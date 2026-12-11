use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use tokio::sync::{mpsc, watch};

use super::notification::Notifications;
use super::{ChatUpdate, SocketEvent};

pub(super) type Rooms = BTreeMap<String, Arc<Membership>>;

pub(super) struct Membership {
    pub id: String,
    pub streams_only: bool,
    pub notifications: Mutex<Notifications>,
    listeners: Mutex<Listeners>,
}

#[derive(Default)]
struct Listeners {
    next_id: u64,
    joined: bool,
    watching_stream: bool,
    ended: bool,
    senders: BTreeMap<u64, mpsc::UnboundedSender<SocketEvent>>,
}

impl Membership {
    fn new(id: &str, streams_only: bool) -> Self {
        Self {
            id: id.to_owned(),
            streams_only,
            notifications: Mutex::default(),
            listeners: Mutex::default(),
        }
    }

    pub fn active(&self) -> bool {
        !self
            .listeners
            .lock()
            .expect("room listeners")
            .senders
            .is_empty()
    }

    pub fn joined(&self) {
        let mut listeners = self.listeners.lock().expect("room listeners");
        if !listeners.joined {
            listeners.joined = true;
            listeners.send(SocketEvent::Update(ChatUpdate::Joined));
        }
    }

    pub fn has_joined(&self) -> bool {
        self.listeners.lock().expect("room listeners").joined
    }

    pub fn watch_stream(&self, active: bool) {
        let mut listeners = self.listeners.lock().expect("room listeners");
        if listeners.watching_stream != active {
            listeners.watching_stream = active;
            listeners.send(SocketEvent::Update(ChatUpdate::StreamWatch { active }));
        }
    }

    pub fn publish(&self, event: SocketEvent) {
        self.listeners.lock().expect("room listeners").send(event);
    }

    pub fn finish(&self, update: ChatUpdate) {
        let mut listeners = self.listeners.lock().expect("room listeners");
        listeners.ended = true;
        listeners.send(SocketEvent::Update(update));
        listeners.senders.clear();
    }
}

impl Listeners {
    fn send(&self, event: SocketEvent) {
        for listener in self.senders.values() {
            let _ = listener.send(event.clone());
        }
    }
}

// Dropping a Room's listening future retires just its registration, including
// when the native command is cancelled during a Twitch subscription request.
pub(super) struct Registration {
    rooms: watch::Sender<Rooms>,
    broadcaster: String,
    membership: Arc<Membership>,
    listener: u64,
}

impl Registration {
    pub fn open(
        rooms: watch::Sender<Rooms>,
        broadcaster: &str,
        id: &str,
        streams_only: bool,
        updates: mpsc::UnboundedSender<SocketEvent>,
    ) -> Self {
        let mut added = None;
        rooms.send_modify(|members| {
            let current = members
                .entry(broadcaster.into())
                .or_insert_with(|| Arc::new(Membership::new(id, streams_only)));
            if current.id != id
                || current.streams_only != streams_only
                || current.listeners.lock().expect("room listeners").ended
            {
                current.finish(ChatUpdate::Unavailable);
                *current = Arc::new(Membership::new(id, streams_only));
            }
            let mut listeners = current.listeners.lock().expect("room listeners");
            let key = listeners.next_id;
            listeners.next_id += 1;
            if listeners.joined {
                let _ = updates.send(SocketEvent::Update(ChatUpdate::Joined));
            }
            if listeners.watching_stream {
                let _ = updates.send(SocketEvent::Update(ChatUpdate::StreamWatch {
                    active: true,
                }));
            }
            listeners.senders.insert(key, updates);
            added = Some((Arc::clone(current), key));
        });
        let (membership, listener) = added.expect("registered room listener");
        Self {
            rooms,
            broadcaster: broadcaster.into(),
            membership,
            listener,
        }
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        self.rooms.send_if_modified(|members| {
            let mut listeners = self.membership.listeners.lock().expect("room listeners");
            listeners.senders.remove(&self.listener);
            if listeners.senders.is_empty()
                && members
                    .get(&self.broadcaster)
                    .is_some_and(|current| Arc::ptr_eq(current, &self.membership))
            {
                members.remove(&self.broadcaster);
                return true;
            }
            false
        });
    }
}
