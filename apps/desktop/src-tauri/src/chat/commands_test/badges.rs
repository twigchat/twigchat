use super::*;

#[tokio::test]
async fn a_regular_viewer_can_read_global_and_channel_badge_versions() {
    let mut server = Server::new_async().await;
    let workspace = tempfile::tempdir().unwrap();
    let desktop = Desktop::launch(
        workspace.path(),
        &server,
        &"ws://127.0.0.1:1".parse().unwrap(),
    );
    assert!(
        desktop
            .try_invoke("get_chat_badges", json!({"viewerId":"42"}))
            .is_err()
    );
    desktop.sign_in_as("42").await;

    for (broadcaster, endpoint, set) in [
        (None, "/helix/chat/badges/global", "moderator"),
        (
            Some("19"),
            "/helix/chat/badges?broadcaster_id=19",
            "subscriber",
        ),
    ] {
        let src = format!("https://static-cdn.jtvnw.net/badges/v1/{set}/1");
        let response = server
            .mock("GET", endpoint)
            .match_header("Client-Id", "client")
            .match_header("Authorization", "Bearer access")
            .with_body(
                json!({"data":[{"set_id":set,"versions":[
                    {"id":"1","title":"First","image_url_1x":src},
                {"id":"2","title":"Second","image_url_1x":"https://example.com/image"},
                {"id":"3","title":"Missing artwork"}
                ]}]})
                .to_string(),
            )
            .expect(1)
            .create_async()
            .await;
        let catalogue = desktop.invoke(
            "get_chat_badges",
            json!({"viewerId":"42","broadcasterId":broadcaster}),
        );
        assert_eq!(
            catalogue,
            json!({ format!("{set}/1"): {"title":"First","src":src} })
        );
        response.assert_async().await;
    }
}
