use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;
use tokio::time::{Instant, sleep_until};

use super::memberships::{Membership, Rooms};
use super::routes::Routes;
use super::{ChatUpdate, Disconnect, Helix, HelixError, STREAM_ONLINE, SocketEvent, TOPICS, Token};
use crate::chat::whispers;

pub(super) struct Subscriptions<'a> {
    helix: &'a Helix,
    viewer: &'a str,
    token: &'a Token,
    session: watch::Receiver<String>,
    routes: &'a Routes,
    retiring: BTreeMap<String, Vec<String>>,
    unconfirmed: BTreeMap<String, UnconfirmedCreate>,
    retry: BTreeMap<String, Backoff>,
    next_join: Instant,
}

struct UnconfirmedCreate {
    topic: &'static str,
    checked_absent: bool,
}

struct Backoff {
    delay: Duration,
    until: Instant,
}

impl Backoff {
    fn after_failure(attempts: &mut BTreeMap<String, Self>, broadcaster: &str) {
        let delay = attempts
            .get(broadcaster)
            .map(|previous| (previous.delay * 2).min(Duration::from_secs(30)))
            .unwrap_or(Duration::from_secs(1));
        attempts.insert(
            broadcaster.into(),
            Self {
                delay,
                until: Instant::now() + delay,
            },
        );
    }
}

impl<'a> Subscriptions<'a> {
    pub fn new(
        helix: &'a Helix,
        viewer: &'a str,
        token: &'a Token,
        session: watch::Receiver<String>,
        routes: &'a Routes,
    ) -> Self {
        Self {
            helix,
            viewer,
            token,
            session,
            routes,
            retiring: BTreeMap::new(),
            unconfirmed: BTreeMap::new(),
            retry: BTreeMap::new(),
            next_join: Instant::now(),
        }
    }

    pub async fn reconcile(mut self, rooms: &mut watch::Receiver<Rooms>) -> Disconnect {
        loop {
            let wanted = rooms.borrow_and_update().clone();
            self.routes.remove_left(&wanted, &mut self.retiring);
            // A new room can recover an ambiguous optional create by subscribing
            // again on this session. Never put that topic in the required chat join.
            self.unconfirmed.retain(|id, receipt| {
                !(receipt.topic == STREAM_ONLINE
                    && wanted
                        .get(id)
                        .is_some_and(|r| r.active() && !r.streams_only)
                    && !self.routes.contains(id))
            });
            self.recover_receipts(&wanted).await;
            self.clean_up(&wanted).await;
            if wanted.is_empty() {
                return Disconnect::Empty;
            }
            self.retry.retain(|id, _| {
                wanted.get(id).is_some_and(|room| room.active())
                    || self.retiring.contains_key(id)
                    || self.unconfirmed.contains_key(id)
            });
            for (id, room) in wanted {
                if room.active()
                    && !self.waiting(&id)
                    && !self.retiring.contains_key(&id)
                    && self
                        .unconfirmed
                        .get(&id)
                        .is_none_or(|receipt| receipt.checked_absent)
                    && !self.routes.contains(&id)
                    && let Err(cause) = self.join(&id, room).await
                {
                    return cause;
                }
            }

            let retry_at = self.retry.values().map(|retry| retry.until).min();
            // A just-failed join can own subscription IDs even after its listener is gone.
            if self
                .retiring
                .keys()
                .chain(self.unconfirmed.iter().filter_map(|(id, receipt)| {
                    (receipt.topic != STREAM_ONLINE || !self.routes.contains(id)).then_some(id)
                }))
                .any(|id| !self.waiting(id))
            {
                continue;
            }
            tokio::select! {
                result = rooms.changed() => if result.is_err() { return Disconnect::Empty; },
                _ = sleep_until(retry_at.unwrap_or_else(Instant::now)), if retry_at.is_some() => {}
            }
        }
    }

    fn waiting(&self, broadcaster: &str) -> bool {
        self.retry
            .get(broadcaster)
            .is_some_and(|retry| retry.until > Instant::now())
    }

    async fn recover_receipts(&mut self, wanted: &Rooms) {
        // A create may have succeeded after its caller left. Recover its ID
        // even when the broadcaster no longer has a listener on this socket.
        for (id, mut receipt) in std::mem::take(&mut self.unconfirmed) {
            if (receipt.topic == STREAM_ONLINE && self.routes.contains(&id))
                || self.waiting(&id)
                || self.retiring.contains_key(&id)
                || (receipt.checked_absent && wanted.get(&id).is_some_and(|room| room.active()))
            {
                self.unconfirmed.insert(id, receipt);
                continue;
            }
            let session_id = self.session.borrow().clone();
            let token = (self.token)().await;
            let lookup = match &token {
                Some(token) => {
                    self.helix
                        .find_unconfirmed_subscription(
                            token,
                            &id,
                            self.viewer,
                            &session_id,
                            receipt.topic,
                        )
                        .await
                }
                None => Err(HelixError::Temporary),
            };
            match lookup {
                Ok(Some(receipt)) => {
                    let failed = self.unsubscribe(vec![receipt], wanted).await;
                    if !failed.is_empty() {
                        self.retiring.entry(id.clone()).or_default().extend(failed);
                    }
                }
                Ok(None) => {
                    // The original POST can still commit after this GET. Keep checking retired
                    // rooms. A wanted room can replace the missing receipt with a fresh create.
                    receipt.checked_absent = *self.session.borrow() == session_id;
                    self.unconfirmed.insert(id.clone(), receipt);
                }
                Err(error) => {
                    if error == HelixError::Unauthorized
                        && let Some(token) = token
                    {
                        Self::recheck(wanted, &token);
                    }
                    receipt.checked_absent = false;
                    self.unconfirmed.insert(id.clone(), receipt);
                }
            }
            Backoff::after_failure(&mut self.retry, &id);
        }
    }

    async fn clean_up(&mut self, wanted: &Rooms) {
        let removals = std::mem::take(&mut self.retiring);
        for (id, subscriptions) in removals {
            if self.waiting(&id) {
                self.retiring.insert(id, subscriptions);
                continue;
            }
            let failed = self.unsubscribe(subscriptions, wanted).await;
            if !failed.is_empty() {
                self.retiring.insert(id.clone(), failed);
                Backoff::after_failure(&mut self.retry, &id);
            }
        }
    }

    async fn unsubscribe(&self, subscriptions: Vec<String>, wanted: &Rooms) -> Vec<String> {
        let Some(token) = (self.token)().await else {
            return subscriptions;
        };
        let mut remaining = subscriptions.into_iter();
        let mut failed = Vec::new();
        while let Some(id) = remaining.next() {
            match self.helix.unsubscribe(&token, &id).await {
                Ok(()) => {}
                Err(HelixError::Unauthorized) => {
                    Self::recheck(wanted, &token);
                    failed.push(id);
                    failed.extend(remaining);
                    break;
                }
                Err(_) => failed.push(id),
            }
        }
        failed
    }

    fn recheck(wanted: &Rooms, token: &str) {
        for room in wanted.values() {
            room.publish(SocketEvent::Unauthorized {
                access_token: token.to_owned(),
            });
        }
    }

    async fn watch_stream(&mut self, broadcaster: &str, token: &str) -> Result<(), Disconnect> {
        let session = self.session.borrow().clone();
        self.routes.begin_stream(broadcaster);
        let result = self
            .helix
            .subscribe(token, broadcaster, self.viewer, &session, STREAM_ONLINE)
            .await;
        if matches!(result, Err(HelixError::UnconfirmedCreate)) {
            // Recover the receipt for cleanup on Leave. The stream directory
            // continues serving this room while push is unavailable.
            self.unconfirmed.insert(
                broadcaster.into(),
                UnconfirmedCreate {
                    topic: STREAM_ONLINE,
                    checked_absent: false,
                },
            );
        }
        self.routes.finish_stream(broadcaster, result.ok())
    }

    async fn join(&mut self, broadcaster: &str, member: Arc<Membership>) -> Result<(), Disconnect> {
        // Twitch allows ordinary viewers 20 room joins per ten seconds.
        if self.next_join > Instant::now() {
            sleep_until(self.next_join).await;
        }
        if !member.active() {
            return Ok(());
        }
        self.next_join = Instant::now() + Duration::from_millis(500);
        let Some(token) = (self.token)().await else {
            Backoff::after_failure(&mut self.retry, broadcaster);
            return Ok(());
        };
        self.routes.begin(broadcaster, member.clone());
        // The inbox belongs to the viewer and has one topic, even with no joined channels.
        let topics: &[&str] = if member.streams_only {
            &[STREAM_ONLINE]
        } else if broadcaster == whispers::TOPIC {
            &[whispers::TOPIC]
        } else {
            &TOPICS
        };
        let mut ids = Vec::with_capacity(topics.len());
        // Resolve the uncertain topic before another POST can acquire a second
        // uncertain receipt. A 409 rotates the verified duplicate on this socket.
        let missing = self
            .unconfirmed
            .get(broadcaster)
            .map(|receipt| receipt.topic);
        for topic in missing.into_iter().chain(
            topics
                .iter()
                .copied()
                .filter(|&topic| Some(topic) != missing),
        ) {
            if !member.active() {
                break;
            }
            let session_id = self.session.borrow().clone();
            match self
                .helix
                .subscribe(&token, broadcaster, self.viewer, &session_id, topic)
                .await
            {
                Ok(id) => {
                    if Some(topic) == missing {
                        self.unconfirmed.remove(broadcaster);
                    }
                    self.routes.confirm(broadcaster, topic, &id)?;
                    ids.push(id);
                }
                Err(cause) => {
                    match cause {
                        HelixError::Unauthorized => {
                            member.publish(SocketEvent::Unauthorized {
                                access_token: token.clone(),
                            });
                            Backoff::after_failure(&mut self.retry, broadcaster);
                        }
                        HelixError::Denied if member.streams_only => {
                            member.finish(ChatUpdate::StreamWatch { active: false })
                        }
                        HelixError::MissingBroadcaster if member.streams_only => {
                            member.finish(ChatUpdate::StreamWatch { active: false })
                        }
                        HelixError::Denied => member.finish(ChatUpdate::Inaccessible),
                        HelixError::MissingBroadcaster => member.finish(ChatUpdate::NotFound),
                        HelixError::ConflictingSubscription
                            if *self.session.borrow() != session_id =>
                        {
                            self.unconfirmed.insert(
                                broadcaster.into(),
                                UnconfirmedCreate {
                                    topic,
                                    checked_absent: false,
                                },
                            );
                        }
                        // Twitch can still list the old socket's subscription during recovery.
                        HelixError::ConflictingSubscription
                            if member.has_joined()
                                || member.streams_only
                                || broadcaster == whispers::TOPIC =>
                        {
                            Backoff::after_failure(&mut self.retry, broadcaster)
                        }
                        HelixError::ConflictingSubscription => {
                            member.finish(ChatUpdate::Unavailable)
                        }
                        HelixError::UnconfirmedCreate => {
                            self.unconfirmed.insert(
                                broadcaster.into(),
                                UnconfirmedCreate {
                                    topic,
                                    checked_absent: false,
                                },
                            );
                        }
                        HelixError::Temporary => {
                            Backoff::after_failure(&mut self.retry, broadcaster)
                        }
                    }
                    break;
                }
            }
        }
        if ids.len() == topics.len() && member.active() {
            self.retry.remove(broadcaster);
            self.routes.enable(broadcaster)?;
            if member.active() && broadcaster != whispers::TOPIC && !member.streams_only {
                self.watch_stream(broadcaster, &token).await?;
            }
            return Ok(());
        }
        if !ids.is_empty() {
            self.retiring.insert(broadcaster.into(), ids);
        }
        self.routes.cancel(broadcaster)
    }
}
