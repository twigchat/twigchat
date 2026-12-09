use std::collections::BTreeSet;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{Value, json, value::RawValue};
use tokio::net::TcpStream;
use tokio::sync::watch;
use tokio::time::{Instant, sleep_until, timeout};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};

use super::{PlatformUser, PresenceEvent, dispatch};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

#[derive(Deserialize)]
struct Envelope<'a> {
    op: u8,
    #[serde(borrow)]
    d: &'a RawValue,
}

#[derive(Deserialize)]
struct Dispatch<'a> {
    #[serde(rename = "type")]
    kind: &'a str,
    #[serde(borrow)]
    body: &'a RawValue,
}

fn presence_event(payload: &RawValue) -> Option<PresenceEvent> {
    let event: Dispatch = serde_json::from_str(payload.get()).ok()?;
    // Cosmetic announcements can contain large paints. Skip their payloads
    // before allocating a JSON tree or sending anything to the renderer.
    if !matches!(
        event.kind,
        "emote_set.update" | "entitlement.create" | "entitlement.delete"
    ) {
        return None;
    }
    dispatch(event.kind, &serde_json::from_str(event.body.get()).ok()?)
}

async fn subscriptions(
    socket: &mut Socket,
    current: &BTreeSet<PlatformUser>,
    next: &BTreeSet<PlatformUser>,
) -> Option<()> {
    let changes = current
        .difference(next)
        .flat_map(|id| [(36, "entitlement.*", id), (36, "user.presence", id)])
        .chain(next.difference(current).map(|id| (35, "entitlement.*", id)));
    // A channel subscription also installs an implicit user.presence topic on 7TV.
    for (op, topic, room) in changes {
        let condition = json!({ "ctx": "channel", "platform": room.platform.as_str().to_ascii_uppercase(), "id": room.id });
        let command = json!({ "op": op, "d": { "type": topic, "condition": condition } });
        socket.send(Message::text(command.to_string())).await.ok()?;
    }
    Some(())
}

pub(super) async fn listen(
    endpoint: &str,
    desired: &mut watch::Receiver<BTreeSet<PlatformUser>>,
    emit: &impl Fn(PresenceEvent) -> bool,
) -> Option<()> {
    let (mut socket, _) = timeout(Duration::from_secs(15), connect_async(endpoint))
        .await
        .ok()?
        .ok()?;
    let mut current = BTreeSet::new();
    let mut limit = None;
    let mut idle = Duration::from_secs(15);
    let mut deadline = Instant::now() + idle;
    loop {
        let frame = tokio::select! {
            _ = sleep_until(deadline) => return None,
            frame = socket.next() => Some(frame?.ok()?),
            changed = desired.changed() => { changed.ok()?; None }
        };
        let mut reconcile = frame.is_none();
        if let Some(frame) = frame {
            match frame {
                Message::Text(text) => {
                    let event: Envelope = serde_json::from_str(&text).ok()?;
                    match event.op {
                        0 => {
                            if let Some(update) = presence_event(event.d)
                                && !emit(update)
                            {
                                return None;
                            }
                        }
                        1 => {
                            let hello: Value = serde_json::from_str(event.d.get()).ok()?;
                            let topics = hello["subscription_limit"]
                                .as_u64()
                                .filter(|n| *n > 0)
                                .unwrap_or(500);
                            limit = Some((topics.min(500) / 2) as usize);
                            reconcile = true;
                            let interval =
                                hello["heartbeat_interval"].as_u64()?.clamp(1_000, 120_000);
                            idle = Duration::from_millis(interval * 2 + 5_000);
                        }
                        4 | 6 | 7 => return None,
                        _ => {}
                    }
                }
                Message::Ping(_) => socket.flush().await.ok()?,
                Message::Close(_) => return None,
                _ => {}
            }
            deadline = Instant::now() + idle;
        }
        if let Some(max) = limit
            && reconcile
        {
            let next = desired
                .borrow_and_update()
                .iter()
                .take(max)
                .cloned()
                .collect();
            subscriptions(&mut socket, &current, &next).await?;
            current = next;
        }
    }
}
