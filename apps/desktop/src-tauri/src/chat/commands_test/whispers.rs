use super::*;
use mockito::Matcher;

#[tokio::test]
async fn whispers_require_the_current_grant_and_only_post_to_the_private_endpoint() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = Server::new_async().await;
    let desktop = Desktop::launch(
        directory.path(),
        &server,
        &"ws://127.0.0.1:1".parse().unwrap(),
    );
    desktop.sign_in_as("42").await;
    let account = &desktop.app.state::<Arc<Accounts>>().remembered;
    let mut args = json!({"viewerId":"42", "generation":account.generation(), "recipientId":"71", "text":"private"});
    assert!(desktop.try_invoke("send_whisper", args.clone()).is_err());

    let mut grant = viewer_session("42");
    grant.viewer.can_whisper = true;
    account
        .remember_after_consent(grant, Some("42"))
        .await
        .unwrap();
    args["generation"] = json!(account.generation());
    let posted = server
        .mock("POST", "/helix/whispers")
        .match_query(Matcher::AllOf(vec![
            Matcher::UrlEncoded("from_user_id".into(), "42".into()),
            Matcher::UrlEncoded("to_user_id".into(), "71".into()),
        ]))
        .match_header("authorization", "Bearer access")
        .match_body(Matcher::Json(json!({"message":"private"})))
        .with_status(204)
        .expect(1)
        .create_async()
        .await;
    let public = server
        .mock("POST", "/helix/chat/messages")
        .expect(0)
        .create_async()
        .await;
    let lookup = server
        .mock("GET", "/helix/users")
        .match_query(Matcher::UrlEncoded("login".into(), "fern".into()))
        .with_body(r#"{"data":[{"id":"71","login":"fern","display_name":"Fern"}]}"#)
        .create_async()
        .await;
    assert_eq!(
        desktop.invoke(
            "resolve_whisper_recipient",
            json!({"viewerId":"42","generation":account.generation(),"login":"Fern"})
        )["id"],
        "71"
    );
    desktop.invoke("send_whisper", args.clone());
    args["generation"] = json!(account.generation() + 1);
    assert!(desktop.try_invoke("send_whisper", args).is_err());
    assert_eq!(
        desktop.try_invoke(
            "send_chat_message",
            json!({"selection":"room","text":" /W fern private"})
        ),
        Err(json!("Open the whisper to send this message privately."))
    );
    lookup.assert_async().await;
    posted.assert_async().await;
    public.assert_async().await;
}
