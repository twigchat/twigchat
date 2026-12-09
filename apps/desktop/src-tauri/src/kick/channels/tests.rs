use super::*;
use crate::{
    chat::commands_test::invoke_window,
    kick::account_vault::{AccountVault, AppCredentials, Grant},
};
use mockito::{Matcher, Server};
use tauri::{
    WebviewWindowBuilder,
    ipc::InvokeResponseBody,
    test::{mock_builder, mock_context, noop_assets},
};

struct Fixture {
    workspace: Arc<Workspace>,
    accounts: Arc<KickAccounts>,
    kick: KickChannels,
    vault: AccountVault,
    directory: tempfile::TempDir,
}

impl Fixture {
    fn new(base: &str) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path();
        let vault = AccountVault::new(path);
        vault
            .save_config(&AppCredentials {
                client_id: "sample-app".into(),
                secret: Some("sample-secret".into()),
                selected: Some("42".into()),
            })
            .unwrap();
        vault
            .save_grant(
                "sample-app",
                "42",
                &Grant {
                    login: "viewer".into(),
                    avatar_url: None,
                    refresh: "test-refresh".into(),
                },
            )
            .unwrap();
        let mut kick = KickChannels::new().unwrap();
        kick.direct = None;
        kick.api = Arc::new(Api::new(format!("{base}/").parse().unwrap()).unwrap());
        Self {
            workspace: Arc::new(Workspace::new(path.into())),
            accounts: Arc::new(KickAccounts::for_test(path.into(), base)),
            kick,
            vault,
            directory,
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.vault.forget("sample-app", "42").unwrap();
        self.vault.clear_test_config();
    }
}

async fn app_token(server: &mut Server) -> mockito::Mock {
    server
        .mock("POST", "/token")
        .match_body(Matcher::UrlEncoded(
            "grant_type".into(),
            "client_credentials".into(),
        ))
        .with_body(r#"{"access_token":"sample-app-token","expires_in":86400}"#)
        .create_async()
        .await
}

#[tokio::test]
async fn exact_lookup_guest_reception_and_user_send_pass_through_native_commands() {
    let _vault = crate::credentials::tests::WINDOWS_TEST_VAULT.lock().await;
    let mut server = Server::new_async().await;
    let fixture = Fixture::new(&server.url());
    let _app = app_token(&mut server).await;
    let _viewer = server
        .mock("POST", "/token")
        .match_body(Matcher::UrlEncoded(
            "grant_type".into(),
            "refresh_token".into(),
        ))
        .with_body(r#"{"access_token":"sample-user-token","expires_in":86400}"#)
        .create_async()
        .await;
    let _identity = server
        .mock("GET", "/users")
        .match_header("authorization", "Bearer sample-user-token")
        .with_body(r#"{"data":[{"user_id":42,"name":"Viewer"}]}"#)
        .create_async()
        .await;
    let channels = r#"{"data":[{"broadcaster_user_id":19,"slug":"test-pond","stream_title":"Replay","category":{"name":"Games"},"stream":{"is_live":true,"viewer_count":27,"start_time":"2026-01-02T03:04:05Z","thumbnail":"https://example.org/thumbnail"}}]}"#;
    let _by_name = server
        .mock("GET", "/channels?slug=test-pond")
        .match_header("authorization", "Bearer sample-app-token")
        .with_body(channels)
        .create_async()
        .await;
    let _by_id = server
        .mock("GET", "/channels?broadcaster_user_id=19")
        .with_body(channels)
        .create_async()
        .await;
    let _photo=server.mock("GET","/users?id=19").with_body(r#"{"data":[{"user_id":19,"name":"Test Pond","profile_picture":"https://example.org/pond.png"}]}"#).create_async().await;
    let _send=server.mock("POST","/chat").match_header("authorization","Bearer sample-user-token")
        .match_body(Matcher::Json(json!({"broadcaster_user_id":19,"type":"user","content":" hello ","reply_to_message_id":"parent"})))
        .with_body(r#"{"data":{"message_id":"confirmed","is_sent":true}}"#).expect(1).create_async().await;

    let (events, mut updates) = tokio::sync::mpsc::unbounded_channel();
    let app = crate::desktop_commands(mock_builder())
        .manage(fixture.workspace.clone())
        .manage(fixture.accounts.clone())
        .manage(fixture.kick.clone())
        .manage(KickWebhook::new(fixture.directory.path().into()))
        .channel_interceptor(move |_, _, _, body| {
            if let InvokeResponseBody::Json(body) = body {
                events
                    .send(serde_json::from_str::<Value>(body).unwrap())
                    .unwrap()
            }
            true
        })
        .build(mock_context(noop_assets()))
        .unwrap();
    let window = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    let invoke = |name, args| invoke_window(&window, name, args);
    let photos = server.mock("GET", "/users?id=12&id=99")
        .match_header("authorization", "Bearer sample-user-token")
        .with_body(r#"{"data":[{"user_id":12,"name":"Pond_Friend","profile_picture":"https://files.kick.com/images/pond.png"},{"user_id":99,"name":"Other","profile_picture":null},{"user_id":42,"name":"Viewer","profile_picture":"https://files.kick.com/images/viewer.png"}]}"#)
        .create_async().await;
    assert_eq!(
        invoke(
            "get_kick_profile_avatars",
            json!({"viewerId":"42","userIds":["12","99"]})
        )
        .unwrap(),
        json!({"12":"https://files.kick.com/images/pond.png"})
    );
    photos.assert_async().await;
    let search = invoke("search_kick_channels", json!({"query":" Test-Pond "})).unwrap();
    assert_eq!(search[0]["platform"], "kick");
    assert_eq!(search[0]["id"], "19");
    assert_eq!(search[0]["avatarUrl"], "https://example.org/pond.png");
    assert_eq!(search[0]["displayName"], "Test Pond");
    assert_eq!(search[0]["gameName"], "Games");
    let streams = invoke("get_kick_channel_streams", json!({"broadcasterIds":["19"]})).unwrap();
    assert_eq!(streams[0]["viewerCount"], 27);
    assert!(
        invoke(
            "get_kick_channel_streams",
            json!({"broadcasterIds":["19","19"]})
        )
        .is_err()
    );

    invoke("open_kick_channel",json!({"selection":"one","viewerId":"42","login":"test-pond","broadcasterId":"19","onUpdate":"__CHANNEL__:1"})).unwrap();
    let resolved = tokio::time::timeout(Duration::from_secs(3), updates.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(resolved["update"]["kind"], "channel-resolved");
    assert_eq!(
        resolved["update"]["channel"]["streamLinks"][0]["url"],
        "https://kick.com/test-pond"
    );
    assert_eq!(updates.recv().await.unwrap()["update"]["kind"], "joined");
    assert_eq!(
        updates.recv().await.unwrap()["update"]["kind"],
        "kick-reception"
    );
    let send = json!({"selection":"one","viewerId":"42","text":" hello ","replyParentMessageId":"parent","emoteNames":["Hello"]});
    let mut wrong = send.clone();
    wrong["viewerId"] = json!("7");
    assert!(invoke("send_kick_chat_message", wrong).is_err());
    let receipt = invoke("send_kick_chat_message", send.clone()).unwrap();
    assert_eq!(receipt["kind"], "accepted");
    assert_eq!(receipt["senderName"], "Viewer");
    assert_eq!(receipt["emoteUsage"]["Hello"], 1);
    invoke("close_kick_channel", json!({"selection":"one"})).unwrap();
    assert!(invoke("send_kick_chat_message", send).is_err());
    _send.assert_async().await;
}

#[tokio::test]
async fn chat_subscriptions_share_readers_and_only_remove_records_owned_by_this_installation() {
    let _vault = crate::credentials::tests::WINDOWS_TEST_VAULT.lock().await;
    let mut server = Server::new_async().await;
    let f = Fixture::new(&server.url());
    let _app = app_token(&mut server).await;
    let list=server.mock("GET","/events/subscriptions?broadcaster_user_id=19")
        .with_body(r#"{"data":[{"app_id":"another-app","broadcaster_user_id":19,"event":"chat.message.sent","method":"webhook","version":1,"id":"another-app-sub"}]}"#).expect(1).create_async().await;
    let create=server.mock("POST","/events/subscriptions").match_body(Matcher::Json(json!({
        "broadcaster_user_id":19,"events":[{"name":"chat.message.sent","version":1}],"method":"webhook"
    }))).with_body(r#"{"data":[{"subscription_id":"ours","name":"chat.message.sent","version":1,"error":""}]}"#).expect(1).create_async().await;
    let delete = server
        .mock("DELETE", "/events/subscriptions?id=ours")
        .match_header("authorization", "Bearer sample-app-token")
        .with_status(204)
        .expect(1)
        .create_async()
        .await;
    let shared = &f.kick.subscriptions;
    let a = shared
        .ensure(&f.kick.api, &f.accounts, &f.workspace, "first", 19)
        .await
        .unwrap();
    let b = shared
        .ensure(&f.kick.api, &f.accounts, &f.workspace, "second", 19)
        .await
        .unwrap();
    assert_eq!(a, b);
    shared
        .release(&f.kick.api, &f.accounts, &f.workspace, "first", a)
        .await;
    assert!(!delete.matched_async().await);
    assert_eq!(
        f.workspace
            .kick_subscriptions("sample-app")
            .unwrap()
            .get("ours"),
        Some(&19)
    );
    shared
        .release(&f.kick.api, &f.accounts, &f.workspace, "second", b)
        .await;
    list.assert_async().await;
    create.assert_async().await;
    delete.assert_async().await;
    assert!(
        f.workspace
            .kick_subscriptions("sample-app")
            .unwrap()
            .is_empty()
    );

    let _borrowed=server.mock("GET","/events/subscriptions?broadcaster_user_id=72").with_body(r#"{"data":[{"app_id":"sample-app","broadcaster_user_id":72,"event":"chat.message.sent","method":"webhook","version":1,"id":"preexisting"}]}"#).create_async().await;
    let leave_existing = server
        .mock("DELETE", "/events/subscriptions?id=preexisting")
        .expect(0)
        .create_async()
        .await;
    let k = shared
        .ensure(&f.kick.api, &f.accounts, &f.workspace, "borrowed", 72)
        .await
        .unwrap();
    shared
        .release(&f.kick.api, &f.accounts, &f.workspace, "borrowed", k)
        .await;
    leave_existing.assert_async().await;
}

#[tokio::test]
async fn a_reader_receives_its_verified_room_and_releases_the_subscription_when_disabled() {
    let _vault = crate::credentials::tests::WINDOWS_TEST_VAULT.lock().await;
    use crate::kick::webhook::{KickChatMessage, WebhookStatus};
    use tokio::sync::{broadcast, mpsc};

    let mut server = Server::new_async().await;
    let fixture = Fixture::new(&server.url());
    let _app = app_token(&mut server).await;
    let _list = server
        .mock("GET", "/events/subscriptions?broadcaster_user_id=19")
        .with_body(r#"{"data":[]}"#)
        .create_async()
        .await;
    let _created = server
        .mock("POST", "/events/subscriptions")
        .with_body(
            r#"{"data":[{"name":"chat.message.sent","version":1,"subscription_id":"owned"}]}"#,
        )
        .create_async()
        .await;
    let deleted = server
        .mock("DELETE", "/events/subscriptions?id=owned")
        .with_status(204)
        .expect(1)
        .create_async()
        .await;
    let (observed, mut updates) = mpsc::unbounded_channel();
    let reader = Reader {
        selection: "active".into(),
        login: "pond".into(),
        viewer_id: None,
        membership_id: None,
        channel: OnceLock::new(),
        left: Mutex::default(),
        closed: watch::channel(false).0,
        sending: Default::default(),
        on_update: Channel::new(move |body| {
            if let InvokeResponseBody::Json(body) = body {
                observed
                    .send(serde_json::from_str::<Value>(&body).unwrap())
                    .unwrap();
            }
            Ok(())
        }),
    };
    let closed = reader.closed.clone();
    let (status, state) = watch::channel(WebhookStatus {
        enabled: true,
        listening: true,
        ..Default::default()
    });
    let (messages, incoming) = broadcast::channel(10);
    let kick = fixture.kick.clone();
    let accounts = fixture.accounts.clone();
    let workspace = fixture.workspace.clone();
    let background = tokio::spawn(async move {
        receiving::listen(&kick, &reader, &accounts, &workspace, 19, state, incoming).await;
    });
    let ready = tokio::time::timeout(Duration::from_secs(3), updates.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(
        ready["update"]["reason"]
            .as_str()
            .unwrap()
            .contains("Waiting for Kick")
    );
    for (room, id) in [(7, "other"), (19, "here")] {
        let event: KickChatMessage = serde_json::from_value(json!({
            "broadcaster":{"user_id":room,"username":"room"},"sender":{"user_id":6,"username":"Fern"},
            "message_id":id,"created_at":"2026-01-02T03:04:05Z","content":"Okayeg"
        })).unwrap();
        messages.send(Arc::new(event)).unwrap();
    }
    let confirmed = tokio::time::timeout(Duration::from_secs(3), updates.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        confirmed["update"],
        json!({"kind":"kick-reception","reason":null})
    );
    let received = tokio::time::timeout(Duration::from_secs(3), updates.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(received["update"]["id"], "here");
    assert_eq!(received["channel"], "pond");
    status.send_replace(WebhookStatus::default());
    let disabled = tokio::time::timeout(Duration::from_secs(3), updates.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(
        disabled["update"]["reason"]
            .as_str()
            .unwrap()
            .contains("Incoming Kick chat is unavailable")
    );
    closed.send_replace(true);
    tokio::time::timeout(Duration::from_secs(3), background)
        .await
        .unwrap()
        .unwrap();
    deleted.assert_async().await;
}
