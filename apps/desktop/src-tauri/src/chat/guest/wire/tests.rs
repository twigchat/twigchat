use super::*;
use futures_util::{FutureExt, SinkExt, StreamExt};
use std::sync::Arc;
use std::time::Duration;
use tokio::{
    net::{TcpListener, TcpStream},
    time::timeout,
};
use tokio_tungstenite::{WebSocketStream, accept_async, tungstenite::Message};

const WAIT: Duration = Duration::from_secs(3);

async fn read_text(socket: &mut WebSocketStream<TcpStream>) -> String {
    timeout(WAIT, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap()
        .into_text()
        .unwrap()
        .to_string()
}

async fn connected_guest(listener: &TcpListener) -> WebSocketStream<TcpStream> {
    let (tcp, _) = timeout(WAIT, listener.accept()).await.unwrap().unwrap();
    let mut socket = accept_async(tcp).await.unwrap();
    assert!(read_text(&mut socket).await.contains("twitch.tv/tags"));
    assert_eq!(read_text(&mut socket).await, "PASS SCHMOOPIIE");
    let nick = read_text(&mut socket).await;
    assert!(nick.starts_with("NICK justinfan"));
    socket
}

async fn registered_guest(listener: TcpListener, login: &str) -> WebSocketStream<TcpStream> {
    let mut socket = connected_guest(&listener).await;
    socket
        .send(Message::text(":tmi.twitch.tv 001 guest :Welcome\r\n"))
        .await
        .unwrap();
    assert_eq!(read_text(&mut socket).await, format!("JOIN #{login}"));
    socket
}

#[tokio::test]
async fn a_quiet_room_is_verified_only_by_its_own_roomstate() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("ws://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let mut socket = registered_guest(listener, "pond").await;
        socket.send(Message::text(concat!(
            "@room-id=55 :tmi.twitch.tv ROOMSTATE #elsewhere\r\n",
            "PING :tmi.twitch.tv\r\n",
            "@id=early;room-id=42;user-id=6;tmi-sent-ts=1000 :fern!f@f PRIVMSG #pond :early\r\n",
            "@room-id=42 :tmi.twitch.tv ROOMSTATE #pond\r\n"
        ))).await.unwrap();
        assert_eq!(read_text(&mut socket).await, "PONG :tmi.twitch.tv");
    });

    let mut verified = None;
    let _ = GuestIrc::new(&endpoint)
        .listen(
            "pond",
            false,
            |id| {
                verified = Some(id);
                std::future::ready(true)
            },
            |_| panic!("traffic before identity verification"),
        )
        .await;
    server.await.unwrap();
    assert_eq!(verified.as_deref(), Some("42"));
}

#[tokio::test]
async fn verified_room_maps_chat_and_moderation_to_the_shared_timeline() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("ws://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let mut socket = registered_guest(listener, "pond").await;
        socket.send(Message::text(concat!(
            "@room-id=42 :tmi.twitch.tv ROOMSTATE #pond\r\n",
            "@id=foreign;room-id=99;user-id=6;tmi-sent-ts=1000 :fern!f@f PRIVMSG #pond :wrong id\r\n",
            "@target-msg-id=m1 :tmi.twitch.tv CLEARMSG #elsewhere :wrong channel\r\n",
            "@id=m1;room-id=42;user-id=6;badge-info=subscriber/24;badges=moderator/1,broken,subscriber/12;color=#9aBD12;first-msg=1;display-name=River\\sFern;tmi-sent-ts=1234;reply-parent-msg-id=question;reply-thread-parent-msg-id=root;reply-parent-user-id=42;reply-parent-display-name=Pond;reply-parent-msg-body=Hello\\sFern :fern!f@f PRIVMSG #pond : hi: pond! \r\n",
            "@room-id=;target-msg-id=m1 :tmi.twitch.tv CLEARMSG #pond : hi: pond! \r\n",
            "@room-id=42;tmi-sent-ts=2000 :tmi.twitch.tv CLEARCHAT #pond :unknown\r\n",
                "@room-id=42;tmi-sent-ts=2000 :tmi.twitch.tv CLEARCHAT #pond unknown\r\n",
            "@room-id=42;target-user-id=6;tmi-sent-ts=2000 :tmi.twitch.tv CLEARCHAT #pond :fern\r\n",
            "@room-id=42;tmi-sent-ts=3000 :tmi.twitch.tv CLEARCHAT #pond\r\n"
        ))).await.unwrap();
    });
    let mut events = Vec::new();
    let _ = GuestIrc::new(&endpoint)
        .listen(
            "pond",
            false,
            |id| std::future::ready(id == "42"),
            |event| {
                events.push(event);
                true
            },
        )
        .await;
    server.await.unwrap();
    assert_eq!(events.len(), 4);
    assert_eq!(
        events[0],
        ChatUpdate::Message {
            id: "m1".into(),
            sender_id: "6".into(),
            sender_name: "River Fern".into(),
            sender_login: Some("fern".into()),
            mentioned_user_ids: Vec::new(),
            badges: vec!["moderator/1".into(), "subscriber/12".into()],
            sender_color: Some("#9aBD12".into()),
            action: false,
            highlight: Some(crate::chat::MessageHighlight::FirstMessage),
            text: " hi: pond! ".into(),
            notice: None,
            notice_chatters: Vec::new(),
            reply_parent: Some(crate::chat::ReplyParent {
                thread_id: Some("root".into()),
                id: "question".into(),
                sender_id: Some("42".into()),
                sender_name: "Pond".into(),
                text: "Hello Fern".into(),
            }),
            fragments: Some(vec![crate::chat::fragments::MessageFragment::Text {
                text: " hi: pond! ".into(),
            }]),
            timestamp: "1970-01-01T00:00:01.234Z".into(),
        }
    );
    assert!(matches!(&events[1], ChatUpdate::Delete { id, .. } if id == "m1"));
    assert!(
        matches!(&events[2], ChatUpdate::ClearSender { sender_id, timestamp, .. }
        if sender_id == "6" && timestamp == "1970-01-01T00:00:02.000Z")
    );
    assert!(matches!(&events[3], ChatUpdate::Clear { timestamp, .. }
        if timestamp == "1970-01-01T00:00:03.000Z"));
}

#[test]
fn guest_highlights_use_only_twitch_markers_and_prefer_a_redeemed_highlight() {
    for (tags, highlight) in [
        ("first-msg=1", Some("first-message")),
        (
            "first-msg=1;msg-id=highlighted-message",
            Some("channel-points"),
        ),
        ("msg-id=highlighted-message", Some("channel-points")),
        ("first-msg=0;msg-id=other", None),
    ] {
        let raw = format!(
            "@id=m;user-id=6;tmi-sent-ts=1234;color=#abc;{tags} :fern!f@f PRIVMSG #pond :hello"
        );
        let update = Line::parse(&raw).unwrap().chat_update("42").unwrap();
        let value = serde_json::to_value(update).unwrap();
        assert_eq!(value["highlight"].as_str(), highlight);
        assert!(value.get("senderColor").is_none());
        assert_eq!(value["text"], "hello");
    }
}

#[tokio::test]
async fn missing_or_invalid_identity_and_room_denial_stop_verification() {
    for (line, reason) in [
        (":tmi.twitch.tv ROOMSTATE #pond", ReadError::Unverified),
        (
            "@room-id=not-a-number :tmi.twitch.tv ROOMSTATE #pond",
            ReadError::Unverified,
        ),
        (
            "@msg-id=no_permission :tmi.twitch.tv NOTICE #pond :Denied",
            ReadError::Denied,
        ),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("ws://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let mut socket = registered_guest(listener, "pond").await;
            socket
                .send(Message::text(format!(
                    "{line}\r\n@room-id=42 :tmi.twitch.tv ROOMSTATE #pond"
                )))
                .await
                .unwrap();
        });

        let result = GuestIrc::new(&endpoint)
            .listen(
                "pond",
                false,
                |_| async { panic!("unverified room") },
                |_| panic!("unverified traffic"),
            )
            .await;
        server.await.unwrap();
        assert_eq!(result, Err(reason));
    }
}

#[tokio::test]
async fn a_timeout_distinguishes_a_silent_connection_from_an_unverified_join() {
    for (welcomed, reason) in [
        (false, ReadError::Disconnected),
        (true, ReadError::Unverified),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("ws://{}", listener.local_addr().unwrap());
        let reader = tokio::spawn(async move {
            GuestIrc::new(&endpoint)
                .listen(
                    "pond",
                    false,
                    |_| async { panic!("unverified room") },
                    |_| panic!("unverified traffic"),
                )
                .await
        });
        let _silent_peer = if welcomed {
            registered_guest(listener, "pond").await
        } else {
            connected_guest(&listener).await
        };
        tokio::time::pause();
        tokio::time::advance(Duration::from_secs(16)).await;
        assert_eq!(reader.await.unwrap(), Err(reason));
        tokio::time::resume();
    }
}

#[tokio::test(start_paused = true)]
async fn guest_restores_space_connections_and_joins_without_delaying_a_new_room() {
    // Keep the clock stationary while the loopback peer exchanges real frames.
    let (_clock_guard, wait) = std::sync::mpsc::channel::<()>();
    tokio::task::spawn_blocking(move || wait.recv_timeout(Duration::from_secs(6)));
    let peer = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let irc = Arc::new(GuestIrc::new(&format!(
        "ws://{}",
        peer.local_addr().unwrap()
    )));
    let start = |login: &'static str, restoring| {
        let irc = irc.clone();
        tokio::spawn(async move {
            irc.listen(login, restoring, |_| async { true }, |_| true)
                .await
        })
    };

    let pond = start("pond", true);
    let mut first = connected_guest(&peer).await;
    let fern = start("fern", true);
    let cancelled = start("left", true);
    let new_room = start("new", false);
    let mut immediate = connected_guest(&peer).await;
    immediate
        .send(Message::text(":tmi.twitch.tv 001 guest :Welcome"))
        .await
        .unwrap();
    assert_eq!(read_text(&mut immediate).await, "JOIN #new");
    cancelled.abort();
    cancelled.await.unwrap_err();
    assert!(peer.accept().now_or_never().is_none());

    tokio::time::advance(Duration::from_millis(500)).await;
    let mut second = connected_guest(&peer).await;
    // The two welcomed sockets can be ready together even with spaced connects.
    first
        .send(Message::text(":tmi.twitch.tv 001 guest :Welcome"))
        .await
        .unwrap();
    assert_eq!(read_text(&mut first).await, "JOIN #pond");
    second
        .send(Message::text(":tmi.twitch.tv 001 guest :Welcome"))
        .await
        .unwrap();
    first.send(Message::text("PING :first")).await.unwrap();
    assert_eq!(read_text(&mut first).await, "PONG :first");
    assert!(second.next().now_or_never().is_none());

    tokio::time::advance(Duration::from_millis(500)).await;
    assert_eq!(read_text(&mut second).await, "JOIN #fern");
    assert!(peer.accept().now_or_never().is_none());
    for reader in [pond, fern, new_room] {
        reader.abort();
    }
}

#[tokio::test]
#[ignore = "checks guest room identity against the public Twitch IRC service"]
async fn twitch_identifies_ol_web_without_viewer_credentials() {
    let mut room = None;
    let _ = GuestIrc::new(TWITCH_IRC)
        .listen(
            "ol_web",
            false,
            |id| {
                room = Some(id);
                std::future::ready(false)
            },
            |_| panic!("identity check should stop before reading chat"),
        )
        .await;
    let room = room.expect("Twitch should identify the selected public channel");
    assert!(!room.is_empty() && room.bytes().all(|byte| byte.is_ascii_digit()));
}
