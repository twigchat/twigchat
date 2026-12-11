use super::*;
use mockito::{Matcher, Server};
use serde_json::json;
use tokio::{io::AsyncReadExt, net::TcpListener};

fn client(server: &Server) -> Helix {
    let base = format!("{}/helix/", server.url()).parse().unwrap();
    Helix::for_test_server("twigchat-test".into(), base)
}

#[tokio::test]
async fn sending_uses_one_request_and_twitchs_delivery_decision() {
    let mut server = Server::new_async().await;
    let helix = client(&server);
    let draft = "hello 🐸";
    let accepted = json!({"is_sent":true, "message_id":"msg-1", "drop_reason":null});
    let dropped = |code: &str, reason: &str| {
        json!({
            "is_sent":false, "message_id":"", "drop_reason":{"code":code,"message":reason}
        })
    };
    for (row, outcome) in [
        (
            accepted,
            SendResult::Accepted {
                message_id: "msg-1".into(),
            },
        ),
        (
            dropped("user_timed_out", "Timed out"),
            SendResult::Rejected {
                reason: "Timed out".into(),
            },
        ),
        (
            dropped("user_banned", "Banned by the channel"),
            SendResult::Banned {
                reason: "Banned by the channel".into(),
            },
        ),
        (
            dropped("automod_held", "Pending review"),
            SendResult::Held {
                reason: "Pending review".into(),
            },
        ),
        (
            json!({"is_sent":false,"drop_reason":{"code":"automod_held"}}),
            SendResult::Held {
                reason: "Twitch held this message for review.".into(),
            },
        ),
        (
            dropped("slow_mode", "   "),
            SendResult::Rejected {
                reason: "Twitch declined this message.".into(),
            },
        ),
        (
            json!({"is_sent":false,"drop_reason":{"code":"user_banned","message":null}}),
            SendResult::Banned {
                reason: "You're banned from this channel.".into(),
            },
        ),
        (
            json!({"is_sent":true, "message_id":""}),
            SendResult::Unknown,
        ),
    ] {
        let sent = server
            .mock("POST", "/helix/chat/messages")
            .match_header("client-id", "twigchat-test")
            .match_header("authorization", "Bearer viewer-access")
            .match_body(Matcher::Json(
                json!({"broadcaster_id":"42","sender_id":"30","message":draft}),
            ))
            .with_body(json!({"data":[row]}).to_string())
            .expect(1)
            .create_async()
            .await;
        assert_eq!(
            helix.send("viewer-access", "42", "30", draft, None).await,
            outcome
        );
        sent.assert_async().await;
        sent.remove_async().await;
    }
}

#[tokio::test]
async fn a_send_http_error_cannot_establish_a_channel_ban() {
    let mut server = Server::new_async().await;
    let helix = client(&server);
    for (status, body, expected) in [
        (
            403,
            r#"{"error":"Forbidden","status":403,"message":"This viewer cannot send messages in this channel."}"#,
            SendResult::PermissionDenied {
                reason: "This viewer cannot send messages in this channel.".into(),
            },
        ),
        (
            403,
            r#"{"message":" "}"#,
            SendResult::PermissionDenied {
                reason: "Twitch did not permit this account to send to this channel.".into(),
            },
        ),
        (
            422,
            "",
            SendResult::Rejected {
                reason: "The message is too long for Twitch.".into(),
            },
        ),
        (
            429,
            "Too many requests",
            SendResult::Rejected {
                reason: "Twitch's rate limit was reached. Try again in a little while.".into(),
            },
        ),
        (401, r#"{"message":"banned"}"#, SendResult::Unauthorized),
        (503, r#"{"message":"banned"}"#, SendResult::Unknown),
    ] {
        let failure = server
            .mock("POST", "/helix/chat/messages")
            .with_status(status)
            .with_body(body)
            .expect(1)
            .create_async()
            .await;
        assert_eq!(
            helix.send("access", "42", "30", "hello", None).await,
            expected
        );
        failure.assert_async().await;
        failure.remove_async().await;
    }
}

#[tokio::test]
async fn a_lost_send_response_makes_no_second_request() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/helix/", listener.local_addr().unwrap())
        .parse()
        .unwrap();
    let helix = Helix::for_test_server("twigchat-test".into(), base);
    let receiver = async {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        let mut bytes = [0; 1024];
        let body = br#""message":"one attempt""#;
        while !request.windows(body.len()).any(|window| window == body) {
            let count = stream.read(&mut bytes).await.unwrap();
            assert!(count > 0, "the server should receive the submitted draft");
            request.extend_from_slice(&bytes[..count]);
        }
        drop(stream);
        listener
    };
    let (result, listener) = tokio::join!(
        helix.send("access", "42", "30", "one attempt", None),
        receiver
    );
    assert_eq!(result, SendResult::Unknown);
    assert!(
        tokio::time::timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn only_an_enabled_subscription_establishes_access_to_a_quiet_chat() {
    let mut server = Server::new_async().await;
    let helix = client(&server);
    for (status, body, expected) in [
        (
            202,
            json!({"data":[{"id":"sub-42","status":"enabled"}]}),
            Ok("sub-42".to_owned()),
        ),
        (
            202,
            json!({"data":[{"status":"enabled"}]}),
            Err(HelixError::UnconfirmedCreate),
        ),
        (
            202,
            json!({"data":[{"id":"","status":"enabled"}]}),
            Err(HelixError::UnconfirmedCreate),
        ),
        (202, json!({"data":[]}), Err(HelixError::UnconfirmedCreate)),
        (
            403,
            json!({"message":"not permitted"}),
            Err(HelixError::Denied),
        ),
        (
            401,
            json!({"message":"invalid token"}),
            Err(HelixError::Unauthorized),
        ),
    ] {
        let subscription = server
            .mock("POST", "/helix/eventsub/subscriptions")
            .match_header("client-id", "twigchat-test")
            .match_header("authorization", "Bearer viewer-access")
            .match_body(Matcher::Json(json!({
                "type":"channel.chat.message", "version":"1",
                "condition":{"broadcaster_user_id":"42","user_id":"30"},
                "transport":{"method":"websocket","session_id":"session"}
            })))
            .with_status(status)
            .with_body(body.to_string())
            .create_async()
            .await;

        assert_eq!(
            helix
                .subscribe(
                    "viewer-access",
                    "42",
                    "30",
                    "session",
                    "channel.chat.message"
                )
                .await,
            expected
        );
        subscription.assert_async().await;
        subscription.remove_async().await;
    }
}

#[tokio::test]
async fn leaving_deletes_the_named_subscription_with_its_viewer_grant() {
    let mut server = Server::new_async().await;
    let helix = client(&server);
    for (status, expected) in [
        (204, Ok(())),
        (404, Ok(())),
        (401, Err(HelixError::Unauthorized)),
        (503, Err(HelixError::Temporary)),
    ] {
        let removal = server
            .mock("DELETE", "/helix/eventsub/subscriptions?id=sub-42")
            .match_header("client-id", "twigchat-test")
            .match_header("authorization", "Bearer viewer-access")
            .with_status(status)
            .create_async()
            .await;
        assert_eq!(helix.unsubscribe("viewer-access", "sub-42").await, expected);
        removal.assert_async().await;
        removal.remove_async().await;
    }
}

#[tokio::test]
async fn a_stale_subscription_session_can_retry_while_the_broadcaster_still_exists() {
    let mut server = Server::new_async().await;
    let helix = client(&server);
    let failed = server
        .mock("POST", "/helix/eventsub/subscriptions")
        .with_status(400)
        .expect(1)
        .create_async()
        .await;
    let lookup = server
        .mock("GET", "/helix/users?id=42")
        .match_header("authorization", "Bearer viewer-access")
        .with_body(r#"{"data":[{"id":"42","login":"river"}]}"#)
        .expect(1)
        .create_async()
        .await;

    assert_eq!(
        helix
            .subscribe("viewer-access", "42", "30", "stale", "channel.chat.message")
            .await,
        Err(HelixError::Temporary)
    );
    failed.assert_async().await;
    lookup.assert_async().await;
}

#[tokio::test]
async fn exact_lookup_returns_the_named_channel_or_an_empty_result() {
    let mut server = Server::new_async().await;
    let helix = client(&server);

    for (login, data, expected_id) in [
        (
            "river",
            json!([{"id":"42", "login":"river", "display_name":"River"}]),
            Some("42"),
        ),
        ("quietpond", json!([]), None),
    ] {
        let lookup = server
            .mock("GET", "/helix/users")
            .match_query(Matcher::UrlEncoded("login".into(), login.into()))
            .match_header("authorization", "Bearer viewer-access")
            .match_header("client-id", "twigchat-test")
            .with_body(json!({"data":data}).to_string())
            .create_async()
            .await;
        let channel = helix
            .resolve("viewer-access", &ChannelLookup::Login(login.into()))
            .await
            .unwrap();

        assert_eq!(
            channel.map(|user| (user.id, user.login)),
            expected_id.map(|id| (String::from(id), String::from(login)))
        );
        lookup.assert_async().await;
    }
}

#[tokio::test]
async fn a_duplicate_subscription_is_replaced_only_after_verifying_its_socket_and_condition() {
    let mut server = Server::new_async().await;
    let helix = client(&server);
    let id = "1187e54b-2532-49b0-80d5-8bdcd85d23d6";
    let topic = "channel.chat.message";
    let conflict = server
        .mock("POST", "/helix/eventsub/subscriptions")
        .with_status(409)
        .with_body(json!({"message":format!("subscription already exists: {id}")}).to_string())
        .expect(1)
        .create_async()
        .await;
    let existing = server.mock("GET",format!("/helix/eventsub/subscriptions?subscription_id={id}").as_str())
        .with_body(json!({"data":[{"id":id,"type":topic,"version":"1","status":"enabled",
        "condition":{"broadcaster_user_id":"42","user_id":"30"},"transport":{"method":"websocket","session_id":"ours"}}]}).to_string())
        .expect(1).create_async().await;
    let removed = server
        .mock(
            "DELETE",
            format!("/helix/eventsub/subscriptions?id={id}").as_str(),
        )
        .with_status(204)
        .expect(1)
        .create_async()
        .await;
    let fresh = server
        .mock("POST", "/helix/eventsub/subscriptions")
        .with_status(202)
        .with_body(r#"{"data":[{"id":"new-subscription","status":"enabled"}]}"#)
        .expect(1)
        .create_async()
        .await;
    assert_eq!(
        helix.subscribe("token", "42", "30", "ours", topic).await,
        Ok("new-subscription".to_owned())
    );
    for request in [conflict, existing, removed, fresh] {
        request.assert_async().await;
    }
}

#[tokio::test]
async fn a_conflict_on_another_socket_never_deletes_its_subscription() {
    let mut server = Server::new_async().await;
    let helix = client(&server);
    let id = "1187e54b-2532-49b0-80d5-8bdcd85d23d6";
    let topic = "channel.chat.message";
    let conflict = server
        .mock("POST", "/helix/eventsub/subscriptions")
        .with_status(409)
        .with_body(json!({"message":format!("subscription already exists: {id}")}).to_string())
        .expect(1)
        .create_async()
        .await;
    let existing = server.mock("GET",format!("/helix/eventsub/subscriptions?subscription_id={id}").as_str())
        .match_header("authorization","Bearer token")
        .with_body(json!({"data":[{"id":id,"type":topic,"version":"1","status":"enabled",
        "condition":{"broadcaster_user_id":"42","user_id":"30"},"transport":{"method":"websocket","session_id":"other-instance"}}]}).to_string())
        .expect(1).create_async().await;
    let never_delete = server
        .mock("DELETE", "/helix/eventsub/subscriptions")
        .match_query(Matcher::Any)
        .expect(0)
        .create_async()
        .await;
    assert_eq!(
        helix.subscribe("token", "42", "30", "ours", topic).await,
        Err(HelixError::ConflictingSubscription)
    );
    for request in [conflict, existing, never_delete] {
        request.assert_async().await;
    }
}
