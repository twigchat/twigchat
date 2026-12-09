use super::*;

#[tokio::test]
async fn action_messages_reach_helix_and_confirm_only_the_action_body() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = Server::new_async().await;
    let (mut desktop, wire, _) = launch(directory.path(), &server).await;
    desktop.sign_in_as("42").await;
    let _subscriptions = subscriptions(&mut server, "42", "actions", "", 5).await;
    open(&mut desktop, &mut server, "pond", "19", "active").await;
    let _socket = welcome(&wire, "actions").await;
    assert_eq!(desktop.next_update().await["update"]["kind"], "joined");

    for (index, (draft, wire, body)) in [
        ("/me something", "/me something", "something"),
        (" /ME\twaves", "/me waves", "waves"),
        ("/me  Kappa 🐸 ", "/me  Kappa 🐸 ", " Kappa 🐸 "),
    ]
    .into_iter()
    .enumerate()
    {
        let id = format!("action-{index}");
        let expected = server
            .mock("POST", "/helix/chat/messages")
            .match_header("authorization", "Bearer access")
            .match_body(Matcher::Json(json!({
                "broadcaster_id":"19", "sender_id":"42", "message":wire,
                "reply_parent_message_id":"parent"
            })))
            .with_body(json!({"data":[{"is_sent":true,"message_id":id}]}).to_string())
            .expect(1)
            .create_async()
            .await;
        let receipt = desktop.try_invoke(
            "send_chat_message",
            json!({
                "selection":"active", "text":draft, "replyParentMessageId":"parent"
            }),
        );
        assert!(
            receipt.is_ok(),
            "a /me draft must reach Twitch: {receipt:?}"
        );
        let receipt = receipt.unwrap();
        assert_eq!(receipt["kind"], "accepted");
        assert_eq!(receipt["id"], id);
        assert_eq!(receipt["text"], body);
        assert_eq!(receipt["action"], true);
        expected.assert_async().await;
        expected.remove_async().await;
    }

    for draft in ["/me", "/me   ", "/meow hello", "/ban pond_guest", "/help"] {
        assert!(
            desktop
                .try_invoke(
                    "send_chat_message",
                    json!({
                        "selection":"active", "text":draft
                    })
                )
                .is_err(),
            "non-message commands must not be sent as public text"
        );
    }
}
