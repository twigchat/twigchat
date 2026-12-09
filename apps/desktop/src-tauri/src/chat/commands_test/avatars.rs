use super::*;

#[tokio::test]
async fn a_chatter_card_reads_public_profile_fields_with_the_selected_viewer() {
    let mut server = Server::new_async().await;
    let workspace = tempfile::tempdir().unwrap();
    let desktop = Desktop::launch(
        workspace.path(),
        &server,
        &"ws://127.0.0.1:1".parse().unwrap(),
    );
    let args = json!({"viewerId":"42","userId":"19"});
    assert!(
        desktop
            .try_invoke("get_chatter_profile", args.clone())
            .is_err()
    );
    desktop.sign_in_as("42").await;
    let reply = server
        .mock("GET", "/helix/users?id=19")
        .match_header("authorization", "Bearer access")
        .with_body(
            json!({"data":[{"id":"19","login":"river","display_name":"River",
            "description":"About the river","created_at":"2017-09-20T00:00:00Z",
            "broadcaster_type":"affiliate","profile_image_url":""}]})
            .to_string(),
        )
        .expect(1)
        .create_async()
        .await;
    let card = desktop.invoke("get_chatter_profile", args);
    assert_eq!(card["createdAt"], "2017-09-20T00:00:00Z");
    assert_eq!(card["broadcasterType"], "affiliate");
    assert_eq!(card["description"], "About the river");
    reply.assert_async().await;
    let by_login = server.mock("GET", "/helix/users?login=river")
        .with_body(json!({"data":[{"id":"19","login":"river","display_name":"River","description":"","created_at":"2017-09-20T00:00:00Z","broadcaster_type":"","profile_image_url":""}]}).to_string())
        .create_async().await;
    let mentioned = desktop.invoke(
        "get_chatter_profile",
        json!({"viewerId":"42","login":"river"}),
    );
    assert_eq!(mentioned["id"], card["id"]);
    by_login.assert_async().await;
}

#[tokio::test]
async fn profile_photos_use_one_viewer_lookup_and_respect_a_directory_rate_limit() {
    let mut server = Server::new_async().await;
    let workspace = tempfile::tempdir().unwrap();
    let desktop = Desktop::launch(
        workspace.path(),
        &server,
        &"ws://127.0.0.1:1".parse().unwrap(),
    );
    let args = json!({"viewerId":"42","userIds":["11","22","33","44"]});
    assert!(
        desktop
            .try_invoke("get_profile_avatars", args.clone())
            .is_err()
    );
    desktop.sign_in_as("42").await;

    let src = "https://static-cdn.jtvnw.net/profiles/river.png";
    let reset = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 60;
    let users = server
        .mock("GET", "/helix/users?id=11&id=22&id=33&id=44")
        .match_header("client-id", "client")
        .match_header("authorization", "Bearer access")
        .with_header("Ratelimit-Remaining", "0")
        .with_header("Ratelimit-Reset", &reset.to_string())
        .with_body(
            json!({"data":[
                {"id":"22","login":"river","profile_image_url":src},
                {"id":"11","login":"reed","profile_image_url":""},
                {"id":"33","login":"pond","profile_image_url":"https://example.org/avatar.png"},
                {"id":"55","login":"other","profile_image_url":src}
            ]})
            .to_string(),
        )
        .expect(1)
        .create_async()
        .await;
    assert_eq!(
        desktop.invoke("get_profile_avatars", args.clone()),
        json!({"avatars":{"22":src},"retryAt":reset})
    );
    assert_eq!(
        desktop.invoke("get_profile_avatars", args),
        json!({"retryAt":reset})
    );
    for ids in [vec![], vec![""], vec!["11", "11"], vec!["11"; 101]] {
        assert!(
            desktop
                .try_invoke(
                    "get_profile_avatars",
                    json!({"viewerId":"42","userIds":ids})
                )
                .is_err()
        );
    }
    users.assert_async().await;
}
