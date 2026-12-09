use super::*;

async fn read_message(
    desktop: &mut Desktop,
    socket: &mut WebSocketStream<TcpStream>,
    id: &str,
    message: Value,
) -> Value {
    notification(
        socket,
        "19",
        "19-channel.chat.message",
        "channel.chat.message",
        id,
        json!({
            "chatter_user_id": "11", "chatter_user_name": "Fern",
            "message_id": id, "message": message
        }),
    )
    .await;
    desktop.next_update().await["update"].clone()
}

#[tokio::test]
async fn signed_in_reader_preserves_text_and_only_displays_verified_emotes() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = Server::new_async().await;
    let (mut desktop, wire, _) = launch(directory.path(), &server).await;
    desktop.sign_in_as("42").await;
    let creates = subscriptions(&mut server, "42", "reader", "", 5).await;
    open(&mut desktop, &mut server, "pond", "19", "first").await;
    let mut socket = welcome(&wire, "reader").await;
    assert_eq!(desktop.next_update().await["update"]["kind"], "joined");
    creates.assert_async().await;

    verify_guest_equivalent(&mut desktop, &mut socket).await;
    let src = "https://media4.giphy.com/media/wave/giphy.gif?cid=fixture&tag=a%2Fb";
    let update = read_message(&mut desktop, &mut socket, "gifs", json!({
        "text":"🐸 [Wave GIF] [Hi GIF]",
        "fragments":[
            {"type":"text","text":"🐸 "},
            {"type":"gif","text":"[Wave GIF]","gif":{"id":"wave","url":src}},
            {"type":"text","text":" "},
            {"type":"gif","text":"[Hi GIF]","gif":{"id":"hi","url":"https://example.org/hi.gif"}}
        ]
    })).await;
    assert_eq!(update["text"], "🐸 [Wave GIF] [Hi GIF]");
    assert_eq!(
        update["fragments"],
        json!([
            {"kind":"text","text":"🐸 "},
            {"kind":"gif","text":"[Wave GIF]","src":src},
            {"kind":"text","text":" "},
            {"kind":"literal","text":"[Hi GIF]"}
        ])
    );

    let body = "🐸 e\u{301}  Kappa Kappa Keepo @Pond Cheer1!";
    let update = read_message(&mut desktop, &mut socket, "action", json!({
        "text": format!("\x01ACTION {body}\x01"),
        "fragments": [
            {"type":"text", "text":"🐸 e\u{301}  Kappa "},
            {"type":"emote", "text":"Kappa", "emote":{"id":"25","format":["static","animated"]}},
            {"type":"text", "text":" "},
            {"type":"emote", "text":"Keepo", "emote":{"id":"1902","format":["static"]}},
            {"type":"text", "text":" "},
            {"type":"mention", "text":"@Pond", "mention":{"user_id":"42"}},
            {"type":"text", "text":" "},
            {"type":"cheermote", "text":"Cheer1"},
            {"type":"text", "text":"!"}
        ]
    })).await;

    assert_eq!(update["text"], body);
    assert_eq!(update["action"], true);
    assert_eq!(update["mentionedUserIds"], json!(["42"]));
    assert_eq!(
        update["fragments"],
        json!([
            {"kind":"text", "text":"🐸 e\u{301}  Kappa "},
            {"kind":"emote", "text":"Kappa",
             "src":"https://static-cdn.jtvnw.net/emoticons/v2/25/animated/dark/1.0", "srcset":"https://static-cdn.jtvnw.net/emoticons/v2/25/animated/dark/1.0 28w, https://static-cdn.jtvnw.net/emoticons/v2/25/animated/dark/2.0 56w, https://static-cdn.jtvnw.net/emoticons/v2/25/animated/dark/3.0 112w", "previewSrc":"https://static-cdn.jtvnw.net/emoticons/v2/25/animated/dark/3.0",
             "fallbackSrc":"https://static-cdn.jtvnw.net/emoticons/v2/25/static/dark/1.0"},
            {"kind":"text", "text":" "},
            {"kind":"emote", "text":"Keepo",
             "src":"https://static-cdn.jtvnw.net/emoticons/v2/1902/static/dark/1.0", "srcset":"https://static-cdn.jtvnw.net/emoticons/v2/1902/static/dark/1.0 28w, https://static-cdn.jtvnw.net/emoticons/v2/1902/static/dark/2.0 56w, https://static-cdn.jtvnw.net/emoticons/v2/1902/static/dark/3.0 112w", "previewSrc":"https://static-cdn.jtvnw.net/emoticons/v2/1902/static/dark/3.0"},
            {"kind":"text", "text":" "},
            {"kind":"literal", "text":"@Pond"},
            {"kind":"text", "text":" "},
            {"kind":"literal", "text":"Cheer1"},
            {"kind":"text", "text":"!"}
        ])
    );

    for (id, message) in [
        ("missing-fragments", json!({"text":"Kappa"})),
        (
            "missing-emote",
            json!({"text":"Kappa","fragments":[{"type":"emote","text":"Kappa"}]}),
        ),
        (
            "body-mismatch",
            json!({"text":"Kappa!","fragments":[
                {"type":"emote","text":"Kappa","emote":{"id":"25","format":["static"]}}
            ]}),
        ),
        (
            "incomplete-action",
            json!({"text":"\x01ACTION Kappa","fragments":[{"type":"text","text":"Kappa"}]}),
        ),
    ] {
        let original = message["text"].clone();
        let update = read_message(&mut desktop, &mut socket, id, message).await;
        assert_eq!(update["text"], original, "{id}");
        assert!(update.get("fragments").is_none(), "{id}");
    }
}

async fn verify_guest_equivalent(desktop: &mut Desktop, socket: &mut WebSocketStream<TcpStream>) {
    let expected = emote_replay();
    let body = expected["text"].as_str().unwrap();
    let fragments = json!([
        {"type":"text", "text":"🐸 e\u{301} "},
        {"type":"emote", "text":"Kappa", "emote":{"id":"25", "format":["static"]}},
        {"type":"text", "text":" "},
        {"type":"emote", "text":"Keepo", "emote":{"id":"1902", "format":["static"]}},
        {"type":"text", "text":" Kappa "},
        {"type":"emote", "text":"Kappa", "emote":{"id":"25", "format":["static"]}}
    ]);
    let action = format!("\x01ACTION {body}\x01");
    for (id, wire_body) in [("shared-chat", body), ("shared-action", action.as_str())] {
        let message = json!({"text": wire_body, "fragments": fragments});
        let update = read_message(desktop, socket, id, message).await;
        assert_eq!(update["text"], body, "{id}");
        assert_eq!(update["fragments"], expected["signedIn"], "{id}");
    }
}
