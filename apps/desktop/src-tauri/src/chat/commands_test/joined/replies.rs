use super::*;

#[tokio::test]
async fn a_reply_names_the_selected_message_even_inside_an_existing_thread() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = Server::new_async().await;
    let (mut desktop, wire, _) = launch(directory.path(), &server).await;
    desktop.sign_in_as("42").await;
    open(&mut desktop, &mut server, "pond", "19", "active").await;
    let mut socket = welcome(&wire, &[("pond", "19")]).await;
    assert_eq!(desktop.next_update().await["update"]["kind"], "joined");

    socket.send(Message::text("@id=selected;room-id=19;user-id=11;display-name=Fern;tmi-sent-ts=1795890600000;reply-parent-msg-id=previous;reply-thread-parent-msg-id=root;reply-parent-user-id=42;reply-parent-display-name=River;reply-parent-msg-body=Same\\shere :fern!f@f PRIVMSG #pond :@River I agree\r\n")).await.unwrap();
    let incoming = &desktop.next_update().await["update"];
    assert_eq!(
        incoming["replyParent"],
        json!({"id":"previous","threadId":"root","senderId":"42","senderName":"River","text":"Same here"})
    );
    assert_eq!(incoming["text"], "@River I agree");

    let expected = server.mock("POST", "/helix/chat/messages")
        .match_body(Matcher::Json(json!({
            "broadcaster_id":"19", "sender_id":"42", "message":"🐸  Yes!", "reply_parent_message_id":"selected"
        })))
        .with_body(r#"{"data":[{"is_sent":true,"message_id":"my-reply"}]}"#)
        .expect(1).create_async().await;
    let receipt = desktop.invoke(
        "send_chat_message",
        json!({
            "selection":"active", "text":"🐸  Yes!", "replyParentMessageId":incoming["id"]
        }),
    );
    assert_eq!(receipt["id"], "my-reply");
    let statistics = desktop.invoke("get_chat_statistics", json!({}));
    let sent: u64 = statistics["days"]
        .as_array()
        .unwrap()
        .iter()
        .map(|day| day["count"].as_u64().unwrap())
        .sum();
    assert_eq!(
        sent, 1,
        "the incoming message and sending a plain-text reply count as one send"
    );
    expected.assert_async().await;
}
