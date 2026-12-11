use super::*;
use futures_util::{SinkExt, StreamExt};
use mockito::Matcher;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{WebSocketStream, accept_async, tungstenite::Message};

mod actions;
mod emote_usage;
mod emotes;
mod replies;

pub(super) async fn text(socket: &mut WebSocketStream<TcpStream>) -> String {
    tokio::time::timeout(Duration::from_secs(5), socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap()
        .into_text()
        .unwrap()
        .to_string()
}

async fn accept(wire: &TcpListener) -> WebSocketStream<TcpStream> {
    let (stream, _) = tokio::time::timeout(Duration::from_secs(5), wire.accept())
        .await
        .unwrap()
        .unwrap();
    let mut socket = accept_async(stream).await.unwrap();
    assert!(text(&mut socket).await.contains("twitch.tv/tags"));
    assert_eq!(text(&mut socket).await, "PASS SCHMOOPIIE");
    assert!(text(&mut socket).await.starts_with("NICK justinfan"));
    socket
        .send(Message::text(":tmi.twitch.tv 001 guest :Welcome\r\n"))
        .await
        .unwrap();
    socket
}

async fn join_rooms(socket: &mut WebSocketStream<TcpStream>, rooms: &[(&str, &str)]) {
    let mut remaining: std::collections::BTreeMap<_, _> = rooms.iter().copied().collect();
    while !remaining.is_empty() {
        let join = text(socket).await;
        let login = join.strip_prefix("JOIN #").expect("one JOIN per room");
        let id = remaining
            .remove(login)
            .expect("only requested rooms are joined");
        socket
            .send(Message::text(format!(
                "@room-id={id} :tmi.twitch.tv ROOMSTATE #{login}\r\n"
            )))
            .await
            .unwrap();
    }
}

async fn welcome(wire: &TcpListener, rooms: &[(&str, &str)]) -> WebSocketStream<TcpStream> {
    let mut socket = accept(wire).await;
    join_rooms(&mut socket, rooms).await;
    socket
}

async fn launch(directory: &Path, server: &Server) -> (Desktop, TcpListener, Url) {
    let wire = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", wire.local_addr().unwrap())
        .parse()
        .unwrap();
    (
        Desktop::launch_at(
            directory,
            server,
            &"ws://127.0.0.1:9".parse().unwrap(),
            &url,
        ),
        wire,
        url,
    )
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

async fn open(
    desktop: &mut Desktop,
    server: &mut Server,
    login: &str,
    id: &str,
    selection: &str,
) -> String {
    let lookup = server
        .mock("GET", format!("/helix/users?login={login}").as_str())
        .with_body(json!({"data":[{"id":id,"login":login,"display_name":login}]}).to_string())
        .create_async()
        .await;
    desktop.invoke("open_channel", json!({
        "selection":selection, "login":login, "viewerId":"42",
        "generation":desktop.app.state::<Arc<Accounts>>().remembered.generation(), "onUpdate":"__CHANNEL__:2"
    }));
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

async fn post(socket: &mut WebSocketStream<TcpStream>, broadcaster: &str, message: &str) {
    let login = if broadcaster == "19" { "pond" } else { "fern" };
    let id = format!("{broadcaster}-{}", message.replace(' ', "_"));
    socket.send(Message::text(format!(
        "@id={id};room-id={broadcaster};user-id=11;display-name=Fern;tmi-sent-ts=1795890600000 :fern!f@f PRIVMSG #{login} :{message}\r\n"
    ))).await.unwrap();
}

#[tokio::test]
async fn switching_viewers_sends_only_with_the_new_viewers_grant() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = Server::new_async().await;
    let (mut desktop, wire, _) = launch(directory.path(), &server).await;
    desktop.sign_in_as("42").await;
    let membership = open(&mut desktop, &mut server, "pond", "19", "old").await;
    let _first = welcome(&wire, &[("pond", "19")]).await;
    assert_eq!(desktop.next_update().await["update"]["kind"], "joined");
    desktop.invoke("close_channel", json!({"selection":"old"}));
    desktop.invoke("remove_account", json!({"viewerId":"42"}));
    let mut replacement = viewer_session("83");
    replacement.tokens.access_token = "next-viewer-access".into();
    let accounts = desktop.app.state::<Arc<Accounts>>().inner().clone();
    accounts.remembered.remember(replacement).await.unwrap();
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
            "selection":"new","login":"pond","broadcasterId":"19","membershipId":membership,
            "viewerId":"83","generation":accounts.remembered.generation(),"onUpdate":"__CHANNEL__:3"
        }),
    );
    assert_eq!(
        desktop.next_update().await["update"]["channel"]["membershipId"],
        membership
    );
    let _next = welcome(&wire, &[("pond", "19")]).await;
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
    send.assert_async().await;
}

#[tokio::test]
async fn multiple_native_readers_share_one_public_socket_and_leave_independently() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = Server::new_async().await;
    let (mut desktop, wire, _) = launch(directory.path(), &server).await;
    desktop.sign_in_as("42").await;
    let creates = server
        .mock("POST", "/helix/eventsub/subscriptions")
        .expect(0)
        .create_async()
        .await;
    let pond = open(&mut desktop, &mut server, "pond", "19", "pond").await;
    open(&mut desktop, &mut server, "fern", "72", "fern").await;
    let mut socket = welcome(&wire, &[("pond", "19"), ("fern", "72")]).await;
    both_joined(&mut desktop).await;
    for (login, id) in [("pond", "19"), ("fern", "72")] {
        post(&mut socket, id, login).await;
        let update = desktop.next_update().await;
        assert_eq!(update["channel"], login);
        assert_eq!(update["update"]["text"], login);
    }
    assert!(
        tokio::time::timeout(Duration::from_millis(100), wire.accept())
            .await
            .is_err()
    );
    desktop.invoke("leave_channel", json!({"id":"19","membershipId":pond}));
    assert_eq!(text(&mut socket).await, "PART #pond");
    post(&mut socket, "72", "neighbor keeps reading").await;
    assert_eq!(
        desktop.next_update().await["update"]["text"],
        "neighbor keeps reading"
    );
    let new_pond = open(&mut desktop, &mut server, "pond", "19", "next-pond").await;
    assert_ne!(pond, new_pond);
    join_rooms(&mut socket, &[("pond", "19")]).await;
    assert_eq!(desktop.next_update().await["update"]["kind"], "joined");
    post(&mut socket, "19", "new membership").await;
    assert_eq!(
        desktop.next_update().await["update"]["text"],
        "new membership"
    );
    creates.assert_async().await;
}

#[tokio::test]
async fn native_public_message_bursts_create_only_stream_subscriptions_on_a_live_event_socket() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = Server::new_async().await;
    let public = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let events = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let public_url = format!("ws://{}", public.local_addr().unwrap())
        .parse()
        .unwrap();
    let events_url = format!("ws://{}", events.local_addr().unwrap())
        .parse()
        .unwrap();
    let mut desktop = Desktop::launch_at(directory.path(), &server, &events_url, &public_url);
    desktop.sign_in_as("42").await;
    let creates = server.mock("POST", "/helix/eventsub/subscriptions")
        .match_body(Matcher::PartialJson(json!({"type":"stream.online"})))
        .with_status(202).with_body_from_request(|request| {
            let body: Value = serde_json::from_slice(request.body().unwrap()).unwrap();
            json!({"data":[{"id":format!("stream-{}",body["condition"]["broadcaster_user_id"].as_str().unwrap()),"status":"enabled"}]}).to_string().into_bytes()
        }).expect(2).create_async().await;
    let forbidden = server
        .mock("POST", "/helix/eventsub/subscriptions")
        .match_body(Matcher::Regex(r#""type":"channel\.chat\."#.into()))
        .expect(0)
        .create_async()
        .await;
    open(&mut desktop, &mut server, "pond", "19", "pond").await;
    open(&mut desktop, &mut server, "fern", "72", "fern").await;
    let (stream, _) = tokio::time::timeout(Duration::from_secs(5), events.accept())
        .await
        .unwrap()
        .unwrap();
    let mut event_socket = accept_async(stream).await.unwrap();
    event_socket.send(Message::text(json!({
        "metadata":{"message_id":"welcome","message_type":"session_welcome","message_timestamp":"2026-12-11T12:00:00Z"},
        "payload":{"session":{"id":"live-events","keepalive_timeout_seconds":30}}
    }).to_string())).await.unwrap();
    for _ in 0..2 {
        assert_eq!(
            desktop.next_update().await["update"],
            json!({"kind":"stream-watch","active":true})
        );
    }
    let mut socket = welcome(&public, &[("pond", "19"), ("fern", "72")]).await;
    both_joined(&mut desktop).await;
    for index in 0..20 {
        for id in ["19", "72"] {
            post(&mut socket, id, &format!("burst-{index}")).await;
            assert_eq!(
                desktop.next_update().await["update"]["text"],
                format!("burst-{index}")
            );
        }
    }
    creates.assert_async().await;
    forbidden.assert_async().await;
    assert!(
        tokio::time::timeout(Duration::from_millis(100), events.accept())
            .await
            .is_err()
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(100), public.accept())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn multiple_public_rooms_restore_on_one_socket_and_leave_cancels_a_queued_join() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = Server::new_async().await;
    let (mut desktop, wire, _) = launch(directory.path(), &server).await;
    desktop.sign_in_as("42").await;
    let pond = open(&mut desktop, &mut server, "pond", "19", "pond").await;
    open(&mut desktop, &mut server, "fern", "72", "fern").await;
    let mut original = welcome(&wire, &[("pond", "19"), ("fern", "72")]).await;
    both_joined(&mut desktop).await;
    original.close(None).await.unwrap();
    let mut restored = welcome(&wire, &[("pond", "19"), ("fern", "72")]).await;
    both_joined(&mut desktop).await;
    restored.close(None).await.unwrap();
    let mut pending = accept(&wire).await;
    desktop.invoke("leave_channel", json!({"id":"19","membershipId":pond}));
    join_rooms(&mut pending, &[("fern", "72")]).await;
    assert_eq!(desktop.next_update().await["channel"], "fern");
    post(&mut pending, "72", "after reconnect").await;
    assert_eq!(
        desktop.next_update().await["update"]["text"],
        "after reconnect"
    );
}

#[tokio::test]
async fn a_selected_viewer_ban_restricts_sending_and_preserves_public_reading_and_neighbors() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = Server::new_async().await;
    let (mut desktop, wire, _) = launch(directory.path(), &server).await;
    desktop.sign_in_as("42").await;
    open(&mut desktop, &mut server, "pond", "19", "pond").await;
    open(&mut desktop, &mut server, "fern", "72", "fern").await;
    let mut socket = welcome(&wire, &[("pond", "19"), ("fern", "72")]).await;
    both_joined(&mut desktop).await;
    socket.send(Message::text("@room-id=19;target-user-id=42;tmi-sent-ts=1795890600000 :tmi.twitch.tv CLEARCHAT #pond :river\r\n")).await.unwrap();
    assert_eq!(desktop.next_update().await["update"]["kind"], "banned");
    assert_eq!(desktop.next_update().await["update"]["kind"], "read-only");
    assert_eq!(
        desktop.next_update().await["update"]["kind"],
        "clear-sender"
    );
    assert_eq!(
        desktop.invoke(
            "send_chat_message",
            json!({"selection":"pond","text":"blocked"})
        )["kind"],
        "rejected"
    );
    for id in ["19", "72"] {
        post(&mut socket, id, "still reading").await;
        assert_eq!(
            desktop.next_update().await["update"]["text"],
            "still reading"
        );
    }
    desktop.invoke("close_channel", json!({"selection":"pond"}));
    assert_eq!(text(&mut socket).await, "PART #pond");
    open(&mut desktop, &mut server, "pond", "19", "reopened").await;
    join_rooms(&mut socket, &[("pond", "19")]).await;
    assert_eq!(desktop.next_update().await["update"]["kind"], "read-only");
    let no_send = server
        .mock("POST", "/helix/chat/messages")
        .expect(0)
        .create_async()
        .await;
    desktop.invoke("retry_chat_sending", json!({"selection":"reopened"}));
    assert_eq!(
        desktop.next_update().await["update"]["kind"],
        "sending-ready"
    );
    assert!(
        desktop
            .try_invoke("retry_chat_sending", json!({"selection":"pond"}))
            .is_err()
    );
    no_send.assert_async().await;
}

#[tokio::test]
async fn changing_the_viewer_retires_both_public_readers_and_preserves_the_workspace() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = Server::new_async().await;
    let (mut desktop, wire, _) = launch(directory.path(), &server).await;
    desktop.sign_in_as("42").await;
    open(&mut desktop, &mut server, "pond", "19", "pond").await;
    open(&mut desktop, &mut server, "fern", "72", "fern").await;
    let _socket = welcome(&wire, &[("pond", "19"), ("fern", "72")]).await;
    both_joined(&mut desktop).await;
    let saved = desktop.invoke("list_joined_channels", json!({}));
    desktop.invoke("remove_account", json!({"viewerId":"42"}));
    for selection in ["pond", "fern"] {
        let receipt = desktop.try_invoke(
            "send_chat_message",
            json!({"selection":selection,"text":"stale"}),
        );
        assert!(receipt.is_err() || receipt.unwrap()["kind"] == "rejected");
    }
    assert_eq!(desktop.invoke("list_joined_channels", json!({})), saved);
}
