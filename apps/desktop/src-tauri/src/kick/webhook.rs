mod delivery;
mod signing_key;
#[cfg(test)]
mod tests;

use std::{
    net::{Ipv4Addr, SocketAddr},
    path::PathBuf,
    sync::Arc,
};

use serde::{Deserialize, Serialize};
use tokio::{
    net::TcpListener,
    sync::{Mutex, broadcast, oneshot, watch},
    task::JoinHandle,
};

use delivery::Deliveries;
use signing_key::SigningKeys;

#[derive(Debug, Deserialize)]
pub(crate) struct KickChatMessage {
    pub(crate) message_id: String,
    pub(crate) broadcaster: KickUser,
    pub(crate) sender: KickUser,
    pub(crate) content: String,
    pub(crate) created_at: String,
    pub(crate) replies_to: Option<KickReply>,
    #[serde(default)]
    pub(crate) emotes: Vec<KickEmote>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct KickUser {
    #[serde(alias = "id")]
    pub(crate) user_id: u64,
    pub(crate) username: String,
    #[serde(alias = "profile_pic")]
    pub(crate) profile_picture: Option<String>,
    pub(crate) identity: Option<KickIdentity>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct KickIdentity {
    #[serde(alias = "color")]
    pub(crate) username_color: Option<String>,
    #[serde(default)]
    pub(crate) badges: Vec<KickBadge>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct KickBadge {
    #[serde(default)]
    pub(crate) text: String,
    #[serde(rename = "type")]
    pub(crate) kind: String,
    pub(crate) count: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct KickReply {
    pub(crate) message_id: String,
    pub(crate) content: String,
    pub(crate) sender: KickUser,
}

#[derive(Debug, Deserialize)]
pub(crate) struct KickEmote {
    pub(crate) emote_id: String,
    pub(crate) positions: Vec<KickEmotePosition>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct KickEmotePosition {
    pub(crate) s: usize,
    pub(crate) e: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WebhookStatus {
    pub(crate) enabled: bool,
    pub(crate) listening: bool,
    pub(crate) last_event_at: Option<String>,
    pub(crate) error: Option<String>,
}

struct Listener {
    _stop_on_drop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

pub(crate) struct KickWebhook {
    directory: PathBuf,
    address: SocketAddr,
    listener: Mutex<Option<Listener>>,
    deliveries: Arc<Deliveries>,
}

impl KickWebhook {
    pub(crate) fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            address: (Ipv4Addr::LOCALHOST, 17382).into(),
            listener: Mutex::new(None),
            deliveries: Arc::new(Deliveries::new()),
        }
    }

    pub(crate) fn subscribe(&self) -> broadcast::Receiver<Arc<KickChatMessage>> {
        self.deliveries.messages.subscribe()
    }

    pub(crate) fn observe(&self) -> watch::Receiver<WebhookStatus> {
        self.deliveries.status.subscribe()
    }

    pub(crate) async fn restore(&self, has_personal_app: bool) {
        if !has_personal_app {
            return;
        }
        let mut listener = self.listener.lock().await;
        match self.directory.join("kick-webhook-enabled").try_exists() {
            Ok(true) => self.start(&mut listener).await,
            Ok(false) => {}
            Err(_) => self.deliveries.status.send_modify(|s| {
                s.error = Some("Couldn't restore the saved Kick chat connection.".into());
            }),
        }
    }

    async fn start(&self, listener: &mut Option<Listener>) {
        if listener
            .as_ref()
            .is_some_and(|listener| !listener.task.is_finished())
        {
            return;
        }
        let mut status = WebhookStatus {
            enabled: true,
            ..Default::default()
        };
        let Ok(socket) = TcpListener::bind(self.address).await else {
            status.error = Some("Couldn't restore the saved Kick chat connection.".into());
            self.deliveries.status.send_replace(status);
            return;
        };
        status.listening = true;
        self.deliveries.status.send_replace(status);
        let (stop, closed) = oneshot::channel();
        let task = tokio::spawn(self.deliveries.clone().serve(socket, closed));
        *listener = Some(Listener {
            _stop_on_drop: stop,
            task,
        });
    }
}
