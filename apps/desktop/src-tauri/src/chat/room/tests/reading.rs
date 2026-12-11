use super::highlights::accept_irc;
use super::*;

#[tokio::test]
async fn a_channel_ban_keeps_public_reading_and_blocks_further_sends() {
    let mut chat = Conversation::join().await;
    chat.socket.send(Message::text("@room-id=19;target-user-id=42;tmi-sent-ts=1795890600000 :tmi.twitch.tv CLEARCHAT #pond :riverfern\r\n")).await.unwrap();
    assert_eq!(chat.next_update().await["update"]["kind"], "banned");
    assert_eq!(
        chat.next_update().await["update"],
        json!({"kind":"read-only","reason":"banned"})
    );
    assert_eq!(chat.next_update().await["update"]["kind"], "clear-sender");
    chat.socket.send(Message::text(concat!(
        "@id=after-ban;room-id=19;user-id=8;display-name=Creek;tmi-sent-ts=1795890600000 :creek!c@c PRIVMSG #pond :Still reading\r\n",
        "@room-id=19;target-msg-id=after-ban;tmi-sent-ts=1795890601000 :tmi.twitch.tv CLEARMSG #pond :Still reading\r\n"
    ))).await.unwrap();
    assert_eq!(chat.next_update().await["update"]["text"], "Still reading");
    assert_eq!(chat.next_update().await["update"]["kind"], "delete");
    let sends = chat
        .http
        .mock("POST", "/helix/chat/messages")
        .expect(0)
        .create_async()
        .await;
    assert_eq!(chat.send("A saved draft").await["kind"], "rejected");
    sends.assert_async().await;
    chat.room.close();
    timeout(WAIT, &mut chat.session).await.unwrap().unwrap();
}

#[tokio::test]
async fn a_public_room_reconnects_without_subscriptions_and_honors_public_denial() {
    let mut chat = Conversation::join().await;
    chat.socket.close(None).await.unwrap();
    let mut restored = accept_irc(&chat.wire, "19").await;
    assert_eq!(chat.next_update().await["update"]["kind"], "joined");
    restored.send(Message::text("@id=next;room-id=19;user-id=8;display-name=Creek;tmi-sent-ts=1795890601000 :creek!c@c PRIVMSG #pond :After reconnect\r\n")).await.unwrap();
    assert_eq!(
        chat.next_update().await["update"]["text"],
        "After reconnect"
    );
    restored
        .send(Message::text(
            "@msg-id=no_permission :tmi.twitch.tv NOTICE #pond :Denied\r\n",
        ))
        .await
        .unwrap();
    assert_eq!(chat.next_update().await["update"]["kind"], "inaccessible");
    timeout(WAIT, &mut chat.session).await.unwrap().unwrap();
}

#[tokio::test]
async fn public_reconnect_rejects_a_different_room_identity() {
    let mut chat = Conversation::join().await;
    chat.socket.close(None).await.unwrap();
    let mut impostor = accept_irc(&chat.wire, "99").await;
    let _ = impostor.send(Message::text("@id=wrong;room-id=99;user-id=8;display-name=Creek;tmi-sent-ts=1795890601000 :creek!c@c PRIVMSG #pond :Wrong room\r\n")).await;
    assert_eq!(chat.next_update().await["update"]["kind"], "unverified");
    timeout(WAIT, &mut chat.session).await.unwrap().unwrap();
    assert!(chat.updates.try_recv().is_err());
}

#[tokio::test]
async fn a_send_side_ban_keeps_reading_until_the_viewer_changes() {
    let mut chat = Conversation::join().await;
    let banned = chat.http.mock("POST", "/helix/chat/messages")
        .with_body(r#"{"data":[{"is_sent":false,"drop_reason":{"code":"user_banned","message":"Banned from this channel."}}]}"#)
        .expect(1).create_async().await;
    assert_eq!(chat.send("A draft").await["kind"], "banned");
    assert_eq!(chat.next_update().await["update"]["kind"], "banned");
    assert_eq!(chat.next_update().await["update"]["kind"], "read-only");
    chat.socket.send(Message::text("@id=live;room-id=19;user-id=8;display-name=Creek;tmi-sent-ts=1795890600000 :creek!c@c PRIVMSG #pond :Still reading\r\n")).await.unwrap();
    assert_eq!(chat.next_update().await["update"]["id"], "live");
    chat.accounts.remembered.forget("42").await.unwrap();
    timeout(WAIT, &mut chat.session).await.unwrap().unwrap();
    assert!(!chat.room.deliver_public(ChatUpdate::Joined));
    assert_eq!(chat.send("Stale draft").await["kind"], "rejected");
    banned.assert_async().await;
}

#[tokio::test]
async fn a_viewer_timeout_does_not_permanently_disable_the_composer() {
    let mut chat = Conversation::join().await;
    chat.socket.send(Message::text("@room-id=19;target-user-id=42;ban-duration=30;tmi-sent-ts=1795890600000 :tmi.twitch.tv CLEARCHAT #pond :riverfern\r\n")).await.unwrap();
    assert_eq!(chat.next_update().await["update"]["kind"], "clear-sender");
    assert!(matches!(*chat.room.access.lock().unwrap(), Access::Joined));
    chat.room.close();
    timeout(WAIT, &mut chat.session).await.unwrap().unwrap();
}
