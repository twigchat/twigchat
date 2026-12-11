mod opening;
mod receipt;
mod recovery;
mod streams;
mod whispers;

use futures_util::SinkExt;
use mockito::{Matcher, Mock, Server};
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::{Duration, timeout};
use tokio_tungstenite::{WebSocketStream, accept_async, tungstenite::Message};

use super::{ChatUpdate, EventSub, Helix, SocketEvent, ViewerGrant};
use crate::chat::{ModerationNotice, NoticeChatter};

type ServerSocket = WebSocketStream<TcpStream>;

fn grant(generation: u64, token: impl Fn() -> String + Send + Sync + 'static) -> ViewerGrant {
    ViewerGrant {
        viewer_id: "19".into(),
        generation,
        token: std::sync::Arc::new(move || Box::pin(std::future::ready(Some(token())))),
        revoke: Box::new(|| {}),
    }
}

struct Replay {
    http: mockito::ServerGuard,
    wire: TcpListener,
    events: mpsc::UnboundedReceiver<SocketEvent>,
    token: tokio::sync::watch::Sender<String>,
    listener: JoinHandle<()>,
    eventsub: EventSub,
}

impl Replay {
    async fn start() -> Self {
        Self::start_for("42").await
    }

    async fn start_for(target: &'static str) -> Self {
        let http = Server::new_async().await;
        let wire = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("{}/helix/", http.url()).parse().unwrap();
        let endpoint = format!("ws://{}/ws", wire.local_addr().unwrap())
            .parse()
            .unwrap();
        let eventsub =
            EventSub::for_test_server(Helix::for_test_server("client".into(), base), endpoint);
        let (sender, events) = mpsc::unbounded_channel();
        let (token, current_token) = tokio::sync::watch::channel(String::from("viewer-grant"));
        let shared = eventsub.clone();
        let listener = tokio::spawn(async move {
            eventsub
                .listen(
                    target,
                    "first-membership",
                    grant(0, move || current_token.borrow().clone()),
                    |event| sender.send(event).unwrap(),
                )
                .await;
        });
        Self {
            http,
            wire,
            events,
            token,
            listener,
            eventsub: shared,
        }
    }

    async fn subscriptions(&mut self, session: &str) -> Vec<Mock> {
        self.room_subscriptions(session, "42").await
    }

    fn listen_to(
        &self,
        broadcaster: &'static str,
    ) -> (JoinHandle<()>, mpsc::UnboundedReceiver<SocketEvent>) {
        let eventsub = self.eventsub.clone();
        let token = self.token.subscribe();
        let (sender, receiver) = mpsc::unbounded_channel();
        let task = tokio::spawn(async move {
            eventsub
                .listen(
                    broadcaster,
                    broadcaster,
                    grant(0, move || token.borrow().clone()),
                    |event| {
                        let _ = sender.send(event);
                    },
                )
                .await;
        });
        (task, receiver)
    }

    async fn room_subscriptions(&mut self, session: &str, broadcaster: &str) -> Vec<Mock> {
        let mut mocks = Vec::new();
        for topic in [
            "channel.chat.message",
            "channel.chat.message_delete",
            "channel.chat.clear_user_messages",
            "channel.chat.notification",
            "channel.chat.clear",
        ] {
            let body = json!({
                "type":topic, "version":"1", "condition":{"user_id":"19","broadcaster_user_id":broadcaster},
                "transport":{"method":"websocket","session_id":session}
            });
            let subscription = self.http.mock("POST", "/helix/eventsub/subscriptions")
                .match_body(Matcher::Json(body.clone()))
                .with_status(202)
                .with_body(json!({"data":[{"id":format!("{broadcaster}-{topic}"), "type":topic, "status":"enabled","transport":body["transport"]}]}).to_string())
                .expect(1)
                .create_async().await;
            mocks.push(subscription);
        }
        mocks
    }

    async fn event(&mut self) -> SocketEvent {
        timeout(Duration::from_secs(5), self.events.recv())
            .await
            .unwrap()
            .unwrap()
    }

    async fn update(&mut self) -> ChatUpdate {
        match self.event().await {
            SocketEvent::Update(update) => update,
            SocketEvent::Unauthorized { .. } | SocketEvent::Revoked | SocketEvent::Whisper(_) => {
                panic!("expected a conversation event")
            }
        }
    }

    async fn joined(&mut self, session: &str) -> ServerSocket {
        let subscriptions = self.subscriptions(session).await;
        let mut socket = self.accept().await;
        welcome(&mut socket, session, 10).await;
        assert_eq!(self.update().await, ChatUpdate::Joined);
        for subscription in subscriptions {
            subscription.assert_async().await;
        }
        socket
    }

    async fn accept(&self) -> ServerSocket {
        let (stream, _) = timeout(Duration::from_secs(5), self.wire.accept())
            .await
            .unwrap()
            .unwrap();
        accept_async(stream).await.unwrap()
    }
}

impl Drop for Replay {
    fn drop(&mut self) {
        self.listener.abort();
    }
}

async fn frame(socket: &mut ServerSocket, kind: &str, event_id: &str, payload: Value) {
    let json = json!({
        "metadata": {"message_type":kind, "message_id":event_id, "message_timestamp":"2026-01-01T12:00:00.000Z"},
        "payload":payload,
    });
    socket.send(Message::text(json.to_string())).await.unwrap();
}

async fn welcome(socket: &mut ServerSocket, id: &str, timeout_seconds: u64) {
    frame(
        socket,
        "session_welcome",
        "welcome",
        json!({"session":{
            "id":id, "status":"connected", "keepalive_timeout_seconds":timeout_seconds
        }}),
    )
    .await;
}

async fn notification(socket: &mut ServerSocket, topic: &str, event_id: &str, mut event: Value) {
    event["broadcaster_user_id"] = json!("42");
    frame(
        socket,
        "notification",
        event_id,
        json!({
            "subscription":{"id":format!("42-{topic}"),"type":topic,"condition":{"user_id":"19","broadcaster_user_id":"42"}},
            "event":event
        }),
    )
    .await;
}

async fn message(socket: &mut ServerSocket, id: &str) {
    notification(socket, "channel.chat.message", &format!("delivery-{id}"), json!({
        "message_id":id,"chatter_user_id":"8","chatter_user_name":"Creek","message":{"text":"Evening!"}
    })).await
}

#[tokio::test]
async fn broadcast_starts_share_the_chat_socket_and_losing_the_watch_preserves_chat() {
    let mut replay = Replay::start().await;
    let watch = replay
        .http
        .mock("POST", "/helix/eventsub/subscriptions")
        .match_body(Matcher::Json(json!({
            "type":"stream.online","version":"1","condition":{"broadcaster_user_id":"42"},
            "transport":{"method":"websocket","session_id":"stream"}
        })))
        .with_status(202)
        .with_body(r#"{"data":[{"id":"watch-42","status":"enabled"}]}"#)
        .expect(1)
        .create_async()
        .await;
    let mut socket = replay.joined("stream").await;
    assert_eq!(
        replay.update().await,
        ChatUpdate::StreamWatch { active: true }
    );
    watch.assert_async().await;

    let mut sub =
        json!({"id":"watch-42","type":"stream.online","condition":{"broadcaster_user_id":"42"}});
    for (subscription, broadcaster, delivery) in [
        ("old-watch", "42", "stale"),
        ("watch-42", "43", "wrong-room"),
        ("watch-42", "42", "start"),
        ("watch-42", "42", "start"),
    ] {
        sub["id"] = json!(subscription);
        frame(
            &mut socket,
            "notification",
            delivery,
            json!({"subscription":sub,
            "event":{"id":"broadcast","broadcaster_user_id":broadcaster}}),
        )
        .await;
    }
    assert_eq!(
        replay.update().await,
        ChatUpdate::StreamOnline {
            stream_id: "broadcast".into()
        }
    );
    sub["status"] = json!("version_removed");
    frame(
        &mut socket,
        "revocation",
        "ended",
        json!({"subscription":sub}),
    )
    .await;
    assert_eq!(
        replay.update().await,
        ChatUpdate::StreamWatch { active: false }
    );
    message(&mut socket, "still-joined").await;
    assert_eq!(replay.update().await, expected_message("still-joined"));
}

fn expected_message(id: &str) -> ChatUpdate {
    ChatUpdate::Message {
        id: id.into(),
        text: "Evening!".into(),
        reply_parent: None,
        fragments: None,
        sender_id: "8".into(),
        sender_name: "Creek".into(),
        sender_login: None,
        mentioned_user_ids: Vec::new(),
        sender_color: None,
        action: false,
        badges: Vec::new(),
        highlight: None,
        notice: None,
        notice_chatters: Vec::new(),
        timestamp: "2026-01-01T12:00:00.000Z".into(),
    }
}

#[tokio::test]
async fn signed_in_reader_receives_a_watch_streak_with_its_message() {
    let mut replay = Replay::start().await;
    let mut socket = replay.joined("notices").await;
    notification(
        &mut socket,
        "channel.chat.notification",
        "notice-event",
        json!({
            "message_id": "notice-message",
            "chatter_user_id": "8",
            "chatter_user_name": "Creek",
            "notice_type": "watch_streak",
            "system_message": "Creek watched 90 consecutive streams!",
            "message": {"text":"Evening!"}
        }),
    )
    .await;
    let mut expected = expected_message("notice-message");
    if let ChatUpdate::Message { notice, .. } = &mut expected {
        *notice = Some("Creek watched 90 consecutive streams!".into());
    }
    assert_eq!(replay.update().await, expected);
}

#[tokio::test]
async fn signed_in_gift_notices_carry_the_named_participants() {
    let mut replay = Replay::start().await;
    let mut socket = replay.joined("gifts").await;
    notification(
        &mut socket,
        "channel.chat.notification",
        "gift-event",
        json!({
            "message_id": "gift-notice", "notice_type": "shared_chat_sub_gift",
            "chatter_user_id": "8", "chatter_user_name": "Creek", "chatter_user_login": "creek",
            "chatter_is_anonymous": true,
            "shared_chat_sub_gift": {
                "recipient_user_id": "9", "recipient_user_name": "Brook", "recipient_user_login": "brook"
            },
            "system_message": "An anonymous viewer gifted a sub to Brook!",
            "message": {"text":"Enjoy, Brook!"}
        }),
    ).await;
    assert_eq!(
        replay.update().await,
        ChatUpdate::Notice {
            id: "gift-notice".into(),
            text: "An anonymous viewer gifted a sub to Brook!\nEnjoy, Brook!".into(),
            timestamp: "2026-01-01T12:00:00.000Z".into(),
            notice: Some("An anonymous viewer gifted a sub to Brook!".into()),
            notice_chatters: vec![
                NoticeChatter::new(Some("9"), Some("Brook"), Some("brook")).unwrap()
            ],
        }
    );
}

async fn verify_restored_moderation(replay: &mut Replay, socket: &mut ServerSocket) {
    notification(socket, "channel.chat.clear", "restored-clear", json!({})).await;
    assert_eq!(
        replay.update().await,
        ChatUpdate::Clear {
            event_id: "restored-clear".into(),
            timestamp: "2026-01-01T12:00:00.000Z".into(),
        }
    );
}

#[tokio::test]
async fn signed_in_messages_keep_their_sender_color_and_channel_points_highlight() {
    let mut replay = Replay::start().await;
    let mut socket = replay.joined("colors").await;

    for (message_type, color, expected_color, expected_highlight) in [
        (
            "channel_points_highlighted",
            "#Ff8800",
            Some("#Ff8800"),
            Some("channel-points"),
        ),
        ("channel_points_sub_only", "#123456", Some("#123456"), None),
        ("text", "var(--other)", None, None),
        ("text", "", None, None),
    ] {
        let id = format!("{message_type}-{color}");
        notification(
            &mut socket,
            "channel.chat.message",
            &id,
            json!({
                "message_id":id, "chatter_user_id":"8", "chatter_user_name":"Creek", "chatter_user_login":"river_creek",
                "message":{"text":"Evening!"}, "color":color, "message_type":message_type,
                "badges":[{"set_id":"moderator","id":"1"},{"set_id":"missing-version"},{"set_id":"subscriber","id":"12","info":"24"}],
                "source_badges":[{"set_id":"vip","id":"1"}]
            }),
        )
        .await;
        let update = serde_json::to_value(replay.update().await).unwrap();
        assert_eq!(update["senderColor"].as_str(), expected_color);
        assert_eq!(update["senderLogin"], "river_creek");
        assert_eq!(update["highlight"].as_str(), expected_highlight);
        assert_eq!(update["badges"], json!(["moderator/1", "subscriber/12"]));
        assert_eq!(update["text"], "Evening!");
    }
}

#[tokio::test]
async fn a_quiet_viewer_joins_with_all_four_subscriptions() {
    let mut replay = Replay::start().await;
    let _quiet_socket = replay.joined("fresh").await;
}

#[tokio::test]
async fn revocation_ends_the_viewer_connection_even_after_ordinary_token_renewal() {
    let mut replay = Replay::start().await;
    let mut socket = replay.joined("original").await;
    replay.token.send_replace("renewed-token".into());
    frame(
        &mut socket,
        "revocation",
        "revoked",
        json!({"subscription":{
            "id":"42-channel.chat.message","type":"channel.chat.message", "status":"authorization_revoked",
            "condition":{"user_id":"19","broadcaster_user_id":"42"}
        }}),
    )
    .await;
    assert!(matches!(replay.event().await, SocketEvent::Revoked));
    assert!(
        timeout(Duration::from_millis(1200), replay.wire.accept())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn recovery_stops_when_the_broadcaster_was_deleted_while_disconnected() {
    let mut replay = Replay::start().await;
    let original = replay.joined("original").await;
    let rejected = replay
        .http
        .mock("POST", "/helix/eventsub/subscriptions")
        .match_body(Matcher::PartialJson(
            json!({"type":"channel.chat.message","transport":{"session_id":"fresh"}}),
        ))
        .with_status(400)
        .expect(1)
        .create_async()
        .await;
    let missing = replay
        .http
        .mock("GET", "/helix/users?id=42")
        .with_body(r#"{"data":[]}"#)
        .expect(1)
        .create_async()
        .await;
    drop(original);
    let mut fresh = replay.accept().await;
    welcome(&mut fresh, "fresh", 10).await;
    assert_eq!(replay.update().await, ChatUpdate::NotFound);
    assert!(
        timeout(Duration::from_secs(1), replay.events.recv())
            .await
            .unwrap()
            .is_none()
    );
    rejected.assert_async().await;
    missing.assert_async().await;
}

#[tokio::test]
async fn chat_and_moderation_are_delivered_once_for_the_selected_viewer() {
    let mut replay = Replay::start().await;
    let mut socket = replay.joined("selected").await;
    message(&mut socket, "a").await;
    notification(
        &mut socket,
        "channel.chat.message_delete",
        "delete",
        json!({"message_id":"a"}),
    )
    .await;
    notification(
        &mut socket,
        "channel.chat.clear_user_messages",
        "clear-sender",
        json!({"target_user_id":"8","target_user_login":"creek","target_user_name":"Creek"}),
    )
    .await;
    notification(&mut socket, "channel.chat.clear", "empty-room", json!({})).await;
    message(&mut socket, "b").await;
    notification(&mut socket, "channel.chat.clear", "empty-room", json!({})).await;
    frame(&mut socket, "revocation", "other-viewer", json!({"subscription":{
        "id":"42-channel.chat.message","type":"channel.chat.message", "status":"chat_user_banned","condition":{"user_id":"another","broadcaster_user_id":"42"}
    }})).await;
    message(&mut socket, "b").await;
    message(&mut socket, "c").await;

    assert_eq!(replay.update().await, expected_message("a"));
    assert_eq!(
        replay.update().await,
        ChatUpdate::Delete {
            event_id: "delete".into(),
            id: "a".into()
        }
    );
    assert_eq!(
        replay.update().await,
        ChatUpdate::ClearSender {
            event_id: "clear-sender".into(),
            sender_id: "8".into(),
            timestamp: "2026-01-01T12:00:00.000Z".into(),
            notice: Some(ModerationNotice {
                banned: false,
                text: "creek has been timed out or banned.".into(),
                exact: false,
                name: "creek".into(),
                login: Some("creek".into()),
            }),
        }
    );
    assert_eq!(
        replay.update().await,
        ChatUpdate::Clear {
            event_id: "empty-room".into(),
            timestamp: "2026-01-01T12:00:00.000Z".into(),
        }
    );
    assert_eq!(replay.update().await, expected_message("b"));
    assert_eq!(replay.update().await, expected_message("c"));
}

async fn start_handoff(replay: &Replay, old: &mut ServerSocket) -> ServerSocket {
    frame(old, "session_reconnect", "move", json!({"session":{
        "reconnect_url":format!("ws://{}/handoff?session=original", replay.wire.local_addr().unwrap())
    }})).await;
    replay.accept().await
}

#[tokio::test]
async fn transferred_subscriptions_keep_both_sides_of_a_handoff_and_restore_after_a_drop() {
    let mut replay = Replay::start().await;
    let mut old = replay.joined("original").await;
    let mut replacement = start_handoff(&replay, &mut old).await;
    message(&mut old, "before-welcome").await;
    assert_eq!(replay.update().await, expected_message("before-welcome"));

    welcome(&mut replacement, "transferred", 10).await;
    message(&mut replacement, "before-welcome").await;
    message(&mut replacement, "after-welcome").await;
    assert_eq!(replay.update().await, expected_message("after-welcome"));

    let restored = replay.subscriptions("restored").await;
    drop(replacement);
    let mut fresh = replay.accept().await;
    welcome(&mut fresh, "restored", 10).await;
    verify_restored_moderation(&mut replay, &mut fresh).await;
    for subscription in restored {
        subscription.assert_async().await;
    }
}

#[tokio::test]
async fn an_explicit_ban_on_the_old_socket_ends_even_a_pending_handoff() {
    let mut replay = Replay::start().await;
    let mut old = replay.joined("original").await;
    let _pending = start_handoff(&replay, &mut old).await;
    frame(&mut old, "revocation", "revoked", json!({"subscription":{
        "id":"42-channel.chat.message","type":"channel.chat.message", "status":"chat_user_banned","condition":{"user_id":"19","broadcaster_user_id":"42"}
    }})).await;

    assert_eq!(replay.update().await, ChatUpdate::Banned);
    assert!(
        timeout(Duration::from_secs(1), replay.events.recv())
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn the_last_old_socket_event_survives_the_replacement_welcome() {
    let mut replay = Replay::start().await;
    let mut old = replay.joined("original").await;
    let mut replacement = start_handoff(&replay, &mut old).await;
    welcome(&mut replacement, "transferred", 10).await;
    message(&mut replacement, "after-transfer").await;

    // Observe the outbound close without consuming it. The last old-server notification
    // can already be on the wire in the opposite direction before Twitch sees the close.
    let mut header = [0; 1];
    let count = timeout(Duration::from_secs(2), old.get_ref().peek(&mut header))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(count, 1);
    assert_eq!(header[0] & 0x0f, 8, "expected a WebSocket close");
    frame(
        &mut old,
        "revocation",
        "last-event",
        json!({"subscription":{
            "id":"42-channel.chat.message","type":"channel.chat.message","status":"chat_user_banned",
            "condition":{"user_id":"19","broadcaster_user_id":"42"}
        }}),
    )
    .await;
    assert_eq!(replay.update().await, ChatUpdate::Banned);
    assert!(
        timeout(Duration::from_secs(1), replay.events.recv())
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn a_generic_join_denial_stops_without_claiming_a_ban() {
    let mut replay = Replay::start().await;
    let rejected = replay
        .http
        .mock("POST", "/helix/eventsub/subscriptions")
        .with_status(403)
        .expect(1)
        .create_async()
        .await;
    let mut socket = replay.accept().await;
    welcome(&mut socket, "denied", 10).await;

    assert_eq!(replay.update().await, ChatUpdate::Inaccessible);
    assert!(
        timeout(Duration::from_secs(1), replay.events.recv())
            .await
            .unwrap()
            .is_none()
    );
    rejected.assert_async().await;
}

#[tokio::test]
async fn a_silent_socket_rejoins_after_its_keepalive_deadline() {
    let mut replay = Replay::start().await;
    let first = replay.subscriptions("silent").await;
    let mut silent = replay.accept().await;
    welcome(&mut silent, "silent", 1).await;
    assert_eq!(replay.update().await, ChatUpdate::Joined);
    let restored = replay.subscriptions("after-silence").await;
    let mut fresh = replay.accept().await;
    welcome(&mut fresh, "after-silence", 10).await;
    message(&mut fresh, "recovered").await;
    assert_eq!(replay.update().await, expected_message("recovered"));
    verify_restored_moderation(&mut replay, &mut fresh).await;
    for subscription in first.into_iter().chain(restored) {
        subscription.assert_async().await;
    }
}

#[tokio::test]
async fn a_ban_ends_only_its_membership_on_the_shared_socket() {
    let mut replay = Replay::start().await;
    let mut socket = replay.joined("shared").await;
    let subscriptions = replay.room_subscriptions("shared", "43").await;
    let (listener, mut other) = replay.listen_to("43");
    assert!(matches!(
        timeout(Duration::from_secs(2), other.recv()).await,
        Ok(Some(SocketEvent::Update(ChatUpdate::Joined)))
    ));
    for subscription in subscriptions {
        subscription.assert_async().await;
    }
    frame(&mut socket, "revocation", "banned", json!({"subscription":{
        "id":"43-channel.chat.message","type":"channel.chat.message","status":"chat_user_banned",
        "condition":{"user_id":"19","broadcaster_user_id":"43"}
    }})).await;
    assert!(matches!(
        timeout(Duration::from_secs(2), other.recv()).await,
        Ok(Some(SocketEvent::Update(ChatUpdate::Banned)))
    ));
    message(&mut socket, "unaffected").await;
    assert_eq!(replay.update().await, expected_message("unaffected"));
    listener.await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_slow_partial_join_cleans_up_its_successful_topic_while_the_other_room_keeps_reading() {
    let mut replay = Replay::start().await;
    let mut socket = replay.joined("shared").await;
    replay.token.send_replace("renewed-grant".into());

    let requested = std::sync::Arc::new(tokio::sync::Notify::new());
    let started = requested.clone();
    let (release, wait) = std::sync::mpsc::channel();
    let wait = std::sync::Mutex::new(wait);
    let first = replay
        .http
        .mock("POST", "/helix/eventsub/subscriptions")
        .match_body(Matcher::PartialJson(
            json!({"condition":{"broadcaster_user_id":"43"},"type":"channel.chat.message"}),
        ))
        .match_header("authorization", "Bearer renewed-grant")
        .with_status(202)
        .with_chunked_body(move |body| {
            started.notify_one();
            wait.lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(5))
                .unwrap();
            body.write_all(br#"{"data":[{"id":"only-created-topic","status":"enabled"}]}"#)
        })
        .create_async()
        .await;
    let denied = replay
        .http
        .mock("POST", "/helix/eventsub/subscriptions")
        .match_body(Matcher::PartialJson(
            json!({"condition":{"broadcaster_user_id":"43"},"type":"channel.chat.message_delete"}),
        ))
        .with_status(403)
        .create_async()
        .await;
    let cleanup = replay
        .http
        .mock(
            "DELETE",
            "/helix/eventsub/subscriptions?id=only-created-topic",
        )
        .match_header("authorization", "Bearer renewed-grant")
        .with_status(204)
        .create_async()
        .await;

    let (listener, mut other) = replay.listen_to("43");
    timeout(Duration::from_secs(3), requested.notified())
        .await
        .unwrap();
    message(&mut socket, "during-create").await;
    assert_eq!(replay.update().await, expected_message("during-create"));
    release.send(()).unwrap();
    assert!(matches!(
        timeout(Duration::from_secs(2), other.recv()).await,
        Ok(Some(SocketEvent::Update(ChatUpdate::Inaccessible)))
    ));
    listener.await.unwrap();
    timeout(Duration::from_secs(3), async {
        while !cleanup.matched_async().await {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("partial join releases the subscription");
    for request in [first, denied, cleanup] {
        request.assert_async().await;
    }
    message(&mut socket, "after-denial").await;
    assert_eq!(replay.update().await, expected_message("after-denial"));
}

#[tokio::test]
async fn one_room_retries_with_the_renewed_grant_and_its_revocation_reaches_the_whole_viewer() {
    let mut replay = Replay::start().await;
    let mut socket = replay.joined("shared").await;
    let unauth = replay
        .http
        .mock("POST", "/helix/eventsub/subscriptions")
        .match_body(Matcher::PartialJson(
            json!({"condition":{"broadcaster_user_id":"43"}}),
        ))
        .match_header("authorization", "Bearer viewer-grant")
        .with_status(401)
        .create_async()
        .await;
    let (listener, mut other) = replay.listen_to("43");
    assert!(
        matches!(timeout(Duration::from_secs(2), other.recv()).await,
        Ok(Some(SocketEvent::Unauthorized { access_token })) if access_token == "viewer-grant")
    );
    unauth.assert_async().await;
    unauth.remove_async().await;
    message(&mut socket, "while-renewing").await;
    assert_eq!(replay.update().await, expected_message("while-renewing"));

    let subscriptions = replay.room_subscriptions("shared", "43").await;
    replay.token.send_replace("renewed-grant".into());
    assert!(matches!(
        timeout(Duration::from_secs(3), other.recv()).await,
        Ok(Some(SocketEvent::Update(ChatUpdate::Joined)))
    ));
    for subscription in subscriptions {
        subscription.assert_async().await;
    }

    frame(&mut socket, "revocation", "expired", json!({"subscription":{
        "id":"43-channel.chat.message", "type":"channel.chat.message", "status":"authorization_revoked",
        "condition":{"user_id":"19","broadcaster_user_id":"43"}
    }})).await;
    assert!(matches!(replay.event().await, SocketEvent::Revoked));
    assert!(matches!(
        timeout(Duration::from_secs(2), other.recv()).await,
        Ok(Some(SocketEvent::Revoked))
    ));
    listener.abort();
}
