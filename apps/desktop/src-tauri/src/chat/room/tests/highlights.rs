use super::*;
use futures_util::StreamExt;

type IrcSocket = WebSocketStream<TcpStream>;

async fn read_irc(socket: &mut IrcSocket) -> String {
    timeout(WAIT, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap()
        .into_text()
        .unwrap()
        .to_string()
}

async fn join() -> (Conversation, IrcSocket) {
    let wire = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let guests = GuestReaders::new(&format!("ws://{}", wire.local_addr().unwrap()));
    let chat = Conversation::join_with_guests(Some(guests)).await;
    let (stream, _) = timeout(WAIT, wire.accept()).await.unwrap().unwrap();
    let mut irc = accept_async(stream).await.unwrap();
    assert!(read_irc(&mut irc).await.contains("twitch.tv/tags"));
    assert_eq!(read_irc(&mut irc).await, "PASS SCHMOOPIIE");
    assert!(read_irc(&mut irc).await.starts_with("NICK justinfan"));
    irc.send(Message::text(":tmi.twitch.tv 001 guest :Welcome\r\n"))
        .await
        .unwrap();
    assert_eq!(read_irc(&mut irc).await, "JOIN #pond");
    irc.send(Message::text(
        "@room-id=19 :tmi.twitch.tv ROOMSTATE #pond\r\n",
    ))
    .await
    .unwrap();
    (chat, irc)
}

async fn live_message(chat: &mut Conversation) {
    chat.socket.send(Message::text(json!({
        "metadata":{"message_id":"delivery-first","message_type":"notification","message_timestamp":"2026-11-28T18:30:00Z"},
        "payload":{
            "subscription":{"id":"channel.chat.message","type":"channel.chat.message","condition":{"broadcaster_user_id":"19","user_id":"42"}},
            "event":{"broadcaster_user_id":"19","chatter_user_id":"8","chatter_user_name":"Creek",
                "message_id":"first","message":{"text":"Evening!"},"message_type":"text","color":"#123456"}
        }
    }).to_string())).await.unwrap();
    let message = chat.next_update().await;
    assert_eq!(message["update"]["kind"], "message");
    assert_eq!(message["update"]["id"], "first");
    assert_eq!(message["update"]["senderColor"], "#123456");
}

async fn first_message_marker(chat: &mut Conversation, irc: &mut IrcSocket) {
    irc.send(Message::text("@id=first;room-id=19;user-id=8;display-name=Creek;first-msg=1;tmi-sent-ts=1795890600000 :creek!c@c PRIVMSG #pond :Evening!\r\n"))
        .await
        .unwrap();
    assert_eq!(
        chat.next_update().await["update"],
        json!({
            "kind":"message-highlight", "id":"first", "highlight":"first-message"
        })
    );
}

#[tokio::test]
async fn live_first_messages_keep_the_irc_marker_after_eventsub_delivery() {
    let (mut chat, mut irc) = join().await;
    live_message(&mut chat).await;
    first_message_marker(&mut chat, &mut irc).await;
}

#[tokio::test]
async fn live_first_messages_keep_the_irc_marker_before_eventsub_delivery() {
    let (mut chat, mut irc) = join().await;
    first_message_marker(&mut chat, &mut irc).await;
    live_message(&mut chat).await;
}

#[tokio::test]
async fn auxiliary_irc_ignores_ordinary_and_other_room_messages_and_keeps_moderation() {
    let (mut chat, mut irc) = join().await;
    irc.send(Message::text(concat!(
        "@id=other-room;room-id=20;user-id=8;first-msg=1;tmi-sent-ts=1000 :creek!c@c PRIVMSG #pond :Hello\r\n",
        "@id=other-channel;room-id=19;user-id=8;first-msg=1;tmi-sent-ts=1000 :creek!c@c PRIVMSG #elsewhere :Hello\r\n",
        "@id=ordinary;room-id=19;user-id=8;first-msg=0;tmi-sent-ts=1000 :creek!c@c PRIVMSG #pond :Hello\r\n",
        "@id=missing-flag;room-id=19;user-id=8;tmi-sent-ts=1000 :creek!c@c PRIVMSG #pond :Hello\r\n",
        "@room-id=19;target-user-id=8;ban-duration=60;tmi-sent-ts=2000 :tmi.twitch.tv CLEARCHAT #pond :creek\r\n",
        "PING :processed\r\n"
    ))).await.unwrap();
    let moderation = chat.next_update().await;
    assert_eq!(moderation["update"]["kind"], "clear-sender");
    assert_eq!(moderation["update"]["notice"]["exact"], true);
    assert_eq!(read_irc(&mut irc).await, "PONG :processed");
    assert!(chat.updates.try_recv().is_err());

    chat.room.close();
    timeout(WAIT, &mut chat.session).await.unwrap().unwrap();
    chat.room.deliver(ChatUpdate::MessageHighlight {
        id: "late".into(),
        highlight: crate::chat::MessageHighlight::FirstMessage,
    });
    assert!(chat.updates.try_recv().is_err());
}
