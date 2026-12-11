use super::*;

#[tokio::test]
async fn revocation_before_the_stream_create_receipt_leaves_polling_enabled() {
    let mut replay = Replay::start().await;
    let mut socket = replay.joined("early-stream").await;
    let requested = std::sync::Arc::new(tokio::sync::Notify::new());
    let barrier = requested.clone();
    let (release, response) = std::sync::mpsc::channel();
    let response = std::sync::Mutex::new(response);
    let subscription = replay
        .http
        .mock("POST", "/helix/eventsub/subscriptions")
        .match_body(Matcher::PartialJson(
            json!({"type":"stream.online","condition":{"broadcaster_user_id":"43"}}),
        ))
        .with_status(202)
        .with_chunked_body(move |writer| {
            barrier.notify_one();
            response
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(15))
                .unwrap();
            writer.write_all(br#"{"data":[{"id":"early-watch","status":"enabled"}]}"#)
        })
        .expect(1)
        .create_async()
        .await;
    let eventsub = replay.eventsub.clone();
    let (sender, mut events) = mpsc::unbounded_channel();
    let task = tokio::spawn(async move {
        eventsub
            .watch_stream(
                "43",
                "member",
                grant(0, || "viewer-grant".into()),
                |event| {
                    let _ = sender.send(event);
                },
            )
            .await;
    });
    timeout(Duration::from_secs(5), requested.notified())
        .await
        .unwrap();
    frame(&mut socket, "revocation", "early-revocation", json!({"subscription":{
        "id":"early-watch","type":"stream.online","status":"version_removed","condition":{"broadcaster_user_id":"43"}
    }})).await;
    message(&mut socket, "revocation-consumed").await;
    assert_eq!(
        replay.update().await,
        expected_message("revocation-consumed")
    );
    release.send(()).unwrap();
    assert!(
        timeout(Duration::from_millis(500), events.recv())
            .await
            .is_err(),
        "a revoked stream must never advertise an active push watch"
    );
    subscription.assert_async().await;
    task.abort();
}

#[tokio::test]
async fn stream_watches_share_the_whisper_socket_without_public_chat_subscriptions() {
    let mut replay = Replay::start_for(crate::chat::whispers::TOPIC).await;
    let whisper = replay
        .http
        .mock("POST", "/helix/eventsub/subscriptions")
        .match_body(Matcher::PartialJson(json!({"type":"user.whisper.message"})))
        .with_status(202)
        .with_body(r#"{"data":[{"id":"inbox","status":"enabled"}]}"#)
        .expect(1)
        .create_async()
        .await;
    let mut mocks = Vec::new();
    let mut listeners = Vec::new();
    for broadcaster in ["42", "72"] {
        mocks.push(replay.http.mock("POST", "/helix/eventsub/subscriptions")
            .match_body(Matcher::Json(json!({
                "type":"stream.online","version":"1","condition":{"broadcaster_user_id":broadcaster},
                "transport":{"method":"websocket","session_id":"shared"}
            })))
            .with_status(202).with_body(json!({"data":[{"id":format!("stream-{broadcaster}"),"status":"enabled"}]}).to_string())
            .expect(1).create_async().await);
        let eventsub = replay.eventsub.clone();
        let (sender, receiver) = mpsc::unbounded_channel();
        let task = tokio::spawn(async move {
            eventsub
                .watch_stream(
                    broadcaster,
                    broadcaster,
                    grant(0, || "viewer-grant".into()),
                    |event| {
                        let _ = sender.send(event);
                    },
                )
                .await;
        });
        listeners.push((task, receiver));
    }
    let forbidden = replay
        .http
        .mock("POST", "/helix/eventsub/subscriptions")
        .match_body(Matcher::Regex(r#""type":"channel\.chat\."#.into()))
        .expect(0)
        .create_async()
        .await;
    let mut socket = replay.accept().await;
    welcome(&mut socket, "shared", 30).await;
    assert_eq!(replay.update().await, ChatUpdate::Joined);
    for (_, events) in &mut listeners {
        assert!(matches!(
            timeout(Duration::from_secs(5), events.recv())
                .await
                .unwrap()
                .unwrap(),
            SocketEvent::Update(ChatUpdate::StreamWatch { active: true })
        ));
    }
    for broadcaster in ["42", "72"] {
        frame(&mut socket,"notification",&format!("live-{broadcaster}"),json!({
            "subscription":{"id":format!("stream-{broadcaster}"),"type":"stream.online","condition":{"broadcaster_user_id":broadcaster}},
            "event":{"broadcaster_user_id":broadcaster,"id":format!("broadcast-{broadcaster}")}
        })).await;
    }
    for (_, events) in &mut listeners {
        assert!(matches!(
            timeout(Duration::from_secs(5), events.recv())
                .await
                .unwrap()
                .unwrap(),
            SocketEvent::Update(ChatUpdate::StreamOnline { .. })
        ));
    }
    assert!(
        timeout(Duration::from_millis(100), replay.wire.accept())
            .await
            .is_err()
    );
    whisper.assert_async().await;
    forbidden.assert_async().await;
    for mock in mocks {
        mock.assert_async().await;
    }
    for (task, _) in listeners {
        task.abort();
    }
}

#[tokio::test]
async fn denied_stream_notifications_do_not_deny_public_chat_reading() {
    let http = Server::new_async().await;
    let wire = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let eventsub = EventSub::for_test_server(
        Helix::for_test_server(
            "client".into(),
            format!("{}/helix/", http.url()).parse().unwrap(),
        ),
        format!("ws://{}", wire.local_addr().unwrap())
            .parse()
            .unwrap(),
    );
    let mut http = http;
    let denied = http
        .mock("POST", "/helix/eventsub/subscriptions")
        .match_body(Matcher::PartialJson(json!({"type":"stream.online"})))
        .with_status(403)
        .expect(1)
        .create_async()
        .await;
    let (sender, mut events) = mpsc::unbounded_channel();
    let task = tokio::spawn(async move {
        eventsub
            .watch_stream(
                "42",
                "member",
                grant(0, || "viewer-grant".into()),
                |event| {
                    let _ = sender.send(event);
                },
            )
            .await;
    });
    let (stream, _) = wire.accept().await.unwrap();
    let mut socket = accept_async(stream).await.unwrap();
    welcome(&mut socket, "denied", 30).await;
    assert!(matches!(
        timeout(Duration::from_secs(5), events.recv())
            .await
            .unwrap()
            .unwrap(),
        SocketEvent::Update(ChatUpdate::StreamWatch { active: false })
    ));
    timeout(Duration::from_secs(5), task)
        .await
        .unwrap()
        .unwrap();
    denied.assert_async().await;
}
