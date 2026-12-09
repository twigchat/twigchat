use super::*;

#[tokio::test]
async fn the_same_viewer_with_a_new_sign_in_gets_fresh_subscriptions_for_the_same_membership() {
    let mut replay = Replay::start().await;
    let mut old = replay.joined("first-sign-in").await;
    let subscriptions = replay.subscriptions("next-sign-in").await;
    let (sender, mut fresh_events) = mpsc::unbounded_channel();
    let new_reader = tokio::spawn(replay.eventsub.listen(
        "42",
        "first-membership",
        grant(1, || "next-grant".into()),
        move |event| sender.send(event).unwrap(),
    ));
    let mut fresh = replay.accept().await;
    welcome(&mut fresh, "next-sign-in", 10).await;
    assert!(matches!(
        timeout(Duration::from_secs(5), fresh_events.recv())
            .await
            .unwrap(),
        Some(SocketEvent::Update(ChatUpdate::Joined))
    ));
    for subscription in subscriptions {
        subscription.assert_async().await;
    }
    notification(
        &mut old,
        "channel.chat.message_delete",
        "old-delete",
        json!({"message_id":"reused-id"}),
    )
    .await;
    assert!(matches!(replay.update().await, ChatUpdate::Delete { .. }));
    message(&mut fresh, "new-message").await;
    let Some(SocketEvent::Update(update)) = timeout(Duration::from_secs(5), fresh_events.recv())
        .await
        .unwrap()
    else {
        panic!("expected a message in the new sign-in");
    };
    assert_eq!(update, expected_message("new-message"));
    new_reader.abort();
}
use std::sync::{Arc, Mutex};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lost_create_receipt_is_retired_before_the_same_broadcaster_rejoins() {
    let mut replay = Replay::start().await;
    let mut socket = replay.joined("shared").await;
    let lost = replay
        .http
        .mock("POST", "/helix/eventsub/subscriptions")
        .match_body(Matcher::PartialJson(
            json!({"condition":{"broadcaster_user_id":"43"},"type":"channel.chat.message"}),
        ))
        .with_status(202)
        .with_body("truncated")
        .expect(1)
        .create_async()
        .await;
    let started = Arc::new(tokio::sync::Notify::new());
    let searching = started.clone();
    let (release, wait) = std::sync::mpsc::channel();
    let wait = Mutex::new(wait);
    let first_page = replay
        .http
        .mock("GET", "/helix/eventsub/subscriptions?user_id=43")
        .with_body(r#"{"data":[],"pagination":{"cursor":"next"}}"#)
        .expect(1)
        .create_async()
        .await;
    let orphan = replay.http.mock("GET","/helix/eventsub/subscriptions?user_id=43&after=next")
        .with_chunked_body(move |body| {
            searching.notify_one();
            wait.lock().unwrap().recv_timeout(Duration::from_secs(4)).unwrap();
            body.write_all(br#"{"data":[{"id":"retired-receipt","status":"enabled","version":"1","type":"channel.chat.message","condition":{"broadcaster_user_id":"43","user_id":"19"},"transport":{"method":"websocket","session_id":"shared"}}]}"#)
        }).expect(1).create_async().await;
    let delete = replay
        .http
        .mock("DELETE", "/helix/eventsub/subscriptions?id=retired-receipt")
        .with_status(204)
        .expect(1)
        .create_async()
        .await;

    let (old, _events) = replay.listen_to("43");
    timeout(Duration::from_secs(3), started.notified())
        .await
        .unwrap();
    old.abort();
    assert!(old.await.unwrap_err().is_cancelled());
    let subscriptions = replay.room_subscriptions("shared", "43").await;
    let (tx, mut rx) = mpsc::unbounded_channel();
    let fresh = replay.eventsub.listen(
        "43",
        "rejoined-43",
        grant(0, || "viewer-grant".into()),
        move |event| tx.send(event).unwrap(),
    );
    let fresh = tokio::spawn(fresh);
    message(&mut socket, "during-reconciliation").await;
    assert_eq!(
        replay.update().await,
        expected_message("during-reconciliation")
    );
    release.send(()).unwrap();
    assert!(matches!(
        timeout(Duration::from_secs(4), rx.recv()).await,
        Ok(Some(SocketEvent::Update(ChatUpdate::Joined)))
    ));
    for request in [lost, first_page, orphan, delete]
        .into_iter()
        .chain(subscriptions)
    {
        request.assert_async().await;
    }

    for (sub_id, message_id) in [
        ("retired-receipt", "stale"),
        ("43-channel.chat.message", "fresh"),
    ] {
        frame(&mut socket,"notification",message_id,json!({"subscription":{"id":sub_id,"type":"channel.chat.message","condition":{"broadcaster_user_id":"43","user_id":"19"}},"event":{"broadcaster_user_id":"43","message_id":message_id,"chatter_user_id":"8","chatter_user_name":"Creek","message":{"text":"Evening!"}}})).await;
    }
    assert!(
        matches!(timeout(Duration::from_secs(2),rx.recv()).await,Ok(Some(SocketEvent::Update(update))) if update == expected_message("fresh"))
    );
    fresh.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn leaving_keeps_checking_an_unconfirmed_create_that_twitch_lists_later() {
    let mut replay = Replay::start().await;
    let mut socket = replay.joined("shared").await;
    let lost = replay
        .http
        .mock("POST", "/helix/eventsub/subscriptions")
        .match_body(Matcher::PartialJson(
            json!({"condition":{"broadcaster_user_id":"43"}}),
        ))
        .with_status(202)
        .with_body("truncated")
        .expect(1)
        .create_async()
        .await;
    let requested = Arc::new(tokio::sync::Notify::new());
    let started = requested.clone();
    let (release, wait) = std::sync::mpsc::channel();
    let wait = Mutex::new(wait);
    let empty = replay
        .http
        .mock("GET", "/helix/eventsub/subscriptions?user_id=43")
        .with_chunked_body(move |body| {
            started.notify_one();
            wait.lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(4))
                .unwrap();
            body.write_all(br#"{"data":[]}"#)
        })
        .expect(1)
        .create_async()
        .await;
    let orphan = replay.http.mock("GET", "/helix/eventsub/subscriptions?user_id=43")
        .with_body(json!({"data":[{"id":"late","status":"enabled","version":"1","type":"channel.chat.message","condition":{"broadcaster_user_id":"43","user_id":"19"},"transport":{"method":"websocket","session_id":"shared"}}]}).to_string())
        .expect(1).create_async().await;
    let deleted = replay
        .http
        .mock("DELETE", "/helix/eventsub/subscriptions?id=late")
        .with_status(204)
        .expect(1)
        .create_async()
        .await;
    let (leaving, _events) = replay.listen_to("43");
    timeout(Duration::from_secs(3), requested.notified())
        .await
        .unwrap();
    leaving.abort();
    assert!(leaving.await.unwrap_err().is_cancelled());
    release.send(()).unwrap();

    message(&mut socket, "while-orphan-is-missing").await;
    assert_eq!(
        replay.update().await,
        expected_message("while-orphan-is-missing")
    );
    timeout(Duration::from_secs(4), async {
        while !deleted.matched_async().await {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("remove an orphan that becomes visible after Leave");
    for request in [lost, empty, orphan, deleted] {
        request.assert_async().await;
    }
    message(&mut socket, "after-orphan-is-retired").await;
    assert_eq!(
        replay.update().await,
        expected_message("after-orphan-is-retired")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rejoin_can_replace_an_unconfirmed_topic_after_a_verified_empty_lookup() {
    let mut replay = Replay::start().await;
    let _socket = replay.joined("shared").await;
    let lost = replay
        .http
        .mock("POST", "/helix/eventsub/subscriptions")
        .match_body(Matcher::PartialJson(
            json!({"condition":{"broadcaster_user_id":"43"}}),
        ))
        .with_status(202)
        .with_body("truncated")
        .expect(1)
        .create_async()
        .await;
    let empty = replay
        .http
        .mock("GET", "/helix/eventsub/subscriptions?user_id=43")
        .with_body(r#"{"data":[]}"#)
        .expect(1)
        .create_async()
        .await;
    let (old, _events) = replay.listen_to("43");
    timeout(Duration::from_secs(3), async {
        while !empty.matched_async().await {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("checked for the unconfirmed create");
    old.abort();
    assert!(old.await.unwrap_err().is_cancelled());

    let subscriptions = replay.room_subscriptions("shared", "43").await;
    let (sender, mut events) = mpsc::unbounded_channel();
    let renewed = tokio::spawn(replay.eventsub.listen(
        "43",
        "new-membership",
        grant(0, || "viewer-grant".into()),
        move |event| sender.send(event).unwrap(),
    ));
    assert!(matches!(
        timeout(Duration::from_secs(4), events.recv()).await,
        Ok(Some(SocketEvent::Update(ChatUpdate::Joined)))
    ));
    for request in [lost, empty].into_iter().chain(subscriptions) {
        request.assert_async().await;
    }
    renewed.abort();
}
