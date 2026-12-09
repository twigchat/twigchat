use super::*;

#[tokio::test]
async fn account_changes_and_restarts_keep_workspace_filters() {
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new_async().await;
    let socket = Url::parse("ws://127.0.0.1:1").unwrap();
    let open = |path: &Path| Desktop::launch(path, &server, &socket);
    let desktop = open(directory.path());
    let defaults = json!({"terms": [], "users": [], "weebFilter": false});
    let saved = json!({"terms": ["spoiler"], "users": ["nightbot"], "weebFilter": true});

    assert_eq!(desktop.invoke("get_chat_filters", json!({})), defaults);
    desktop.invoke("save_chat_filters", json!({"filters": saved}));
    drop(desktop);

    let reopened = open(directory.path());
    reopened.sign_in_as("42").await;
    assert_eq!(reopened.invoke("get_chat_filters", json!({})), saved);
    assert!(
        reopened
            .try_invoke(
                "save_chat_filters",
                json!({"filters": {"users": "invalid"}})
            )
            .is_err()
    );
    assert_eq!(reopened.invoke("get_chat_filters", json!({})), saved);
    let separate = tempfile::tempdir().unwrap();
    assert_eq!(
        open(separate.path()).invoke("get_chat_filters", json!({})),
        defaults
    );
}
