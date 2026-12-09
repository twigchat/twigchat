use super::*;
use mockito::{Matcher, Mock};

async fn public_get(server: &mut Server, path: &str, body: Value) -> Mock {
    server
        .mock("GET", path)
        .match_header("authorization", Matcher::Missing)
        .match_header("client-id", Matcher::Missing)
        .match_header("x-7tv-missing-emoteset-aware", "1")
        .with_body(body.to_string())
        .expect(1)
        .create_async()
        .await
}

fn entry(alias: &str, id: &str) -> Value {
    json!({
        "id":id, "name":alias,
        "data":{"id":id, "name":"Original", "host":{
            "url":format!("//cdn.7tv.app/emote/{id}"),
            "files":[
                {"name":"small.webp","format":"WEBP","width":16,"height":16},
                {"name":"1x.webp","format":"WEBP","width":64,"height":32},
                {"name":"2x.png","format":"PNG","width":128,"height":64},
                {"name":"2x.webp","format":"WEBP","width":128,"height":64},
                {"name":"4x.webp","format":"WEBP","width":256,"height":128}
            ]
        }}
    })
}

fn read_catalogue(window: &WebviewWindow<MockRuntime>, id: Option<&str>) -> Result<Value, Value> {
    let lookup = invoke_window(window, "get_seven_tv_emotes", json!({"broadcasterId":id}))?;
    match lookup["kind"].as_str() {
        Some("ready") => Ok(lookup["emotes"].clone()),
        Some("bound") => {
            invoke_window(window, "get_seven_tv_set", json!({"setId":lookup["setId"]}))
        }
        _ => panic!("unknown 7TV catalogue response: {lookup}"),
    }
}

#[tokio::test]
async fn personal_emotes_require_the_current_viewer_a_personal_set_and_approved_entries() {
    let mut server = Server::new_async().await;
    let workspace = tempfile::tempdir().unwrap();
    let desktop = Desktop::launch(
        workspace.path(),
        &server,
        &"ws://127.0.0.1:1".parse().unwrap(),
    );
    let account = desktop.app.state::<Arc<Accounts>>();
    let read = |id: &str| {
        desktop.try_invoke(
            "get_personal_seven_tv_emotes",
            json!({"viewerId":id,"generation":account.remembered.generation()}),
        )
    };
    assert!(read("42").is_err());
    desktop.sign_in_as("42").await;
    assert!(read("83").is_err());

    let connection = json!({"emote_set_id":"channel","user":{"emote_sets":[
        {"id":"channel","flags":0},{"id":"owned","flags":0},{"id":"personal","flags":4}
    ]}});
    let lookup = public_get(&mut server, "/v3/users/twitch/42", connection).await;
    let mut approved = entry("MyAlias", "approved");
    approved["data"]["state"] = json!(["PERSONAL", "LISTED"]);
    let mut denied = entry("Blocked", "blocked");
    denied["data"]["state"] = json!(["NO_PERSONAL"]);
    let set = public_get(
        &mut server,
        "/v3/emote-sets/personal",
        json!({
            "id":"personal", "emotes":[approved, denied, entry("Unreviewed","pending")]
        }),
    )
    .await;
    let emotes = read("42").unwrap();
    assert_eq!(emotes.as_object().unwrap().len(), 1);
    assert_eq!(emotes["MyAlias"]["id"], "approved");
    lookup.assert_async().await;
    set.assert_async().await;

    let no_set = public_get(&mut server, "/v3/users/twitch/42",
        json!({"emote_set_id":"personal","user":{"emote_sets":[{"id":"named-personal","name":"Personal Emotes","flags":0}]}})).await;
    assert_eq!(read("42").unwrap(), json!({}));
    no_set.assert_async().await;
}

#[tokio::test]
async fn reads_enabled_channel_aliases_from_embedded_and_shared_public_sets() {
    let mut server = Server::new_async().await;
    let workspace = tempfile::tempdir().unwrap();
    let desktop = Desktop::launch(
        workspace.path(),
        &server,
        &"ws://127.0.0.1:1".parse().unwrap(),
    );
    let first = "01FC9T2SSG000AVDV7RKT04H7P";
    let second = "01F07P1CXR0004V54C00A616BW";
    let mut unavailable = entry("Unavailable", first);
    unavailable["data"]["host"]["files"] = json!([]);
    let a = public_get(&mut server, "/v3/users/twitch/51", json!({
        "emote_set_id":"pond", "emote_set":{"id":"pond","emotes":[entry("4House", first),entry("Alias", first),unavailable]},
        "user":{"emote_sets":[{"id":"personal","emotes":[entry("Personal", first)]}]}
    })).await;
    let b = public_get(
        &mut server,
        "/v3/users/twitch/72",
        json!({"emote_set_id":"shared"}),
    )
    .await;
    let kick = public_get(
        &mut server,
        "/v3/users/kick/51",
        json!({"emote_set_id":"kick-room", "emote_set":{"id":"kick-room","emotes":[entry("4House",second)]}}),
    )
    .await;
    let c = public_get(
        &mut server,
        "/v3/users/twitch/3",
        json!({"emote_set_id":"shared"}),
    )
    .await;
    let shared = public_get(
        &mut server,
        "/v3/emote-sets/shared",
        json!({"id":"shared","emotes":[entry("4House",second)]}),
    )
    .await;
    let global = public_get(
        &mut server,
        "/v3/emote-sets/global",
        json!({"id":"global-set","emotes":[entry("World",first)]}),
    )
    .await;

    let window = &desktop.window;
    let read = |id: Option<&str>| read_catalogue(window, id).unwrap();
    assert!(read(None).get("World").is_some());
    let pond = read(Some("51"));
    let cdn = format!("https://cdn.7tv.app/emote/{first}");
    assert_eq!(
        pond["4House"],
        json!({
            "id": first, "width": 64, "height": 32,
            "src": format!("{cdn}/1x.webp"),
            "srcset": format!("{cdn}/1x.webp 64w, {cdn}/2x.webp 128w, {cdn}/4x.webp 256w"),
            "previewSrc": format!("{cdn}/4x.webp")
        })
    );
    assert_eq!(pond["Alias"], pond["4House"]);
    assert_eq!(pond.get("Unavailable"), Some(&Value::Null));
    assert_eq!(pond.as_object().unwrap().len(), 3);
    let kick_room = desktop.invoke(
        "get_seven_tv_emotes",
        json!({"platform":"kick","broadcasterId":"51"}),
    );
    assert_eq!(kick_room["emotes"]["4House"]["id"], second);

    desktop.sign_in_as("42").await;
    let other = read(Some("72"));
    assert_eq!(other["4House"]["id"], second);
    assert_eq!(
        desktop.invoke("get_seven_tv_emotes", json!({"broadcasterId":"3"})),
        json!({"kind":"bound","setId":"shared"})
    );
    let newer = public_get(
        &mut server,
        "/v3/users/twitch/4",
        json!({
            "emote_set_id":"shared", "emote_set":{"id":"shared","emotes":[entry("NewAlias",second)]}
        }),
    )
    .await;
    let updated = read(Some("4"));
    assert_eq!(updated["NewAlias"]["id"], second);
    assert!(updated.get("4House").is_none());
    for request in [a, b, c, shared, global, newer, kick] {
        request.assert_async().await;
    }
}

#[tokio::test]
async fn channel_aliases_keep_their_overlay_override_and_advertised_animation() {
    let mut server = Server::new_async().await;
    let workspace = tempfile::tempdir().unwrap();
    let desktop = Desktop::launch(
        workspace.path(),
        &server,
        &"ws://127.0.0.1:1".parse().unwrap(),
    );
    let mut face = entry("Face", "art");
    face["data"]["animated"] = json!(true);
    face["data"]["flags"] = json!(256);
    face["data"]["host"]["files"] = json!([
        {"name":"still.webp","format":"WEBP","width":65,"height":26,"frame_count":1},
        {"name":"moving.gif","static_name":"still.gif","format":"GIF","width":70,"height":28,"frame_count":8},
        {"name":"moving-large.gif","format":"GIF","width":140,"height":56,"frame_count":8}
    ]);
    let mut hat = face.clone();
    hat["name"] = json!("Hat");
    face["flags"] = json!(0);
    let mut flower = entry("Flower", "petals");
    flower["flags"] = json!(3);
    let request = public_get(
        &mut server,
        "/v3/users/twitch/51",
        json!({
            "emote_set_id":"pond","emote_set":{"id":"pond","emotes":[face,hat,flower]}
        }),
    )
    .await;
    let aliases = read_catalogue(&desktop.window, Some("51")).unwrap();
    assert_eq!(
        aliases["Face"]["src"],
        "https://cdn.7tv.app/emote/art/moving.gif"
    );
    assert_eq!(aliases["Face"]["width"], 70);
    assert_eq!(
        aliases["Face"]["srcset"],
        "https://cdn.7tv.app/emote/art/moving.gif 70w, https://cdn.7tv.app/emote/art/moving-large.gif 140w"
    );
    assert_eq!(aliases["Face"]["height"], 28);
    assert!(!aliases["Face"]["zeroWidth"].as_bool().unwrap_or(false));
    assert_eq!(aliases["Hat"]["zeroWidth"], true);
    assert_eq!(aliases["Flower"]["zeroWidth"], true);
    request.assert_async().await;
}

#[tokio::test]
async fn missing_bindings_and_empty_sets_are_distinct_from_provider_failures() {
    let mut server = Server::new_async().await;
    let workspace = tempfile::tempdir().unwrap();
    let desktop = Desktop::launch(
        workspace.path(),
        &server,
        &"ws://127.0.0.1:1".parse().unwrap(),
    );
    let missing = server
        .mock("GET", "/v3/users/twitch/1")
        .with_status(404)
        .create_async()
        .await;
    let unbound = public_get(
        &mut server,
        "/v3/users/twitch/2",
        json!({"emote_set_id":null}),
    )
    .await;
    let empty = public_get(
        &mut server,
        "/v3/users/twitch/3",
        json!({
            "emote_set_id":"empty", "emote_set":{"id":"empty","immutable":false}
        }),
    )
    .await;
    let partial = public_get(&mut server, "/v3/users/twitch/4", json!({
        "emote_set_id":"partial", "emote_set":{"id":"partial","name":"Short form","emote_count":1}
    })).await;
    let failed = server
        .mock("GET", "/v3/emote-sets/partial")
        .with_status(503)
        .create_async()
        .await;
    let removed = public_get(
        &mut server,
        "/v3/users/twitch/5",
        json!({"emote_set_id":"gone"}),
    )
    .await;
    let gone = server
        .mock("GET", "/v3/emote-sets/gone")
        .with_status(404)
        .create_async()
        .await;
    for id in ["1", "2", "3", "5"] {
        assert_eq!(
            read_catalogue(&desktop.window, Some(id)).unwrap(),
            json!({})
        );
    }
    assert_eq!(
        desktop.invoke("get_seven_tv_emotes", json!({"broadcasterId":"4"})),
        json!({"kind":"bound","setId":"partial"})
    );
    assert!(
        desktop
            .try_invoke("get_seven_tv_set", json!({"setId":"partial"}))
            .is_err()
    );
    let malformed = public_get(
        &mut server,
        "/v3/users/twitch/6",
        json!({
            "emote_set_id":"replacement", "emote_set":{"id":"replacement","emotes":[{"id":null}]}
        }),
    )
    .await;
    assert_eq!(
        desktop.invoke("get_seven_tv_emotes", json!({"broadcasterId":"6"})),
        json!({"kind":"bound","setId":"replacement"})
    );
    for request in [
        missing, unbound, empty, partial, failed, removed, gone, malformed,
    ] {
        request.assert_async().await;
    }
}

#[tokio::test]
async fn provider_retry_delay_applies_to_other_rooms_and_sets() {
    let mut server = Server::new_async().await;
    let workspace = tempfile::tempdir().unwrap();
    let desktop = Desktop::launch(
        workspace.path(),
        &server,
        &"ws://127.0.0.1:1".parse().unwrap(),
    );
    let limited = server
        .mock("GET", "/v3/users/twitch/1")
        .with_status(429)
        .with_header("retry-after", "7200")
        .expect(1)
        .create_async()
        .await;
    let other = server
        .mock("GET", "/v3/emote-sets/other")
        .expect(0)
        .create_async()
        .await;
    let before = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let error = desktop
        .try_invoke("get_seven_tv_emotes", json!({"broadcasterId":"1"}))
        .unwrap_err();
    assert!(
        error["retryAt"]
            .as_u64()
            .is_some_and(|at| at >= before + 7_200_000)
    );
    assert_eq!(
        desktop.try_invoke("get_seven_tv_set", json!({"setId":"other"})),
        Err(error)
    );
    limited.assert_async().await;
    other.assert_async().await;
}
