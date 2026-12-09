use super::*;
use mockito::Matcher;
use std::time::{SystemTime, UNIX_EPOCH};

async fn stream_fixture() -> (mockito::ServerGuard, tempfile::TempDir, Desktop) {
    let server = Server::new_async().await;
    let workspace = tempfile::tempdir().unwrap();
    let desktop = Desktop::launch(
        workspace.path(),
        &server,
        &"ws://127.0.0.1:1".parse().unwrap(),
    );
    (server, workspace, desktop)
}

#[tokio::test]
async fn missing_stream_descriptions_are_read_together_without_marking_offline_channels_live() {
    let (mut server, _workspace, desktop) = stream_fixture().await;
    desktop.sign_in_as("42").await;
    let streams = server.mock("GET", "/helix/streams")
        .match_query(Matcher::Any)
        .with_body(r#"{"data":[{"user_id":"19","viewer_count":0,"title":"Live match","game_name":"Chess"}]}"#)
        .create_async().await;
    let channels = server
        .mock("GET", "/helix/channels?broadcaster_id=21&broadcaster_id=77")
        .match_header("authorization", "Bearer access")
        .with_body(
            r#"{"data":[
            {"broadcaster_id":"21","title":"Yesterday's walk","game_name":"Travel"},
            {"broadcaster_id":"77","title":null,"game_name":"Music"},
            {"broadcaster_id":"99","title":"Another channel"}
        ]}"#,
        )
        .create_async()
        .await;
    let result = desktop.invoke(
        "get_channel_streams",
        json!({
            "viewerId":"42","broadcasterIds":["19","21","43","77"],"detailIds":["19","21","77"]
        }),
    );
    assert_eq!(
        result,
        json!({
            "kind":"ready","streams":[{"id":"19","viewerCount":0,"title":"Live match","gameName":"Chess"}],
            "channelInfo":[{"id":"21","title":"Yesterday's walk","gameName":"Travel"},{"id":"77","gameName":"Music"}]
        })
    );
    streams.assert_async().await;
    channels.assert_async().await;
}

#[tokio::test]
async fn optional_channel_info_reports_empty_results_and_preserves_live_counts_on_failure() {
    let (mut server, _workspace, desktop) = stream_fixture().await;
    desktop.sign_in_as("42").await;
    let streams = server
        .mock("GET", "/helix/streams?first=100&user_id=19")
        .with_body(r#"{"data":[{"id":"stream-session","user_id":"19","viewer_count":7}]}"#)
        .expect(3)
        .create_async()
        .await;
    let args = json!({"viewerId":"42","broadcasterIds":["19"],"detailIds":["19"]});
    let live =
        json!({"kind":"ready","streams":[{"id":"19","streamId":"stream-session","viewerCount":7}]});
    let endpoint = "/helix/channels?broadcaster_id=19";

    let unavailable = server
        .mock("GET", endpoint)
        .with_status(503)
        .create_async()
        .await;
    assert_eq!(desktop.invoke("get_channel_streams", args.clone()), live);
    unavailable.assert_async().await;
    unavailable.remove_async().await;

    let empty = server
        .mock("GET", endpoint)
        .with_body(r#"{"data":[]}"#)
        .create_async()
        .await;
    let mut expected = live.clone();
    expected["channelInfo"] = json!([]);
    assert_eq!(
        desktop.invoke("get_channel_streams", args.clone()),
        expected
    );
    empty.assert_async().await;
    empty.remove_async().await;

    let reset = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 60;
    let limited = server
        .mock("GET", endpoint)
        .with_status(429)
        .with_header("Ratelimit-Reset", &reset.to_string())
        .create_async()
        .await;
    let mut expected = live;
    expected["retryAt"] = json!(reset);
    assert_eq!(
        desktop.invoke("get_channel_streams", args.clone()),
        expected
    );
    assert_eq!(
        desktop.invoke("get_channel_streams", args),
        json!({"kind":"rate-limited","retryAt":reset})
    );
    limited.assert_async().await;
    streams.assert_async().await;
}

#[tokio::test]
async fn one_stream_lookup_reads_only_the_requested_broadcasters_and_preserves_zero() {
    let (mut server, _workspace, desktop) = stream_fixture().await;
    desktop.sign_in_as("42").await;
    let request = server
        .mock("GET", "/helix/streams?first=100&user_id=19&user_id=21")
        .match_header("client-id", "client")
        .match_header("authorization", "Bearer access")
        .with_body(
            json!({"data":[
                {"user_id":"19","viewer_count":0,"title":"Morning stream","game_name":"Chess"},
                {"user_id":"87","viewer_count":400}
            ]})
            .to_string(),
        )
        .expect(1)
        .create_async()
        .await;
    let chatters = server
        .mock("GET", "/helix/chat/chatters")
        .match_query(Matcher::Any)
        .expect(0)
        .create_async()
        .await;

    let result = desktop.invoke(
        "get_channel_streams",
        json!({"viewerId":"42","broadcasterIds":["19","21"]}),
    );
    assert_eq!(
        result,
        json!({"kind":"ready","streams":[
            {"id":"19","viewerCount":0,"title":"Morning stream","gameName":"Chess"}
        ]})
    );
    request.assert_async().await;
    chatters.assert_async().await;
}

#[tokio::test]
async fn the_last_available_stream_read_keeps_its_data_and_holds_directory_reads_until_reset() {
    let (mut server, _workspace, desktop) = stream_fixture().await;
    desktop.sign_in_as("42").await;
    let reset = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 60;
    let streams = server
        .mock("GET", "/helix/streams")
        .match_query(Matcher::Any)
        .with_header("Ratelimit-Remaining", "0")
        .with_header("Ratelimit-Reset", &reset.to_string())
        .with_body(r#"{"data":[{"user_id":"19","viewer_count":null}]}"#)
        .expect(1)
        .create_async()
        .await;
    let search = server
        .mock("GET", "/helix/search/channels")
        .match_query(Matcher::Any)
        .with_body(r#"{"data":[]}"#)
        .expect(0)
        .create_async()
        .await;
    let info = server
        .mock("GET", "/helix/channels")
        .match_query(Matcher::Any)
        .expect(0)
        .create_async()
        .await;
    let args = json!({"viewerId":"42","broadcasterIds":["19"],"detailIds":["19"]});

    assert_eq!(
        desktop.invoke("get_channel_streams", args.clone()),
        json!({
            "kind":"ready","streams":[{"id":"19"}],"retryAt":reset
        })
    );
    assert!(
        desktop
            .try_invoke(
                "search_twitch_channels",
                json!({"viewerId":"42","query":"pond"})
            )
            .is_err()
    );
    assert_eq!(
        desktop.invoke("get_channel_streams", args),
        json!({"kind":"rate-limited","retryAt":reset})
    );
    streams.assert_async().await;
    search.assert_async().await;
    info.assert_async().await;
}

#[tokio::test]
async fn a_search_rate_limit_stays_with_the_viewer_across_directory_queries() {
    let (mut server, _workspace, desktop) = stream_fixture().await;
    desktop.sign_in_as("42").await;
    let reset = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 60;
    let search = server
        .mock("GET", "/helix/search/channels")
        .match_query(Matcher::Any)
        .with_status(429)
        .with_header("Ratelimit-Reset", &reset.to_string())
        .create_async()
        .await;
    let streams = server
        .mock("GET", "/helix/streams")
        .match_query(Matcher::Any)
        .with_body(r#"{"data":[]}"#)
        .expect(1)
        .create_async()
        .await;

    assert!(
        desktop
            .try_invoke(
                "search_twitch_channels",
                json!({"viewerId":"42","query":"pond"})
            )
            .is_err()
    );
    let args = json!({"viewerId":"42","broadcasterIds":["19"]});
    assert_eq!(
        desktop.invoke("get_channel_streams", args),
        json!({"kind":"rate-limited","retryAt":reset})
    );
    desktop
        .app
        .state::<Arc<Accounts>>()
        .remembered
        .forget("42")
        .await
        .unwrap();
    desktop.sign_in_as("77").await;
    assert_eq!(
        desktop.invoke(
            "get_channel_streams",
            json!({"viewerId":"77","broadcasterIds":["19"]})
        ),
        json!({"kind":"ready","streams":[]})
    );
    search.assert_async().await;
    streams.assert_async().await;
}

#[tokio::test]
async fn a_stream_failure_is_reported_without_mistaking_it_for_an_empty_page() {
    let (mut server, _workspace, desktop) = stream_fixture().await;
    let failed = server
        .mock("GET", "/helix/streams")
        .match_query(Matcher::Any)
        .with_status(503)
        .expect(1)
        .create_async()
        .await;
    let ids = json!({"viewerId":"42","broadcasterIds":["19","21"]});
    assert!(
        desktop
            .try_invoke("get_channel_streams", ids.clone())
            .is_err()
    );
    desktop.sign_in_as("42").await;
    assert!(
        desktop
            .try_invoke(
                "get_channel_streams",
                json!({"viewerId":"77","broadcasterIds":["19","21"]})
            )
            .is_err()
    );
    for invalid in [
        json!([]),
        json!([""]),
        json!(["19", "19"]),
        json!((1..=101).map(|i| i.to_string()).collect::<Vec<_>>()),
    ] {
        assert!(
            desktop
                .try_invoke(
                    "get_channel_streams",
                    json!({"viewerId":"42","broadcasterIds":invalid})
                )
                .is_err()
        );
    }
    assert!(
        desktop
            .try_invoke(
                "get_channel_streams",
                json!({
                    "viewerId":"42","broadcasterIds":["19"],"detailIds":["87"]
                })
            )
            .is_err()
    );
    assert!(desktop.try_invoke("get_channel_streams", ids).is_err());
    failed.assert_async().await;
}

#[tokio::test]
async fn an_elapsed_reset_does_not_postpone_the_next_refresh_by_another_minute() {
    let (mut server, _workspace, desktop) = stream_fixture().await;
    desktop.sign_in_as("42").await;
    let past = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        - 1;
    let limited = server
        .mock("GET", "/helix/streams")
        .match_query(Matcher::Any)
        .with_status(429)
        .with_header("Ratelimit-Reset", &past.to_string())
        .create_async()
        .await;
    let args = json!({"viewerId":"42","broadcasterIds":["19"]});
    assert_eq!(
        desktop.invoke("get_channel_streams", args.clone()),
        json!({"kind":"rate-limited","retryAt":past})
    );
    limited.assert_async().await;
    limited.remove_async().await;

    let available = server
        .mock("GET", "/helix/streams")
        .match_query(Matcher::Any)
        .with_body(r#"{"data":[]}"#)
        .create_async()
        .await;
    assert_eq!(
        desktop.invoke("get_channel_streams", args),
        json!({"kind":"ready","streams":[]})
    );
    available.assert_async().await;
}
