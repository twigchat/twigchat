use super::*;

#[tokio::test]
async fn appearance_survives_restart_and_belongs_to_the_windows_workspace() {
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new_async().await;
    let socket = Url::parse("ws://127.0.0.1:1").unwrap();
    let open = |path: &Path| Desktop::launch(path, &server, &socket);
    let desktop = open(directory.path());
    let defaults = json!({"layout":"stacked", "showAvatars":true, "moderatorBadgesOnly":false,"fontSizePercent":100,"emoteSizePercent":100,"loadRecentChatHistory":false,"repeatIntervalMs":1500,"messageQueueDelayMs":500});
    let saved = json!({"layout":"inline", "showAvatars":false, "moderatorBadgesOnly":true,"fontSizePercent":145,"emoteSizePercent":175,"loadRecentChatHistory":true,"repeatIntervalMs":1000,"messageQueueDelayMs":0});
    assert_eq!(desktop.invoke("get_chat_appearance", json!({})), defaults);
    std::fs::write(
        directory.path().join("chat-appearance.json"),
        br#"{"layout":"inline","showAvatars":false,"twitchRecentMessages":true}"#,
    )
    .unwrap();
    assert_eq!(
        desktop.invoke("get_chat_appearance", json!({})),
        json!({"layout":"inline", "showAvatars":false, "moderatorBadgesOnly":false,"fontSizePercent":100,"emoteSizePercent":100,"loadRecentChatHistory":false,"repeatIntervalMs":1500,"messageQueueDelayMs":500})
    );
    desktop.invoke("save_chat_appearance", json!({"appearance": saved}));
    drop(desktop);

    let reopened = open(directory.path());
    reopened.sign_in_as("42").await;
    assert_eq!(reopened.invoke("get_chat_appearance", json!({})), saved);
    assert!(
        reopened
            .try_invoke(
                "save_chat_appearance",
                json!({"appearance":{"repeatIntervalMs":999}})
            )
            .is_err()
    );
    assert!(
        reopened
            .try_invoke(
                "save_chat_appearance",
                json!({"appearance":{"messageQueueDelayMs":-1}})
            )
            .is_err()
    );
    assert!(
        reopened
            .try_invoke(
                "save_chat_appearance",
                json!({"appearance":{"layout":"unknown"}})
            )
            .is_err()
    );
    assert_eq!(reopened.invoke("get_chat_appearance", json!({})), saved);
    let separate = tempfile::tempdir().unwrap();
    assert_eq!(
        open(separate.path()).invoke("get_chat_appearance", json!({})),
        defaults
    );
}
