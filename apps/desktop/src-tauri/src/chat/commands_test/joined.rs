use super::*;
use futures_util::SinkExt;
use mockito::{Matcher, Mock};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{WebSocketStream, accept_async, tungstenite::Message};

mod actions;
mod emote_usage;
mod emotes;
mod replies;

async fn notification(
    socket: &mut WebSocketStream<TcpStream>,
    broadcaster: &str,
    subscription: &str,
    topic: &str,
    delivery: &str,
    mut event: Value,
) {
    event["broadcaster_user_id"] = json!(broadcaster);
    let frame = json!({
        "metadata": {"message_id": delivery, "message_type": "notification",
            "message_timestamp": "2026-11-28T18:30:00Z"},
        "payload": {
            "subscription": {"id": subscription, "type": topic,
                "condition": {"broadcaster_user_id": broadcaster, "user_id": "42"}},
            "event": event
        }
    });
    socket.send(Message::text(frame.to_string())).await.unwrap();
}

async fn post(
    socket: &mut WebSocketStream<TcpStream>,
    broadcaster: &str,
    subscription: &str,
    message: &str,
) {
    let message_id = format!("{broadcaster}-{message}");
    notification(socket, broadcaster, subscription, "channel.chat.message", &format!("event-{message_id}"),
        json!({"chatter_user_id":"11", "chatter_user_name":"Fern", "message_id":message_id, "message":{"text":message}})
    ).await;
}

async fn subscriptions(
    server: &mut Server,
    viewer: &str,
    session: &str,
    prefix: &'static str,
    count: usize,
) -> Mock {
    server
        .mock("POST", "/helix/eventsub/subscriptions")
        .match_body(Matcher::PartialJson(json!({
            "condition": {"user_id":viewer},
            "transport": {"method":"websocket", "session_id": session}
        })))
        .with_status(202)
        .with_body_from_request(move |request| {
            let body: Value = serde_json::from_slice(request.body().unwrap()).unwrap();
            let broadcaster = body["condition"]["broadcaster_user_id"].as_str().unwrap();
            let topic = body["type"].as_str().unwrap();
            let id = format!("{prefix}{broadcaster}-{topic}");
            json!({"data":[{"id":id, "status":"enabled"}]})
                .to_string()
                .into_bytes()
        })
        .expect(count)
        .create_async()
        .await
}

async fn accept(wire: &TcpListener) -> WebSocketStream<TcpStream> {
    let (stream, _) = tokio::time::timeout(Duration::from_secs(5), wire.accept())
        .await
        .unwrap()
        .unwrap();
    accept_async(stream).await.unwrap()
}

async fn send_welcome(socket: &mut WebSocketStream<TcpStream>, session: &str) {
    let frame = json!({
        "metadata":{"message_id":"welcome","message_type":"session_welcome","message_timestamp":"2026-11-28T18:29:59Z"},
        "payload":{"session":{"id":session,"keepalive_timeout_seconds":30}}
    });
    socket.send(Message::text(frame.to_string())).await.unwrap();
}

async fn welcome(wire: &TcpListener, session: &str) -> WebSocketStream<TcpStream> {
    let mut socket = accept(wire).await;
    send_welcome(&mut socket, session).await;
    socket
}

async fn launch(directory: &Path, server: &Server) -> (Desktop, TcpListener, Url) {
    let wire = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", wire.local_addr().unwrap())
        .parse()
        .unwrap();
    (Desktop::launch(directory, server, &url), wire, url)
}

async fn both_joined(desktop: &mut Desktop) {
    let mut joined = Vec::new();
    for _ in 0..2 {
        let update = desktop.next_update().await;
        assert_eq!(update["update"]["kind"], "joined");
        joined.push(update["channel"].as_str().unwrap().to_owned());
    }
    joined.sort();
    assert_eq!(joined, ["fern", "pond"]);
}

async fn received(mock: &Mock) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !mock.matched_async().await {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("Helix receives the expected requests");
    mock.assert_async().await;
}

async fn open(
    desktop: &mut Desktop,
    server: &mut Server,
    login: &str,
    id: &str,
    selection: &str,
) -> String {
    let profile = json!({"data":[{"id":id,"login":login,"display_name":login}]});
    let lookup = server
        .mock("GET", format!("/helix/users?login={login}").as_str())
        .with_body(profile.to_string())
        .create_async()
        .await;
    desktop.invoke(
        "open_channel",
        json!({
            "selection":selection, "login":login, "viewerId":"42", "generation":0, "onUpdate":"__CHANNEL__:2"
        }),
    );
    let update = desktop.next_update().await;
    assert_eq!(update["channel"], login);
    assert_eq!(update["update"]["channel"]["id"], id);
    lookup.assert_async().await;
    lookup.remove_async().await;
    update["update"]["channel"]["membershipId"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn switching_viewers_sends_to_the_saved_channel_with_only_the_new_viewers_grant() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = Server::new_async().await;
    let (mut desktop, wire, _) = launch(directory.path(), &server).await;
    desktop.sign_in_as("42").await;
    let first = subscriptions(&mut server, "42", "first", "", 5).await;
    let membership = open(&mut desktop, &mut server, "pond", "19", "old").await;
    let _first_socket = welcome(&wire, "first").await;
    assert_eq!(desktop.next_update().await["update"]["kind"], "joined");
    first.assert_async().await;
    desktop.invoke("close_channel", json!({"selection": "old"}));
    desktop.invoke("remove_account", json!({"viewerId": "42"}));
    let mut replacement = viewer_session("83");
    replacement.tokens.access_token = "next-viewer-access".into();
    let account = desktop.app.state::<Arc<Accounts>>();
    account.remembered.remember(replacement).await.unwrap();
    let generation = account.remembered.generation();
    let next = subscriptions(&mut server, "83", "second", "new-", 5).await;
    let lookup = server
        .mock("GET", "/helix/users?id=19")
        .match_header("authorization", "Bearer next-viewer-access")
        .with_body(r#"{"data":[{"id":"19","login":"pond","display_name":"Pond"}]}"#)
        .create_async()
        .await;
    let send = server
        .mock("POST", "/helix/chat/messages")
        .match_header("authorization", "Bearer next-viewer-access")
        .match_body(Matcher::Json(
            json!({"sender_id":"83","broadcaster_id":"19","message":"from reed"}),
        ))
        .with_body(r#"{"data":[{"is_sent":true,"message_id":"new-send"}]}"#)
        .expect(1)
        .create_async()
        .await;
    desktop.invoke(
        "open_channel",
        json!({
            "selection":"new", "login":"pond", "broadcasterId":"19", "membershipId":membership,
            "viewerId":"83", "generation":generation, "onUpdate":"__CHANNEL__:3"
        }),
    );
    assert_eq!(
        desktop.next_update().await["update"]["channel"]["membershipId"],
        membership
    );
    let _next_socket = welcome(&wire, "second").await;
    assert_eq!(desktop.next_update().await["update"]["kind"], "joined");
    assert!(
        desktop
            .try_invoke(
                "send_chat_message",
                json!({"selection":"old","text":"old draft"})
            )
            .is_err()
    );
    let receipt = desktop.invoke(
        "send_chat_message",
        json!({"selection":"new","text":"from reed"}),
    );
    assert_eq!(receipt["senderId"], "83");
    assert_eq!(receipt["id"], "new-send");
    lookup.assert_async().await;
    next.assert_async().await;
    send.assert_async().await;
}

#[tokio::test]
async fn two_desktop_readers_share_delivery_and_leaving_one_preserves_the_other() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = Server::new_async().await;
    let (mut desktop, wire, _) = launch(directory.path(), &server).await;
    desktop.sign_in_as("42").await;
    let creates = subscriptions(&mut server, "42", "both-rooms", "", 10).await;
    let mut deletes = Vec::new();
    for topic in [
        "message",
        "notification",
        "message_delete",
        "clear_user_messages",
        "clear",
    ] {
        let path = format!("/helix/eventsub/subscriptions?id=19-channel.chat.{topic}");
        deletes.push(
            server
                .mock("DELETE", path.as_str())
                .with_status(204)
                .create_async()
                .await,
        );
    }
    let sender = server
        .mock("POST", "/helix/chat/messages")
        .match_body(Matcher::Json(
            json!({"sender_id":"42","broadcaster_id":"72","message":"hello fern"}),
        ))
        .with_body(r#"{"data":[{"is_sent":true,"message_id":"fern-send"}]}"#)
        .create_async()
        .await;
    let pond = open(&mut desktop, &mut server, "pond", "19", "first-pond").await;
    open(&mut desktop, &mut server, "fern", "72", "fern").await;

    let mut socket = welcome(&wire, "both-rooms").await;
    both_joined(&mut desktop).await;
    creates.assert_async().await;
    creates.remove_async().await;

    for (login, id) in [("fern", "72"), ("pond", "19")] {
        post(
            &mut socket,
            id,
            &format!("{id}-channel.chat.message"),
            login,
        )
        .await;
        let update = desktop.next_update().await;
        assert_eq!(update["channel"], login);
        assert_eq!(update["update"]["text"], login);
    }
    for (login, id, topic, event, expected) in [
        (
            "pond",
            "19",
            "channel.chat.message_delete",
            json!({"message_id":"19-pond"}),
            json!({"kind":"delete","id":"19-pond"}),
        ),
        (
            "fern",
            "72",
            "channel.chat.clear_user_messages",
            json!({"target_user_id":"11"}),
            json!({"kind":"clear-sender","senderId":"11","timestamp":"2026-11-28T18:30:00Z"}),
        ),
        (
            "pond",
            "19",
            "channel.chat.clear",
            json!({}),
            json!({"kind":"clear","timestamp":"2026-11-28T18:30:00Z"}),
        ),
    ] {
        let delivery = format!("moderation-{topic}");
        let subscription = format!("{id}-{topic}");
        notification(
            &mut socket,
            id,
            &subscription,
            topic,
            &delivery,
            event.clone(),
        )
        .await;
        let mut expected = expected;
        expected["eventId"] = json!(delivery);
        assert_eq!(
            desktop.next_update().await,
            json!({"channel":login,"update":expected})
        );
        notification(&mut socket, id, &subscription, topic, &delivery, event).await;
    }
    assert_eq!(
        desktop.invoke(
            "leave_channel",
            json!({
                "id":"19","membershipId":pond
            })
        ),
        true
    );
    let rejoined = subscriptions(&mut server, "42", "both-rooms", "new-", 5).await;
    let new_pond = open(&mut desktop, &mut server, "pond", "19", "second-pond").await;
    assert_ne!(new_pond, pond);
    assert_eq!(
        desktop.next_update().await,
        json!({"channel":"pond","update":{"kind":"joined"}})
    );
    rejoined.assert_async().await;

    // Same channel and viewer, but the first subscription belongs to the retired membership.
    post(&mut socket, "19", "19-channel.chat.message", "retired").await;
    post(&mut socket, "19", "new-19-channel.chat.message", "new chat").await;
    let new_message = desktop.next_update().await;
    assert_eq!(new_message["channel"], "pond");
    assert_eq!(new_message["update"]["text"], "new chat");
    post(&mut socket, "19", "new-19-channel.chat.message", "new chat").await;
    post(
        &mut socket,
        "72",
        "72-channel.chat.message",
        "still reading",
    )
    .await;
    let remaining = desktop.next_update().await;
    assert_eq!(remaining["channel"], "fern");
    assert_eq!(remaining["update"]["text"], "still reading");
    assert_eq!(
        desktop.invoke(
            "send_chat_message",
            json!({"selection":"fern","text":"hello fern"})
        )["id"],
        "fern-send"
    );
    sender.assert_async().await;
    for removal in deletes {
        received(&removal).await;
    }
}

#[tokio::test]
async fn two_joined_rooms_transfer_together_and_resubscribe_after_a_disconnect() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = Server::new_async().await;
    let (mut desktop, wire, url) = launch(directory.path(), &server).await;
    desktop.sign_in_as("42").await;
    let first = subscriptions(&mut server, "42", "first", "", 10).await;
    let pond = open(&mut desktop, &mut server, "pond", "19", "pond").await;
    open(&mut desktop, &mut server, "fern", "72", "fern").await;
    let mut original = welcome(&wire, "first").await;
    both_joined(&mut desktop).await;
    first.assert_async().await;

    let transfer = subscriptions(&mut server, "42", "transfer", "", 0).await;
    let reconnect = json!({
        "metadata":{"message_id":"handoff","message_type":"session_reconnect","message_timestamp":"2026-11-28T18:30:00Z"},
        "payload":{"session":{"reconnect_url":url.join("transfer").unwrap().as_str()}}
    });
    original
        .send(Message::text(reconnect.to_string()))
        .await
        .unwrap();
    let mut transferred = welcome(&wire, "transfer").await;
    drop(original);
    for (login, id) in [("pond", "19"), ("fern", "72")] {
        post(
            &mut transferred,
            id,
            &format!("{id}-channel.chat.message"),
            "on transfer",
        )
        .await;
        let update = desktop.next_update().await;
        assert_eq!(update["channel"], login);
        assert_eq!(update["update"]["text"], "on transfer");
    }
    transfer.assert_async().await;

    let restored = subscriptions(&mut server, "42", "fresh", "fresh-", 10).await;
    drop(transferred);
    let mut fresh = welcome(&wire, "fresh").await;
    received(&restored).await;
    for (login, id) in [("fern", "72"), ("pond", "19")] {
        post(
            &mut fresh,
            id,
            &format!("fresh-{id}-channel.chat.message"),
            "after reconnect",
        )
        .await;
        let update = desktop.next_update().await;
        assert_eq!(update["channel"], login);
        assert_eq!(update["update"]["text"], "after reconnect");
    }

    drop(fresh);
    let mut opening = accept(&wire).await;
    desktop.invoke("leave_channel", json!({"id":"19", "membershipId":pond}));
    let remaining = subscriptions(&mut server, "42", "after-leave", "after-leave-", 5).await;
    send_welcome(&mut opening, "after-leave").await;
    received(&remaining).await;
    post(
        &mut opening,
        "72",
        "after-leave-72-channel.chat.message",
        "after Leave",
    )
    .await;
    assert_eq!(desktop.next_update().await["update"]["text"], "after Leave");
    remaining.assert_async().await;
}

#[tokio::test]
async fn resolving_a_denied_membership_again_preserves_its_restriction_and_neighbor() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = Server::new_async().await;
    let (mut desktop, wire, _) = launch(directory.path(), &server).await;
    desktop.sign_in_as("42").await;
    let denied = server
        .mock("POST", "/helix/eventsub/subscriptions")
        .match_body(Matcher::PartialJson(
            json!({"condition":{"broadcaster_user_id":"19"}}),
        ))
        .with_status(403)
        .expect(1)
        .create_async()
        .await;
    let neighbor = subscriptions(&mut server, "42", "both", "", 5).await;
    let first = open(&mut desktop, &mut server, "pond", "19", "original").await;
    open(&mut desktop, &mut server, "fern", "72", "neighbor").await;
    let mut socket = welcome(&wire, "both").await;
    for (channel, status) in [("pond", "inaccessible"), ("fern", "joined")] {
        let update = desktop.next_update().await;
        assert_eq!(update["channel"], channel);
        assert_eq!(update["update"]["kind"], status);
    }
    neighbor.assert_async().await;
    desktop.invoke("close_channel", json!({"selection":"original"}));
    let reopened = open(&mut desktop, &mut server, "renamed_pond", "19", "lookup").await;
    assert_eq!(first, reopened);
    assert_eq!(
        desktop.next_update().await["update"]["kind"],
        "inaccessible"
    );
    denied.assert_async().await;
    post(
        &mut socket,
        "72",
        "72-channel.chat.message",
        "still reading",
    )
    .await;
    assert_eq!(
        desktop.next_update().await["update"]["text"],
        "still reading"
    );

    denied.remove_async().await;
    assert_eq!(
        desktop.invoke("leave_channel", json!({"id":"19","membershipId":first})),
        true
    );
    let restored = subscriptions(&mut server, "42", "both", "new-", 5).await;
    let next = open(&mut desktop, &mut server, "renamed_pond", "19", "rejoined").await;
    assert_ne!(first, next);
    assert_eq!(desktop.next_update().await["update"]["kind"], "joined");
    restored.assert_async().await;
}

#[tokio::test]
async fn revoking_the_viewer_grant_stops_both_rooms_and_preserves_the_workspace() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = Server::new_async().await;
    let (mut desktop, wire, _) = launch(directory.path(), &server).await;
    desktop.sign_in_as("42").await;
    let creates = subscriptions(&mut server, "42", "original", "", 10).await;
    let sends = server
        .mock("POST", "/helix/chat/messages")
        .expect(0)
        .create_async()
        .await;
    open(&mut desktop, &mut server, "pond", "19", "pond").await;
    open(&mut desktop, &mut server, "fern", "72", "fern").await;
    let mut socket = welcome(&wire, "original").await;
    both_joined(&mut desktop).await;
    creates.assert_async().await;
    let joined = desktop.invoke("list_joined_channels", json!({}));
    let revoked = json!({
        "metadata":{"message_id":"revoked","message_type":"revocation","message_timestamp":"2026-11-28T18:30:00Z"},
        "payload":{"subscription":{"id":"19-channel.chat.message","type":"channel.chat.message",
            "condition":{"broadcaster_user_id":"19","user_id":"42"},"status":"authorization_revoked"}}
    });
    socket
        .send(Message::text(revoked.to_string()))
        .await
        .unwrap();
    let accounts = desktop.app.state::<Arc<Accounts>>();
    let mut status = accounts.remembered.observe();
    tokio::time::timeout(
        Duration::from_secs(3),
        status.wait_for(|state| matches!(state, AccountStatus::ReauthorizationRequired)),
    )
    .await
    .unwrap()
    .unwrap();
    for selection in ["pond", "fern"] {
        let result = desktop.try_invoke(
            "send_chat_message",
            json!({"selection":selection,"text":"after revocation"}),
        );
        assert!(result.is_err() || result.unwrap()["kind"] == "rejected");
    }
    assert_eq!(desktop.invoke("list_joined_channels", json!({})), joined);
    sends.assert_async().await;
}
