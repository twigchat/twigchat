use std::{
    collections::{HashSet, VecDeque},
    convert::Infallible,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use chrono::{DateTime, Utc};
use http_body_util::{BodyExt, Empty, Limited};
use hyper::{
    HeaderMap, Method, Request, Response, StatusCode,
    body::{Bytes, Incoming},
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::TokioIo;
use tokio::{
    net::TcpListener,
    sync::{broadcast, oneshot, watch},
    task::JoinSet,
    time::timeout,
};

use super::{KickChatMessage, SigningKeys, WebhookStatus};

const BODY_LIMIT: usize = 64 * 1024;
const MAX_CONNECTIONS: usize = 64;
const MAX_AGE_SECONDS: i64 = 300;
const CLOCK_SKEW_SECONDS: i64 = 60;

#[derive(Default)]
struct RecentDeliveries {
    ids: HashSet<Arc<str>>,
    expires: VecDeque<(Instant, Arc<str>)>,
}

impl RecentDeliveries {
    fn insert(&mut self, id: &str) -> Result<bool, StatusCode> {
        let now = Instant::now();
        while self
            .expires
            .front()
            .is_some_and(|(expiry, _)| *expiry <= now)
        {
            let (_, expired) = self.expires.pop_front().unwrap();
            self.ids.remove(&expired);
        }
        if self.ids.contains(id) {
            return Ok(false);
        }
        // Keep every accepted ID for its entire replay window, including clock skew.
        if self.ids.len() >= 131_072 {
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
        let id: Arc<str> = id.into();
        self.ids.insert(id.clone());
        self.expires.push_back((
            now + Duration::from_secs((MAX_AGE_SECONDS + CLOCK_SKEW_SECONDS + 1) as u64),
            id,
        ));
        Ok(true)
    }
}

pub(super) struct Deliveries {
    pub(super) messages: broadcast::Sender<Arc<KickChatMessage>>,
    pub(super) status: watch::Sender<WebhookStatus>,
    pub(super) keys: SigningKeys,
    recent: Mutex<RecentDeliveries>,
}

impl Deliveries {
    pub(super) fn new() -> Self {
        Self {
            messages: broadcast::channel(1024).0,
            status: watch::channel(WebhookStatus::default()).0,
            keys: SigningKeys::kick(),
            recent: Mutex::default(),
        }
    }

    pub(super) async fn serve(
        self: Arc<Self>,
        socket: TcpListener,
        mut stop: oneshot::Receiver<()>,
    ) {
        let mut connections = JoinSet::new();
        loop {
            tokio::select! {
                biased;
                _ = &mut stop => break,
                _ = connections.join_next(), if !connections.is_empty() => {},
                next = socket.accept(), if connections.len() < MAX_CONNECTIONS => {
                    let stream = match next {
                        Ok((stream, _)) => stream,
                        Err(error) if matches!(error.kind(), std::io::ErrorKind::ConnectionAborted | std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::Interrupted) => continue,
                        Err(_) => {
                            self.status.send_modify(|s| {
                                s.listening = false;
                                s.error = Some("The Kick chat connection stopped.".into());
                            });
                            break;
                        }
                    };
                    connections.spawn(self.clone().serve_connection(stream));
                }
            }
        }
        connections.shutdown().await;
    }

    async fn serve_connection(self: Arc<Self>, stream: tokio::net::TcpStream) {
        let http = http1::Builder::new()
            .keep_alive(false)
            .max_headers(40)
            .max_buf_size(16 * 1024)
            .serve_connection(
                TokioIo::new(stream),
                service_fn(move |request| {
                    let receiver = self.clone();
                    async move {
                        let status = match receiver.handle(request).await {
                            Ok(()) => StatusCode::NO_CONTENT,
                            Err(status) => status,
                        };
                        let mut response = Response::new(Empty::<Bytes>::new());
                        *response.status_mut() = status;
                        Ok::<_, Infallible>(response)
                    }
                }),
            );
        let _ = timeout(Duration::from_secs(12), http).await;
    }

    async fn handle(&self, request: Request<Incoming>) -> Result<(), StatusCode> {
        if request.uri().path_and_query().map(|p| p.as_str()) != Some("/kick/events") {
            return Err(StatusCode::NOT_FOUND);
        }
        if request.method() != Method::POST {
            return Err(StatusCode::METHOD_NOT_ALLOWED);
        }
        let (parts, body) = request.into_parts();
        let body = Limited::new(body, BODY_LIMIT)
            .collect()
            .await
            .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?
            .to_bytes();
        self.process(&parts.headers, &body).await
    }

    async fn process(&self, headers: &HeaderMap, body: &[u8]) -> Result<(), StatusCode> {
        let header = |name| {
            let mut values = headers.get_all(name).iter();
            let value = values
                .next()
                .and_then(|v| v.to_str().ok())
                .filter(|v| !v.is_empty());
            if values.next().is_some() {
                return Err(StatusCode::BAD_REQUEST);
            }
            value.ok_or(StatusCode::BAD_REQUEST)
        };
        let id = header("kick-event-message-id")?;
        let stamp = header("kick-event-message-timestamp")?;
        let kind = header("kick-event-type")?;
        let version = header("kick-event-version")?;
        let signature = header("kick-event-signature")?;
        if id.len() > 128
            || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || stamp.len() > 64
        {
            return Err(StatusCode::BAD_REQUEST);
        }
        let sent = DateTime::parse_from_rfc3339(stamp).map_err(|_| StatusCode::BAD_REQUEST)?;
        let age = Utc::now().signed_duration_since(sent).num_seconds();
        if !(-CLOCK_SKEW_SECONDS..=MAX_AGE_SECONDS).contains(&age) {
            return Err(StatusCode::FORBIDDEN);
        }
        if let Err(status) = self.keys.verify(id, stamp, body, signature).await {
            if status == StatusCode::SERVICE_UNAVAILABLE {
                self.status.send_modify(|s| {
                    s.error = Some(
                        "Couldn't verify the delivery with Kick's current public signing key."
                            .into(),
                    )
                });
            }
            return Err(status);
        }
        // Kick signs the ID, time and raw body. Never use the unsigned event headers alone to route a message.
        if (kind, version) != ("chat.message.sent", "1") {
            return Ok(());
        }
        let message: KickChatMessage =
            serde_json::from_slice(body).map_err(|_| StatusCode::BAD_REQUEST)?;
        if message.broadcaster.user_id == 0
            || message.sender.user_id == 0
            || message.message_id.is_empty()
            || DateTime::parse_from_rfc3339(&message.created_at).is_err()
        {
            return Err(StatusCode::BAD_REQUEST);
        }
        if self.recent.lock().unwrap().insert(id)? {
            let _ = self.messages.send(Arc::new(message));
            self.status.send_modify(|s| {
                s.last_event_at = Some(Utc::now().to_rfc3339());
                s.error = None;
            });
        }
        Ok(())
    }
}
