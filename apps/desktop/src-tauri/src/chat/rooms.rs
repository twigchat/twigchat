use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::workspace::{ChannelProfile, JoinedChannel, Platform, Workspace};
use tokio::sync::watch;

use super::{ChatUpdate, room::Room};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReadDenial {
    Inaccessible,
    Banned,
}

impl ReadDenial {
    pub fn reading(self) -> ChatUpdate {
        ChatUpdate::ReadOnly {
            reason: match self {
                Self::Banned => super::ReadRestriction::Banned,
                Self::Inaccessible => super::ReadRestriction::Restricted,
            },
        }
    }

    pub fn update(self) -> ChatUpdate {
        match self {
            Self::Inaccessible => ChatUpdate::Inaccessible,
            Self::Banned => ChatUpdate::Banned,
        }
    }
}

#[derive(Debug)]
pub(super) struct LastSend {
    pub text: String,
    pub observed_at: Instant,
}

#[derive(Debug)]
pub(super) struct MembershipAccess {
    generation: u64,
    pub denial: watch::Sender<Option<ReadDenial>>,
    pub sending: tokio::sync::Mutex<Option<LastSend>>,
}

pub(super) struct SignedInRooms {
    pub(super) workspace: Arc<Workspace>,
    readers: Mutex<HashMap<String, Arc<Room>>>,
    membership_access: Mutex<HashMap<String, Arc<MembershipAccess>>>,
    // A Leave covers both the disk change and invalidation of pending lookups.
    // Opening or focusing an unrelated reader needn't wait on a disk write.
    membership_change: Mutex<()>,
}

impl SignedInRooms {
    pub(super) fn new(workspace: impl Into<Arc<Workspace>>) -> Self {
        Self {
            workspace: workspace.into(),
            readers: Mutex::default(),
            membership_access: Mutex::default(),
            membership_change: Mutex::default(),
        }
    }

    pub(super) fn insert(&self, selection: String, room: Arc<Room>) {
        let previous = self
            .readers
            .lock()
            .expect("room readers")
            .insert(selection, room);
        if let Some(previous) = previous {
            previous.close();
        }
    }

    pub(super) fn reader(&self, selection: &str) -> Option<Arc<Room>> {
        self.readers
            .lock()
            .expect("room readers")
            .get(selection)
            .cloned()
    }

    pub(super) fn membership_access(
        &self,
        membership: &str,
        generation: u64,
    ) -> Arc<MembershipAccess> {
        let mut rooms = self.membership_access.lock().expect("membership access");
        if let Some(access) = rooms.get(membership)
            && access.generation == generation
        {
            return Arc::clone(access);
        }
        let access = Arc::new(MembershipAccess {
            generation,
            denial: watch::channel(None).0,
            sending: tokio::sync::Mutex::default(),
        });
        rooms.insert(membership.into(), Arc::clone(&access));
        access
    }

    pub(super) fn close(&self, selection: &str) {
        let room = self.readers.lock().expect("room readers").remove(selection);
        if let Some(room) = room {
            room.close();
        }
    }

    pub(super) fn close_all(&self) {
        let readers = std::mem::take(&mut *self.readers.lock().expect("room readers"));
        for room in readers.into_values() {
            room.close();
        }
    }

    pub(super) fn finished(&self, selection: &str, room: &Arc<Room>) {
        let mut readers = self.readers.lock().expect("room readers");
        if readers
            .get(selection)
            .is_some_and(|current| Arc::ptr_eq(current, room))
        {
            readers.remove(selection);
        }
    }

    pub(super) fn leave(&self, id: &str, membership_id: &str) -> Result<bool, String> {
        let _change = self.membership_change.lock().expect("membership change");
        let readers: Vec<_> = self
            .readers
            .lock()
            .expect("room readers")
            .values()
            .cloned()
            .collect();
        let removed = self.workspace.leave(Platform::Twitch, id, membership_id)?;
        for reader in readers {
            reader.left(id, membership_id, removed);
        }
        if removed {
            self.membership_access
                .lock()
                .expect("membership access")
                .remove(membership_id);
        }
        Ok(removed)
    }

    pub(super) async fn remember(
        self: &Arc<Self>,
        room: Arc<Room>,
        profile: ChannelProfile,
        expected_membership: Option<String>,
    ) -> Result<JoinedChannel, ChatUpdate> {
        let rooms = Arc::clone(self);
        let broadcaster = profile.id.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _change = rooms.membership_change.lock().expect("membership change");
            room.confirm(&rooms, profile, |current| {
                if current == expected_membership.as_deref() {
                    return true;
                }
                // Two first opens can start from an empty sidebar. Accept the
                // membership the other reader just confirmed if it is still on disk.
                expected_membership.is_none()
                    && rooms
                        .readers
                        .lock()
                        .expect("room readers")
                        .values()
                        .filter_map(|reader| reader.channel())
                        .any(|channel| {
                            channel.profile.id == broadcaster
                                && Some(channel.membership_id.as_str()) == current
                        })
            })
        })
        .await
        .map_err(|_| ChatUpdate::Unavailable)?
    }

    pub(super) async fn restore_saved(
        self: &Arc<Self>,
        room: Arc<Room>,
    ) -> Result<JoinedChannel, ChatUpdate> {
        let rooms = Arc::clone(self);
        tauri::async_runtime::spawn_blocking(move || {
            let _change = rooms.membership_change.lock().expect("membership change");
            room.confirm_saved(&rooms)
        })
        .await
        .map_err(|_| ChatUpdate::Unavailable)?
    }
}
