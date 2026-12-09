use std::collections::HashSet;
use std::sync::Mutex;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::{net::TcpListener, sync::watch, time::timeout};
use tokio_tungstenite::{accept_async, tungstenite::Message};

use super::{Platform, PlatformUser, PresenceEvent, dispatch, wire};

fn user(platform: Platform, id: &str) -> PlatformUser {
    PlatformUser {
        platform,
        id: id.into(),
    }
}

fn set_update() -> Value {
    let entry = |name: &str, state: &str| {
        json!({
            "key":"emotes", "value":{ "id":"image","name":name,
            "data":{"state":[state],"host":{"url":"//cdn.7tv.app/emote/image","files":[
                {"name":"1x.webp","format":"WEBP","width":32,"height":32}
            ]}}}
        })
    };
    json!({"type":"emote_set.update","body":{"id":"set","pushed":[entry("House","PERSONAL"),entry("Unapproved","LISTED")]}})
}

#[test]
fn decodes_personal_artwork_and_grants_for_supported_platforms() {
    let Some(PresenceEvent::Set { emotes, .. }) =
        dispatch("emote_set.update", &set_update()["body"])
    else {
        panic!()
    };
    assert_eq!(emotes.len(), 1);
    assert_eq!(
        emotes["House"].as_ref().unwrap().src,
        "https://cdn.7tv.app/emote/image/1x.webp"
    );
    let mut grant = json!({"type":"entitlement.delete","body":{"object":{"kind":"EMOTE_SET","ref_id":"set",
        "user":{"connections":[{"platform":"TWITCH","id":"123"},{"platform":"KICK","id":"123"},{"platform":"YOUTUBE","id":"456"}]}}}});
    let Some(PresenceEvent::Grant {
        senders, active, ..
    }) = dispatch("entitlement.delete", &grant["body"])
    else {
        panic!()
    };
    assert_eq!(
        senders,
        [user(Platform::Twitch, "123"), user(Platform::Kick, "123")]
    );
    assert!(!active);
    grant["body"]["object"]["kind"] = json!("PAINT");
    assert!(dispatch("entitlement.delete", &grant["body"]).is_none());
}

#[tokio::test]
async fn changes_room_subscriptions_on_one_socket() {
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("ws://{}", server.local_addr().unwrap());
    let twitch = |id| user(Platform::Twitch, id);
    let kick = |id| user(Platform::Kick, id);
    let (rooms, mut desired) = watch::channel([twitch("1"), kick("1")].into());
    let client =
        tokio::spawn(async move { wire::listen(&endpoint, &mut desired, &|_| true).await });
    timeout(Duration::from_secs(5), async {
        let mut peer = accept_async(server.accept().await.unwrap().0).await.unwrap();
        peer.send(Message::text(json!({"op":1,"d":{"heartbeat_interval":1000,"subscription_limit":4}}).to_string())).await.unwrap();
        for (op, topic, platform, id) in [(35,"entitlement.*","TWITCH","1"),(35,"entitlement.*","KICK","1"),(36,"entitlement.*","TWITCH","1"),(36,"user.presence","TWITCH","1"),(35,"entitlement.*","TWITCH","3")] {
            let frame = peer.next().await.unwrap().unwrap();
            let command: Value = serde_json::from_str(frame.to_text().unwrap()).unwrap();
            assert_eq!(command, json!({"op":op,"d":{"type":topic,"condition":{"ctx":"channel","platform":platform,"id":id}}}));
            if op == 35 && platform == "KICK" { rooms.send_replace([kick("1"),twitch("3"),kick("5")].into()); }
        }
        peer.close(None).await.unwrap();
        client.await.unwrap();
    }).await.unwrap();
}

#[tokio::test]
#[ignore = "listens to the public 7TV event service until a viewer announces a personal set"]
async fn reads_live_seven_tv_sender_announcement() {
    let ids = std::env::var("TWIGCHAT_TEST_7TV_ROOMS")
        .expect("supply comma-separated public broadcaster IDs, prefixed with kick: for Kick");
    let rooms: std::collections::BTreeSet<_> = ids
        .split(',')
        .map(|id| match id.strip_prefix("kick:") {
            Some(kick) => user(Platform::Kick, kick),
            None => user(Platform::Twitch, id),
        })
        .collect();
    let platforms: std::collections::BTreeSet<_> = rooms.iter().map(|room| room.platform).collect();
    let (_watch, mut rooms) = watch::channel(rooms);
    let seen = Mutex::new((HashSet::new(), HashSet::new()));
    timeout(
        Duration::from_secs(75),
        wire::listen("wss://events.7tv.io/v3", &mut rooms, &|event| {
            let mut seen = seen.lock().unwrap();
            match event {
                PresenceEvent::Set { set_id, emotes } if emotes.values().any(Option::is_some) => {
                    seen.0.insert(set_id);
                }
                PresenceEvent::Grant {
                    set_id,
                    active: true,
                    senders,
                } if senders
                    .iter()
                    .any(|sender| platforms.contains(&sender.platform)) =>
                {
                    seen.1.insert(set_id);
                }
                _ => {}
            }
            seen.0.is_disjoint(&seen.1)
        }),
    )
    .await
    .unwrap();
    let seen = seen.into_inner().unwrap();
    assert!(!seen.0.is_disjoint(&seen.1));
}
