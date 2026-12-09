use super::*;
use crate::{
    chat::commands_test::invoke_window,
    kick::{KickAccounts, channels::KickChannels, webhook::KickWebhook},
    workspace::Workspace,
};
use futures_util::{SinkExt, StreamExt};
use mockito::{Matcher, Server};
use serde_json::Value;
use std::sync::Arc;
use tauri::{
    WebviewWindowBuilder,
    ipc::InvokeResponseBody,
    test::{mock_builder, mock_context, noop_assets},
};
use tokio::{net::TcpListener, sync::mpsc};
use tokio_tungstenite::{accept_async, tungstenite::Message};

fn endpoints(base: &str) -> Endpoints {
    Endpoints {
        channels: format!("{base}/directory/").parse().unwrap(),
        realtime: format!("{base}/realtime/").parse().unwrap(),
        loopback: true,
    }
}

#[test]
fn bundle_only_accepts_secure_kick_endpoints() {
    let base = "https://kick.com/channels/";
    let endpoints = Endpoints::parse(base, "https://web.kick.com/realtime/").unwrap();
    assert!(endpoints.socket_allowed(&"wss://chat.kick.com/connection/websocket".parse().unwrap()));
    for invalid in [
        "http://kick.com/",
        "https://user@kick.com/",
        "https://kick.com:777/",
        "https://notkick.com/",
        "https://kick.com.test/",
        "https://kick.com/channels",
        "https://kick.com/?key=secret",
        "https://kick.com/#fragment",
    ] {
        assert!(Endpoints::parse(invalid, base).is_none());
        assert!(Endpoints::parse(base, invalid).is_none());
    }
    for invalid in [
        "wss://example.org/",
        "ws://localhost/",
        "wss://kick.com/?secret=1",
    ] {
        assert!(!endpoints.socket_allowed(&invalid.parse().unwrap()));
    }
}

fn publication(topic: &str, id: &str, thread: Option<&str>) -> String {
    let message = json!({
        "id":id, "chatroom_id":33, "sender":{"id":12,"username":"Pond_Friend","slug":"pond-friend",
            "identity":{"color":"#12AB34","badges":[{"type":"moderator"}]}},
        "created_at":"2026-03-10T12:00:00Z", "content":"é [emote:42:Wave] Okayeg",
        "type":"reply","thread_parent_id":thread,"metadata":json!({"original_message":{"id":"direct-parent","content":"earlier"},"original_sender":{"id":42,"username":"Viewer"}}).to_string()
    });
    json!({"push":{"channel":topic,"pub":{"tags":{"event":r"App\Events\ChatMessageEvent"},
        "data":{"data":message.to_string()}}}})
    .to_string()
}

#[tokio::test]
async fn refused_and_unrecognized_connections_stop_before_requesting_a_token() {
    let mut server = Server::new_async().await;
    let feed = DirectFeed::new(endpoints(&server.url())).unwrap();
    let token = server
        .mock("POST", "/realtime/auth/connection")
        .expect(0)
        .create_async()
        .await;
    let refused = server
        .mock("POST", "/realtime/channels/1/chat/connection")
        .with_status(403)
        .expect(1)
        .create_async()
        .await;
    let unknown = server.mock("POST", "/realtime/channels/2/chat/connection")
        .with_body(r#"{"data":{"connections":[{"provider":"centrifugo","credentials":{"url":"wss://another-host.test/"}}]}}"#)
        .expect(1).create_async().await;
    let limited = server
        .mock("GET", "/directory/limited")
        .with_status(429)
        .with_header("retry-after", "30")
        .expect(1)
        .create_async()
        .await;
    let later = server
        .mock("GET", "/directory/later")
        .expect(0)
        .create_async()
        .await;
    assert!(matches!(
        feed.ticket(Room {
            channel: 1,
            chatroom: 11
        })
        .await,
        Err(Failure::Denied)
    ));
    assert!(!Failure::Denied.retryable());
    assert!(matches!(
        feed.ticket(Room {
            channel: 2,
            chatroom: 22
        })
        .await,
        Err(Failure::Unsupported)
    ));
    assert!(!Failure::Unsupported.retryable());
    assert!(matches!(
        feed.lookup("limited").await,
        Err(Failure::Limited)
    ));
    assert!(matches!(feed.lookup("later").await, Err(Failure::Limited)));
    for mock in [token, refused, unknown, limited, later] {
        mock.assert_async().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn desktop_guest_search_join_streams_reconnect_and_leave() {
    let mut server = Server::new_async().await;
    let directory = tempfile::tempdir().unwrap();
    let workspace = Arc::new(Workspace::new(directory.path().into()));
    let mut kick = KickChannels::new().unwrap();
    kick.direct = Some(Arc::new(DirectFeed::new(endpoints(&server.url())).unwrap()));
    let room = server.mock("GET", "/directory/test-pond")
        .match_header("authorization", Matcher::Missing)
        .with_body(json!({"id":87,"user_id":19,"slug":"test-pond","user":{"username":"Test Pond","profile_pic":"https://example.org/pond.png"},
            "chatroom":{"id":33},"livestream":{"session_title":"On air","viewer_count":27,"categories":[{"name":"Games"}],
            "start_time":"2026-03-10 12:00:00","created_at":"2026-03-10 12:00:04","thumbnail":null}}).to_string())
        .expect(5).create_async().await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let boot = server.mock("POST", "/realtime/channels/87/chat/connection")
        .match_header("origin", Matcher::Missing).match_header("referer", Matcher::Missing)
        .match_header("cookie", Matcher::Missing).match_header("authorization", Matcher::Missing)
        .match_body(Matcher::PartialJson(json!({"client":{"type":"desktop"},"capabilities":{"accepted_providers":[{"provider":"centrifugo"}]}})))
        .with_body(json!({"data":{"connections":[{"provider":"centrifugo","credentials":{"url":format!("ws://{address}/socket")}}]}}).to_string())
        .expect(2).create_async().await;
    let historical = |id, channel| {
        json!({"id":id,"chat_id":channel,"type":"message","sender":{"id":12,"username":"Pond"},
            "content":"Earlier public chat","created_at":"2026-03-10T11:00:00Z"})
    };
    let history = server
        .mock("GET", "/chat/87/history")
        .with_body(
            json!({"data":{"messages":[historical("before",87),historical("wrong",33),
            historical("earlier",87)],"cursor":null}})
            .to_string(),
        )
        .expect(1)
        .create_async()
        .await;
    let token_clients = Arc::new(Mutex::new(Vec::new()));
    let captured = token_clients.clone();
    let token = server
        .mock("POST", "/realtime/auth/connection")
        .match_body(Matcher::Regex(r#""client_id":"[a-f0-9-]{36}""#.into()))
        .match_header("authorization", Matcher::Missing)
        .with_body_from_request(move |request| {
            let body: Value = serde_json::from_slice(request.body().unwrap()).unwrap();
            captured
                .lock()
                .unwrap()
                .push(body["client_id"].as_str().unwrap().to_owned());
            br#"{"data":{"token":"fixture-guest"}}"#.to_vec()
        })
        .expect(3)
        .create_async()
        .await;
    let socket_task = tokio::spawn(async move {
        for attempt in 0..2 {
            let (stream, _) = listener.accept().await.unwrap();
            let mut socket = accept_async(stream).await.unwrap();
            let connect: Value =
                serde_json::from_str(socket.next().await.unwrap().unwrap().to_text().unwrap())
                    .unwrap();
            assert_eq!(
                connect,
                json!({"id":1,"connect":{"token":"fixture-guest","name":"twigchat"}})
            );
            socket
                .send(Message::Text(
                    json!({"id":1,"connect":{"client":"abc","ping":30,"pong":true,"expires":true,"ttl":if attempt == 0 { 2 } else { 3600 }}}).to_string().into(),
                ))
                .await
                .unwrap();
            let subscribe: Value =
                serde_json::from_str(socket.next().await.unwrap().unwrap().to_text().unwrap())
                    .unwrap();
            assert_eq!(
                subscribe,
                json!({"id":2,"subscribe":{"channel":"chatrooms.33.v2"}})
            );
            let events = [
                r#"{"id":2,"subscribe":{}}"#.into(),
                "{}".into(),
                publication("chatrooms.999.v2", "wrong-room", None),
                publication("chatrooms.33.v2", "before", Some("thread-root")),
                deletion("chatrooms.999.v2", json!({"message":{"id":"other"}})),
                deletion("chatrooms.33.v2", json!({"id":"missing-target"})),
                deletion(
                    "chatrooms.33.v2",
                    json!({"id":"moderation-event","message":{"id":"before"}}),
                ),
                publication(
                    "chatrooms.33.v2",
                    if attempt == 0 { "before" } else { "after" },
                    None,
                ),
            ]
            .join("\n");
            socket.send(Message::Text(events.into())).await.unwrap();
            assert_eq!(
                socket.next().await.unwrap().unwrap().to_text().unwrap(),
                "{}"
            );
            if attempt == 0 {
                let refresh: Value =
                    serde_json::from_str(socket.next().await.unwrap().unwrap().to_text().unwrap())
                        .unwrap();
                assert_eq!(refresh, json!({"id":3,"refresh":{"token":"fixture-guest"}}));
                socket
                    .send(Message::Text(
                        r#"{"id":3,"refresh":{"expires":true,"ttl":3600}}"#.into(),
                    ))
                    .await
                    .unwrap();
                socket.close(None).await.unwrap();
            } else {
                assert!(matches!(
                    socket.next().await,
                    None | Some(Err(_)) | Some(Ok(Message::Close(_)))
                ));
            }
        }
    });
    let (events, mut updates) = mpsc::unbounded_channel();
    let app = crate::desktop_commands(mock_builder())
        .manage(workspace.clone())
        .manage(Arc::new(KickAccounts::for_test(
            directory.path().into(),
            &server.url(),
        )))
        .manage(kick.clone())
        .manage(KickWebhook::new(directory.path().into()))
        .channel_interceptor(move |_, _, _, body| {
            if let InvokeResponseBody::Json(body) = body {
                let _ = events.send(serde_json::from_str::<Value>(body).unwrap());
            }
            true
        })
        .build(mock_context(noop_assets()))
        .unwrap();
    let window = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    let invoke = |name, args| invoke_window(&window, name, args);
    let search = invoke("search_kick_channels", json!({"query":" Test-Pond "})).unwrap();
    assert_eq!(search[0]["id"], "19");
    assert_eq!(search[0]["displayName"], "Test Pond");
    assert_eq!(search[0]["avatarUrl"], "https://example.org/pond.png");
    assert_eq!(search[0]["startedAt"], "2026-03-10T12:00:00Z");
    assert_eq!(
        search[0]["thumbnail"],
        "https://web.kick.com/api/v1/channels/87/thumbnail.jpeg"
    );
    let visible = invoke("get_kick_channel_streams", json!({"broadcasterIds":["19"]})).unwrap();
    assert_eq!(visible[0]["isLive"], true);
    invoke("open_kick_channel", json!({"selection":"stale","login":"test-pond","broadcasterId":"99","onUpdate":"__CHANNEL__:1"})).unwrap();
    let next = |mut update: Value| update["update"].take();
    assert_eq!(next(updates.recv().await.unwrap())["kind"], "not-found");
    invoke("set_kick_chat_selection", json!({"selection":"guest"})).unwrap();
    assert_eq!(
        kick.direct
            .as_ref()
            .unwrap()
            .selected_chat
            .borrow()
            .as_deref(),
        Some("guest")
    );
    invoke(
        "open_kick_channel",
        json!({"selection":"guest","login":"test-pond","onUpdate":"__CHANNEL__:1"}),
    )
    .unwrap();
    let resolved = next(updates.recv().await.unwrap());
    assert_eq!(resolved["kind"], "channel-resolved");
    let membership = resolved["channel"]["membershipId"].as_str().unwrap();
    assert_eq!(next(updates.recv().await.unwrap())["kind"], "joined");
    let streams = invoke(
        "get_kick_channel_streams",
        json!({"broadcasterIds":["19","99"]}),
    )
    .unwrap();
    assert_eq!(streams.as_array().unwrap().len(), 1);
    assert_eq!(streams[0]["viewerCount"], 27);
    let mut ids = Vec::new();
    let mut backlog = Vec::new();
    let mut history_ready = false;
    tokio::time::timeout(Duration::from_secs(8), async {
        while ids.len() < 3 || !history_ready {
            let update = next(updates.recv().await.unwrap());
            if update["kind"] == "history-ready" {
                assert_eq!(backlog, ["earlier"]);
                history_ready = true;
                continue;
            }
            if update["historical"] == true {
                backlog.push(update["id"].as_str().unwrap().to_owned());
                continue;
            }
            if update["kind"] == "message" {
                assert_eq!(update["senderLogin"], "pond_friend");
                assert_eq!(update["senderColor"], "#12AB34");
                let mut expected =
                    json!({"id":"direct-parent","senderId":"42","senderName":"Viewer","text":"earlier"});
                if update["id"] == "before" {
                    expected["threadId"] = json!("thread-root");
                }
                assert_eq!(update["replyParent"], expected);
                assert_eq!(
                    update["fragments"][1],
                    json!({"kind":"emote","text":"Wave","src":"https://files.kick.com/emotes/42/fullsize"})
                );
                assert_eq!(update["kickBadges"][0]["kind"], "moderator");
                ids.push(update["id"].as_str().unwrap().to_owned());
            } else if update["kind"] == "delete" {
                assert_eq!(update["id"], "before");
                ids.push(update["eventId"].as_str().unwrap().to_owned());
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(ids, ["before", "moderation-event", "after"]);
    assert_eq!(backlog, ["earlier"]);
    assert!(kick.leave(&workspace, "19", membership).unwrap());
    tokio::time::timeout(Duration::from_secs(2), socket_task)
        .await
        .unwrap()
        .unwrap();
    assert!(workspace.list_for(Platform::Kick).unwrap().is_empty());
    room.assert_async().await;
    boot.assert_async().await;
    history.assert_async().await;
    token.assert_async().await;
    let clients = token_clients.lock().unwrap();
    assert_eq!(clients[0], clients[1]);
    assert_ne!(clients[0], clients[2]);
}

fn deletion(topic: &str, data: Value) -> String {
    json!({"push":{"channel":topic,"pub":{"data":{"event":r"App\Events\MessageDeletedEvent","data":data}}}}).to_string()
}

fn test_reader() -> (Reader, mpsc::UnboundedReceiver<Value>) {
    let (events, updates) = mpsc::unbounded_channel();
    let reader = Reader {
        selection: "test".into(),
        login: "test".into(),
        viewer_id: None,
        membership_id: None,
        channel: Default::default(),
        left: Default::default(),
        closed: tokio::sync::watch::channel(false).0,
        sending: Default::default(),
        on_update: tauri::ipc::Channel::new(move |body| {
            if let InvokeResponseBody::Json(body) = body {
                let mut envelope: Value = serde_json::from_str(&body).unwrap();
                let _ = events.send(envelope["update"].take());
            }
            Ok(())
        }),
    };
    (reader, updates)
}

#[tokio::test]
async fn unsupported_socket_reads_recent_then_new_messages_from_the_confirmed_channel() {
    let mut server = Server::new_async().await;
    let feed = DirectFeed::new(endpoints(&server.url())).unwrap();
    let refused = server
        .mock("POST", "/realtime/channels/87/chat/connection")
        .with_status(400)
        .create_async()
        .await;
    let event = |id, channel| {
        json!({"id":id,"chat_id":channel,"type":"message","sender":{"id":12,"username":"Pond"},
        "content":"A [emote:42:Wave]","created_at":"2026-03-10T12:00:00Z"})
    };
    let first = server.mock("GET", "/chat/87/history")
        .with_body(json!({"data":{"messages":[event("b",87),event("wrong",33),event("a",87)],"cursor":"123"}}).to_string()).create_async().await;
    let second = server
        .mock("GET", "/chat/87/history")
        .with_body(json!({"data":{"messages":[event("d",87)],"cursor":"456"}}).to_string())
        .create_async()
        .await;
    let older = server
        .mock("GET", "/chat/87/history")
        .match_query(Matcher::UrlEncoded("cursor".into(), "456".into()))
        .with_body(
            json!({"data":{"messages":[event("c",87),event("b",87)],"cursor":null}}).to_string(),
        )
        .create_async()
        .await;
    let (reader, mut updates) = test_reader();
    feed.selected_chat
        .send_replace(Some(reader.selection.clone()));
    let receive = async {
        let mut ids = Vec::new();
        while ids.len() < 4 {
            let row = updates.recv().await.unwrap();
            if row["kind"] == "message" {
                assert_eq!(row["historical"] == true, ids.len() < 2);
                assert_eq!(row["fragments"][1]["kind"], "emote");
                ids.push(row["id"].as_str().unwrap().to_owned());
            }
        }
        assert_eq!(ids, ["a", "b", "c", "d"]);
    };
    tokio::select! {
        _ = feed.listen(&reader, Some(Room {channel:87, chatroom:33})) => panic!("reader ended"),
        result = tokio::time::timeout(Duration::from_secs(10), receive) => result.expect("no timeline messages from Kick"),
    }
    for mock in [refused, first, second, older] {
        mock.assert_async().await;
    }
}

#[tokio::test]
#[ignore = "reads a public live Kick channel specified by TWIGCHAT_TEST_KICK_CHANNEL"]
async fn live_kick_room_delivers_chat_and_preview() {
    let slug = std::env::var("TWIGCHAT_TEST_KICK_CHANNEL").unwrap();
    let feed = DirectFeed::new(Endpoints::bundled().unwrap()).unwrap();
    let (row, room) = feed
        .lookup(&slug)
        .await
        .map_err(String::from)
        .unwrap()
        .unwrap();
    assert!(row.is_live && row.started_at.is_some());
    let preview = feed
        .http
        .get(row.thumbnail.expect("missing live preview"))
        .send()
        .await
        .unwrap();
    assert!(preview.status().is_success());
    assert!(
        preview.headers()["content-type"]
            .to_str()
            .unwrap()
            .starts_with("image/")
    );
    let (reader, mut updates) = test_reader();
    feed.selected_chat
        .send_replace(Some(reader.selection.clone()));
    let receive = async {
        while let Some(row) = updates.recv().await {
            if row["kind"] == "message"
                && row["historical"] != true
                && row["text"].as_str().is_some_and(|s| !s.is_empty())
            {
                return;
            }
        }
        panic!("reader closed");
    };
    tokio::select! {
        _ = feed.listen(&reader, Some(room)) => panic!("reader ended"),
        result = tokio::time::timeout(Duration::from_secs(90), receive) => result.expect("no new Kick chat message"),
    }
}
