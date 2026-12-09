use super::*;

#[tokio::test]
async fn twitch_lookup_rejects_a_kick_membership_before_opening_a_matching_twitch_channel() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = Workspace::new(directory.path().into());
    let kick = workspace
        .resolve(
            ChannelProfile {
                platform: Platform::Kick,
                id: "19".into(),
                login: "pond".into(),
                display_name: "Kick Pond".into(),
                avatar_url: String::new(),
            },
            None,
        )
        .unwrap()
        .unwrap();
    let mut server = Server::new_async().await;
    let socket = "ws://127.0.0.1:1".parse().unwrap();
    let mut desktop = Desktop::launch(directory.path(), &server, &socket);
    desktop.sign_in_as("42").await;
    let wrong = server
        .mock("GET", "/helix/users?id=19")
        .expect(0)
        .create_async()
        .await;
    desktop.invoke(
        "open_channel",
        json!({
            "viewerId":"42", "generation":0, "selection":"wrong", "login":"pond",
            "broadcasterId":"19", "membershipId":kick.membership_id, "onUpdate":"__CHANNEL__:2",
        }),
    );
    assert_eq!(desktop.next_update().await["update"]["kind"], "unavailable");
    wrong.assert_async().await;
    let twitch = server
        .mock("GET", "/helix/users?login=pond")
        .with_body(r#"{"data":[{"id":"19","login":"pond","display_name":"Twitch Pond"}]}"#)
        .create_async()
        .await;
    desktop.invoke("open_channel", json!({
        "viewerId":"42", "generation":0, "selection":"exact", "login":"pond", "onUpdate":"__CHANNEL__:3",
    }));
    let joined = desktop.next_update().await;
    assert_eq!(joined["update"]["kind"], "channel-resolved");
    let resolved = &joined["update"]["channel"];
    assert_eq!(resolved["displayName"], "Twitch Pond");
    assert_ne!(resolved["membershipId"], kick.membership_id);
    assert_eq!(
        desktop.invoke("list_joined_channels", json!({})),
        json!([kick, resolved])
    );
    twitch.assert_async().await;
}

#[tokio::test]
async fn a_search_profile_only_updates_its_current_membership_in_place() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = Workspace::new(directory.path().into());
    let join = |id: &str, login: &str| {
        let profile = ChannelProfile {
            platform: Platform::Twitch,
            id: id.into(),
            login: login.into(),
            display_name: login.into(),
            avatar_url: format!("https://example.org/{login}.png"),
        };
        workspace.resolve(profile, None).unwrap().unwrap()
    };
    let pond = join("19", "pond");
    let fern = join("72", "fern");
    let server = Server::new_async().await;
    let desktop = Desktop::launch(
        directory.path(),
        &server,
        &"ws://127.0.0.1:1".parse().unwrap(),
    );
    let refresh = || {
        desktop.invoke(
            "update_joined_channel_profile",
            json!({
                "profile": {"id":"19", "login":"lake", "displayName":"Lake", "avatarUrl":""},
                "membershipId": pond.membership_id
            }),
        )
    };
    let updated = refresh();
    assert_eq!(
        updated,
        json!({
            "id":"19", "login":"lake", "displayName":"Lake", "avatarUrl":pond.profile.avatar_url,
            "membershipId":pond.membership_id, "streamLinks":[{"url":"https://www.twitch.tv/lake"}]
        })
    );
    assert_eq!(
        desktop.invoke("list_joined_channels", json!({})),
        json!([updated, fern])
    );

    assert_eq!(
        desktop.invoke(
            "leave_channel",
            json!({"id":"19", "membershipId":pond.membership_id})
        ),
        true
    );
    assert_eq!(refresh(), Value::Null);
    let rejoined = join("19", "lake");
    assert_ne!(pond.membership_id, rejoined.membership_id);
    assert_eq!(refresh(), Value::Null);
    assert_eq!(
        desktop.invoke("list_joined_channels", json!({})),
        json!([fern, rejoined])
    );
}

#[tokio::test]
async fn channel_preferences_follow_the_joined_channel_until_leave() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path();
    let workspace = Workspace::new(path.into());
    // Entries from before the preference existed still open with it off.
    std::fs::write(
        path.join("joined-channels.json"),
        br#"[{"id":"19","login":"pond","displayName":"Pond","avatarUrl":""}]"#,
    )
    .unwrap();
    let saved = workspace.list().unwrap().remove(0);
    assert!(!saved.local_slow_mode);
    assert!(!saved.keep_connection);
    assert!(!saved.mention_sounds_muted);
    assert!(!saved.go_live_muted);
    assert!(!saved.category_change_notifications);
    let server = Server::new_async().await;
    let socket = "ws://127.0.0.1:1".parse().unwrap();
    let open = || Desktop::launch(path, &server, &socket);
    let desktop = open();
    let enable = json!({"membershipId":saved.membership_id, "enabled":true});
    desktop.invoke("set_local_slow_mode", enable.clone());
    desktop.invoke(
        "set_channel_preference",
        json!({"membershipId":saved.membership_id, "preference":"keepConnection", "enabled":true}),
    );
    let mute = json!({"membershipId":saved.membership_id, "preference":"mentionSoundsMuted", "enabled":true});
    desktop.invoke("set_channel_preference", mute.clone());
    let mute_live =
        json!({"membershipId":saved.membership_id, "preference":"goLiveMuted", "enabled":true});
    desktop.invoke("set_channel_preference", mute_live.clone());
    let category_alerts = json!({"membershipId":saved.membership_id, "preference":"categoryChangeNotifications", "enabled":true});
    desktop.invoke("set_channel_preference", category_alerts.clone());
    drop(desktop);

    let reopened = open();
    reopened.sign_in_as("42").await;
    let mut profile = saved.profile;
    profile.login = "renamed_pond".into();
    let renamed = reopened.invoke(
        "update_joined_channel_profile",
        json!({"membershipId":saved.membership_id, "profile":profile}),
    );
    assert_eq!(renamed["localSlowMode"], true);
    assert_eq!(renamed["keepConnection"], true);
    assert_eq!(renamed["mentionSoundsMuted"], true);
    assert_eq!(renamed["goLiveMuted"], true);
    assert_eq!(renamed["categoryChangeNotifications"], true);
    assert_eq!(
        reopened.invoke("list_joined_channels", json!({})),
        json!([renamed])
    );

    reopened.invoke(
        "leave_channel",
        json!({"id":"19", "membershipId":saved.membership_id}),
    );
    let fresh = workspace.resolve(profile, None).unwrap().unwrap();
    reopened.invoke("set_local_slow_mode", enable);
    reopened.invoke("set_channel_preference", mute);
    reopened.invoke("set_channel_preference", mute_live);
    reopened.invoke("set_channel_preference", category_alerts);
    assert!(!fresh.local_slow_mode);
    assert!(!fresh.keep_connection);
    assert!(!fresh.mention_sounds_muted);
    assert!(!fresh.go_live_muted);
    assert!(!fresh.category_change_notifications);
    assert_eq!(workspace.list().unwrap(), [fresh]);
}

#[tokio::test]
async fn closing_a_signed_in_reader_does_not_wait_for_another_process_to_unlock_the_workspace() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = Server::new_async().await;
    let endpoint = "ws://127.0.0.1:1".parse().unwrap();
    let desktop = Desktop::launch(directory.path(), &server, &endpoint);
    desktop.sign_in_as("42").await;
    let lookup = server
        .mock("GET", "/helix/users?login=pond")
        .with_body(r#"{"data":[{"id":"19","login":"pond"}]}"#)
        .create_async()
        .await;

    let lock = std::fs::File::create(directory.path().join("joined-channels.lock")).unwrap();
    lock.lock().unwrap();
    let (release, wait) = std::sync::mpsc::channel();
    let blocker = std::thread::spawn(move || {
        let result = wait.recv_timeout(Duration::from_secs(4));
        drop(lock);
        result.is_ok()
    });
    desktop.invoke(
        "open_channel",
        json!({
            "selection":"delayed", "login":"pond", "viewerId":"42", "generation":0, "onUpdate":"__CHANNEL__:2"
        }),
    );
    tokio::time::timeout(Duration::from_secs(3), async {
        while !lookup.matched_async().await {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    // Allow the completed Helix lookup to reach the occupied OS file lock.
    tokio::time::sleep(Duration::from_millis(50)).await;
    desktop.invoke("close_channel", json!({"selection":"delayed"}));
    let _ = release.send(());
    assert!(
        blocker.join().unwrap(),
        "Close must complete while another process owns the file"
    );
    let fresh = server
        .mock("GET", "/helix/users?login=fern")
        .with_body(r#"{"data":[{"id":"72","login":"fern"}]}"#)
        .create_async()
        .await;
    let mut desktop = desktop;
    desktop.invoke(
        "open_channel",
        json!({
            "selection":"fresh", "login":"fern", "viewerId":"42", "generation":0, "onUpdate":"__CHANNEL__:3"
        }),
    );
    let added = desktop.next_update().await;
    assert_eq!(added["channel"], "fern");
    assert_eq!(
        desktop.invoke("list_joined_channels", json!({})),
        json!([added["update"]["channel"]])
    );
    fresh.assert_async().await;
}

#[tokio::test]
async fn overlapping_first_opens_by_login_and_by_id_confirm_the_same_membership() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = Server::new_async().await;
    let peer = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("ws://{}", peer.local_addr().unwrap())
        .parse()
        .unwrap();
    let mut desktop = Desktop::launch(directory.path(), &server, &endpoint);
    desktop.sign_in_as("42").await;

    let profile = br#"{"data":[{"id":"19","login":"pond","display_name":"Pond"}]}"#;
    let (started, mut lookup_started) = mpsc::unbounded_channel();
    let (finish, wait) = std::sync::mpsc::channel();
    let wait = Mutex::new(wait);
    let exact = server
        .mock("GET", "/helix/users?login=pond")
        .with_chunked_body(move |writer| {
            started.send(()).unwrap();
            wait.lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(5))
                .unwrap();
            writer.write_all(profile)
        })
        .create_async()
        .await;
    let selected = server
        .mock("GET", "/helix/users?id=19")
        .with_body(profile.as_slice())
        .create_async()
        .await;

    desktop.invoke(
        "open_channel",
        json!({
            "selection":"exact","viewerId":"42", "generation":0,"login":"pond","onUpdate":"__CHANNEL__:2"
        }),
    );
    tokio::time::timeout(Duration::from_secs(5), lookup_started.recv())
        .await
        .unwrap()
        .unwrap();
    desktop.invoke("open_channel", json!({
        "selection":"suggestion","viewerId":"42", "generation":0,"login":"pond","broadcasterId":"19","onUpdate":"__CHANNEL__:3"
    }));
    let first = desktop.next_update().await;
    assert_eq!(first["update"]["kind"], "channel-resolved");
    finish.send(()).unwrap();
    assert_eq!(desktop.next_update().await, first);
    assert_eq!(
        desktop.invoke("list_joined_channels", json!({})),
        json!([first["update"]["channel"]])
    );
    exact.assert_async().await;
    selected.assert_async().await;
}

#[tokio::test]
async fn a_selected_broadcaster_keeps_its_membership_after_renaming_and_reuse_of_its_login() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = Server::new_async().await;
    let peer = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("ws://{}", peer.local_addr().unwrap())
        .parse()
        .unwrap();
    let mut desktop = Desktop::launch(directory.path(), &server, &endpoint);
    desktop.sign_in_as("42").await;

    let selected = server
        .mock("GET", "/helix/users?id=19")
        .with_body(r#"{"data":[{"id":"19","login":"pond","display_name":"Pond"}]}"#)
        .create_async()
        .await;
    let result = json!({
        "viewerId":"42", "generation":0, "selection":"result", "login":"pond",
        "broadcasterId":"19", "onUpdate":"__CHANNEL__:2"
    });
    desktop.invoke("open_channel", result.clone());
    let original = desktop.next_update().await["update"]["channel"].clone();
    assert_eq!(original["id"], "19");
    selected.assert_async().await;
    selected.remove_async().await;

    let reused = server
        .mock("GET", "/helix/users?login=pond")
        .with_body(r#"{"data":[{"id":"72","login":"pond","display_name":"New owner"}]}"#)
        .create_async()
        .await;
    desktop.invoke(
        "open_channel",
        json!({
            "viewerId":"42", "generation":0, "selection":"exact", "login":"PoNd", "onUpdate":"__CHANNEL__:3"
        }),
    );
    let other = desktop.next_update().await["update"]["channel"].clone();
    assert_eq!(other["id"], "72");
    assert_ne!(other["membershipId"], original["membershipId"]);
    reused.assert_async().await;

    let renamed = server.mock("GET", "/helix/users?id=19")
        .with_body(r#"{"data":[{"id":"19","login":"lake","display_name":"Lake","profile_image_url":"https://example.org/lake.png"}]}"#)
        .create_async().await;
    desktop.invoke("open_channel", result);
    let updated = desktop.next_update().await["update"]["channel"].clone();
    assert_eq!(
        updated,
        json!({
            "id":"19", "membershipId":original["membershipId"], "login":"lake",
            "displayName":"Lake", "avatarUrl":"https://example.org/lake.png", "streamLinks":[{"url":"https://www.twitch.tv/lake"}]
        })
    );
    renamed.assert_async().await;
    assert_eq!(
        desktop.invoke("list_joined_channels", json!({})),
        json!([updated, other])
    );
}

#[tokio::test]
async fn an_exact_lookup_distinguishes_an_empty_reply_from_a_twitch_outage() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = Server::new_async().await;
    let endpoint = "ws://127.0.0.1:1".parse().unwrap();
    let mut desktop = Desktop::launch(directory.path(), &server, &endpoint);
    desktop.sign_in_as("42").await;

    let request = json!({
        "viewerId":"42", "generation":0, "selection":"exact", "login":"quiet_pond", "onUpdate":"__CHANNEL__:2"
    });
    let missing = server
        .mock("GET", "/helix/users?login=quiet_pond")
        .with_body(r#"{"data":[]}"#)
        .create_async()
        .await;
    desktop.invoke("open_channel", request.clone());
    assert_eq!(desktop.next_update().await["update"]["kind"], "not-found");
    missing.assert_async().await;
    missing.remove_async().await;

    let unavailable = server
        .mock("GET", "/helix/users?login=quiet_pond")
        .with_status(503)
        .create_async()
        .await;
    desktop.invoke("open_channel", request);
    assert_eq!(desktop.next_update().await["update"]["kind"], "unavailable");
    unavailable.assert_async().await;
    assert_eq!(desktop.invoke("list_joined_channels", json!({})), json!([]));
}
