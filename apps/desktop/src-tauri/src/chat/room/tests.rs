use super::*;
use crate::chat::ChannelUpdate;
use crate::remembered::{RememberedAccount, tests::TestVault};
use crate::twitch::{Session, Tokens, Twitch, Viewer};
use crate::workspace::Workspace;
use futures_util::SinkExt;
use mockito::{Matcher, Server, ServerGuard};
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::{Duration, timeout};
use tokio_tungstenite::{WebSocketStream, accept_async, tungstenite::Message};

const WAIT: Duration = Duration::from_secs(5);
const FIXTURE: &str = include_str!("../../../../tests/fixtures/chat.json");

struct Conversation {
    accounts: Arc<Accounts>,
    helix: Helix,
    http: ServerGuard,
    room: Arc<Room>,
    rooms: Arc<SignedInRooms>,
    directory: tempfile::TempDir,
    updates: mpsc::UnboundedReceiver<Value>,
    session: JoinHandle<()>,
    socket: WebSocketStream<TcpStream>,
}

impl Conversation {
    async fn join() -> Self {
        Self::join_with_guests(None).await
    }

    async fn join_with_guests(guests: Option<GuestReaders>) -> Self {
        let mut http = Server::new_async().await;
        let base = format!("{}/helix/", http.url()).parse().unwrap();
        let helix = Helix::for_test_server("client".into(), base);
        let twitch = Twitch::for_test_server("client".into(), http.url().parse().unwrap());
        let accounts = Arc::new(Accounts::new(RememberedAccount::new(
            twitch,
            Arc::new(TestVault::default()),
        )));
        accounts
            .remembered
            .remember(Session {
                viewer: Viewer {
                    can_read_emotes: false,
                    can_whisper: false,
                    id: "42".into(),
                    login: "riverfern".into(),
                },
                tokens: Tokens {
                    access_token: "access".into(),
                    refresh_token: "refresh".into(),
                },
            })
            .await
            .unwrap();

        let lookup = http
            .mock("GET", "/helix/users?login=pond")
            .with_body(r#"{"data":[{"id":"19","login":"pond","display_name":"Pond","profile_image_url":"https://example.org/pond.png"}]}"#)
            .expect(1)
            .create_async()
            .await;
        let subscriptions = http
            .mock("POST", "/helix/eventsub/subscriptions")
            .match_body(mockito::Matcher::PartialJson(
                json!({"condition":{"user_id":"42"}}),
            ))
            .with_status(202)
            .with_body_from_request(|request| {
                let body: Value = serde_json::from_slice(request.body().unwrap()).unwrap();
                json!({"data":[{"id":body["type"],"status":"enabled"}]})
                    .to_string()
                    .into_bytes()
            })
            .expect(5)
            .create_async()
            .await;
        let wire = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("ws://{}/ws", wire.local_addr().unwrap())
            .parse()
            .unwrap();
        let eventsub = EventSub::for_test_server(helix.clone(), endpoint);
        let (publish, updates) = mpsc::unbounded_channel();
        let directory = tempfile::tempdir().unwrap();
        let rooms = Arc::new(SignedInRooms::new(Workspace::new(directory.path().into())));
        let room = Arc::new(Room::new(
            ChannelLookup::Login("pond".into()),
            accounts.remembered.viewer_session("42").unwrap(),
            move |update| {
                let packet = ChannelUpdate {
                    channel: "pond".into(),
                    update,
                };
                publish.send(serde_json::to_value(packet).unwrap()).is_ok()
            },
        ));
        rooms.insert("pond".into(), Arc::clone(&room));
        let session = {
            let (room, accounts, helix) = (room.clone(), accounts.clone(), helix.clone());
            let rooms = Arc::clone(&rooms);
            tokio::spawn(async move {
                room.run(accounts, helix, eventsub, &rooms, guests.as_ref())
                    .await;
                rooms.finished("pond", &room);
            })
        };
        let (stream, _) = timeout(WAIT, wire.accept()).await.unwrap().unwrap();
        let mut socket = accept_async(stream).await.unwrap();
        socket.send(Message::text(json!({
            "metadata":{"message_id":"welcome","message_type":"session_welcome","message_timestamp":"2026-11-28T18:29:59Z"},
            "payload":{"session":{"id":"pond-session","keepalive_timeout_seconds":30}}
        }).to_string())).await.unwrap();

        let mut conversation = Self {
            accounts,
            helix,
            http,
            room,
            rooms,
            directory,
            updates,
            session,
            socket,
        };
        let fixture: Value = serde_json::from_str(FIXTURE).unwrap();
        let restored = Workspace::new(conversation.directory.path().into())
            .list()
            .unwrap();
        assert_eq!(restored.len(), 1);
        assert_eq!(
            conversation.next_update().await,
            json!({"channel":"pond","update":{"kind":"channel-resolved","channel":{
                "id":"19","login":"pond","displayName":"Pond","avatarUrl":"https://example.org/pond.png",
                "membershipId": restored[0].membership_id, "streamLinks":[{"url":"https://www.twitch.tv/pond"}]
            }}})
        );
        assert_eq!(conversation.next_update().await, fixture["joined"]);
        assert_eq!(
            restored
                .iter()
                .map(|channel| channel.profile.id.as_str())
                .collect::<Vec<_>>(),
            ["19"]
        );
        lookup.assert_async().await;
        subscriptions.assert_async().await;
        conversation
    }

    async fn next_update(&mut self) -> Value {
        timeout(WAIT, self.updates.recv())
            .await
            .unwrap()
            .expect("room publishes an update")
    }

    fn start_lookup(
        &self,
        lookup: ChannelLookup,
    ) -> (Arc<Room>, mpsc::UnboundedReceiver<ChatUpdate>) {
        let viewer = self.accounts.remembered.viewer_session("42").unwrap();
        let (publish, updates) = mpsc::unbounded_channel();
        let room = Arc::new(Room::new(lookup, viewer, move |update| {
            publish.send(update).unwrap();
            false // Close after the lookup outcome, before joining EventSub.
        }));
        let rooms = Arc::new(SignedInRooms::new(Workspace::new(
            self.directory.path().into(),
        )));
        let (session, accounts, helix) = (room.clone(), self.accounts.clone(), self.helix.clone());
        let eventsub =
            EventSub::for_test_server(helix.clone(), "ws://127.0.0.1:9".parse().unwrap());
        tokio::spawn(async move { session.run(accounts, helix, eventsub, &rooms, None).await });
        (room, updates)
    }

    async fn open_again(&self, lookup: ChannelLookup) -> ChatUpdate {
        let (_room, mut updates) = self.start_lookup(lookup);
        timeout(WAIT, updates.recv()).await.unwrap().unwrap()
    }

    async fn send(&self, text: &str) -> Value {
        serde_json::to_value(
            self.room
                .send(&self.accounts, &self.helix, text.into(), None)
                .await,
        )
        .unwrap()
    }
}

#[tokio::test]
async fn leaving_while_an_exact_lookup_is_in_flight_cannot_rejoin_the_removed_channel() {
    let mut chat = Conversation::join().await;
    chat.room.close();
    timeout(WAIT, &mut chat.session).await.unwrap().unwrap();
    let workspace = Workspace::new(chat.directory.path().into());
    let (started, mut requests) = mpsc::unbounded_channel();
    let (resume, wait) = std::sync::mpsc::channel();
    let wait = Mutex::new(wait);
    let pending = chat
        .http
        .mock("GET", "/helix/users?login=new_name")
        .with_body_from_request(move |_| {
            started.send(()).unwrap();
            wait.lock().unwrap().recv_timeout(WAIT).unwrap();
            br#"{"data":[{"id":"19","login":"new_name"}]}"#.to_vec()
        })
        .create_async()
        .await;
    let (_room, mut updates) = chat.start_lookup(ChannelLookup::Login("new_name".into()));
    timeout(WAIT, requests.recv()).await.unwrap().unwrap();
    let saved = workspace.list().unwrap().remove(0);
    assert!(
        workspace
            .leave(Platform::Twitch, "19", &saved.membership_id)
            .unwrap()
    );
    resume.send(()).unwrap();
    assert_eq!(
        timeout(WAIT, updates.recv()).await.unwrap().unwrap(),
        ChatUpdate::Unavailable
    );
    assert!(workspace.list().unwrap().is_empty());
    pending.assert_async().await;
}

#[tokio::test]
async fn an_old_sidebar_entry_cannot_attach_to_a_replacement_membership() {
    let mut chat = Conversation::join().await;
    chat.room.close();
    timeout(WAIT, &mut chat.session).await.unwrap().unwrap();
    let other_window = Workspace::new(chat.directory.path().into());
    let old = other_window.list().unwrap().remove(0);
    other_window
        .leave(old.profile.platform, &old.profile.id, &old.membership_id)
        .unwrap();
    let fresh = other_window.resolve(old.profile, None).unwrap().unwrap();
    let _lookup = chat
        .http
        .mock("GET", "/helix/users?id=19")
        .with_body(r#"{"data":[{"id":"19","login":"pond","display_name":"Stale profile"}]}"#)
        .create_async()
        .await;

    let update = chat
        .open_again(ChannelLookup::Saved {
            id: "19".into(),
            membership_id: old.membership_id,
        })
        .await;
    assert_eq!(update, ChatUpdate::Unavailable);
    assert_eq!(other_window.list().unwrap(), [fresh]);
}

#[tokio::test]
async fn reopening_by_id_refreshes_a_rename_and_preserves_the_saved_entry_when_lookup_fails() {
    let mut chat = Conversation::join().await;
    chat.room.close();
    timeout(WAIT, &mut chat.session).await.unwrap().unwrap();
    let workspace = Workspace::new(chat.directory.path().into());
    let membership_id = workspace.list().unwrap().remove(0).membership_id;
    let saved_lookup = || ChannelLookup::Saved {
        id: "19".into(),
        membership_id: membership_id.clone(),
    };
    let renamed = chat.http.mock("GET", "/helix/users?id=19")
        .with_body(r#"{"data":[{"id":"19","login":"pond_renamed","display_name":"Pond Renamed","profile_image_url":"https://example.org/new.png"}]}"#)
        .create_async().await;
    let updated = JoinedChannel {
        keep_connection: false,
        local_slow_mode: false,
        mention_sounds_muted: false,
        go_live_muted: false,
        category_change_notifications: false,
        stream_links: vec![crate::workspace::stream_links::StreamLink {
            url: "https://www.twitch.tv/pond_renamed".into(),
        }],
        membership_id: membership_id.clone(),
        profile: ChannelProfile {
            platform: Platform::Twitch,
            id: "19".into(),
            login: "pond_renamed".into(),
            display_name: "Pond Renamed".into(),
            avatar_url: "https://example.org/new.png".into(),
        },
    };
    assert_eq!(
        chat.open_again(saved_lookup()).await,
        ChatUpdate::ChannelResolved {
            channel: updated.clone()
        }
    );
    assert_eq!(workspace.list().unwrap(), [updated.clone()]);
    renamed.assert_async().await;
    renamed.remove_async().await;

    let mismatch = chat
        .http
        .mock("GET", "/helix/users?id=19")
        .with_body(r#"{"data":[{"id":"57","login":"pond"}]}"#)
        .create_async()
        .await;
    assert_eq!(chat.open_again(saved_lookup()).await, ChatUpdate::NotFound);
    mismatch.assert_async().await;

    let missing = chat
        .http
        .mock("GET", "/helix/users?login=missing")
        .with_body(r#"{"data":[]}"#)
        .create_async()
        .await;
    assert_eq!(
        chat.open_again(ChannelLookup::Login("missing".into()))
            .await,
        ChatUpdate::NotFound
    );
    missing.assert_async().await;
    assert_eq!(workspace.list().unwrap(), [updated]);
}

#[tokio::test]
async fn an_accepted_send_and_its_echo_share_an_id_and_a_later_send_ban_ends_the_room() {
    let mut chat = Conversation::join().await;
    let fixture: Value = serde_json::from_str(FIXTURE).unwrap();
    let accepted = chat
        .http
        .mock("POST", "/helix/chat/messages")
        .match_body(Matcher::Json(
            json!({"broadcaster_id":"19","sender_id":"42","message":"Evening, pond."}),
        ))
        .with_body(r#"{"data":[{"is_sent":true,"message_id":"pond-1","drop_reason":null}]}"#)
        .expect(1)
        .create_async()
        .await;
    assert_eq!(chat.send("Evening, pond.").await, fixture["accepted"]);
    accepted.assert_async().await;

    chat.socket.send(Message::text(json!({
        "metadata":{"message_id":"echo","message_type":"notification","message_timestamp":"2026-11-28T18:30:00Z"},
        "payload":{
            "subscription":{"id":"channel.chat.message","type":"channel.chat.message","condition":{"broadcaster_user_id":"19","user_id":"42"}},
            "event":{"broadcaster_user_id":"19","chatter_user_id":"42","chatter_user_name":"RiverFern",
                "message_id":"pond-1","message":{"text":"Evening, pond."}}
        }
    }).to_string())).await.unwrap();
    assert_eq!(chat.next_update().await, fixture["echo"]);

    let ban = chat.http.mock("POST", "/helix/chat/messages")
        .with_body(r#"{"data":[{"is_sent":false,"drop_reason":{"code":"user_banned","message":"Banned from this channel."}}]}"#)
        .expect(1).create_async().await;
    // Drop the current socket so the send-side ban must cancel even a pending reconnect.
    chat.socket.close(None).await.unwrap();
    assert_eq!(chat.send("A second message").await["kind"], "banned");
    assert_eq!(chat.next_update().await, fixture["banned"]);
    timeout(WAIT, &mut chat.session).await.unwrap().unwrap();
    assert_eq!(chat.send("A stale draft").await["kind"], "rejected");
    ban.assert_async().await;
}

#[tokio::test]
async fn leaving_or_removing_the_viewer_prevents_another_outbound_send() {
    for remove_account in [false, true] {
        let mut chat = Conversation::join().await;
        let sends = chat
            .http
            .mock("POST", "/helix/chat/messages")
            .expect(0)
            .create_async()
            .await;
        if remove_account {
            chat.accounts.remembered.forget("42").await.unwrap();
            assert_eq!(chat.next_update().await["update"]["kind"], "unavailable");
        } else {
            chat.room.close();
        }
        timeout(WAIT, &mut chat.session).await.unwrap().unwrap();
        assert_eq!(chat.send("stale").await["kind"], "rejected");
        sends.assert_async().await;
    }
}

mod highlights;
mod sending;
