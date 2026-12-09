mod direct;
mod directory;
pub(crate) mod emotes;
mod receiving;
pub(crate) mod sending;
mod subscriptions;
#[cfg(all(test, windows))]
mod tests;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};
use tauri::{State, ipc::Channel};
use tokio::sync::watch;

use crate::chat::ChatUpdate;
use crate::kick::{KickAccounts, webhook::KickWebhook};
use crate::workspace::{ChannelProfile, JoinedChannel, Platform, Workspace};
use direct::{DirectFeed, Room};
pub(crate) use directory::ChannelResult;
use directory::{Api, valid_batch, valid_id, valid_slug};
use subscriptions::Subscriptions;

pub(crate) fn direct_chat_available() -> bool {
    direct::Endpoints::bundled().is_some()
}

#[derive(Clone)]
pub(crate) struct KickChannels {
    api: Arc<Api>,
    direct: Option<Arc<DirectFeed>>,
    readers: Arc<Mutex<HashMap<String, Arc<Reader>>>>,
    membership_change: Arc<Mutex<()>>,
    subscriptions: Arc<Subscriptions>,
}

struct Reader {
    selection: String,
    login: String,
    viewer_id: Option<String>,
    membership_id: Option<String>,
    channel: OnceLock<JoinedChannel>,
    left: Mutex<HashSet<String>>,
    closed: watch::Sender<bool>,
    sending: tokio::sync::Mutex<()>,
    on_update: Channel<Value>,
}

impl Reader {
    fn publish(&self, update: impl Serialize) {
        if !*self.closed.borrow()
            && self
                .on_update
                .send(json!({"channel":self.login,"update":update}))
                .is_err()
        {
            self.closed.send_replace(true);
        }
    }

    fn reception(&self, reason: Option<&str>) {
        self.publish(json!({"kind":"kick-reception","reason":reason}))
    }

    fn history_ready(&self) {
        self.publish(json!({"kind":"history-ready"}))
    }
}

impl KickChannels {
    pub(crate) fn new() -> Result<Self, String> {
        Ok(Self {
            api: Arc::new(Api::new(
                "https://api.kick.com/public/v1/"
                    .parse()
                    .expect("Kick API URL"),
            )?),
            direct: direct::Endpoints::bundled()
                .map(DirectFeed::new)
                .transpose()?
                .map(Arc::new),
            readers: Arc::default(),
            membership_change: Arc::default(),
            subscriptions: Arc::default(),
        })
    }

    pub(crate) fn recover_subscriptions(
        &self,
        workspace: Arc<Workspace>,
        accounts: Arc<KickAccounts>,
    ) {
        let channels = self.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(60)).await;
                let _ = channels
                    .subscriptions
                    .recover(&channels.api, &accounts, &workspace)
                    .await;
                tokio::time::sleep(Duration::from_secs(240)).await;
            }
        });
    }

    pub(crate) fn leave(
        &self,
        workspace: &Workspace,
        id: &str,
        membership: &str,
    ) -> Result<bool, String> {
        let _change = self
            .membership_change
            .lock()
            .expect("Kick membership change");
        let removed = workspace.leave(Platform::Kick, id, membership)?;
        for reader in self.readers.lock().expect("Kick readers").values() {
            if reader
                .channel
                .get()
                .is_some_and(|c| c.membership_id == membership)
                || reader.membership_id.as_deref() == Some(membership)
            {
                reader.closed.send_replace(true);
            } else if removed && reader.channel.get().is_none() {
                reader.left.lock().expect("Kick leaves").insert(id.into());
            }
        }
        Ok(removed)
    }

    async fn resolve(
        &self,
        accounts: &KickAccounts,
        workspace: Arc<Workspace>,
        reader: Arc<Reader>,
        id: Option<String>,
        direct: Option<&DirectFeed>,
    ) -> Result<Option<(JoinedChannel, Option<Room>)>, String> {
        let snapshot = workspace.clone();
        let saved = tauri::async_runtime::spawn_blocking(move || snapshot.list_for(Platform::Kick))
            .await
            .map_err(|_| "Couldn't read the saved Kick channels.")??;
        if let Some(expected) = &reader.membership_id
            && !saved
                .iter()
                .any(|c| &c.membership_id == expected && Some(&c.profile.id) == id.as_ref())
        {
            return Err("This Kick channel is no longer joined.".into());
        }
        let (key, value) = match &id {
            Some(id) => ("broadcaster_user_id", id),
            None => ("slug", &reader.login),
        };
        let (profile, room) = if let Some(feed) = direct {
            let Some((row, room)) = feed.lookup(&reader.login).await? else {
                return Ok(None);
            };
            if id
                .as_ref()
                .is_some_and(|expected| *expected != row.profile.id)
            {
                return Ok(None);
            }
            (row.profile, Some(room))
        } else {
            let rows = self
                .api
                .channels(accounts, key, std::slice::from_ref(value), true)
                .await?;
            let Some(row) = rows.into_iter().next() else {
                return Ok(None);
            };
            (row.profile, None)
        };
        let expected = saved
            .iter()
            .find(|c| c.profile.id == profile.id)
            .map(|c| c.membership_id.clone());
        let manager = self.clone();
        tauri::async_runtime::spawn_blocking(move || {
            manager.confirm(&workspace, &reader, profile, expected.as_deref())
        })
        .await
        .map_err(|_| "Couldn't save the Kick channel.")?
        .map(|channel| Some((channel, room)))
    }

    fn confirm(
        &self,
        workspace: &Workspace,
        reader: &Reader,
        profile: ChannelProfile,
        expected: Option<&str>,
    ) -> Result<JoinedChannel, String> {
        let _change = self
            .membership_change
            .lock()
            .expect("Kick membership change");
        let id = profile.id.clone();
        let inactive = "This Kick channel is no longer open.";
        if *reader.closed.borrow() || reader.left.lock().expect("Kick leaves").contains(&id) {
            return Err(inactive.into());
        }
        let joined = workspace
            .resolve_if(
                profile,
                |current| {
                    current == expected
                        || (expected.is_none()
                            && self
                                .readers
                                .lock()
                                .expect("Kick readers")
                                .values()
                                .filter_map(|r| r.channel.get())
                                .any(|c| {
                                    c.profile.id == id && Some(c.membership_id.as_str()) == current
                                }))
                },
                || {
                    let permit = reader.closed.borrow();
                    if *permit {
                        Err(inactive.into())
                    } else {
                        Ok(permit)
                    }
                },
            )?
            .ok_or(inactive)?;
        let _ = reader.channel.set(joined.clone());
        Ok(joined)
    }

    fn finish(&self, reader: &Arc<Reader>) {
        let mut readers = self.readers.lock().expect("Kick readers");
        if readers
            .get(&reader.selection)
            .is_some_and(|current| Arc::ptr_eq(current, reader))
        {
            readers.remove(&reader.selection);
        }
    }
}

#[tauri::command]
pub(crate) async fn search_kick_channels(
    kick: State<'_, KickChannels>,
    accounts: State<'_, Arc<KickAccounts>>,
    webhook: State<'_, KickWebhook>,
    query: String,
) -> Result<Vec<ChannelResult>, String> {
    let slug = query.trim().to_ascii_lowercase();
    if !valid_slug(&slug) {
        return Ok(vec![]);
    }
    if let Some(feed) = kick
        .direct
        .as_ref()
        .filter(|_| !webhook.observe().borrow().enabled)
    {
        return feed.search(&slug).await;
    }
    kick.api.channels(&accounts, "slug", &[slug], true).await
}

#[tauri::command]
pub(crate) async fn get_kick_profile_avatars(
    kick: State<'_, KickChannels>,
    accounts: State<'_, Arc<KickAccounts>>,
    viewer_id: String,
    user_ids: Vec<String>,
) -> Result<HashMap<String, String>, String> {
    if !valid_id(&viewer_id) || !valid_batch(&user_ids) {
        return Err("Invalid Kick profile IDs.".into());
    }
    kick.api
        .viewer_avatars(&accounts, &viewer_id, &user_ids)
        .await
}

#[tauri::command]
pub(crate) fn set_kick_chat_selection(kick: State<'_, KickChannels>, selection: Option<String>) {
    if let Some(feed) = &kick.direct {
        feed.selected_chat.send_if_modified(|current| {
            if *current == selection {
                return false;
            }
            *current = selection;
            true
        });
    }
}

#[tauri::command]
pub(crate) async fn get_kick_channel_streams(
    kick: State<'_, KickChannels>,
    accounts: State<'_, Arc<KickAccounts>>,
    workspace: State<'_, Arc<Workspace>>,
    webhook: State<'_, KickWebhook>,
    broadcaster_ids: Vec<String>,
) -> Result<Vec<ChannelResult>, String> {
    if !valid_batch(&broadcaster_ids) {
        return Err("Choose between 1 and 50 distinct Kick broadcaster IDs.".into());
    }
    if let Some(feed) = kick
        .direct
        .as_ref()
        .filter(|_| !webhook.observe().borrow().enabled)
    {
        let workspace = workspace.inner().clone();
        let channels =
            tauri::async_runtime::spawn_blocking(move || workspace.list_for(Platform::Kick))
                .await
                .map_err(|_| "Couldn't read the saved Kick channels.")??;
        return feed.streams(channels, broadcaster_ids).await;
    }
    kick.api
        .channels(&accounts, "broadcaster_user_id", &broadcaster_ids, false)
        .await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) fn open_kick_channel(
    kick: State<'_, KickChannels>,
    accounts: State<'_, Arc<KickAccounts>>,
    workspace: State<'_, Arc<Workspace>>,
    webhook: State<'_, KickWebhook>,
    selection: String,
    login: String,
    viewer_id: Option<String>,
    broadcaster_id: Option<String>,
    membership_id: Option<String>,
    on_update: Channel<Value>,
) -> Result<(), String> {
    let login = login.trim().to_ascii_lowercase();
    if !valid_slug(&login)
        || broadcaster_id.as_deref().is_some_and(|id| !valid_id(id))
        || (membership_id.is_some() && broadcaster_id.is_none())
    {
        return Err("Choose a valid Kick channel.".into());
    }
    let reader = Arc::new(Reader {
        selection: selection.clone(),
        login,
        viewer_id,
        membership_id,
        channel: OnceLock::new(),
        left: Mutex::default(),
        closed: watch::channel(false).0,
        sending: Default::default(),
        on_update,
    });
    {
        let mut readers = kick.readers.lock().expect("Kick readers");
        if readers.contains_key(&selection) {
            return Err("This Kick reader is already open.".into());
        }
        readers.insert(selection, reader.clone());
    }
    let kick = kick.inner().clone();
    let workspace = workspace.inner().clone();
    let accounts = accounts.inner().clone();
    let mut status = webhook.observe();
    let messages = webhook.subscribe();
    tauri::async_runtime::spawn(async move {
        let mut stopped = reader.closed.subscribe();
        let direct = kick.direct.as_deref().filter(|_| !status.borrow().enabled);
        let resolution = tokio::select! {
            biased;
            _=stopped.wait_for(|closed| *closed)=>None,
            result=kick.resolve(&accounts,workspace.clone(),reader.clone(),broadcaster_id,direct)=>Some(result),
        };
        match resolution {
            Some(Ok(Some((channel, room)))) => {
                let broadcaster: u64 = channel.profile.id.parse().expect("verified Kick id");
                reader.publish(ChatUpdate::ChannelResolved { channel });
                reader.publish(ChatUpdate::Joined);
                while !*stopped.borrow() {
                    if let Some(feed) = &kick.direct
                        && !status.borrow_and_update().enabled
                    {
                        tokio::select! {
                            biased;
                            _ = stopped.wait_for(|closed| *closed) => break,
                            _ = status.wait_for(|s| s.enabled) => {},
                            _ = feed.listen(&reader, room) => {},
                        }
                    } else {
                        receiving::listen(
                            &kick,
                            &reader,
                            &accounts,
                            &workspace,
                            broadcaster,
                            status.clone(),
                            messages.resubscribe(),
                        )
                        .await;
                    }
                }
            }
            Some(Ok(None)) => reader.publish(ChatUpdate::NotFound),
            Some(Err(error)) => {
                reader.reception(Some(&error));
                reader.publish(ChatUpdate::Unavailable);
            }
            None => {}
        }
        kick.finish(&reader);
    });
    Ok(())
}

#[tauri::command]
pub(crate) fn close_kick_channel(kick: State<'_, KickChannels>, selection: String) {
    if let Some(reader) = kick
        .readers
        .lock()
        .expect("Kick readers")
        .remove(&selection)
    {
        reader.closed.send_replace(true);
    }
}
