use super::*;
use crate::chat::whispers::TOPIC;

async fn subscribe(http: &mut Server, session: &str) -> Mock {
    http.mock("POST", "/helix/eventsub/subscriptions")
        .match_body(Matcher::Json(json!({
            "type": TOPIC, "version": "1", "condition": {"user_id":"19"},
            "transport": {"method":"websocket","session_id":session}
        })))
        .with_status(202)
        .with_body(r#"{"data":[{"id":"inbox","status":"enabled"}]}"#)
        .expect(1)
        .create_async()
        .await
}

#[tokio::test]
async fn the_inbox_connects_with_no_joined_channels() {
    let mut replay = Replay::start_for(TOPIC).await;
    let subscription = subscribe(&mut replay.http, "private").await;
    let mut socket = replay.accept().await;
    welcome(&mut socket, "private", 10).await;
    assert_eq!(replay.update().await, ChatUpdate::Joined);
    subscription.assert_async().await;
}

#[tokio::test]
async fn inbox_shares_the_socket_but_only_receives_private_events_for_its_viewer() {
    let mut replay = Replay::start().await;
    let mut socket = replay.joined("shared").await;
    let subscription = subscribe(&mut replay.http, "shared").await;
    let (listener, mut inbox) = replay.listen_to(TOPIC);
    assert!(matches!(
        timeout(Duration::from_secs(5), inbox.recv()).await.unwrap(),
        Some(SocketEvent::Update(ChatUpdate::Joined))
    ));
    subscription.assert_async().await;

    for (condition, recipient, receipt, id) in [
        ("77", "77", "inbox", "wrong-account"),
        ("19", "77", "inbox", "wrong-recipient"),
        ("19", "19", "old", "stale-receipt"),
        ("19", "19", "inbox", "first"),
        ("19", "19", "inbox", "first"),
        ("19", "19", "inbox", "second"),
    ] {
        frame(
            &mut socket,
            "notification",
            id,
            json!({
                "subscription":{"id":receipt,"type":TOPIC,"condition":{"user_id":condition}},
                "event":{"from_user_id":"52","from_user_name":"Fern","from_user_login":"fern",
                         "to_user_id":recipient,"whisper_id":id,"whisper":{"text":"a private line"}}
            }),
        )
        .await;
    }
    for id in ["first", "second"] {
        let Some(SocketEvent::Whisper(message)) =
            timeout(Duration::from_secs(5), inbox.recv()).await.unwrap()
        else {
            panic!("expected a whisper")
        };
        assert_eq!(message.id, id);
    }
    message(&mut socket, "channel").await;
    assert!(
        matches!(replay.event().await, SocketEvent::Update(ChatUpdate::Message { id, .. }) if id == "channel")
    );
    listener.abort();
}
