use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};

use reqwest::{Method, StatusCode};
use serde::Deserialize;
use tokio::sync::Mutex;

use super::directory::{Api, read_data};
use crate::{kick::KickAccounts, workspace::Workspace};

const PATH: &str = "events/subscriptions";
const EVENT: &str = "chat.message.sent";
pub(super) const CHECK_INTERVAL: Duration = Duration::from_secs(180);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Key {
    app: String,
    broadcaster: u64,
}

struct Listening {
    subscription: String,
    owned: bool,
    readers: HashSet<String>,
    checked: Instant,
}

#[derive(Default)]
pub(super) struct Subscriptions {
    active: Mutex<HashMap<Key, Listening>>,
}

#[derive(Deserialize)]
struct Remote {
    id: String,
    app_id: String,
    broadcaster_user_id: u64,
    event: String,
    method: String,
    version: u32,
}

impl Remote {
    fn matches(&self, key: &Key) -> bool {
        self.app_id == key.app
            && self.broadcaster_user_id == key.broadcaster
            && self.event == EVENT
            && self.method == "webhook"
            && self.version == 1
            && !self.id.is_empty()
    }
}

#[derive(Deserialize)]
struct Created {
    subscription_id: Option<String>,
    error: Option<String>,
    name: String,
    version: u32,
}

async fn record(
    workspace: &Arc<Workspace>,
    key: &Key,
    subscription: &str,
    owned: bool,
) -> Result<(), String> {
    let workspace = Arc::clone(workspace);
    let id = subscription.to_owned();
    let app = key.app.clone();
    let broadcaster = owned.then_some(key.broadcaster);
    tauri::async_runtime::spawn_blocking(move || {
        workspace.record_kick_subscription(&app, &id, broadcaster)
    })
    .await
    .map_err(|_| "Couldn't update the saved Kick subscriptions.")?
    .map_err(|_| "Couldn't update the saved Kick subscriptions.".into())
}

async fn saved(
    workspace: &Arc<Workspace>,
    app: &str,
) -> Result<std::collections::BTreeMap<String, u64>, String> {
    let workspace = Arc::clone(workspace);
    let app = app.to_owned();
    tauri::async_runtime::spawn_blocking(move || workspace.kick_subscriptions(&app))
        .await
        .map_err(|_| "Couldn't read the saved Kick subscriptions.")?
        .map_err(|_| "Couldn't read the saved Kick subscriptions.".into())
}

async fn remove(
    api: &Api,
    accounts: &KickAccounts,
    key: &Key,
    subscription: &str,
) -> Result<(), String> {
    let (app, token) = accounts.app_grant().await?;
    if key.app != app {
        return Err("The saved Kick connection changed. Reopen the channel.".into());
    }
    let response = api
        .execute(
            api.request(Method::DELETE, PATH)
                .query(&[("id", subscription)]),
            &token,
        )
        .await?;
    if response.status() == StatusCode::UNAUTHORIZED {
        accounts.invalidate_app_token(&token).await;
    }
    if response.status().is_success() || response.status() == StatusCode::NOT_FOUND {
        Ok(())
    } else {
        Err("Couldn't remove the Kick subscription.".into())
    }
}

impl Subscriptions {
    pub(super) async fn ensure(
        &self,
        api: &Api,
        accounts: &KickAccounts,
        workspace: &Arc<Workspace>,
        reader: &str,
        broadcaster: u64,
    ) -> Result<Key, String> {
        let (app, token) = accounts.app_grant().await?;
        let key = Key { app, broadcaster };
        let mut active = self.active.lock().await;
        if let Some(listening) = active.get_mut(&key)
            && listening.checked.elapsed() < CHECK_INTERVAL
        {
            listening.readers.insert(reader.into());
            return Ok(key);
        }
        let cached = saved(workspace, &key.app).await?;
        let query = api
            .request(Method::GET, PATH)
            .query(&[("broadcaster_user_id", broadcaster)]);
        let response = api.execute(query, &token).await?;
        if response.status() == StatusCode::UNAUTHORIZED {
            accounts.invalidate_app_token(&token).await;
        }
        let existing: Vec<Remote> = read_data(response).await?;
        let (subscription, owned) = if let Some(remote) =
            existing.iter().find(|row| row.matches(&key))
        {
            let owned = cached.get(&remote.id) == Some(&broadcaster);
            (remote.id.clone(), owned)
        } else {
            let body = serde_json::json!({"broadcaster_user_id":broadcaster,"events":[{"name":EVENT,"version":1}],"method":"webhook"});
            let response = api
                .execute(api.request(Method::POST, PATH).json(&body), &token)
                .await?;
            if response.status() == StatusCode::UNAUTHORIZED {
                accounts.invalidate_app_token(&token).await;
            }
            let created: Vec<Created> = read_data(response).await?;
            let subscription = created
                .into_iter()
                .find(|row| {
                    row.name == EVENT
                        && row.version == 1
                        && row.error.as_deref().unwrap_or("").is_empty()
                })
                .and_then(|row| row.subscription_id)
                .filter(|id| !id.is_empty())
                .ok_or("Kick declined the connection for this channel.")?;
            if let Err(error) = record(workspace, &key, &subscription, true).await {
                let _ = remove(api, accounts, &key, &subscription).await;
                return Err(error);
            }
            (subscription, true)
        };
        let mut readers = active
            .remove(&key)
            .map(|previous| previous.readers)
            .unwrap_or_default();
        readers.insert(reader.into());
        active.insert(
            key.clone(),
            Listening {
                subscription,
                owned,
                readers,
                checked: Instant::now(),
            },
        );
        Ok(key)
    }

    pub(super) async fn release(
        &self,
        api: &Api,
        accounts: &KickAccounts,
        workspace: &Arc<Workspace>,
        reader: &str,
        key: Key,
    ) {
        // Keep a rejoin from borrowing a subscription while its last reader is removing it.
        let mut active = self.active.lock().await;
        let Some(listening) = active.get_mut(&key) else {
            return;
        };
        listening.readers.remove(reader);
        if !listening.readers.is_empty() {
            return;
        }
        let entry = active.remove(&key).expect("last subscriber");
        if entry.owned
            && remove(api, accounts, &key, &entry.subscription)
                .await
                .is_ok()
        {
            let _ = record(workspace, &key, &entry.subscription, false).await;
        }
    }

    pub(super) async fn recover(
        &self,
        api: &Api,
        accounts: &KickAccounts,
        workspace: &Arc<Workspace>,
    ) -> Result<(), String> {
        let Some(app) = accounts.status().await?.client_id else {
            return Ok(());
        };
        let owned = saved(workspace, &app).await?;
        if owned.is_empty() {
            return Ok(());
        }
        let active = self.active.lock().await;
        for (subscription, broadcaster) in owned {
            let key = Key {
                app: app.clone(),
                broadcaster,
            };
            if active
                .get(&key)
                .is_some_and(|room| room.subscription == subscription)
            {
                continue;
            }
            // Kick can retire a subscription while this PC is off. Only delete an
            // exact live match, and forget the local receipt when it is already gone.
            let (current_app, token) = accounts.app_grant().await?;
            if app != current_app {
                return Err("The saved Kick connection changed. Reopen the channel.".into());
            }
            let response = api
                .execute(
                    api.request(Method::GET, PATH)
                        .query(&[("broadcaster_user_id", broadcaster)]),
                    &token,
                )
                .await?;
            if response.status() == StatusCode::UNAUTHORIZED {
                accounts.invalidate_app_token(&token).await;
            }
            let remote: Vec<Remote> = read_data(response).await?;
            if !remote
                .iter()
                .any(|row| row.id == subscription && row.matches(&key))
                || remove(api, accounts, &key, &subscription).await.is_ok()
            {
                record(workspace, &key, &subscription, false).await?;
            }
        }
        Ok(())
    }
}
