use super::*;
use mockito::Matcher;

#[tokio::test]
async fn search_twitch_channels_distinguishes_an_empty_page_from_an_unavailable_search() {
    let mut server = Server::new_async().await;
    let directory = tempfile::tempdir().unwrap();
    let desktop = Desktop::launch(
        directory.path(),
        &server,
        &"ws://127.0.0.1:1".parse().unwrap(),
    );
    let accounts = desktop.app.state::<Arc<Accounts>>();
    let args = json!({"viewerId":"42","query":"quietpond"});
    let empty = server
        .mock("GET", "/helix/search/channels")
        .match_query(Matcher::UrlEncoded("query".into(), "quietpond".into()))
        .with_body(r#"{"data":[]}"#)
        .expect(1)
        .create_async()
        .await;

    accounts.remembered.check_due().await;
    assert!(
        desktop
            .try_invoke("search_twitch_channels", args.clone())
            .is_err()
    );
    desktop.sign_in_as("42").await;
    assert!(
        desktop
            .try_invoke(
                "search_twitch_channels",
                json!({"viewerId":"93","query":"quietpond"})
            )
            .is_err()
    );

    assert_eq!(
        desktop.invoke("search_twitch_channels", args.clone()),
        json!([])
    );
    empty.assert_async().await;
    empty.remove_async().await;

    let offline = server
        .mock("GET", "/helix/search/channels")
        .match_query(Matcher::Any)
        .with_status(503)
        .create_async()
        .await;
    assert!(desktop.try_invoke("search_twitch_channels", args).is_err());
    offline.assert_async().await;
}

#[tokio::test]
async fn search_twitch_channels_returns_live_and_offline_profiles_for_the_signed_in_viewer() {
    let mut server = Server::new_async().await;
    let directory = tempfile::tempdir().unwrap();
    let desktop = Desktop::launch(
        directory.path(),
        &server,
        &"ws://127.0.0.1:1".parse().unwrap(),
    );
    desktop.sign_in_as("42").await;

    let lookup = server.mock("GET", "/helix/search/channels")
        .match_query(Matcher::AllOf(vec![
            Matcher::UrlEncoded("query".into(), "rIv".into()),
            Matcher::UrlEncoded("live_only".into(), "false".into()),
        ]))
        .match_header("client-id", "client")
        .match_header("authorization", "Bearer access")
        .with_body(json!({"data":[
            {"id":"19","broadcaster_login":"riverbank","display_name":"RiverBank","thumbnail_url":"https://example.org/19.png","is_live":true,"game_name":"Chess"},
            {"id":"21","broadcaster_login":"riverside","display_name":"Riverside","thumbnail_url":"","is_live":false,"title":"Last week's river walk","game_name":"Travel"},
            {"id":"87","broadcaster_login":"riverbed","display_name":"Riverbed","is_live":null}
        ]}).to_string())
        .create_async().await;

    assert_eq!(
        desktop.invoke(
            "search_twitch_channels",
            json!({"viewerId":"42","query":" rIv "})
        ),
        json!([
            {"id":"19","login":"riverbank","displayName":"RiverBank","avatarUrl":"https://example.org/19.png","isLive":true,"gameName":"Chess"},
            {"id":"21","login":"riverside","displayName":"Riverside","avatarUrl":"","isLive":false,"title":"Last week's river walk","gameName":"Travel"},
            {"id":"87","login":"riverbed","displayName":"Riverbed","avatarUrl":""}
        ])
    );
    lookup.assert_async().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn directory_reads_discard_a_reply_from_before_sign_out() {
    reply_after_sign_out(
        "search_twitch_channels",
        "/helix/search/channels",
        json!({"viewerId":"42","query":"river"}),
    )
    .await;
    reply_after_sign_out(
        "get_channel_streams",
        "/helix/streams",
        json!({"viewerId":"42","broadcasterIds":["19","21"]}),
    )
    .await;
}

async fn reply_after_sign_out(command: &str, endpoint: &str, args: Value) {
    let mut server = Server::new_async().await;
    let directory = tempfile::tempdir().unwrap();
    let desktop = Desktop::launch(
        directory.path(),
        &server,
        &"ws://127.0.0.1:1".parse().unwrap(),
    );
    let account = Arc::clone(&desktop.app.state::<Arc<Accounts>>().remembered);
    desktop.sign_in_as("42").await;

    let requested = Arc::new(tokio::sync::Notify::new());
    let (finish, resume) = std::sync::mpsc::channel();
    let resume = Mutex::new(resume);
    let waiting = Arc::clone(&requested);
    let lookup = server
        .mock("GET", endpoint)
        .match_query(Matcher::Any)
        .with_chunked_body(move |body| {
            waiting.notify_one();
            resume
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(5))
                .unwrap();
            body.write_all(br#"{"data":[]}"#)
        })
        .create_async()
        .await;

    let switch = tokio::spawn(async move {
        tokio::time::timeout(Duration::from_secs(5), requested.notified())
            .await
            .expect("Helix receives the pending directory request");
        account.forget("42").await.unwrap();
        account.remember(viewer_session("42")).await.unwrap();
        finish.send(()).unwrap();
    });
    let result = desktop.try_invoke(command, args);
    switch.await.unwrap();
    lookup.assert_async().await;
    assert!(
        result.is_err(),
        "a new sign-in invalidates an earlier {command}"
    );
}
