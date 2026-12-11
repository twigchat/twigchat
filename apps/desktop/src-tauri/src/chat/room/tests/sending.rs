use super::*;

const BAN_REPLY: &str = r#"{"data":[{"is_sent":false,"drop_reason":{"code":"user_banned","message":"Banned from pond"}}]}"#;

struct PendingSend {
    _http: ServerGuard,
    request: mockito::Mock,
    release: std::sync::mpsc::Sender<()>,
    receipt: JoinHandle<Value>,
}

impl PendingSend {
    async fn start(chat: &Conversation, response: &'static str) -> Self {
        // Hold the Helix reply on its own server so OAuth can still renew independently.
        let mut http = Server::new_async().await;
        let base = format!("{}/helix/", http.url()).parse().unwrap();
        let helix = Helix::for_test_server("client".into(), base);
        let (started, mut dispatched) = mpsc::unbounded_channel();
        let (release, wait) = std::sync::mpsc::channel();
        let wait = Mutex::new(wait);
        let request = http
            .mock("POST", "/helix/chat/messages")
            .match_header("authorization", "Bearer access")
            .match_body(Matcher::Json(
                json!({"broadcaster_id":"19", "sender_id":"42", "message":"one click"}),
            ))
            .with_body_from_request(move |_| {
                started.send(()).unwrap();
                wait.lock().unwrap().recv_timeout(WAIT).unwrap();
                response.as_bytes().to_vec()
            })
            .expect(1)
            .create_async()
            .await;
        let room = Arc::clone(&chat.room);
        let accounts = Arc::clone(&chat.accounts);
        let receipt = tokio::spawn(async move {
            serde_json::to_value(room.send(&accounts, &helix, "one click".into(), None).await)
                .unwrap()
        });
        timeout(WAIT, dispatched.recv()).await.unwrap().unwrap();
        Self {
            _http: http,
            request,
            release,
            receipt,
        }
    }

    async fn finish(self) -> Value {
        self.release.send(()).unwrap();
        let outcome = timeout(WAIT, self.receipt).await.unwrap().unwrap();
        self.request.assert_async().await;
        outcome
    }
}

#[tokio::test]
async fn generic_rejections_are_silent_regardless_of_their_wording() {
    let mut chat = Conversation::join().await;
    for reason in [
        Some("Your message could not be sent, please try again later."),
        Some("A completely different explanation"),
        None,
    ] {
        let request = chat
            .http
            .mock("POST", "/helix/chat/messages")
            .with_body(json!({"data":[{"is_sent":false,"drop_reason":{"code":"msg_rejected","message":reason}}]}).to_string())
            .expect(1)
            .create_async()
            .await;
        assert_eq!(chat.send("hello pond").await, json!({"kind":"dropped"}));
        request.assert_async().await;
        request.remove_async().await;
    }

    let reason = "Your message could not be sent, please try again later.";
    let restriction = chat
        .http
        .mock("POST", "/helix/chat/messages")
        .with_body(
            json!({"data":[{"is_sent":false,"drop_reason":{"code":"slow_mode","message":reason}}]})
                .to_string(),
        )
        .expect(1)
        .create_async()
        .await;
    assert_eq!(
        chat.send("hello pond").await,
        json!({"kind":"rejected","reason":reason}),
        "the error code determines the outcome, even when the explanation is identical",
    );
    restriction.assert_async().await;
}

#[tokio::test]
async fn repeating_a_twitch_message_sends_one_request_per_message() {
    let mut chat = Conversation::join().await;
    for (text, alternate) in [("Kappa", "Kappa \u{034f}"), ("hello pond", "hello  pond")] {
        let messages = Arc::new(Mutex::new(Vec::new()));
        let requests = Arc::clone(&messages);
        let server = chat
            .http
            .mock("POST", "/helix/chat/messages")
            .with_body_from_request(move |request| {
                let body: Value = serde_json::from_slice(request.body().unwrap()).unwrap();
                let message = body["message"].as_str().unwrap();
                let mut requests = requests.lock().unwrap();
                requests.push(message.to_owned());
                // A duplicate consumes a send slot. An immediate extra request gets throttled.
                let row = match requests.as_slice() {
                    [first, second] if first == second => {
                        json!({"is_sent":false,"drop_reason":{"code":"msg_duplicate","message":"Identical to the previous message sent less than 30 seconds ago."}})
                    }
                    [first, second, _] if first == second => {
                        json!({"is_sent":false,"drop_reason":{"code":"slow_mode","message":"Your message was not sent because you are sending messages too quickly."}})
                    }
                    _ => json!({"is_sent":true,"message_id":requests.len().to_string()}),
                };
                json!({"data":[row]}).to_string().into_bytes()
            })
            .expect(3)
            .create_async()
            .await;
        for id in ["1", "2", "3"] {
            assert_eq!(
                chat.send(text).await,
                json!({"kind":"accepted","id":id,"senderId":"42","senderName":"riverfern","text":text}),
            );
        }
        assert_eq!(*messages.lock().unwrap(), [text, alternate, text]);
        server.assert_async().await;
        server.remove_async().await;
    }
}

#[tokio::test]
async fn a_duplicate_from_another_client_uses_a_variant_on_the_next_send() {
    let mut chat = Conversation::join().await;
    let duplicate = chat
        .http
        .mock("POST", "/helix/chat/messages")
        .match_body(Matcher::Json(
            json!({"broadcaster_id":"19","sender_id":"42","message":"hello pond"}),
        ))
        .with_body(r#"{"data":[{"is_sent":false,"drop_reason":{"code":"msg_duplicate","message":"Identical to the previous message sent less than 30 seconds ago."}}]}"#)
        .expect(1)
        .create_async()
        .await;
    let variant = chat
        .http
        .mock("POST", "/helix/chat/messages")
        .match_body(Matcher::Json(
            json!({"broadcaster_id":"19","sender_id":"42","message":"hello  pond"}),
        ))
        .with_body(r#"{"data":[{"is_sent":true,"message_id":"repeat"}]}"#)
        .expect(1)
        .create_async()
        .await;

    assert_eq!(chat.send("hello pond").await["kind"], "rejected");
    assert_eq!(chat.send("hello pond").await["id"], "repeat");
    duplicate.assert_async().await;
    variant.assert_async().await;
}

#[tokio::test]
async fn a_channel_restriction_or_a_full_length_duplicate_is_returned_to_the_composer() {
    let mut chat = Conversation::join().await;
    let full_length = "a".repeat(500);
    for (code, text) in [
        ("unique_mode", "hello pond"),
        ("msg_duplicate", &full_length),
    ] {
        let request = chat
            .http
            .mock("POST", "/helix/chat/messages")
            .match_body(Matcher::Json(
                json!({"broadcaster_id":"19","sender_id":"42","message":text}),
            ))
            .with_body(json!({"data":[{"is_sent":false,"drop_reason":{"code":code,"message":"Twitch rejected the message."}}]}).to_string())
            .expect(1)
            .create_async()
            .await;
        assert_eq!(
            chat.send(text).await,
            json!({"kind":"rejected","reason":"Twitch rejected the message."}),
        );
        request.assert_async().await;
    }
}

#[tokio::test]
async fn long_drafts_reach_twitch_intact_and_return_its_length_error() {
    let mut chat = Conversation::join().await;
    let text = "🐸".repeat(501);
    let request = chat
        .http
        .mock("POST", "/helix/chat/messages")
        .match_body(Matcher::Json(
            json!({"broadcaster_id":"19","sender_id":"42","message":text}),
        ))
        .with_status(422)
        .with_body(r#"{"message":"Too long for Twitch"}"#)
        .expect(1)
        .create_async()
        .await;

    assert_eq!(
        chat.send(&text).await,
        json!({"kind":"rejected","reason":"Too long for Twitch"})
    );
    request.assert_async().await;
}

#[tokio::test]
async fn an_accepted_send_after_leaving_reports_delivery_without_reopening_the_old_chat() {
    let mut chat = Conversation::join().await;
    let pending = PendingSend::start(
        &chat,
        r#"{"data":[{"is_sent":true,"message_id":"retired"}]}"#,
    )
    .await;
    chat.room.close();
    assert_eq!(
        pending.finish().await,
        json!({"kind":"delivered-after-close","id":"retired"})
    );
    timeout(WAIT, &mut chat.session).await.unwrap().unwrap();
}

#[tokio::test]
async fn a_receipt_after_leaving_or_reauthorizing_the_same_viewer_is_retired() {
    for reauthorize in [false, true] {
        let mut chat = Conversation::join().await;
        let pending = PendingSend::start(&chat, BAN_REPLY).await;
        if reauthorize {
            chat.accounts.remembered.forget("42").await.unwrap();
            chat.accounts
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
        } else {
            let joined = chat.room.channel().unwrap();
            chat.room
                .left(&joined.profile.id, &joined.membership_id, true);
        }
        assert_eq!(pending.finish().await["kind"], "unknown");
        assert_eq!(chat.send("stale").await["kind"], "rejected");
        timeout(WAIT, &mut chat.session).await.unwrap().unwrap();
        assert!(
            !std::iter::from_fn(|| chat.updates.try_recv().ok())
                .any(|event| event["update"]["kind"] == "banned")
        );
    }
}

#[tokio::test]
async fn a_ban_receipt_can_explain_only_its_own_still_open_banned_membership() {
    for (revocation, expected, leave) in [
        ("chat_user_banned", "banned", false),
        ("chat_user_banned", "banned", true),
        ("version_removed", "inaccessible", false),
    ] {
        let mut chat = Conversation::join().await;
        let pending = PendingSend::start(&chat, BAN_REPLY).await;
        chat.room.deliver(if revocation == "chat_user_banned" {
            ChatUpdate::Banned
        } else {
            ChatUpdate::Inaccessible
        });
        assert_eq!(chat.next_update().await["update"]["kind"], expected);
        assert_eq!(chat.next_update().await["update"]["kind"], "read-only");
        if leave {
            let original = chat.room.channel().unwrap();
            assert!(
                chat.rooms
                    .leave(&original.profile.id, &original.membership_id)
                    .unwrap()
            );
            let rejoined = chat
                .rooms
                .workspace
                .resolve(original.profile.clone(), None)
                .unwrap()
                .unwrap();
            assert_ne!(rejoined.membership_id, original.membership_id);
        }
        let outcome = pending.finish().await;
        if expected == "banned" && !leave {
            assert_eq!(
                outcome,
                json!({"kind":"banned", "reason":"Banned from pond"})
            );
        } else {
            assert_eq!(outcome, json!({"kind":"unknown"}));
        }
        chat.room.close();
        timeout(WAIT, &mut chat.session).await.unwrap().unwrap();
        assert!(chat.updates.try_recv().is_err());
    }
}

#[tokio::test]
async fn renewing_the_token_preserves_the_receipt_for_an_in_flight_send() {
    let mut chat = Conversation::join().await;
    let pending = PendingSend::start(
        &chat,
        r#"{"data":[{"is_sent":true,"message_id":"pond-1"}]}"#,
    )
    .await;
    let expired = chat
        .http
        .mock("GET", "/validate")
        .match_header("authorization", "Bearer access")
        .with_status(401)
        .create_async()
        .await;
    let refresh = chat
        .http
        .mock("POST", "/token")
        .with_body(r#"{"access_token":"replacement","refresh_token":"rotated"}"#)
        .create_async()
        .await;
    let valid = chat.http.mock("GET", "/validate")
        .match_header("authorization", "Bearer replacement")
        .with_body(r#"{"client_id":"client","user_id":"42","login":"riverfern","scopes":["user:read:chat","user:write:chat"]}"#)
        .create_async().await;

    chat.room
        .session
        .recheck_rejected_token(&chat.accounts.remembered, "access".into())
        .await
        .unwrap();
    assert_eq!(
        chat.room
            .session
            .access_token(&chat.accounts.remembered)
            .await
            .as_deref(),
        Some("replacement")
    );
    let receipt = pending.finish().await;
    assert_eq!(
        receipt,
        json!({"kind":"accepted", "id":"pond-1", "senderId":"42", "senderName":"riverfern", "text":"one click"})
    );
    for request in [expired, refresh, valid] {
        request.assert_async().await;
    }
}
