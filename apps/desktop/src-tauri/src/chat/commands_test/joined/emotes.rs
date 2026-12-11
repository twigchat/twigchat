use super::*;

async fn read_message(
    desktop: &mut Desktop,
    socket: &mut WebSocketStream<TcpStream>,
    id: &str,
    body: &str,
    tags: &str,
) -> Value {
    socket.send(Message::text(format!("@id={id};room-id=19;user-id=11;display-name=Fern;tmi-sent-ts=1795890600000;{tags} :fern!f@f PRIVMSG #pond :{body}\r\n"))).await.unwrap();
    desktop.next_update().await["update"].clone()
}

#[tokio::test]
async fn signed_in_public_reader_uses_the_same_verified_native_emotes_as_guest_reading() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = Server::new_async().await;
    let (mut desktop, wire, _) = launch(directory.path(), &server).await;
    desktop.sign_in_as("42").await;
    open(&mut desktop, &mut server, "pond", "19", "first").await;
    let mut socket = welcome(&wire, &[("pond", "19")]).await;
    assert_eq!(desktop.next_update().await["update"]["kind"], "joined");
    let expected = emote_replay();
    let body = expected["text"].as_str().unwrap();
    let tags = "emotes=25:5-9,23-27/1902:11-15";
    for (id, body) in [
        ("plain", body.to_owned()),
        ("action", format!("\x01ACTION {body}\x01")),
    ] {
        let update = read_message(&mut desktop, &mut socket, id, &body, tags).await;
        assert_eq!(update["text"], expected["text"]);
        assert_eq!(update["fragments"], expected["guest"]);
        assert_eq!(update["action"].as_bool().unwrap_or(false), id == "action");
    }
    let plain = read_message(&mut desktop, &mut socket, "no-marker", "Kappa", "").await;
    assert!(
        plain["fragments"]
            .as_array()
            .unwrap()
            .iter()
            .all(|part| part["kind"] == "text")
    );
    let invalid = read_message(
        &mut desktop,
        &mut socket,
        "wrong-range",
        "Kappa",
        "emotes=25:99-120",
    )
    .await;
    assert!(invalid.get("fragments").is_none());
}
