use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use rand::Rng;
use tokio::net::TcpStream;
use tokio::sync::Mutex;
use tokio::time::{Instant, sleep_until, timeout_at};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite};

use crate::chat::ChatUpdate;
use crate::chat::irc::Line;
use tungstenite::Message;

pub(super) const TWITCH_IRC: &str = "wss://irc-ws.chat.twitch.tv:443";
const VERIFY_TIMEOUT: Duration = Duration::from_secs(15);
const IDLE_TIMEOUT: Duration = Duration::from_secs(7 * 60);
const RESTORE_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Debug, PartialEq, Eq)]
pub(super) enum ReadError {
    Disconnected,
    Unverified,
    Denied,
}

async fn connect_guest(
    endpoint: &str,
) -> Result<WebSocketStream<MaybeTlsStream<TcpStream>>, tungstenite::Error> {
    let (mut socket, _) = connect_async(endpoint).await?;
    let guest = rand::thread_rng().gen_range(1000..100000);

    // The anonymous handshake used by tmi.js carries no viewer credential.
    for command in [
        "CAP REQ :twitch.tv/tags twitch.tv/commands".to_owned(),
        "PASS SCHMOOPIIE".to_owned(),
        format!("NICK justinfan{guest}"),
    ] {
        socket.send(Message::text(command)).await?;
    }
    Ok(socket)
}

pub(super) struct GuestIrc {
    endpoint: String,
    next_connect: Mutex<Option<Instant>>,
    next_join: Mutex<Option<Instant>>,
}

impl GuestIrc {
    pub(super) fn new(endpoint: &str) -> Self {
        Self {
            endpoint: endpoint.into(),
            next_connect: Mutex::default(),
            next_join: Mutex::default(),
        }
    }

    pub(super) async fn listen<F: Future<Output = bool>>(
        &self,
        login: &str,
        restoring: bool,
        on_verified: impl FnOnce(String) -> F,
        mut on_update: impl FnMut(ChatUpdate) -> bool,
    ) -> Result<(), ReadError> {
        if restoring {
            wait_for_turn(&self.next_connect).await;
        }
        let welcome_by = Instant::now() + VERIFY_TIMEOUT;
        let mut socket = timeout_at(welcome_by, connect_guest(&self.endpoint))
            .await
            .map_err(|_| ReadError::Disconnected)?
            .map_err(|_| ReadError::Disconnected)?;

        let channel = format!("#{login}");
        let mut verify = Some(on_verified);
        let mut verify_by = None;
        let mut room = None::<String>;
        loop {
            let (deadline, elapsed) = if room.is_some() {
                (Instant::now() + IDLE_TIMEOUT, ReadError::Disconnected)
            } else if let Some(verify_by) = verify_by {
                (verify_by, ReadError::Unverified)
            } else {
                (welcome_by, ReadError::Disconnected)
            };
            let frame = timeout_at(deadline, socket.next())
                .await
                .map_err(|_| elapsed)?
                .ok_or(ReadError::Disconnected)?
                .map_err(|_| ReadError::Disconnected)?;
            let text = match frame {
                Message::Text(text) => text,
                Message::Close(_) => return Err(ReadError::Disconnected),
                _ => continue,
            };
            for line in text.lines().filter_map(Line::parse) {
                match line.command {
                    "PING" => {
                        socket
                            .send(Message::text(format!("PONG {}", line.params)))
                            .await
                            .map_err(|_| ReadError::Disconnected)?;
                    }
                    "001" if verify_by.is_none() => {
                        if restoring {
                            wait_for_turn(&self.next_join).await;
                        }
                        socket
                            .send(Message::text(format!("JOIN {channel}")))
                            .await
                            .map_err(|_| ReadError::Disconnected)?;
                        verify_by = Some(Instant::now() + VERIFY_TIMEOUT);
                    }
                    "RECONNECT" => return Err(ReadError::Disconnected),
                    "NOTICE" if line.denies(&channel) => return Err(ReadError::Denied),
                    "ROOMSTATE" if verify_by.is_some() && line.target() == channel => {
                        if let Some(confirm) = verify.take() {
                            let id = line
                                .tag("room-id")
                                .filter(|id| id.bytes().all(|b| b.is_ascii_digit()))
                                .ok_or(ReadError::Unverified)?;
                            if !confirm(id.to_owned()).await {
                                return Err(ReadError::Unverified);
                            }
                            room = Some(id.to_owned());
                        } else if line
                            .tag("room-id")
                            .is_some_and(|id| Some(id) != room.as_deref())
                        {
                            return Err(ReadError::Unverified);
                        }
                    }
                    _ if line.target() == channel => {
                        if let Some(id) = &room
                            && let Some(update) = line.chat_update(id)
                            && !on_update(update)
                        {
                            return Ok(());
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

async fn wait_for_turn(next: &Mutex<Option<Instant>>) {
    let mut next = next.lock().await;
    if let Some(allowed) = *next {
        sleep_until(allowed).await;
    }
    *next = Some(Instant::now() + RESTORE_INTERVAL);
}

#[cfg(test)]
mod tests;
