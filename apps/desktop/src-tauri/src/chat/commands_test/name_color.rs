use super::*;
use mockito::Matcher;

#[tokio::test]
async fn color_commands_read_and_update_only_the_current_viewer() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = Server::new_async().await;
    let desktop = Desktop::launch(
        directory.path(),
        &server,
        &"ws://127.0.0.1:1".parse().unwrap(),
    );
    desktop.sign_in_as("42").await;
    let generation = desktop.app.state::<Arc<Accounts>>().remembered.generation();
    let mut args = json!({"viewerId":"42","generation":generation,"color":null});
    let get = server
        .mock("GET", "/helix/chat/color")
        .match_query(Matcher::UrlEncoded("user_id".into(), "42".into()))
        .match_header("authorization", "Bearer access")
        .with_body(r##"{"data":[{"user_id":"42","color":"#00FF00"}]}"##)
        .expect(1)
        .create_async()
        .await;
    let put = server
        .mock("PUT", "/helix/chat/color")
        .match_query(Matcher::AllOf(vec![
            Matcher::UrlEncoded("user_id".into(), "42".into()),
            Matcher::UrlEncoded("color".into(), "dodger_blue".into()),
        ]))
        .match_header("authorization", "Bearer access")
        .with_status(204)
        .expect(1)
        .create_async()
        .await;
    let needs_consent = server
        .mock("PUT", "/helix/chat/color")
        .match_query(Matcher::UrlEncoded("color".into(), "red".into()))
        .with_status(401)
        .expect(1)
        .create_async()
        .await;
    assert_eq!(desktop.invoke("viewer_chat_color", args.clone()), "#00FF00");
    args["color"] = json!("DodgerBlue");
    assert_eq!(
        desktop.invoke("viewer_chat_color", args.clone()),
        "dodger_blue"
    );
    args["color"] = json!("twilight");
    assert!(
        desktop
            .try_invoke("viewer_chat_color", args.clone())
            .unwrap_err()
            .as_str()
            .unwrap()
            .contains("Choose a Twitch color")
    );
    args["color"] = json!("red");
    assert!(
        desktop
            .try_invoke("viewer_chat_color", args.clone())
            .unwrap_err()
            .as_str()
            .unwrap()
            .contains("Authorize this viewer again")
    );
    args["generation"] = json!(generation + 1);
    assert!(desktop.try_invoke("viewer_chat_color", args).is_err());
    for text in ["/color red", " /unknown private"] {
        assert_eq!(
            desktop.try_invoke("send_chat_message", json!({"selection":"room","text":text})),
            Err(json!("Choose a supported chat command."))
        );
    }
    get.assert_async().await;
    put.assert_async().await;
    needs_consent.assert_async().await;
}
