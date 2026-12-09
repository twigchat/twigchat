use super::*;

fn channel(id: &str, login: &str, display_name: &str) -> ChannelProfile {
    ChannelProfile {
        platform: Platform::Twitch,
        id: id.into(),
        login: login.into(),
        display_name: display_name.into(),
        avatar_url: format!("https://example.com/{login}.png"),
    }
}

#[test]
fn channel_order_survives_restart_and_stale_drags_after_rejoining() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = Workspace::new(directory.path().into());
    let mut ids = Vec::new();
    for id in ["a", "b", "c"] {
        ids.push(
            workspace
                .resolve(channel(id, id, id), None)
                .unwrap()
                .unwrap()
                .membership_id,
        );
    }
    workspace.move_channel(&ids[0], &ids[2], true).unwrap();
    workspace.move_channel(&ids[2], &ids[1], false).unwrap();
    workspace.leave(Platform::Twitch, "b", &ids[1]).unwrap();
    workspace.resolve(channel("b", "b", "b"), None).unwrap();
    workspace.move_channel(&ids[1], &ids[2], false).unwrap();
    let reopened = Workspace::new(directory.path().into()).list().unwrap();
    assert_eq!(
        reopened
            .iter()
            .map(|c| c.profile.id.as_str())
            .collect::<Vec<_>>(),
        ["c", "a", "b"]
    );
}

#[test]
fn stream_links_follow_a_saved_membership_through_restart_and_leave() {
    let directory = tempfile::tempdir().unwrap();
    let open = || Workspace::new(directory.path().into());
    let pond = channel("42", "pond", "Pond");
    let workspace = open();
    let membership = workspace
        .resolve(pond.clone(), None)
        .unwrap()
        .unwrap()
        .membership_id;
    workspace
        .resolve(channel("51", "fern", "Fern"), None)
        .unwrap();
    let url = "https://example.org/player";
    workspace.edit_stream_link(&membership, url, false).unwrap();
    workspace.edit_stream_link(&membership, url, false).unwrap();
    for invalid in [
        "javascript:alert(1)",
        "file:///x",
        "https://tauri.localhost",
        "https://user:pass@example.org/",
    ] {
        assert!(
            workspace
                .edit_stream_link(&membership, invalid, false)
                .is_err()
        );
    }
    let saved = open().list().unwrap();
    let twitch = stream_links::StreamLink::channel(Platform::Twitch, "pond");
    assert_eq!(saved[0].stream_links.len(), 2);
    assert_eq!(saved[0].stream_links[0], twitch);
    assert_eq!(saved[0].stream_links[1].url, url);
    assert_eq!(
        saved[1].stream_links,
        [stream_links::StreamLink::channel(Platform::Twitch, "fern")]
    );
    workspace
        .edit_stream_link(&membership, &twitch.url, true)
        .unwrap();
    workspace.resolve(pond.clone(), Some(&membership)).unwrap();
    workspace.edit_stream_link(&membership, url, true).unwrap();
    assert!(open().list().unwrap()[0].stream_links.is_empty());
    workspace.edit_stream_link(&membership, url, false).unwrap();
    workspace
        .leave(Platform::Twitch, "42", &membership)
        .unwrap();
    let fresh = workspace.resolve(pond, None).unwrap().unwrap();
    assert_eq!(fresh.stream_links, [twitch]);
    assert!(workspace.edit_stream_link(&membership, url, false).is_err());
}

#[test]
fn an_existing_named_stream_link_keeps_its_url() {
    let saved: JoinedChannel = serde_json::from_value(serde_json::json!({
        "id": "42", "login": "pond", "displayName": "Pond", "avatarUrl": "",
        "streamLinks": [{"name": "Camera", "url": "https://example.org/view"}]
    }))
    .unwrap();
    assert_eq!(
        serde_json::to_value(saved).unwrap()["streamLinks"],
        serde_json::json!([{"url": "https://example.org/view"}])
    );
}

#[test]
fn matching_channel_ids_and_logins_on_two_platforms_keep_their_own_memberships() {
    let settings = tempfile::tempdir().unwrap();
    let open = || Workspace::new(settings.path().into());
    let workspace = open();
    let kick_profile = ChannelProfile {
        platform: Platform::Kick,
        ..channel("42", "pond", "Kick Pond")
    };
    let kick = workspace
        .resolve(kick_profile.clone(), None)
        .unwrap()
        .unwrap();
    let twitch = workspace
        .resolve(channel("42", "pond", "Twitch Pond"), None)
        .unwrap()
        .unwrap();
    assert_ne!(kick.membership_id, twitch.membership_id);
    assert_eq!(kick.stream_links[0].url, "https://kick.com/pond");
    assert_eq!(serde_json::to_value(&kick).unwrap()["platform"], "kick");
    assert_eq!(open().list().unwrap(), [kick.clone(), twitch.clone()]);

    let renamed = ChannelProfile {
        login: "lake".into(),
        ..kick_profile
    };
    assert!(
        workspace
            .resolve(renamed.clone(), Some(&twitch.membership_id))
            .unwrap()
            .is_none()
    );
    let updated = workspace
        .resolve(renamed, Some(&kick.membership_id))
        .unwrap()
        .unwrap();
    assert_eq!(updated.stream_links[0].url, "https://kick.com/lake");
    assert_eq!(open().list_for(Platform::Twitch).unwrap(), [twitch.clone()]);
    assert!(
        !workspace
            .leave(Platform::Kick, "42", &twitch.membership_id)
            .unwrap()
    );
    assert!(
        workspace
            .leave(Platform::Kick, "42", &kick.membership_id)
            .unwrap()
    );
    assert_eq!(open().list().unwrap(), [twitch]);
}

#[test]
fn a_fresh_workspace_reopens_joined_channels_in_order_with_their_latest_profiles() {
    let settings = tempfile::tempdir().unwrap();
    let open = || Workspace::new(settings.path().join("Twigchat"));
    let room_a = channel("42", "ol_web", "OL_Web");
    let room_b = channel("73", "snailpace", "Snailpace");
    let renamed_a = channel("42", "river_pond", "River_Pond");

    let workspace = open();
    assert!(workspace.list().unwrap().is_empty());
    let joined_a = workspace.resolve(room_a, None).unwrap().unwrap();
    let joined_b = workspace.resolve(room_b, None).unwrap().unwrap();
    let updated_a = workspace
        .resolve(renamed_a.clone(), Some(&joined_a.membership_id))
        .unwrap()
        .unwrap();
    assert_eq!(updated_a.membership_id, joined_a.membership_id);
    assert_eq!(updated_a.profile, renamed_a);
    assert_eq!(
        updated_a.stream_links,
        [stream_links::StreamLink::channel(
            Platform::Twitch,
            "river_pond"
        )]
    );
    drop(workspace);

    assert_eq!(open().list().unwrap(), [updated_a, joined_b]);
}

#[test]
fn leaving_in_another_window_survives_a_late_profile_refresh_and_relaunch() {
    let settings = tempfile::tempdir().unwrap();
    let open = || Workspace::new(settings.path().into());
    let workspace = open();
    let room_a = channel("42", "ol_web", "OL_Web");
    let room_b = channel("73", "snailpace", "Snailpace");
    let renamed_b = channel("73", "river_pond", "River_Pond");
    let joined_a = workspace.resolve(room_a.clone(), None).unwrap().unwrap();
    let joined_b = workspace.resolve(room_b, None).unwrap().unwrap();

    let other_window = open();
    assert!(
        other_window
            .leave(room_a.platform, &room_a.id, &joined_a.membership_id)
            .unwrap()
    );
    assert!(
        workspace
            .resolve(room_a.clone(), Some(&joined_a.membership_id))
            .unwrap()
            .is_none()
    );
    let updated_b = workspace
        .resolve(renamed_b, Some(&joined_b.membership_id))
        .unwrap()
        .unwrap();
    assert_eq!(open().list().unwrap(), [updated_b.clone()]);

    let rejoined_a = other_window.resolve(room_a.clone(), None).unwrap().unwrap();
    assert_ne!(joined_a.membership_id, rejoined_a.membership_id);
    assert!(
        workspace
            .resolve(room_a, Some(&joined_a.membership_id))
            .unwrap()
            .is_none()
    );
    assert!(
        !workspace
            .leave(Platform::Twitch, "42", &joined_a.membership_id)
            .unwrap()
    );
    assert_eq!(open().list().unwrap(), [updated_b, rejoined_a]);
}

#[test]
fn windows_joining_different_channels_together_preserve_each_membership() {
    let settings = tempfile::tempdir().unwrap();
    let wait_for_windows = std::sync::Barrier::new(4);
    std::thread::scope(|scope| {
        for (id, login) in [("1", "river"), ("2", "pond"), ("3", "snail"), ("4", "lake")] {
            let workspace = Workspace::new(settings.path().into());
            let barrier = &wait_for_windows;
            scope.spawn(move || {
                barrier.wait();
                workspace
                    .resolve(channel(id, login, login), None)
                    .unwrap()
                    .unwrap();
            });
        }
    });

    let mut logins: Vec<_> = Workspace::new(settings.path().into())
        .list()
        .unwrap()
        .into_iter()
        .map(|room| room.profile.login)
        .collect();
    logins.sort();
    assert_eq!(logins, ["lake", "pond", "river", "snail"]);
}

#[test]
fn a_failed_read_preserves_the_original_saved_list() {
    let settings = tempfile::tempdir().unwrap();
    let file = settings.path().join(JOINED_CHANNELS);
    let incomplete = br#"[{"id":"42""#;
    fs::write(&file, incomplete).unwrap();
    let workspace = Workspace::new(settings.path().into());

    assert!(workspace.list().is_err());
    assert!(
        workspace
            .resolve(channel("73", "snailpace", "Snailpace"), None)
            .is_err()
    );
    assert!(
        workspace
            .leave(Platform::Twitch, "42", "some-membership")
            .is_err()
    );
    assert_eq!(fs::read(file).unwrap(), incomplete);
}

#[test]
fn a_sparse_refresh_keeps_the_profile_and_identity_saved_by_an_older_build() {
    let settings = tempfile::tempdir().unwrap();
    fs::write(settings.path().join(JOINED_CHANNELS), br#"[{"id":"42","login":"ol_web","displayName":"OL_Web","avatarUrl":"https://example.com/cached.png"}]"#).unwrap();
    let workspace = Workspace::new(settings.path().into());
    let saved = workspace.list().unwrap().remove(0);
    assert_eq!(saved.profile.platform, Platform::Twitch);
    assert_eq!(saved.membership_id, "legacy-42");
    let profile = ChannelProfile {
        platform: Platform::Twitch,
        id: "42".into(),
        login: "ol_web".into(),
        display_name: String::new(),
        avatar_url: String::new(),
    };
    let updated = workspace
        .resolve(profile.clone(), Some(&saved.membership_id))
        .unwrap()
        .unwrap();
    assert_eq!(updated, saved);
    assert_eq!(updated.profile.display_name, "OL_Web");
    assert_eq!(updated.profile.avatar_url, "https://example.com/cached.png");
    assert!(
        workspace
            .leave(Platform::Twitch, "42", &saved.membership_id)
            .unwrap()
    );
    let fresh = workspace.resolve(profile, None).unwrap().unwrap();
    assert_ne!(fresh.membership_id, saved.membership_id);
    assert_eq!(fresh.profile.display_name, "ol_web");
    assert!(fresh.profile.avatar_url.is_empty());
}
