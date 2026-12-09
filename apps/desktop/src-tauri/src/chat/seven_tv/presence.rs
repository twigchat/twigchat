mod wire;

use std::collections::BTreeSet;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{Runtime, State, Webview, async_runtime, ipc::JavaScriptChannelId};
use tokio::sync::watch;
use tokio::time::{Instant, sleep};

use super::artwork::EmoteSet;
use crate::chat::{public_emotes::Catalogue, recovery::ReconnectBackoff};
use crate::workspace::Platform;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PlatformUser {
    platform: Platform,
    id: String,
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum PresenceEvent {
    Reset,
    Set {
        set_id: String,
        emotes: Catalogue,
    },
    Grant {
        set_id: String,
        senders: Vec<PlatformUser>,
        active: bool,
    },
}

fn dispatch(kind: &str, body: &Value) -> Option<PresenceEvent> {
    let object = &body["object"];
    match kind {
        // On a channel presence subscription 7TV sends a full list of pushed
        // entries when it announces or refreshes a personal set.
        "emote_set.update" => {
            let id = body["id"].as_str()?.to_owned();
            let fields = body["pushed"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default();
            let emotes = EmoteSet::from_presence(id.clone(), fields).personal_catalogue();
            Some(PresenceEvent::Set { set_id: id, emotes })
        }
        event @ ("entitlement.create" | "entitlement.delete") if object["kind"] == "EMOTE_SET" => {
            let senders: Vec<_> = object["user"]["connections"]
                .as_array()?
                .iter()
                .filter_map(|c| {
                    let platform = match c["platform"].as_str()? {
                        "TWITCH" => Platform::Twitch,
                        "KICK" => Platform::Kick,
                        _ => return None,
                    };
                    let id = c["id"].as_str().filter(|id| valid_id(id))?;
                    Some(PlatformUser {
                        platform,
                        id: id.into(),
                    })
                })
                .collect();
            if senders.is_empty() {
                return None;
            }
            Some(PresenceEvent::Grant {
                set_id: object["ref_id"].as_str()?.into(),
                senders,
                active: event == "entitlement.create",
            })
        }
        _ => None,
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 20 && id.bytes().all(|byte| byte.is_ascii_digit())
}

struct Worker {
    rooms: watch::Sender<BTreeSet<PlatformUser>>,
    task: async_runtime::JoinHandle<()>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[derive(Default)]
pub(crate) struct PresenceListener(Mutex<Option<Worker>>);

#[tauri::command]
pub(crate) fn watch_seven_tv_channels<R: Runtime>(
    webview: Webview<R>,
    listener: State<'_, PresenceListener>,
    rooms: Vec<PlatformUser>,
    on_event: Option<JavaScriptChannelId>,
) {
    let rooms: BTreeSet<_> = rooms
        .into_iter()
        .filter(|room| valid_id(&room.id))
        .collect();
    let mut worker = listener.0.lock().expect("7TV presence listener");
    if rooms.is_empty() {
        worker.take();
    } else if let Some(id) = on_event {
        worker.take();
        let events = id.channel_on(webview);
        let (rooms, mut desired) = watch::channel(rooms);
        let task = async_runtime::spawn(async move {
            let mut backoff = ReconnectBackoff::default();
            loop {
                let started = Instant::now();
                wire::listen("wss://events.7tv.io/v3", &mut desired, &|event| {
                    events.send(event).is_ok()
                })
                .await;
                if events.send(PresenceEvent::Reset).is_err() {
                    break;
                }
                sleep(backoff.after_disconnect(started.elapsed())).await;
            }
        });
        *worker = Some(Worker { rooms, task });
    } else if let Some(worker) = worker.as_ref() {
        worker.rooms.send_replace(rooms);
    }
}

#[cfg(test)]
mod tests;
