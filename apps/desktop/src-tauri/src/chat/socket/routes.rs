use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

use super::memberships::{Membership, Rooms};
use super::{ChatUpdate, Disconnect, Frame, STREAM_ONLINE, SocketEvent, TOPICS};
use crate::chat::whispers;

#[derive(Default)]
pub(super) struct Routes(Mutex<BTreeMap<String, Route>>);

struct Route {
    member: Arc<Membership>,
    ids: BTreeMap<&'static str, String>,
    // Twitch can deliver before the HTTP response identifies the subscription.
    opening: Option<PendingFrames>,
    opening_stream: Option<VecDeque<Frame>>,
}

#[derive(Default)]
struct PendingFrames {
    revocations: Vec<Frame>,
    next_sequence: u64,
    topics: BTreeMap<&'static str, VecDeque<(u64, Frame)>>,
    // A burst of deletions may refer to unseen messages. Keep the first deletion
    // of a recently delivered row until an earlier unconfirmed frame clears.
    known_deletes: BTreeMap<(String, String), (u64, Frame)>,
}

impl PendingFrames {
    fn is_empty(&self) -> bool {
        self.revocations.is_empty() && self.topics.is_empty() && self.known_deletes.is_empty()
    }

    fn retain(
        &mut self,
        frame: Frame,
        deleted_row: Option<(String, String)>,
    ) -> Result<(), Disconnect> {
        let Some(topic) = TOPICS
            .iter()
            .copied()
            .chain([whispers::TOPIC, STREAM_ONLINE])
            .find(|topic| frame.payload["subscription"]["type"] == *topic)
        else {
            return Ok(());
        };
        match frame.metadata.message_type.as_str() {
            "revocation" => {
                if self.revocations.len() == 300 {
                    return Err(Disconnect::Lost);
                }
                self.revocations.push(frame);
            }
            "notification" => {
                let sequence = self.next_sequence;
                self.next_sequence += 1;
                if let Some(id) = deleted_row
                    && self.known_deletes.len() < 8192
                {
                    // Retain the subscription ID too: the final receipt may still
                    // have to distinguish this socket's delete from an old one.
                    self.known_deletes.entry(id).or_insert((sequence, frame));
                    return Ok(());
                }
                // Only the newest 300 messages fit in the timeline. Moderation may
                // also apply to rows retained before reconnect; each topic gets its
                // own budget so a busy chat or deletion burst cannot erase a clear.
                let limit = if matches!(topic, "channel.chat.message" | "channel.chat.notification")
                    || topic == whispers::TOPIC
                {
                    300
                } else {
                    4096
                };
                let queue = self.topics.entry(topic).or_default();
                if queue.len() == limit {
                    queue.pop_front();
                }
                queue.push_back((sequence, frame));
            }
            _ => {}
        }
        Ok(())
    }

    fn notifications(self) -> impl Iterator<Item = Frame> {
        let mut frames: Vec<_> = self
            .topics
            .into_values()
            .flatten()
            .chain(self.known_deletes.into_values())
            .collect();
        frames.sort_unstable_by_key(|(sequence, _)| *sequence);
        frames.into_iter().map(|(_, frame)| frame)
    }

    fn in_delivery_order(mut self) -> impl Iterator<Item = Frame> {
        std::mem::take(&mut self.revocations)
            .into_iter()
            .chain(self.notifications())
    }
}

impl Route {
    fn finish_restore(mut self) -> Result<(), Disconnect> {
        if self.member.has_joined()
            && self.member.active()
            && let Some(pending) = self.opening.take()
        {
            // A create or socket can fail while confirmed deliveries are queued
            // behind a frame whose topic never received its receipt.
            for frame in pending.in_delivery_order() {
                self.deliver(&frame)?;
            }
        }
        Ok(())
    }

    fn receive(&mut self, frame: Frame) -> Result<(), Disconnect> {
        if frame.payload["subscription"]["type"] == STREAM_ONLINE
            && let Some(pending) = &mut self.opening_stream
        {
            if pending.len() == 16 {
                pending.pop_front();
            }
            pending.push_back(frame);
            return Ok(());
        }
        let Some(opening) = self.opening.as_mut() else {
            return self.deliver(&frame);
        };
        let subscription = &frame.payload["subscription"];
        let topic = subscription["type"].as_str().unwrap_or_default();
        let confirmed = self.ids.get(topic);
        if let Some(id) = confirmed {
            if subscription["id"] != id.as_str() {
                return Ok(());
            }
            if frame.metadata.message_type == "revocation"
                || (self.member.has_joined() && opening.is_empty())
            {
                return self.deliver(&frame);
            }
        }
        let deleted_row = if topic == "channel.chat.message_delete"
            && let Some(row) = frame.payload["event"]["message_id"].as_str()
            && let Some(subscription_id) = subscription["id"].as_str()
            && self
                .member
                .notifications
                .lock()
                .expect("room deliveries")
                .saw_message(row)
        {
            Some((row.to_owned(), subscription_id.to_owned()))
        } else {
            None
        };
        opening.retain(frame, deleted_row)
    }

    fn confirm(&mut self, topic: &'static str, id: &str) -> Result<(), Disconnect> {
        self.ids.insert(topic, id.to_owned());
        let opening = self.opening.as_mut().expect("opening room");
        // A verified revocation applies immediately, including during the first join.
        // Buffer the first chat deliveries until Twitch confirms every subscription.
        let revocations = std::mem::take(&mut opening.revocations);
        let previously_joined = self.member.has_joined().then(|| std::mem::take(opening));
        for frame in revocations.into_iter().chain(
            previously_joined
                .into_iter()
                .flat_map(PendingFrames::notifications),
        ) {
            self.receive(frame)?;
        }
        Ok(())
    }

    fn deliver(&mut self, frame: &Frame) -> Result<(), Disconnect> {
        let subscription = &frame.payload["subscription"];
        let Some(topic) = subscription["type"].as_str() else {
            return Ok(());
        };
        let Some(id) = self.ids.get(topic) else {
            return Ok(());
        };
        if subscription["id"] != id.as_str() {
            return Ok(());
        }
        if topic == STREAM_ONLINE && frame.metadata.message_type == "revocation" {
            self.ids.remove(topic);
            self.member.watch_stream(false);
            return Ok(());
        }
        if frame.metadata.message_type == "revocation"
            && subscription["status"] == "authorization_revoked"
        {
            return Err(Disconnect::Revoked);
        }
        if !self.member.active() {
            return Ok(());
        }

        if frame.metadata.message_type == "revocation" {
            match subscription["status"].as_str() {
                Some("chat_user_banned") => self.member.finish(ChatUpdate::Banned),
                _ => self.member.finish(ChatUpdate::Inaccessible),
            }
        } else if frame.metadata.message_type == "notification" {
            let mut notifications = self.member.notifications.lock().expect("room deliveries");
            if topic == whispers::TOPIC {
                if let Some(message) = notifications.whisper(frame) {
                    self.member.publish(SocketEvent::Whisper(message));
                }
            } else if let Some(update) = notifications.update(topic, frame) {
                self.member.publish(SocketEvent::Update(update));
            }
        }
        Ok(())
    }
}

impl Routes {
    pub fn dispatch(&self, frame: Frame, viewer: &str) -> Result<(), Disconnect> {
        let subscription = &frame.payload["subscription"];
        let condition = &subscription["condition"];
        if subscription["type"] == whispers::TOPIC {
            if condition["user_id"] == viewer
                && (frame.metadata.message_type != "notification"
                    || frame.payload["event"]["to_user_id"] == viewer)
                && let Some(route) = self
                    .0
                    .lock()
                    .expect("EventSub routes")
                    .get_mut(whispers::TOPIC)
            {
                return route.receive(frame);
            }
            return Ok(());
        }
        let Some(id) = condition["broadcaster_user_id"].as_str() else {
            return Ok(());
        };
        if id == whispers::TOPIC
            || (subscription["type"] != STREAM_ONLINE && condition["user_id"] != viewer)
            || (frame.metadata.message_type == "notification"
                && frame.payload["event"]["broadcaster_user_id"] != id)
        {
            return Ok(());
        }

        let mut routes = self.0.lock().expect("EventSub routes");
        let Some(route) = routes.get_mut(id) else {
            return Ok(());
        };
        route.receive(frame)
    }

    pub fn contains(&self, broadcaster: &str) -> bool {
        self.0
            .lock()
            .expect("EventSub routes")
            .contains_key(broadcaster)
    }

    pub fn begin(&self, broadcaster: &str, member: Arc<Membership>) {
        self.0.lock().expect("EventSub routes").insert(
            broadcaster.into(),
            Route {
                member,
                opening: Some(PendingFrames::default()),
                opening_stream: None,
                ids: BTreeMap::new(),
            },
        );
    }

    pub fn cancel(&self, broadcaster: &str) -> Result<(), Disconnect> {
        let room = self
            .0
            .lock()
            .expect("EventSub routes")
            .remove(broadcaster)
            .expect("opening room");
        room.finish_restore()
    }

    pub fn disconnected(self) -> Result<(), Disconnect> {
        for route in self.0.into_inner().expect("EventSub routes").into_values() {
            route.member.watch_stream(false);
            route.finish_restore()?;
        }
        Ok(())
    }

    pub fn begin_stream(&self, broadcaster: &str) {
        let mut routes = self.0.lock().expect("EventSub routes");
        routes
            .get_mut(broadcaster)
            .expect("joined room")
            .opening_stream = Some(VecDeque::new());
    }

    pub fn finish_stream(&self, broadcaster: &str, id: Option<String>) -> Result<(), Disconnect> {
        let mut routes = self.0.lock().expect("EventSub routes");
        let route = routes.get_mut(broadcaster).expect("joined room");
        let pending = route
            .opening_stream
            .take()
            .expect("pending stream subscription");
        if let Some(id) = id {
            route.ids.insert(STREAM_ONLINE, id);
            route.member.watch_stream(true);
            for frame in pending {
                route.deliver(&frame)?;
            }
        }
        Ok(())
    }

    pub fn confirm(
        &self,
        broadcaster: &str,
        topic: &'static str,
        id: &str,
    ) -> Result<(), Disconnect> {
        self.0
            .lock()
            .expect("EventSub routes")
            .get_mut(broadcaster)
            .expect("opening room")
            .confirm(topic, id)
    }

    pub fn enable(&self, broadcaster: &str) -> Result<(), Disconnect> {
        let mut routes = self.0.lock().expect("EventSub routes");
        let route = routes.get_mut(broadcaster).expect("opening room");
        let pending = route.opening.take().expect("registered once");
        for frame in &pending.revocations {
            route.deliver(frame)?;
        }
        if route.member.active() {
            if route.member.streams_only {
                route
                    .member
                    .watch_stream(route.ids.contains_key(STREAM_ONLINE));
            } else {
                route.member.joined();
            }
            for frame in pending.notifications() {
                route.deliver(&frame)?;
            }
        }
        Ok(())
    }

    pub fn remove_left(&self, wanted: &Rooms, retiring: &mut BTreeMap<String, Vec<String>>) {
        self.0.lock().expect("EventSub routes").retain(|id, route| {
            if wanted
                .get(id)
                .is_some_and(|current| Arc::ptr_eq(&route.member, current))
            {
                return true;
            }
            retiring
                .entry(id.clone())
                .or_default()
                .extend(route.ids.values().cloned());
            false
        });
    }
}
