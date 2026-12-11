mod connection;
mod memberships;
mod notification;
mod routes;
mod subscriptions;
#[cfg(test)]
mod tests;

use std::future::Future;
use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, sleep};
use url::Url;

use super::ChatUpdate;
use super::helix::{Helix, HelixError};
use super::recovery::ReconnectBackoff;
use crate::remembered::{RememberedAccount, ViewerSession};
use connection::{Connection, Frame};
use memberships::{Registration, Rooms};
use subscriptions::Subscriptions;

const TOPICS: [&str; 5] = [
    "channel.chat.message",
    "channel.chat.message_delete",
    "channel.chat.clear_user_messages",
    "channel.chat.notification",
    "channel.chat.clear",
];

pub(super) const STREAM_ONLINE: &str = "stream.online";

#[derive(Clone)]
pub(crate) enum SocketEvent {
    Whisper(super::whispers::Whisper),
    Update(ChatUpdate),
    Unauthorized { access_token: String },
    Revoked,
}

type Token = Arc<dyn Fn() -> BoxFuture<'static, Option<String>> + Send + Sync>;

pub(super) struct ViewerGrant {
    viewer_id: String,
    generation: u64,
    token: Token,
    revoke: Box<dyn FnOnce() + Send>,
}

impl ViewerGrant {
    pub fn verified(session: ViewerSession, account: Arc<RememberedAccount>) -> Self {
        let viewer_id = session.viewer.id.clone();
        let generation = session.generation;
        let token: Token = {
            let session = session.clone();
            let account = account.clone();
            Arc::new(move || {
                let session = session.clone();
                let account = account.clone();
                Box::pin(async move { session.access_token(&account).await })
            })
        };
        let revoke = Box::new(move || {
            tokio::spawn(async move { session.revoke_if_current(&account).await });
        });
        Self {
            viewer_id,
            generation,
            token,
            revoke,
        }
    }
}

#[derive(Clone)]
pub(crate) struct EventSub {
    helix: Helix,
    endpoint: Url,
    viewer: Arc<Mutex<Option<ViewerConnection>>>,
}

struct ViewerConnection {
    viewer_id: String,
    generation: u64,
    rooms: watch::Sender<Rooms>,
}

enum Disconnect {
    Lost,
    Revoked,
    Empty,
}

impl EventSub {
    fn at(helix: Helix, endpoint: Url) -> Self {
        Self {
            helix,
            endpoint,
            viewer: Arc::default(),
        }
    }

    #[cfg(test)]
    pub(crate) fn for_test_server(helix: Helix, endpoint: Url) -> Self {
        Self::at(helix, endpoint)
    }

    pub(crate) fn new(helix: Helix) -> Self {
        Self::at(
            helix,
            Url::parse("wss://eventsub.wss.twitch.tv/ws").expect("fixed EventSub URL"),
        )
    }

    pub(super) fn listen_whispers<Emit>(
        &self,
        grant: ViewerGrant,
        emit: Emit,
    ) -> impl Future<Output = ()> + use<Emit>
    where
        Emit: Fn(SocketEvent),
    {
        self.listen_kind(
            super::whispers::TOPIC,
            super::whispers::TOPIC,
            grant,
            false,
            emit,
        )
    }

    #[cfg(test)]
    pub(super) fn listen<Emit>(
        &self,
        broadcaster_id: &str,
        membership_id: &str,
        grant: ViewerGrant,
        emit: Emit,
    ) -> impl Future<Output = ()> + use<Emit>
    where
        Emit: Fn(SocketEvent),
    {
        self.listen_kind(broadcaster_id, membership_id, grant, false, emit)
    }

    pub(super) fn watch_stream<Emit>(
        &self,
        broadcaster_id: &str,
        membership_id: &str,
        grant: ViewerGrant,
        emit: Emit,
    ) -> impl Future<Output = ()> + use<Emit>
    where
        Emit: Fn(SocketEvent),
    {
        self.listen_kind(broadcaster_id, membership_id, grant, true, emit)
    }

    fn listen_kind<Emit>(
        &self,
        broadcaster_id: &str,
        membership_id: &str,
        grant: ViewerGrant,
        streams_only: bool,
        emit: Emit,
    ) -> impl Future<Output = ()> + use<Emit>
    where
        Emit: Fn(SocketEvent),
    {
        let rooms = {
            let mut current = self.viewer.lock().expect("EventSub viewer");
            let session = match current.as_ref() {
                Some(session)
                    if session.viewer_id == grant.viewer_id
                        && session.generation == grant.generation =>
                {
                    session
                }
                _ => {
                    let (rooms, changes) = watch::channel(Rooms::new());
                    let session = ViewerConnection {
                        viewer_id: grant.viewer_id.clone(),
                        generation: grant.generation,
                        rooms,
                    };
                    tokio::spawn(run_viewer(
                        self.helix.clone(),
                        self.endpoint.clone(),
                        changes,
                        grant,
                    ));
                    current.insert(session)
                }
            };
            session.rooms.clone()
        };
        let (sender, mut updates) = mpsc::unbounded_channel();
        let registration =
            Registration::open(rooms, broadcaster_id, membership_id, streams_only, sender);
        async move {
            let _registration = registration;
            while let Some(event) = updates.recv().await {
                emit(event);
            }
        }
    }
}

async fn run_viewer(
    helix: Helix,
    endpoint: Url,
    mut rooms: watch::Receiver<Rooms>,
    grant: ViewerGrant,
) {
    let mut backoff = ReconnectBackoff::default();
    loop {
        if rooms.wait_for(|rooms| !rooms.is_empty()).await.is_err() {
            return;
        }
        let started = Instant::now();
        let mut empty = rooms.clone();
        if (grant.token)().await.is_some() {
            // A disappearing last room cancels even a pending WebSocket welcome.
            let connection = tokio::select! {
                _ = empty.wait_for(|set| set.is_empty()) => continue,
                connection = Connection::open(&endpoint) => connection,
            };
            let cause = match connection {
                Ok(connection) => {
                    run_connection(
                        connection,
                        &helix,
                        &grant.viewer_id,
                        &grant.token,
                        &mut rooms,
                    )
                    .await
                }
                Err(cause) => cause,
            };
            match cause {
                Disconnect::Empty => {
                    backoff = ReconnectBackoff::default();
                    continue;
                }
                Disconnect::Lost => {}
                Disconnect::Revoked => {
                    (grant.revoke)();
                    for room in rooms.borrow().values() {
                        room.publish(SocketEvent::Revoked);
                    }
                    return;
                }
            }
        }
        let delay = backoff.after_disconnect(started.elapsed());
        tokio::select! {
            _ = empty.wait_for(|set| set.is_empty()) => backoff = ReconnectBackoff::default(),
            _ = sleep(delay) => {}
        }
    }
}

async fn run_connection(
    connection: Connection,
    helix: &Helix,
    viewer: &str,
    token: &Token,
    rooms: &mut watch::Receiver<Rooms>,
) -> Disconnect {
    let routes = routes::Routes::default();
    let (session, session_id) = watch::channel(connection.session_id.clone());
    let subscriptions = Subscriptions::new(helix, viewer, token, session_id, &routes);
    let cause = tokio::select! {
        biased;
        cause = subscriptions.reconcile(rooms) => cause,
        cause = connection.receive(|frame| routes.dispatch(frame, viewer), |id| { session.send_replace(id); }) => cause,
    };
    if matches!(cause, Disconnect::Lost)
        && let Err(revoked) = routes.disconnected()
    {
        return revoked;
    }
    cause
}
