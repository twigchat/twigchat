use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn changing_accounts_on_page_two_discards_the_whole_catalogue() {
    let mut server = Server::new_async().await;
    let workspace = tempfile::tempdir().unwrap();
    let desktop = Desktop::launch(
        workspace.path(),
        &server,
        &"ws://127.0.0.1:1".parse().unwrap(),
    );
    let account = Arc::clone(&desktop.app.state::<Arc<Accounts>>().remembered);
    let mut grant = viewer_session("42");
    grant.viewer.can_read_emotes = true;
    account.remember(grant).await.unwrap();
    let args = json!({"viewerId":"42","generation":account.generation(),"broadcasterId":"19"});

    let endpoint = "/helix/chat/emotes/user?user_id=42&broadcaster_id=19";
    let first = server
        .mock("GET", endpoint)
        .with_body(r#"{"data":[],"template":"first","pagination":{"cursor":"next"}}"#)
        .create_async()
        .await;
    let requested = Arc::new(tokio::sync::Notify::new());
    let waiting = Arc::clone(&requested);
    let (release, resume) = std::sync::mpsc::channel();
    let resume = Mutex::new(resume);
    let second = server
        .mock("GET", format!("{endpoint}&after=next").as_str())
        .with_chunked_body(move |body| {
            waiting.notify_one();
            resume
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(5))
                .unwrap();
            body.write_all(br#"{"data":[],"template":"second","pagination":{}}"#)
        })
        .create_async()
        .await;

    let switch = tokio::spawn(async move {
        tokio::time::timeout(Duration::from_secs(5), requested.notified())
            .await
            .unwrap();
        account.forget("42").await.unwrap();
        account.remember(viewer_session("87")).await.unwrap();
        release.send(()).unwrap();
    });
    assert!(desktop.try_invoke("get_viewer_emotes", args).is_err());
    switch.await.unwrap();
    first.assert_async().await;
    second.assert_async().await;
}

#[tokio::test]
async fn viewer_emotes_require_the_current_grant_and_return_all_pages_for_the_broadcaster() {
    let mut server = Server::new_async().await;
    let workspace = tempfile::tempdir().unwrap();
    let desktop = Desktop::launch(
        workspace.path(),
        &server,
        &"ws://127.0.0.1:1".parse().unwrap(),
    );
    let accounts = desktop.app.state::<Arc<Accounts>>();
    desktop.sign_in_as("42").await;
    let args = |generation| json!({"viewerId":"42","generation":generation,"broadcasterId":"19"});
    let old = accounts.remembered.generation();
    assert!(desktop.try_invoke("get_viewer_emotes", args(old)).is_err());

    accounts.remembered.forget("42").await.unwrap();
    let mut grant = viewer_session("42");
    grant.viewer.can_read_emotes = true;
    accounts.remembered.remember(grant).await.unwrap();
    assert!(desktop.try_invoke("get_viewer_emotes", args(old)).is_err());

    let emote = |name, id, owner, formats: &[&str]| {
        json!({"name":name,"id":id,"owner_id":owner,"format":formats,
               "theme_mode":["light","dark"],"scale":["1.0","2.0"]})
    };
    let page = |data: Vec<Value>, pagination| {
        json!({
            "data": data,
            "template":"https://static-cdn.jtvnw.net/emoticons/v2/{{id}}/{{format}}/{{theme_mode}}/{{scale}}",
            "pagination":pagination
        }).to_string()
    };
    let endpoint = "/helix/chat/emotes/user?user_id=42&broadcaster_id=19";
    let first = server
        .mock("GET", endpoint)
        .match_header("client-id", "client")
        .match_header("authorization", "Bearer access")
        .with_body(page(
            vec![
                emote("AlderHi", "101", "19", &["static"]),
                emote("TwitchGlobal", "303", "0", &["static"]),
            ],
            json!({"cursor":"next+page"}),
        ))
        .create_async()
        .await;
    let second = server
        .mock("GET", format!("{endpoint}&after=next%2Bpage").as_str())
        .match_header("authorization", "Bearer access")
        .with_body(page(
            vec![emote("BirchSub", "202", "20", &["static", "animated"])],
            json!({}),
        ))
        .create_async()
        .await;
    let emotes = desktop.invoke("get_viewer_emotes", args(accounts.remembered.generation()));
    let composer_fixture: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/viewer-emotes.json"
    ))
    .unwrap();
    assert_eq!(emotes, composer_fixture);
    first.assert_async().await;
    second.assert_async().await;
}
