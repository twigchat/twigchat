use super::*;
use futures_util::StreamExt;

pub(super) async fn read_irc(socket: &mut WebSocketStream<TcpStream>) -> String {
    timeout(WAIT, socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap()
        .into_text()
        .unwrap()
        .to_string()
}

pub(super) async fn accept_irc(wire: &TcpListener, room_id: &str) -> WebSocketStream<TcpStream> {
    accept_irc_login(wire, "pond", room_id).await
}

pub(super) async fn accept_irc_login(
    wire: &TcpListener,
    login: &str,
    room_id: &str,
) -> WebSocketStream<TcpStream> {
    let (stream, _) = timeout(WAIT, wire.accept()).await.unwrap().unwrap();
    let mut socket = accept_async(stream).await.unwrap();
    assert!(read_irc(&mut socket).await.contains("twitch.tv/tags"));
    assert_eq!(read_irc(&mut socket).await, "PASS SCHMOOPIIE");
    assert!(read_irc(&mut socket).await.starts_with("NICK justinfan"));
    socket
        .send(Message::text(":tmi.twitch.tv 001 guest :Welcome\r\n"))
        .await
        .unwrap();
    assert_eq!(read_irc(&mut socket).await, format!("JOIN #{login}"));
    if room_id.is_empty() {
        return socket;
    }
    socket
        .send(Message::text(format!(
            "@room-id={room_id} :tmi.twitch.tv ROOMSTATE #{login}\r\n"
        )))
        .await
        .unwrap();
    socket
}

#[tokio::test]
async fn the_public_reader_keeps_first_message_color_and_precise_moderation_without_a_second_feed()
{
    let mut chat = Conversation::join().await;
    chat.socket.send(Message::text(concat!(
        "@id=first;room-id=19;user-id=8;display-name=Creek;color=#123456;first-msg=1;tmi-sent-ts=1795890600000 :creek!c@c PRIVMSG #pond :Evening!\r\n",
        "@room-id=19;target-user-id=8;ban-duration=60;tmi-sent-ts=1795890601000 :tmi.twitch.tv CLEARCHAT #pond :creek\r\n"
    ))).await.unwrap();
    let message = chat.next_update().await;
    assert_eq!(message["update"]["id"], "first");
    assert_eq!(message["update"]["highlight"], "first-message");
    assert_eq!(message["update"]["senderColor"], "#123456");
    let moderation = chat.next_update().await;
    assert_eq!(
        moderation["update"]["notice"]["text"],
        "creek has been timed out for 60s."
    );
    assert_eq!(moderation["update"]["notice"]["exact"], true);
    chat.room.close();
    timeout(WAIT, &mut chat.session).await.unwrap().unwrap();
}
