use super::{DirectFeed, Failure, Reader, Room, Ticket, history};
use crate::{
    chat::{ChatUpdate, MessageFragment, ReplyParent},
    kick::{
        channels::receiving::{chat_row, native_emote},
        webhook::KickUser,
    },
};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{HashSet, VecDeque},
    time::Duration,
};
use tokio::time::{Instant, sleep_until, timeout};
use tokio_tungstenite::{
    connect_async_with_config,
    tungstenite::{Message, protocol::WebSocketConfig},
};

#[derive(Default)]
pub(super) struct RecentMessages {
    order: VecDeque<String>,
    ids: HashSet<String>,
}

impl RecentMessages {
    pub(super) fn contains_message(&self, id: &str) -> bool {
        self.ids.contains(&format!("message:{id}"))
    }

    fn insert(&mut self, id: &str) -> bool {
        if !self.ids.insert(id.into()) {
            return false;
        }
        self.order.push_back(id.into());
        if self.order.len() > 1024
            && let Some(old) = self.order.pop_front()
        {
            self.ids.remove(&old);
        }
        true
    }
}

#[derive(Deserialize)]
pub(super) struct MessageEvent {
    pub(super) id: String,
    pub(super) chat_id: Option<u64>,
    chatroom_id: Option<u64>,
    sender: KickUser,
    content: String,
    pub(super) created_at: String,
    #[serde(rename = "type")]
    kind: Option<String>,
    metadata: Option<Value>,
    #[serde(default)]
    thread_parent_id: Value,
}

fn object(value: &Value) -> Option<Value> {
    if let Some(raw) = value.as_str() {
        serde_json::from_str(raw).ok()
    } else {
        Some(value.clone())
    }
}

fn parent(event: &MessageEvent) -> Option<ReplyParent> {
    if event.kind.as_deref() != Some("reply") {
        return None;
    }
    let meta = object(event.metadata.as_ref()?)?;
    let message = &meta["original_message"];
    let parent_id = message["id"]
        .as_str()
        .filter(|id| !id.is_empty() && *id != event.id)?;
    let thread_id = event
        .thread_parent_id
        .as_str()
        .filter(|id| !id.trim().is_empty() && *id != event.id);
    let sender = &meta["original_sender"];
    Some(ReplyParent::new(
        parent_id.into(),
        thread_id.map(str::to_owned),
        sender["id"]
            .as_u64()
            .filter(|id| *id != 0)
            .map(|id| id.to_string()),
        sender["username"].as_str()?.into(),
        message["content"].as_str()?.into(),
    ))
}

fn fragments(text: &str) -> Vec<MessageFragment> {
    let mut parts = Vec::new();
    let mut before = 0;
    for (start, marker) in text.match_indices("[emote:") {
        if start < before {
            continue;
        }
        let rest = &text[start + marker.len()..];
        // Stop at another opening bracket, so a malformed marker can't swallow a valid one.
        let Some(end) = rest.find(['[', ']']) else {
            continue;
        };
        if rest.as_bytes()[end] != b']' {
            continue;
        }
        let after = start + marker.len() + end + 1;
        let Some(emote) = native_emote(&text[start..after]) else {
            continue;
        };
        if before < start {
            parts.push(MessageFragment::Text {
                text: text[before..start].into(),
            });
        }
        parts.push(emote);
        before = after;
    }
    if before < text.len() {
        parts.push(MessageFragment::Text {
            text: text[before..].into(),
        });
    }
    parts
}

fn deliver(publication: &Value, room: Room, reader: &Reader, seen: &mut RecentMessages) {
    let envelope = &publication["data"];
    let event = envelope["event"]
        .as_str()
        .or_else(|| publication["tags"]["event"].as_str());
    if event == Some(r"App\Events\MessageDeletedEvent") {
        let Some(data) = object(&envelope["data"]) else {
            return;
        };
        if data
            .get("chatroom_id")
            .is_some_and(|id| id.as_u64() != Some(room.chatroom))
        {
            return;
        }
        let Some(target) = data["message"]["id"].as_str().filter(|id| !id.is_empty()) else {
            return;
        };
        if seen.insert(&format!("delete:{target}")) {
            // A re-delivered message must not reappear after its deletion.
            seen.insert(&format!("message:{target}"));
            let event_id = data["id"]
                .as_str()
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("kick-delete:{target}"));
            reader.publish(ChatUpdate::Delete {
                event_id,
                id: target.into(),
            });
        }
        return;
    }
    if event != Some(r"App\Events\ChatMessageEvent") {
        return;
    }
    let Some(event) =
        object(&envelope["data"]).and_then(|v| serde_json::from_value::<MessageEvent>(v).ok())
    else {
        return;
    };
    deliver_message(event, room, reader, seen, false);
}

pub(super) fn deliver_message(
    event: MessageEvent,
    room: Room,
    reader: &Reader,
    seen: &mut RecentMessages,
    historical: bool,
) {
    if event.id.is_empty()
        || event.sender.user_id == 0
        || event.sender.username.is_empty()
        || event.chatroom_id.is_some_and(|id| id != room.chatroom)
        || chrono::DateTime::parse_from_rfc3339(&event.created_at).is_err()
        || !seen.insert(&format!("message:{}", event.id))
    {
        return;
    }
    let mut row = chat_row(
        &event.id,
        &event.sender,
        &event.content,
        &event.created_at,
        parent(&event),
        fragments(&event.content),
    );
    row.historical = historical;
    reader.publish(row);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjacent_native_kick_emotes_keep_their_own_artwork() {
        let parts = fragments("[emote:41:FixtureWave][emote:42:FixtureWide]");
        assert_eq!(
            serde_json::to_value(parts).unwrap(),
            json!([
                {"kind":"emote","text":"FixtureWave","src":"https://files.kick.com/emotes/41/fullsize"},
                {"kind":"emote","text":"FixtureWide","src":"https://files.kick.com/emotes/42/fullsize"}
            ])
        );
    }
}

enum Phase {
    Connecting,
    Subscribing,
    Reading,
}

async fn deadline(at: Option<Instant>) {
    match at {
        Some(at) => sleep_until(at).await,
        None => std::future::pending().await,
    }
}

const HANDSHAKE: Duration = Duration::from_secs(12);

fn refresh_at(result: &Value) -> Result<Option<Instant>, Failure> {
    if result["expires"] != true {
        return Ok(None);
    }
    let ttl = result["ttl"]
        .as_u64()
        .ok_or(Failure::Unsupported)?
        .min(86400);
    if ttl == 0 {
        return Err(Failure::Retry);
    }
    Ok(Some(
        Instant::now() + Duration::from_secs(ttl - (ttl / 2).min(60)),
    ))
}

pub(super) async fn read(
    feed: &DirectFeed,
    ticket: Ticket,
    room: Room,
    reader: &Reader,
    seen: &mut RecentMessages,
    retry: &mut Duration,
    loaded_history: &mut bool,
) -> Result<(), Failure> {
    let before_join = chrono::Utc::now();
    let config = WebSocketConfig::default()
        .max_message_size(Some(1024 * 1024))
        .max_frame_size(Some(1024 * 1024));
    let (mut socket, _) = timeout(
        HANDSHAKE,
        connect_async_with_config(ticket.url.as_str(), Some(config), false),
    )
    .await
    .map_err(|_| Failure::Retry)?
    .map_err(|error| match error {
        tokio_tungstenite::tungstenite::Error::Http(response)
            if matches!(response.status().as_u16(), 401 | 403) =>
        {
            Failure::Denied
        }
        _ => Failure::Retry,
    })?;
    let connect = json!({"id":1, "connect":{"token":ticket.token, "name":"twigchat"}});
    socket
        .send(Message::Text(connect.to_string().into()))
        .await
        .map_err(|_| Failure::Retry)?;
    let topic = format!("chatrooms.{}.v2", room.chatroom);
    let mut phase = Phase::Connecting;
    let mut idle = Some(Instant::now() + HANDSHAKE);
    let mut heartbeat = None;
    let mut refresh = None;
    let mut refresh_ack = None;
    let mut refresh_id = 2u64;
    let mut pong = false;
    let mut backlog = std::pin::pin!(history::recent(feed, room, before_join, &reader.selection));
    loop {
        let frame = tokio::select! {
            biased;
            _ = deadline(refresh_ack) => return Err(Failure::Retry),
            _ = deadline(idle) => return Err(Failure::Retry),
            messages = &mut backlog, if matches!(phase, Phase::Reading) && !*loaded_history => {
                *loaded_history = true;
                for event in messages {
                    deliver_message(event, room, reader, seen, true);
                }
                reader.history_ready();
                continue;
            }
            _ = deadline(refresh), if matches!(phase, Phase::Reading) => {
                let token = feed.guest_token(&ticket.client_id).await?;
                refresh_id += 1;
                let command = json!({"id":refresh_id,"refresh":{"token":token}});
                socket.send(Message::Text(command.to_string().into())).await.map_err(|_| Failure::Retry)?;
                refresh = None;
                refresh_ack = Some(Instant::now() + HANDSHAKE);
                continue;
            }
            frame = socket.next() => frame.ok_or(Failure::Retry)?.map_err(|_| Failure::Retry)?,
        };
        let text = match frame {
            Message::Text(text) => text,
            Message::Ping(_) => {
                socket.flush().await.map_err(|_| Failure::Retry)?;
                continue;
            }
            Message::Close(frame) => {
                if frame.is_some_and(|f| permanent_disconnect(u16::from(f.code).into())) {
                    return Err(Failure::Denied);
                }
                return Err(Failure::Retry);
            }
            _ => continue,
        };
        for line in text.lines().filter(|l| !l.is_empty()) {
            let message: Value = serde_json::from_str(line).map_err(|_| Failure::Unsupported)?;
            if message.as_object().is_some_and(|o| o.is_empty()) {
                if pong {
                    socket
                        .send(Message::Text("{}".into()))
                        .await
                        .map_err(|_| Failure::Retry)?;
                }
                continue;
            }
            if let Some(error) = message.get("error") {
                return Err(if error["temporary"] == true || error["code"] == 109 {
                    Failure::Retry
                } else {
                    Failure::Denied
                });
            }
            if let Some(disconnect) = message.pointer("/push/disconnect") {
                return Err(
                    if disconnect["code"]
                        .as_u64()
                        .is_some_and(permanent_disconnect)
                    {
                        Failure::Denied
                    } else {
                        Failure::Retry
                    },
                );
            }
            match phase {
                Phase::Connecting if message["id"] == 1 && message["connect"].is_object() => {
                    let connected = &message["connect"];
                    pong = connected["pong"] == true;
                    heartbeat = connected["ping"]
                        .as_u64()
                        .filter(|s| *s > 0)
                        .map(|s| Duration::from_secs(s.min(86400) + 10));
                    refresh = refresh_at(connected)?;
                    let subscribe = json!({"id":2,"subscribe":{"channel":topic}});
                    socket
                        .send(Message::Text(subscribe.to_string().into()))
                        .await
                        .map_err(|_| Failure::Retry)?;
                    phase = Phase::Subscribing;
                    idle = Some(Instant::now() + HANDSHAKE);
                }
                Phase::Subscribing if message["id"] == 2 && message["subscribe"].is_object() => {
                    phase = Phase::Reading;
                    reader.reception(None);
                }
                Phase::Reading
                    if refresh_ack.is_some()
                        && message["id"] == refresh_id
                        && message["refresh"].is_object() =>
                {
                    refresh_ack = None;
                    refresh = refresh_at(&message["refresh"])?;
                }
                Phase::Reading if message["push"]["channel"].as_str() == Some(&topic) => {
                    if let Some(unsub) = message.pointer("/push/unsubscribe") {
                        return Err(
                            if unsub["code"]
                                .as_u64()
                                .is_some_and(|c| (2500..3000).contains(&c))
                            {
                                Failure::Retry
                            } else {
                                Failure::Denied
                            },
                        );
                    }
                    if let Some(publication) = message.pointer("/push/pub") {
                        deliver(publication, room, reader, seen);
                    }
                }
                _ => {}
            }
        }
        if matches!(phase, Phase::Reading) {
            *retry = Duration::from_secs(1);
            idle = heartbeat.map(|duration| Instant::now() + duration);
        }
    }
}

fn permanent_disconnect(code: u64) -> bool {
    (3500..4000).contains(&code) || (4500..5000).contains(&code) || code == 1008
}
