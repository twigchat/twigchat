use super::*;
use std::sync::{Arc, Mutex};

const CLEAR_RECEIPT: &[u8] = br#"{"data":[{"id":"43-channel.chat.clear","status":"enabled"}]}"#;

async fn hold_final_subscription(
    replay: &mut Replay,
    session: &str,
) -> (
    Arc<tokio::sync::Notify>,
    std::sync::mpsc::Sender<&'static [u8]>,
    Mock,
) {
    let mut subscriptions = replay.room_subscriptions(session, "43").await;
    subscriptions.pop().unwrap().remove_async().await;

    let requested = Arc::new(tokio::sync::Notify::new());
    let barrier = Arc::clone(&requested);
    let (finish, response) = std::sync::mpsc::channel();
    let response = Mutex::new(response);
    let last = replay
        .http
        .mock("POST", "/helix/eventsub/subscriptions")
        .match_body(Matcher::PartialJson(
            json!({"type":"channel.chat.clear","condition":{"broadcaster_user_id":"43"}}),
        ))
        .with_status(202)
        .with_chunked_body(move |writer| {
            barrier.notify_one();
            let body = response
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(15))
                .unwrap();
            writer.write_all(body)
        })
        .create_async()
        .await;

    (requested, finish, last)
}

#[tokio::test]
async fn a_ban_during_the_last_subscription_survives_a_busy_opening_room() {
    let mut replay = Replay::start().await;
    let mut socket = replay.joined("both").await;
    let (requested, finish, last) = hold_final_subscription(&mut replay, "both").await;
    let (listener, mut events) = replay.listen_to("43");
    timeout(Duration::from_secs(3), requested.notified())
        .await
        .unwrap();
    let condition = json!({"broadcaster_user_id":"43","user_id":"19"});
    frame(&mut socket, "revocation", "early-ban", json!({"subscription":{
        "id":"43-channel.chat.clear","type":"channel.chat.clear","status":"chat_user_banned","condition":condition
    }})).await;
    for index in 0..301 {
        let id = format!("early-{index}");
        frame(&mut socket, "notification", &id, json!({
            "subscription":{"id":"43-channel.chat.message","type":"channel.chat.message","condition":condition},
            "event":{"broadcaster_user_id":"43","message_id":id,"chatter_user_id":"8","chatter_user_name":"Creek","message":{"text":"During join"}}
        })).await;
    }
    // This healthy room's delivery proves the socket consumed every earlier frame.
    message(&mut socket, "after-burst").await;
    assert_eq!(replay.update().await, expected_message("after-burst"));
    finish.send(CLEAR_RECEIPT).unwrap();

    assert!(
        matches!(
            timeout(Duration::from_secs(3), events.recv()).await,
            Ok(Some(SocketEvent::Update(ChatUpdate::Banned)))
        ),
        "the first update must report the ban"
    );
    timeout(Duration::from_secs(3), listener)
        .await
        .unwrap()
        .unwrap();
    assert!(
        events.recv().await.is_none(),
        "no buffered messages should follow the ban"
    );
    last.assert_async().await;
}

#[tokio::test]
async fn a_confirmed_topic_revokes_the_whole_grant_while_another_topic_is_still_opening() {
    let mut replay = Replay::start().await;
    let mut socket = replay.joined("both").await;
    let (requested, finish, _last) = hold_final_subscription(&mut replay, "both").await;
    let (listener, mut events) = replay.listen_to("43");
    timeout(Duration::from_secs(3), requested.notified())
        .await
        .unwrap();
    frame(&mut socket, "revocation", "grant-removed", json!({"subscription":{
        "id":"43-channel.chat.message","type":"channel.chat.message","status":"authorization_revoked",
        "condition":{"broadcaster_user_id":"43","user_id":"19"}
    }})).await;
    let revoked = timeout(Duration::from_secs(2), replay.events.recv()).await;
    finish.send(CLEAR_RECEIPT).unwrap();
    assert!(matches!(revoked, Ok(Some(SocketEvent::Revoked))));
    assert!(matches!(
        timeout(Duration::from_secs(2), events.recv()).await,
        Ok(Some(SocketEvent::Revoked))
    ));
    listener.abort();
}

async fn restoring_room_event(
    socket: &mut ServerSocket,
    topic: &str,
    id: &str,
    mut payload: Value,
) {
    payload["broadcaster_user_id"] = json!("43");
    frame(socket, "notification", id, json!({
        "subscription":{"id":format!("43-{topic}"),"type":topic,"condition":{"broadcaster_user_id":"43","user_id":"19"}},
        "event":payload
    })).await;
}

#[tokio::test]
async fn restoring_a_busy_room_preserves_moderation_for_its_existing_timeline() {
    let mut replay = Replay::start().await;
    let mut original = replay.joined("original").await;
    let _subscribed = replay.room_subscriptions("original", "43").await;
    let (listener, mut events) = replay.listen_to("43");
    assert!(matches!(
        timeout(Duration::from_secs(3), events.recv()).await,
        Ok(Some(SocketEvent::Update(ChatUpdate::Joined)))
    ));
    for id in ["seen-before-drop", "second-row"] {
        restoring_room_event(&mut original, "channel.chat.message", id, json!({
            "message_id":id, "chatter_user_id":"8", "chatter_user_name":"Creek", "message":{"text":"Already displayed"}
        })).await;
        assert!(matches!(
            timeout(Duration::from_secs(3), events.recv()).await,
            Ok(Some(SocketEvent::Update(ChatUpdate::Message { .. })))
        ));
    }
    let _healthy = replay.subscriptions("restored").await;
    let (requested, finish, last) = hold_final_subscription(&mut replay, "restored").await;
    drop(original);
    let mut socket = replay.accept().await;
    welcome(&mut socket, "restored", 10).await;
    timeout(Duration::from_secs(3), requested.notified())
        .await
        .unwrap();

    // This topic's own receipt has arrived. A different outstanding POST
    // must not block the deletion of a row the viewer is already reading.
    restoring_room_event(
        &mut socket,
        "channel.chat.message_delete",
        "confirmed-delete",
        json!({"message_id":"second-row"}),
    )
    .await;
    assert!(
        matches!(timeout(Duration::from_secs(2), events.recv()).await,
        Ok(Some(SocketEvent::Update(ChatUpdate::Delete { id, .. }))) if id == "second-row")
    );

    restoring_room_event(&mut socket, "channel.chat.clear", "room-clear", json!({})).await;
    restoring_room_event(
        &mut socket,
        "channel.chat.message_delete",
        "retained-delete",
        json!({"message_id":"seen-before-drop"}),
    )
    .await;
    restoring_room_event(
        &mut socket,
        "channel.chat.clear_user_messages",
        "sender-clear",
        json!({"target_user_id":"previous-sender"}),
    )
    .await;
    for index in 0..4097 {
        let id = format!("unknown-{index}");
        restoring_room_event(
            &mut socket,
            "channel.chat.message_delete",
            &id,
            json!({"message_id":id}),
        )
        .await;
    }
    for index in 0..301 {
        let id = format!("chat-{index}");
        restoring_room_event(&mut socket, "channel.chat.message", &id, json!({
            "message_id":id,"chatter_user_id":"8","chatter_user_name":"Creek","message":{"text":"During restore"}
        })).await;
    }
    message(&mut socket, "after-burst").await;
    let healthy = timeout(Duration::from_secs(10), replay.events.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(
        matches!(healthy, SocketEvent::Update(message) if message == expected_message("after-burst"))
    );
    finish.send(CLEAR_RECEIPT).unwrap();

    for expected in [
        ChatUpdate::Clear {
            event_id: "room-clear".into(),
            timestamp: "2026-01-01T12:00:00.000Z".into(),
        },
        ChatUpdate::Delete {
            event_id: "retained-delete".into(),
            id: "seen-before-drop".into(),
        },
        ChatUpdate::ClearSender {
            event_id: "sender-clear".into(),
            sender_id: "previous-sender".into(),
            timestamp: "2026-01-01T12:00:00.000Z".into(),
            notice: None,
        },
    ] {
        let SocketEvent::Update(update) = timeout(Duration::from_secs(3), events.recv())
            .await
            .unwrap()
            .unwrap()
        else {
            panic!("expected moderation")
        };
        assert_eq!(update, expected);
    }
    last.assert_async().await;
    listener.abort();
}

#[tokio::test]
async fn a_failed_restore_keeps_confirmed_moderation_and_discards_the_unconfirmed_clear() {
    for lose_socket in [false, true] {
        check_interrupted_restore(lose_socket).await;
    }
}

async fn check_interrupted_restore(lose_socket: bool) {
    let mut replay = Replay::start().await;
    let mut original = replay.joined("original").await;
    let _subscribed = replay.room_subscriptions("original", "43").await;
    let (listener, mut events) = replay.listen_to("43");
    assert!(matches!(
        timeout(Duration::from_secs(3), events.recv()).await,
        Ok(Some(SocketEvent::Update(ChatUpdate::Joined)))
    ));
    restoring_room_event(&mut original, "channel.chat.message", "before", json!({
        "message_id":"retained","chatter_user_id":"8","chatter_user_name":"Creek","message":{"text":"Before disconnect"}
    })).await;
    assert!(matches!(
        timeout(Duration::from_secs(3), events.recv()).await,
        Ok(Some(SocketEvent::Update(ChatUpdate::Message { .. })))
    ));

    let _healthy = replay.subscriptions("restored").await;
    let (requested, finish, last) = hold_final_subscription(&mut replay, "restored").await;
    drop(original);
    let mut socket = replay.accept().await;
    welcome(&mut socket, "restored", 10).await;
    timeout(Duration::from_secs(3), requested.notified())
        .await
        .unwrap();

    restoring_room_event(&mut socket, "channel.chat.clear", "uncertain", json!({})).await;
    restoring_room_event(
        &mut socket,
        "channel.chat.message_delete",
        "delete",
        json!({"message_id":"retained"}),
    )
    .await;
    restoring_room_event(
        &mut socket,
        "channel.chat.clear_user_messages",
        "sender-clear",
        json!({"target_user_id":"8"}),
    )
    .await;
    message(&mut socket, "barrier").await;
    assert_eq!(replay.update().await, expected_message("barrier"));
    if lose_socket {
        drop(socket);
    } else {
        finish.send(br#"{"data":["#).unwrap();
    }

    let first = timeout(Duration::from_secs(3), events.recv())
        .await
        .expect("confirmed deletion survives the failed restore");
    assert!(
        matches!(first, Some(SocketEvent::Update(ChatUpdate::Delete {id, ..})) if id == "retained")
    );
    assert!(
        matches!(timeout(Duration::from_secs(3), events.recv()).await, Ok(Some(SocketEvent::Update(ChatUpdate::ClearSender { sender_id, .. }))) if sender_id == "8")
    );
    if lose_socket {
        finish.send(CLEAR_RECEIPT).unwrap();
    }
    last.assert_async().await;
    listener.abort();
}
