use super::*;
use mockito::Matcher;

#[tokio::test]
async fn public_better_ttv_reads_global_channel_and_shared_emotes_without_a_viewer() {
    let mut server = Server::new_async().await;
    let directory = tempfile::tempdir().unwrap();
    let desktop = Desktop::launch(
        directory.path(),
        &server,
        &"ws://127.0.0.1:1".parse().unwrap(),
    );
    let global = server
        .mock("GET", "/3/cached/emotes/global")
        .match_header("authorization", Matcher::Missing)
        .match_header("client-id", Matcher::Missing)
        .with_body(
            json!([
                {"id":"global","code":"Wave","animated":true,"width":56,"height":28},
                {"id":"restricted","code":"Private","restrictions":{"emoticonSet":"night"}},
                {"id":"modifier","code":"h!","modifier":true},
                {"id":"bad/path","code":"Invalid"}
            ])
            .to_string(),
        )
        .create_async()
        .await;
    let channel = server.mock("GET", "/3/cached/users/twitch/42")
        .match_header("authorization", Matcher::Missing)
        .with_body(json!({"channelEmotes":[{"id":"own","code":"Wave"}],"sharedEmotes":[{"id":"share","code":"Shared","user":{"name":"someone"}}]}).to_string())
        .create_async().await;
    let absent = server
        .mock("GET", "/3/cached/users/twitch/37")
        .with_status(404)
        .create_async()
        .await;
    let command = "get_better_ttv_emotes";
    let art = desktop.invoke(command, json!({}));
    let cdn = "https://cdn.betterttv.net/emote/global";
    assert_eq!(
        art,
        json!({"Wave": {
            "id": "global",
            "src": format!("{cdn}/1x"),
            "srcset": format!("{cdn}/1x 56w, {cdn}/2x 112w, {cdn}/3x 224w"),
            "previewSrc": format!("{cdn}/3x"),
            "width": 56, "height": 28
        }})
    );
    let art = desktop.invoke(command, json!({"broadcasterId":"42"}));
    assert_eq!(art["Wave"]["id"], "own");
    assert_eq!(
        art["Shared"]["src"],
        "https://cdn.betterttv.net/emote/share/1x"
    );
    assert_eq!(art["Shared"]["width"], 28);
    assert_eq!(
        desktop.invoke(command, json!({"broadcasterId":"37"})),
        json!({})
    );
    assert!(
        desktop
            .try_invoke(command, json!({"broadcasterId":"/other"}))
            .is_err()
    );
    for request in [global, channel, absent] {
        request.assert_async().await;
    }
}

#[tokio::test]
async fn better_ttv_retry_after_covers_global_and_channel_lookups() {
    let mut server = Server::new_async().await;
    let directory = tempfile::tempdir().unwrap();
    let desktop = Desktop::launch(
        directory.path(),
        &server,
        &"ws://127.0.0.1:1".parse().unwrap(),
    );
    let limited = server
        .mock("GET", "/3/cached/emotes/global")
        .with_status(429)
        .with_header("Retry-After", "120")
        .create_async()
        .await;
    let quiet = server
        .mock("GET", "/3/cached/users/twitch/42")
        .expect(0)
        .create_async()
        .await;
    assert!(
        desktop
            .try_invoke("get_better_ttv_emotes", json!({}))
            .is_err()
    );
    assert!(
        desktop
            .try_invoke("get_better_ttv_emotes", json!({"broadcasterId":"42"}))
            .is_err()
    );
    limited.assert_async().await;
    quiet.assert_async().await;
}
