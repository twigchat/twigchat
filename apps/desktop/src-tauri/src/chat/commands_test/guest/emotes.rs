use super::*;

async fn read_message(
    desktop: &mut Desktop,
    socket: &mut WebSocketStream<TcpStream>,
    id: &str,
    tag: &str,
    body: &str,
) -> Value {
    let line = format!(
        "@id={id};room-id=19;user-id=6;tmi-sent-ts=1000{tag} :fern!f@f PRIVMSG #pond :{body}"
    );
    socket.send(Message::text(line)).await.unwrap();
    desktop.next_update().await["update"].clone()
}

#[tokio::test]
async fn verified_guest_reads_twitch_emotes_in_message_order() {
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new_async().await;
    let peer = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("ws://{}", peer.local_addr().unwrap())
        .parse()
        .unwrap();
    let mut desktop = Desktop::launch(directory.path(), &server, &endpoint);
    desktop
        .app
        .state::<Arc<Accounts>>()
        .remembered
        .check_due()
        .await;
    let mut socket = open_reader(&desktop, &peer, "reader", "pond", None).await;
    verify(&mut desktop, &mut socket, "pond", "19").await;

    let expected = emote_replay();
    let body = expected["text"].as_str().unwrap();
    let action = format!("\x01ACTION {body}\x01");
    for (id, wire_body) in [("chat", body), ("action", action.as_str())] {
        let update = read_message(
            &mut desktop,
            &mut socket,
            id,
            ";emotes=25:5-9,23-27/1902:11-15",
            wire_body,
        )
        .await;
        assert_eq!(update["text"], body, "{id}");
        assert_eq!(update["action"] == true, id == "action", "{id}");
        assert_eq!(update["fragments"], expected["guest"], "{id}");
    }

    let update = read_message(
        &mut desktop,
        &mut socket,
        "edges",
        ";emotes=25:0-4",
        "Kappa!  ",
    )
    .await;
    assert_eq!(update["text"], "Kappa!  ");
    assert_eq!(
        update["fragments"],
        json!([
            expected["guest"][1], {"kind":"text","text":"!  "}
        ])
    );

    // Without marked Twitch emotes the whole guest message is eligible for channel emotes.
    for (id, tag) in [("missing", ""), ("empty", ";emotes=")] {
        let update = read_message(&mut desktop, &mut socket, id, tag, &action).await;
        assert_eq!(update["text"], body, "{id}");
        assert_eq!(
            update["fragments"],
            json!([{"kind":"text", "text":body}]),
            "{id}"
        );
    }
    let src = "https://media4.giphy.com/media/wave/giphy.gif?cid=fixture&tag=a%2Fb";
    let mixed = "🐸 Kappa [Wave GIF] [Hi GIF]!";
    let update = read_message(
        &mut desktop,
        &mut socket,
        "gifs",
        &format!(";emotes=25:2-6;gifs=19-26|hi|https://example.org/hi.gif,8-17|wave|{src}"),
        mixed,
    )
    .await;
    assert_eq!(update["text"], mixed);
    assert_eq!(
        update["fragments"],
        json!([
            {"kind":"text","text":"🐸 "}, expected["guest"][1], {"kind":"text","text":" "},
            {"kind":"gif","text":"[Wave GIF]","src":src}, {"kind":"text","text":" "},
            {"kind":"literal","text":"[Hi GIF]"}, {"kind":"text","text":"!"}
        ])
    );
    for (id, tag) in [
        ("missing-id", ";emotes=:5-9"),
        ("malformed", ";emotes=25:5-9/1902:"),
        ("non-decimal", ";emotes=25:+5-9"),
        ("reversed", ";emotes=25:9-5"),
        ("overlap", ";emotes=25:5-9/1902:9-11"),
        ("out-of-bounds", ";emotes=25:5-9,23-28"),
        ("overflow", ";emotes=25:5-18446744073709551615"),
        (
            "gif-overlap",
            ";emotes=25:5-9;gifs=8-12|wave|https://media.giphy.com/wave.gif",
        ),
        (
            "gif-outside-message",
            ";gifs=0-999|wave|https://media.giphy.com/wave.gif",
        ),
    ] {
        let update = read_message(&mut desktop, &mut socket, id, tag, &action).await;
        assert_eq!(update["text"], body, "{id}");
        assert!(update.get("fragments").is_none(), "{id}");
    }
}
