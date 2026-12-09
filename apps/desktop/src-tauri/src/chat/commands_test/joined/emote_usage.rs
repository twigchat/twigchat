use super::*;

#[tokio::test]
async fn confirmed_emote_usage_survives_reopening_the_workspace() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = Server::new_async().await;
    let (mut desktop, wire, _) = launch(directory.path(), &server).await;
    assert_eq!(desktop.invoke("get_emote_usage", json!({})), json!({}));
    desktop.sign_in_as("42").await;
    let _subscriptions = subscriptions(&mut server, "42", "ranking", "", 5).await;
    open(&mut desktop, &mut server, "pond", "19", "active").await;
    let _socket = welcome(&wire, "ranking").await;
    assert_eq!(desktop.next_update().await["update"]["kind"], "joined");

    let text = "Keepo Keepo ordinary Kappa";
    let args = json!({"selection":"active","text":text,"emoteNames":["Keepo","Keepo","Kappa"]});
    let accepted = server
        .mock("POST", "/helix/chat/messages")
        .match_body(Matcher::Json(
            json!({"sender_id":"42","broadcaster_id":"19","message":text}),
        ))
        .with_body(r#"{"data":[{"is_sent":true,"message_id":"sent-1"}]}"#)
        .create_async()
        .await;
    let receipt = desktop.invoke("send_chat_message", args.clone());
    let counts = json!({"Keepo":2,"Kappa":1});
    assert_eq!(receipt["emoteUsage"], counts);
    accepted.assert_async().await;
    accepted.remove_async().await;

    for (expected, response) in [
        (
            "rejected",
            json!({"is_sent":false,"drop_reason":{"code":"msg_rejected"}}),
        ),
        (
            "held",
            json!({"is_sent":false,"drop_reason":{"code":"automod_held"}}),
        ),
        ("unknown", json!({"is_sent":true})),
    ] {
        let mock = server
            .mock("POST", "/helix/chat/messages")
            .with_body(json!({"data":[response]}).to_string())
            .create_async()
            .await;
        assert_eq!(
            desktop.invoke("send_chat_message", args.clone())["kind"],
            expected
        );
        mock.assert_async().await;
        mock.remove_async().await;
    }
    drop(desktop);

    let (reopened, _, _) = launch(directory.path(), &server).await;
    assert_eq!(reopened.invoke("get_emote_usage", json!({})), counts);
    let late = reopened.invoke(
        "record_emote_usage",
        json!({"emoteNames":["Keepo","Karma"]}),
    );
    assert_eq!(late, json!({"Keepo":3, "Karma":1}));
    assert_eq!(
        reopened.invoke("get_emote_usage", json!({})),
        json!({"Keepo":3,"Kappa":1,"Karma":1})
    );
    let statistics = reopened.invoke("get_chat_statistics", json!({}));
    let sent: u64 = statistics["days"]
        .as_array()
        .unwrap()
        .iter()
        .map(|day| day["count"].as_u64().unwrap())
        .sum();
    assert_eq!(sent, 1, "only the single confirmed send counts");
    assert_eq!(
        statistics["favoriteEmotes"],
        json!([
            {"name":"Keepo","count":3}, {"name":"Kappa","count":1}, {"name":"Karma","count":1}
        ])
    );
    let isolated = tempfile::tempdir().unwrap();
    let (fresh, _, _) = launch(isolated.path(), &server).await;
    assert_eq!(fresh.invoke("get_emote_usage", json!({})), json!({}));
    let fresh_statistics = fresh.invoke("get_chat_statistics", json!({}));
    assert_eq!(fresh_statistics["favoriteEmotes"], json!([]));
    assert!(
        fresh_statistics["days"]
            .as_array()
            .unwrap()
            .iter()
            .all(|day| day["count"] == 0)
    );
}
