use super::*;

#[tokio::test]
async fn commands_saved_while_signed_out_survive_a_desktop_restart() {
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new_async().await;
    let socket = Url::parse("ws://127.0.0.1:1").unwrap();
    let open = || Desktop::launch(directory.path(), &server, &socket);
    let desktop = open();
    let text = "  Kappa <3\n!gg 🐸 ";
    let args = json!({"command": "!xd", "text": text});
    let saved = json!({"!xd": text});
    assert_eq!(desktop.invoke("get_notepad", json!({})), json!({}));
    assert_eq!(desktop.invoke("edit_notepad", args.clone()), saved);
    assert!(desktop.try_invoke("edit_notepad", args).is_err());
    drop(desktop);

    let reopened = open();
    reopened.sign_in_as("42").await;
    assert_eq!(reopened.invoke("get_notepad", json!({})), saved);
    assert_eq!(
        reopened.invoke("edit_notepad", json!({"command": "!xd"})),
        json!({})
    );
    assert_eq!(reopened.invoke("get_notepad", json!({})), json!({}));
}
