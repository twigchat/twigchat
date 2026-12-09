use std::time::Duration;

use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::Value;
use tokio::net::TcpStream;
use tokio::time::{Instant, sleep, timeout, timeout_at};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use url::Url;

use super::Disconnect;

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

#[derive(Deserialize)]
pub(super) struct Frame {
    pub metadata: Metadata,
    pub payload: Value,
}

#[derive(Deserialize)]
pub(super) struct Metadata {
    pub message_type: String,
    pub message_id: String,
    pub message_timestamp: String,
}

pub(super) struct Connection {
    socket: Socket,
    pub session_id: String,
    keepalive: Duration,
    deadline: Instant,
    endpoint: Url,
}

impl Connection {
    pub async fn open(endpoint: &Url) -> Result<Self, Disconnect> {
        timeout(Duration::from_secs(10), async {
            let (mut socket, _) = connect_async(endpoint.as_str())
                .await
                .map_err(|_| Disconnect::Lost)?;
            let welcome = read_frame(&mut socket).await?;
            if welcome.metadata.message_type != "session_welcome" {
                return Err(Disconnect::Lost);
            }
            let session = &welcome.payload["session"];
            let session_id = session["id"]
                .as_str()
                .filter(|id| !id.is_empty())
                .ok_or(Disconnect::Lost)?;
            let seconds = session["keepalive_timeout_seconds"]
                .as_u64()
                .filter(|seconds| (1..=600).contains(seconds))
                .ok_or(Disconnect::Lost)?;
            let keepalive = Duration::from_secs(seconds);
            Ok(Self {
                socket,
                session_id: session_id.into(),
                keepalive,
                deadline: Instant::now() + keepalive,
                endpoint: endpoint.clone(),
            })
        })
        .await
        .map_err(|_| Disconnect::Lost)?
    }

    pub async fn receive(
        mut self,
        mut deliver: impl FnMut(Frame) -> Result<(), Disconnect>,
        mut transferred: impl FnMut(String),
    ) -> Disconnect {
        loop {
            let frame = match self.next().await {
                Ok(frame) => frame,
                Err(cause) => return cause,
            };
            if frame.metadata.message_type == "session_reconnect" {
                let Some(url) = self.transfer_url(&frame) else {
                    return Disconnect::Lost;
                };
                self = match self.handoff(url, &mut deliver).await {
                    Ok(next) => {
                        transferred(next.session_id.clone());
                        next
                    }
                    Err(cause) => return cause,
                };
            } else if let Err(cause) = deliver(frame) {
                return cause;
            }
        }
    }

    async fn handoff(
        mut self,
        url: Url,
        deliver: &mut impl FnMut(Frame) -> Result<(), Disconnect>,
    ) -> Result<Self, Disconnect> {
        // Twitch allows 30 seconds for the replacement to welcome the transferred session.
        let transfer = timeout(Duration::from_secs(30), async {
            let mut delay = Duration::from_secs(1);
            loop {
                if let Ok(next) = Self::open(&url).await {
                    return next;
                }
                sleep(delay).await;
                delay = (delay * 2).min(Duration::from_secs(8));
            }
        });
        tokio::pin!(transfer);
        loop {
            tokio::select! {
                biased;
                next = &mut transfer => {
                    let next = next.map_err(|_| Disconnect::Lost)?;
                    self.finish_handoff(deliver).await?;
                    return Ok(next);
                }
                frame = self.next() => match frame {
                    Ok(frame) => deliver(frame)?,
                    Err(_) => return transfer.await.map_err(|_| Disconnect::Lost),
                },
            }
        }
    }

    async fn finish_handoff(
        &mut self,
        deliver: &mut impl FnMut(Frame) -> Result<(), Disconnect>,
    ) -> Result<(), Disconnect> {
        // Frames already sent by Twitch can cross our close. Drain until the peer's close,
        // with an absolute deadline so a stalled or busy old socket cannot hold up the new one.
        let deadline = Instant::now() + Duration::from_secs(1);
        let _ = timeout_at(deadline, self.socket.close(None)).await;
        while Instant::now() < deadline {
            let Ok(Ok(frame)) = timeout_at(deadline, read_frame(&mut self.socket)).await else {
                break;
            };
            deliver(frame)?;
        }
        Ok(())
    }

    async fn next(&mut self) -> Result<Frame, Disconnect> {
        let frame = timeout_at(self.deadline, read_frame(&mut self.socket))
            .await
            .map_err(|_| Disconnect::Lost)??;
        if matches!(
            frame.metadata.message_type.as_str(),
            "notification" | "session_keepalive"
        ) {
            self.deadline = Instant::now() + self.keepalive;
        }
        Ok(frame)
    }

    fn transfer_url(&self, frame: &Frame) -> Option<Url> {
        let url = Url::parse(frame.payload["session"]["reconnect_url"].as_str()?).ok()?;
        if url.scheme() == "wss"
            || (self.endpoint.scheme() == "ws" && url.origin() == self.endpoint.origin())
        {
            Some(url)
        } else {
            None
        }
    }
}

async fn read_frame(socket: &mut Socket) -> Result<Frame, Disconnect> {
    while let Some(message) = socket.next().await {
        match message.map_err(|_| Disconnect::Lost)? {
            Message::Text(text) => {
                return serde_json::from_str(&text).map_err(|_| Disconnect::Lost);
            }
            Message::Close(_) => break,
            // Tungstenite answers Ping on the next read. No application messages are sent.
            _ => continue,
        }
    }
    Err(Disconnect::Lost)
}
