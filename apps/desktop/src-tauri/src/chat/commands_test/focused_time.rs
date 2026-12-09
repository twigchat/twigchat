use super::*;

#[tokio::test]
async fn closing_an_active_chat_saves_its_time_for_the_next_launch() {
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new_async().await;
    let socket = Url::parse("ws://127.0.0.1:1").unwrap();
    let open = || Desktop::launch(directory.path(), &server, &socket);
    let desktop = open();
    let elapsed = |app: &Desktop| {
        app.invoke("get_chat_statistics", json!({}))["focusedTime"]["byChannel"]["51"]["ms"]
            .as_u64()
            .unwrap_or_default()
    };
    assert_eq!(elapsed(&desktop), 0);
    desktop.invoke(
        "set_chat_focused",
        json!({ "channel": { "id": "51", "login": "pond" } }),
    );
    tokio::time::sleep(Duration::from_millis(50)).await;
    let running = elapsed(&desktop);
    assert!(running > 0);
    desktop.app.state::<Chat>().finish_chat_time();
    let saved = elapsed(&desktop);
    assert!(saved >= running);
    drop(desktop);

    let reopened = open();
    reopened.sign_in_as("42").await;
    assert_eq!(elapsed(&reopened), saved);
}
