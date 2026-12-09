mod wire;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use tokio::sync::watch;
use tokio::time::{Instant, sleep};

use crate::remembered::AccountStatus;
use crate::workspace::{ChannelProfile, Platform, Workspace};

use super::helix::ChannelLookup;
use super::recovery::ReconnectBackoff;
use super::{ChatUpdate, MessageHighlight};

pub(super) struct GuestReaders {
    irc: Arc<wire::GuestIrc>,
    readers: Mutex<HashMap<String, Arc<Reader>>>,
}

impl Default for GuestReaders {
    fn default() -> Self {
        Self::new(wire::TWITCH_IRC)
    }
}

impl GuestReaders {
    pub(super) fn new(endpoint: &str) -> Self {
        Self {
            irc: Arc::new(wire::GuestIrc::new(endpoint)),
            readers: Mutex::default(),
        }
    }

    pub(super) fn open(
        self: &Arc<Self>,
        selection: String,
        login: String,
        lookup: ChannelLookup,
        workspace: Arc<Workspace>,
        mut account: watch::Receiver<AccountStatus>,
        publish: impl Fn(ChatUpdate) -> bool + Send + Sync + 'static,
    ) -> Result<(), String> {
        let reader = Arc::new(Reader::new(&lookup));
        {
            let mut readers = self.readers.lock().expect("guest readers");
            if readers.contains_key(&selection) {
                return Err("This guest reader is already open.".into());
            }
            readers.insert(selection.clone(), reader.clone());
        }

        let owner = Arc::downgrade(self);
        let irc = self.irc.clone();
        tauri::async_runtime::spawn(async move {
            let mut stopped = reader.stopped.subscribe();
            let status = account.clone();
            tokio::select! {
                biased;
                _ = stopped.wait_for(|closed| *closed) => {}
                _ = account.changed() => {}
                _ = reader.listen(&irc, &login, lookup, workspace, &status, &publish) => {}
            }
            if let Some(owner) = owner.upgrade() {
                let mut readers = owner.readers.lock().expect("guest readers");
                if readers
                    .get(&selection)
                    .is_some_and(|current| Arc::ptr_eq(current, &reader))
                {
                    readers.remove(&selection);
                }
            }
        });
        Ok(())
    }

    pub(super) fn close(&self, selection: &str) {
        let reader = self
            .readers
            .lock()
            .expect("guest readers")
            .remove(selection);
        if let Some(reader) = reader {
            reader.close();
        }
    }

    pub(super) async fn supplement(
        &self,
        profile: &ChannelProfile,
        mut publish: impl FnMut(ChatUpdate) -> bool,
    ) {
        let mut backoff = ReconnectBackoff::default();
        loop {
            let started = Instant::now();
            let result = self
                .irc
                .listen(
                    &profile.login,
                    true,
                    |id| std::future::ready(id == profile.id),
                    |update| match update {
                        ChatUpdate::Message {
                            id,
                            highlight: Some(MessageHighlight::FirstMessage),
                            ..
                        } => publish(ChatUpdate::MessageHighlight {
                            id,
                            highlight: MessageHighlight::FirstMessage,
                        }),
                        update @ ChatUpdate::ClearSender {
                            notice: Some(_), ..
                        } => publish(update),
                        _ => true,
                    },
                )
                .await;
            match result {
                Err(wire::ReadError::Disconnected) => {
                    sleep(backoff.after_disconnect(started.elapsed())).await;
                }
                _ => return,
            }
        }
    }

    pub(super) fn left(&self, id: &str, membership: &str, removed: bool) {
        let readers: Vec<_> = self
            .readers
            .lock()
            .expect("guest readers")
            .values()
            .cloned()
            .collect();
        for reader in readers {
            reader.left(id, membership, removed);
        }
    }
}

impl Drop for GuestReaders {
    fn drop(&mut self) {
        for reader in self.readers.get_mut().expect("guest readers").values() {
            reader.close();
        }
    }
}

enum ReadState {
    Verifying {
        membership: Option<String>,
        left: HashSet<String>,
    },
    Reading {
        id: String,
        membership: String,
    },
    Closed,
}

impl ReadState {
    fn can_verify(&self, id: &str) -> bool {
        matches!(self, Self::Verifying { left, .. } if !left.contains(id))
    }
}

enum ExpectedRoom {
    Known {
        id: String,
        membership_id: Option<String>,
    },
    ExactLogin {
        memberships: HashMap<String, String>,
    },
}

impl ExpectedRoom {
    async fn at_open(lookup: ChannelLookup, workspace: Arc<Workspace>) -> Option<Self> {
        let channels =
            tauri::async_runtime::spawn_blocking(move || workspace.list_for(Platform::Twitch))
                .await
                .ok()?
                .ok()?;
        if !lookup.still_saved(&channels) {
            return None;
        }
        match lookup {
            ChannelLookup::Saved { id, membership_id } => Some(Self::Known {
                id,
                membership_id: Some(membership_id),
            }),
            ChannelLookup::BroadcasterId(id) => {
                let membership_id = channels
                    .into_iter()
                    .find(|channel| channel.profile.id == id)
                    .map(|channel| channel.membership_id);
                Some(Self::Known { id, membership_id })
            }
            ChannelLookup::Login(login) => {
                let mut memberships = HashMap::new();
                for saved in channels {
                    if saved.profile.login == login {
                        return Some(Self::Known {
                            id: saved.profile.id,
                            membership_id: Some(saved.membership_id),
                        });
                    }
                    memberships.insert(saved.profile.id, saved.membership_id);
                }
                Some(Self::ExactLogin { memberships })
            }
        }
    }

    fn membership_for(self, room_id: &str) -> Result<Option<String>, ()> {
        match self {
            Self::Known { id, membership_id } if id == room_id => Ok(membership_id),
            Self::Known { .. } => Err(()),
            Self::ExactLogin { mut memberships } => Ok(memberships.remove(room_id)),
        }
    }
}

struct Reader {
    state: Mutex<ReadState>,
    stopped: watch::Sender<bool>,
}

impl Reader {
    fn new(lookup: &ChannelLookup) -> Self {
        let membership = lookup.saved_membership().map(str::to_owned);
        Self {
            state: Mutex::new(ReadState::Verifying {
                membership,
                left: HashSet::new(),
            }),
            stopped: watch::channel(false).0,
        }
    }

    fn close(&self) {
        *self.state.lock().expect("guest room") = ReadState::Closed;
        self.stopped.send_replace(true);
    }

    fn left(&self, id: &str, membership: &str, removed: bool) {
        let mut state = self.state.lock().expect("guest room");
        match &mut *state {
            ReadState::Reading {
                membership: current,
                ..
            } if current == membership => {}
            ReadState::Verifying {
                membership: Some(current),
                ..
            } if current == membership => {}
            ReadState::Verifying { left, .. } if removed => {
                left.insert(id.to_owned());
                return;
            }
            _ => return,
        }
        *state = ReadState::Closed;
        self.stopped.send_replace(true);
    }

    async fn listen(
        self: &Arc<Self>,
        irc: &wire::GuestIrc,
        login: &str,
        lookup: ChannelLookup,
        workspace: Arc<Workspace>,
        account: &watch::Receiver<AccountStatus>,
        publish: &impl Fn(ChatUpdate) -> bool,
    ) {
        let Some(expected) = ExpectedRoom::at_open(lookup, workspace.clone()).await else {
            publish(ChatUpdate::Unverified);
            return;
        };
        let mut initial_room = Some(expected);
        let mut backoff = ReconnectBackoff::default();
        loop {
            let started = Instant::now();
            let result = irc
                .listen(
                    login,
                    initial_room.is_none(),
                    |id| {
                        self.verify(
                            id,
                            login,
                            initial_room.take(),
                            workspace.clone(),
                            account,
                            publish,
                        )
                    },
                    |update| {
                        let status = account.borrow();
                        let state = self.state.lock().expect("guest room");
                        !status.has_changed()
                            && matches!(*state, ReadState::Reading { .. })
                            && publish(update)
                    },
                )
                .await;
            let Err(error) = result else { return };
            {
                let status = account.borrow();
                let state = self.state.lock().expect("guest room");
                if status.has_changed() || matches!(*state, ReadState::Closed) {
                    return;
                }
                match (&*state, error) {
                    (ReadState::Reading { .. }, wire::ReadError::Disconnected) => {}
                    (ReadState::Reading { .. }, wire::ReadError::Denied) => {
                        publish(ChatUpdate::Inaccessible);
                        return;
                    }
                    _ => {
                        publish(ChatUpdate::Unverified);
                        return;
                    }
                }
            }
            sleep(backoff.after_disconnect(started.elapsed())).await;
        }
    }

    async fn verify(
        self: &Arc<Self>,
        id: String,
        login: &str,
        initial_room: Option<ExpectedRoom>,
        workspace: Arc<Workspace>,
        account: &watch::Receiver<AccountStatus>,
        publish: &impl Fn(ChatUpdate) -> bool,
    ) -> bool {
        let Some(expected) = initial_room else {
            return matches!(&*self.state.lock().expect("guest room"), ReadState::Reading { id: saved, .. } if saved == &id);
        };
        let Ok(membership) = expected.membership_for(&id) else {
            return false;
        };
        let profile = ChannelProfile {
            platform: Platform::Twitch,
            id: id.clone(),
            login: login.into(),
            display_name: String::new(),
            avatar_url: String::new(),
        };
        let reader = self.clone();
        let status_at_open = account.clone();
        let saved = tauri::async_runtime::spawn_blocking(move || {
            workspace.resolve_guest(profile, membership.as_deref(), || {
                let status = status_at_open.borrow();
                let state = reader.state.lock().expect("guest room");
                if status.has_changed() || !state.can_verify(&id) {
                    return Err("This guest reader has closed.".into());
                }
                Ok((status, state))
            })
        })
        .await;
        let Ok(Ok(Some(channel))) = saved else {
            return false;
        };
        let status = account.borrow();
        let mut state = self.state.lock().expect("guest room");
        if status.has_changed() || !state.can_verify(&channel.profile.id) {
            return false;
        }
        *state = ReadState::Reading {
            id: channel.profile.id.clone(),
            membership: channel.membership_id.clone(),
        };
        publish(ChatUpdate::ChannelResolved { channel }) && publish(ChatUpdate::Joined)
    }
}
