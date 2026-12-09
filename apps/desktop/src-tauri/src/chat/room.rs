use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::remembered::ViewerSession;
use crate::sign_in::Accounts;
use crate::workspace::{ChannelProfile, JoinedChannel, Platform};

use super::guest::GuestReaders;
use super::helix::{ChannelLookup, Helix, HelixError, SendResult};
use super::rooms::{LastSend, MembershipAccess, ReadDenial, SignedInRooms};
use super::socket::{EventSub, SocketEvent, ViewerGrant};
use super::{ChatUpdate, SendOutcome};

fn duplicate_message_variant(text: &str) -> Option<String> {
    const TWITCH_MESSAGE_LIMIT: usize = 500;
    // Chatterino doubles an internal space, or adds a space and combining grapheme
    // joiner after a single word so the original word still works as an emote.
    let trimmed_start = text.trim_start();
    let space = trimmed_start.trim_end().find(' ');
    let added = if space.is_some() { 1 } else { 2 };
    if text.chars().count() + added > TWITCH_MESSAGE_LIMIT {
        return None;
    }
    let mut variant = text.to_owned();
    if let Some(space) = space {
        variant.insert(text.len() - trimmed_start.len() + space, ' ');
    } else {
        variant.push_str(" \u{034f}");
    }
    Some(variant)
}

enum Access {
    Opening { left_during_lookup: HashSet<String> },
    Joined,
    Banned,
    Closed,
}

#[derive(Debug)]
struct ResolvedMembership {
    channel: JoinedChannel,
    access: Arc<MembershipAccess>,
}

impl ResolvedMembership {
    fn denied(&self) -> Option<ReadDenial> {
        *self.access.denial.borrow()
    }

    async fn wait_for_denial(&self) -> ReadDenial {
        let mut updates = self.access.denial.subscribe();
        updates
            .wait_for(Option::is_some)
            .await
            .expect("membership owns sender")
            .expect("read denial")
    }
}

pub(super) struct Room {
    lookup: ChannelLookup,
    session: ViewerSession,
    access: Mutex<Access>,
    membership: OnceLock<ResolvedMembership>,
    stopped: tokio::sync::watch::Sender<bool>,
    publish: Box<dyn Fn(ChatUpdate) -> bool + Send + Sync>,
}

impl Room {
    pub(super) fn new(
        lookup: ChannelLookup,
        session: ViewerSession,
        publish: impl Fn(ChatUpdate) -> bool + Send + Sync + 'static,
    ) -> Self {
        Self {
            lookup,
            session,
            access: Mutex::new(Access::Opening {
                left_during_lookup: HashSet::new(),
            }),
            membership: OnceLock::new(),
            stopped: tokio::sync::watch::channel(false).0,
            publish: Box::new(publish),
        }
    }

    pub(super) fn close(&self) {
        *self.access.lock().expect("channel access") = Access::Closed;
        self.stopped.send_replace(true);
    }

    pub(super) fn left(&self, id: &str, membership_id: &str, removed: bool) {
        let mut access = self.access.lock().expect("channel access");
        if self
            .channel()
            .is_some_and(|current| current.membership_id == membership_id)
            || self.lookup.saved_membership() == Some(membership_id)
        {
            *access = Access::Closed;
            self.stopped.send_replace(true);
        } else if removed && let Access::Opening { left_during_lookup } = &mut *access {
            // The outstanding lookup may resolve to the channel just left.
            left_during_lookup.insert(id.to_owned());
        }
    }

    fn deliver(&self, update: ChatUpdate) {
        let mut access = self.access.lock().expect("channel access");
        if matches!(*access, Access::Banned | Access::Closed) {
            return;
        }
        // Concurrent exact lookups can share this membership. Once either reader is denied,
        // its peer must discard queued deliveries even before the watch change is polled.
        let update = match (
            &update,
            self.membership.get().and_then(ResolvedMembership::denied),
        ) {
            (ChatUpdate::ChannelResolved { .. } | ChatUpdate::Banned, _) | (_, None) => update,
            (_, Some(denial)) => denial.update(),
        };
        match &update {
            ChatUpdate::Joined => *access = Access::Joined,
            ChatUpdate::Banned => {
                self.deny(ReadDenial::Banned);
                *access = Access::Banned;
                self.stopped.send_replace(true);
            }
            ChatUpdate::Inaccessible | ChatUpdate::NotFound | ChatUpdate::Unavailable => {
                if matches!(update, ChatUpdate::Inaccessible) {
                    self.deny(ReadDenial::Inaccessible);
                }
                *access = Access::Closed;
                self.stopped.send_replace(true);
            }
            _ => {}
        }
        if !(self.publish)(update) {
            *access = Access::Closed;
            self.stopped.send_replace(true);
        }
    }

    fn deny(&self, reason: ReadDenial) {
        if let Some(member) = self.membership.get() {
            member.access.denial.send_if_modified(|known| {
                if *known == Some(reason) || matches!(known, Some(ReadDenial::Banned)) {
                    return false;
                }
                *known = Some(reason);
                true
            });
        }
    }

    pub(super) async fn run(
        self: &Arc<Self>,
        accounts: Arc<Accounts>,
        helix: Helix,
        eventsub: EventSub,
        rooms: &Arc<SignedInRooms>,
        guests: Option<&GuestReaders>,
    ) {
        let mut stopped = self.stopped.subscribe();
        tokio::select! {
            biased;
            _ = stopped.wait_for(|stopped| *stopped) => {},
            _ = self.session.ended() => self.deliver(ChatUpdate::Unavailable),
            _ = self.join(&accounts, &helix, &eventsub, rooms, guests) => {},
        }
        if matches!(*self.access.lock().expect("channel access"), Access::Banned)
            && let Some(membership) = self.membership.get()
        {
            // Keep the reader reachable by Leave while a pending receipt can still explain the ban.
            let _finished = membership.access.sending.lock().await;
        }
    }

    async fn resolve(
        &self,
        accounts: &Accounts,
        helix: &Helix,
    ) -> Result<ChannelProfile, ChatUpdate> {
        let token = self
            .session
            .access_token(&accounts.remembered)
            .await
            .ok_or(ChatUpdate::Unavailable)?;
        let mut lookup = helix.resolve(&token, &self.lookup).await;
        if matches!(lookup, Err(HelixError::Unauthorized)) {
            let _ = self
                .session
                .recheck_rejected_token(&accounts.remembered, token.clone())
                .await;
            if let Some(replacement) = self.session.access_token(&accounts.remembered).await
                && replacement != token
            {
                lookup = helix.resolve(&replacement, &self.lookup).await;
            }
        }
        match lookup {
            Ok(channel) => channel.ok_or(ChatUpdate::NotFound),
            Err(HelixError::Denied) => Err(ChatUpdate::Inaccessible),
            Err(_) => Err(ChatUpdate::Unavailable),
        }
    }

    pub(super) fn channel(&self) -> Option<&JoinedChannel> {
        self.membership.get().map(|member| &member.channel)
    }

    pub(super) fn confirm(
        &self,
        rooms: &SignedInRooms,
        profile: ChannelProfile,
        accepts: impl FnOnce(Option<&str>) -> bool,
    ) -> Result<JoinedChannel, ChatUpdate> {
        let broadcaster_id = profile.id.clone();
        let permit = || {
            let session = self
                .session
                .current()
                .ok_or_else(|| "This channel is no longer open.".to_owned())?;
            let access = self.access.lock().expect("channel access");
            if !matches!(
                &*access,
                Access::Opening { left_during_lookup } if !left_during_lookup.contains(&broadcaster_id)
            ) {
                return Err("This channel is no longer open.".into());
            }
            Ok((session, access))
        };
        let channel = rooms
            .workspace
            .resolve_if(profile, accepts, permit)
            .map_err(|_| ChatUpdate::Unavailable)?
            .ok_or(ChatUpdate::Unavailable)?;
        let _permit = permit().map_err(|_: String| ChatUpdate::Unavailable)?;
        self.membership
            .set(ResolvedMembership {
                channel: channel.clone(),
                access: rooms.membership_access(&channel.membership_id, self.session.generation),
            })
            .expect("channel identity resolved once");
        Ok(channel)
    }

    async fn join(
        self: &Arc<Self>,
        accounts: &Arc<Accounts>,
        helix: &Helix,
        eventsub: &EventSub,
        rooms: &Arc<SignedInRooms>,
        guests: Option<&GuestReaders>,
    ) {
        // A login may resolve to any saved broadcaster after a rename. Remember which
        // memberships existed before the network request, so a late reply cannot revive one.
        let workspace = Arc::clone(&rooms.workspace);
        let snapshot =
            tauri::async_runtime::spawn_blocking(move || workspace.list_for(Platform::Twitch))
                .await;
        let twitch_channels = match snapshot {
            Ok(Ok(channels)) if self.lookup.still_saved(&channels) => channels,
            _ => {
                self.deliver(ChatUpdate::Unavailable);
                return;
            }
        };
        let profile = match self.resolve(accounts, helix).await {
            Ok(profile) => profile,
            Err(update) => {
                self.deliver(update);
                return;
            }
        };
        let expected_membership = self.lookup.saved_membership().or_else(|| {
            twitch_channels
                .iter()
                .find(|saved| saved.profile.id == profile.id)
                .map(|saved| saved.membership_id.as_str())
        });
        let channel = match rooms
            .remember(
                Arc::clone(self),
                profile,
                expected_membership.map(str::to_owned),
            )
            .await
        {
            Ok(channel) => channel,
            Err(update) => {
                self.deliver(update);
                return;
            }
        };
        let broadcaster_id = channel.profile.id.clone();
        let membership_id = channel.membership_id.clone();
        self.deliver(ChatUpdate::ChannelResolved { channel });
        let membership = self.membership.get().expect("resolved membership");
        if let Some(reason) = membership.denied() {
            self.deliver(reason.update());
            return;
        }
        // Close and Leave take the same lock. A late lookup must never register
        // its old membership after a fresh join of the same broadcaster.
        let deliveries = {
            let Some(_session) = self.session.current() else {
                return;
            };
            let access = self.access.lock().expect("channel access");
            if matches!(*access, Access::Closed) {
                return;
            }
            eventsub.listen(
                &broadcaster_id,
                &membership_id,
                ViewerGrant::verified(self.session.clone(), accounts.remembered.clone()),
                |event| match event {
                    SocketEvent::Update(update) => {
                        if let Some(_current) = self.session.current() {
                            self.deliver(update);
                        }
                    }
                    SocketEvent::Unauthorized { access_token } => {
                        drop(
                            self.session
                                .recheck_rejected_token(&accounts.remembered, access_token),
                        );
                    }
                    SocketEvent::Revoked => self.deliver(ChatUpdate::Unavailable),
                    SocketEvent::Whisper(_) => {}
                },
            )
        };
        let supplemental = async {
            // IRC adds first-message flags and exact moderation actions to EventSub rows.
            if let Some(guests) = guests {
                guests
                    .supplement(&membership.channel.profile, |update| {
                        let Some(_session) = self.session.current() else {
                            return false;
                        };
                        let joined =
                            matches!(*self.access.lock().expect("channel access"), Access::Joined);
                        // Metadata can precede Joined and the authoritative message.
                        if joined || matches!(update, ChatUpdate::MessageHighlight { .. }) {
                            self.deliver(update);
                        }
                        true
                    })
                    .await;
            }
            std::future::pending::<()>().await;
        };
        tokio::select! {
            biased;
            reason = membership.wait_for_denial() => self.deliver(reason.update()),
            _ = deliveries => {}
            _ = supplemental => {}
        }
    }

    pub(super) async fn send(
        &self,
        accounts: &Accounts,
        helix: &Helix,
        text: String,
        reply_parent_message_id: Option<&str>,
    ) -> SendOutcome {
        if text.trim().is_empty() {
            return SendOutcome::Rejected {
                reason: "Enter a message.".into(),
            };
        }
        let Some(membership) = self.membership.get() else {
            return SendOutcome::Rejected {
                reason: "This chat is unavailable.".into(),
            };
        };
        let Ok(mut last_send) = membership.access.sending.try_lock() else {
            return SendOutcome::Rejected {
                reason: "A message is already being sent.".into(),
            };
        };
        let Some(token) = self.session.access_token(&accounts.remembered).await else {
            return SendOutcome::Rejected {
                reason: "Check your Twitch account before sending.".into(),
            };
        };
        if !self.can_send(membership) {
            return SendOutcome::Rejected {
                reason: "This chat is unavailable.".into(),
            };
        }
        let variant = last_send
            .as_ref()
            .filter(|last| {
                last.observed_at.elapsed() < Duration::from_secs(30)
                    && last.text.trim() == text.trim()
            })
            .and_then(|_| duplicate_message_variant(&text));
        let outcome = helix
            .send(
                &token,
                &membership.channel.profile.id,
                &self.session.viewer.id,
                variant.as_deref().unwrap_or(&text),
                reply_parent_message_id,
            )
            .await;
        // A duplicate receipt also identifies the previous message, even if it came from another client.
        if matches!(
            outcome,
            SendResult::Accepted { .. } | SendResult::Duplicate { .. }
        ) {
            *last_send = Some(LastSend {
                text: variant.unwrap_or_else(|| text.clone()),
                observed_at: Instant::now(),
            });
        }
        if !self.accepts_receipt(&outcome) {
            return match outcome {
                SendResult::Accepted { message_id } => SendOutcome::DeliveredAfterClose {
                    id: message_id,
                    emote_usage: Default::default(),
                },
                _ => SendOutcome::Unknown,
            };
        }
        match outcome {
            SendResult::Accepted { message_id } => SendOutcome::Accepted {
                emote_usage: Default::default(),
                id: message_id,
                sender_id: self.session.viewer.id.clone(),
                sender_name: self.session.viewer.login.clone(),
                action: super::actions::action_body(&text).is_some(),
                text,
            },
            SendResult::Duplicate { reason } | SendResult::Rejected { reason } => {
                SendOutcome::Rejected { reason }
            }
            SendResult::Held { reason } => SendOutcome::Held { reason },
            SendResult::Banned { reason } => {
                self.deliver(ChatUpdate::Banned);
                SendOutcome::Banned { reason }
            }
            SendResult::Unauthorized => {
                let _ = self
                    .session
                    .recheck_rejected_token(&accounts.remembered, token)
                    .await;
                if !self.accepts_receipt(&SendResult::Unauthorized) {
                    return SendOutcome::Unknown;
                }
                SendOutcome::Rejected {
                    reason: "Twitch rejected this sign-in. Check your account and try again."
                        .into(),
                }
            }
            SendResult::Unknown => SendOutcome::Unknown,
        }
    }

    fn can_send(&self, membership: &ResolvedMembership) -> bool {
        self.session.current().is_some()
            && membership.denied().is_none()
            && matches!(*self.access.lock().expect("channel access"), Access::Joined)
    }

    fn accepts_receipt(&self, outcome: &SendResult) -> bool {
        self.session.current().is_some()
            && match (
                &*self.access.lock().expect("channel access"),
                self.membership.get().and_then(ResolvedMembership::denied),
            ) {
                (Access::Joined, None) => true,
                (Access::Banned, _) | (Access::Joined, Some(ReadDenial::Banned)) => {
                    matches!(outcome, SendResult::Banned { .. })
                }
                _ => false,
            }
    }
}

#[cfg(test)]
mod tests;
