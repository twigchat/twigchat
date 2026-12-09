use super::*;
use mockito::Matcher;

fn image(id: u64, name: &str) -> Value {
    json!({
        "id":id, "name":name, "width":42, "height":28,
        "urls":{"1":format!("//cdn.frankerfacez.com/emote/{id}/1")}
    })
}

#[tokio::test]
async fn ffz_exposes_only_default_sets_and_the_verified_rooms_enabled_set() {
    let mut server = Server::new_async().await;
    let directory = tempfile::tempdir().unwrap();
    let desktop = Desktop::launch(
        directory.path(),
        &server,
        &"ws://127.0.0.1:1".parse().unwrap(),
    );
    let mut moving = image(11, "Dance");
    moving["animated"] = json!({"1":"https://cdn.frankerfacez.com/emote/11/animated/1","2":"https://cdn.frankerfacez.com/emote/11/animated/2"});
    moving["aliases"] = json!(["Groove"]);
    let mut hidden = image(12, "Quiet");
    hidden["hidden"] = json!(true);
    let mut effect = image(13, "Spin");
    effect["modifier"] = json!(true);
    let mut invalid = image(14, "BadURL");
    invalid["urls"] = json!({"1":"https://example.com/not-an-ffz-image"});
    let global = server
        .mock("GET", "/v1/set/global")
        .match_header("authorization", Matcher::Missing)
        .match_header("client-id", Matcher::Missing)
        .with_body(
            json!({
                "default_sets":[3,5], "sets":{
                    "3":{"emoticons":[moving, effect, invalid]},
                    "5":{"emoticons":[hidden]},
                    "9":{"emoticons":[image(99,"SupporterOnly")]}
                }, "users":{"9":["a_supporter"]}
            })
            .to_string(),
        )
        .create_async()
        .await;
    let room = server
        .mock("GET", "/v1/room/id/42")
        .match_header("authorization", Matcher::Missing)
        .match_header("client-id", Matcher::Missing)
        .with_body(
            json!({"room":{"twitch_id":42,"set":8},"sets":{
                "8":{"emoticons":[image(22,"Dance")]}, "9":{"emoticons":[image(99,"Other")]}
            }})
            .to_string(),
        )
        .create_async()
        .await;
    let absent = server
        .mock("GET", "/v1/room/id/37")
        .with_status(404)
        .create_async()
        .await;
    let wrong = server
        .mock("GET", "/v1/room/id/38")
        .with_body(
            json!({"room":{"twitch_id":99,"set":8},"sets":{"8":{"emoticons":[]}}}).to_string(),
        )
        .create_async()
        .await;

    let command = "get_franker_face_z_emotes";
    let art = desktop.invoke(command, json!({}));
    assert_eq!(art.as_object().unwrap().len(), 3);
    let cdn = "https://cdn.frankerfacez.com/emote/11";
    assert_eq!(
        art["Dance"],
        json!({
            "id": "11", "width": 42, "height": 28,
            "src": format!("{cdn}/animated/1"),
            "srcset": format!("{cdn}/animated/1 42w, {cdn}/animated/2 84w"),
            "previewSrc": format!("{cdn}/animated/2"),
            "fallbackSrc": format!("{cdn}/1")
        })
    );
    assert_eq!(art["Groove"], art["Dance"]);
    assert_eq!(art["Quiet"]["hidden"], true);
    let art = desktop.invoke(command, json!({"broadcasterId":"42"}));
    assert_eq!(art.as_object().unwrap().len(), 1);
    assert_eq!(art["Dance"]["id"], "22");
    assert_eq!(
        desktop.invoke(command, json!({"broadcasterId":"37"})),
        json!({})
    );
    assert!(
        desktop
            .try_invoke(command, json!({"broadcasterId":"38"}))
            .is_err()
    );
    for request in [global, room, absent, wrong] {
        request.assert_async().await;
    }
}
