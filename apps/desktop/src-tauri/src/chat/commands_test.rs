use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use mockito::Server;
use serde_json::{Value, json};
use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponseBody};
use tauri::test::{
    INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context, noop_assets,
};
use tauri::webview::InvokeRequest;
use tauri::{App, Manager, WebviewWindow, WebviewWindowBuilder};
use tokio::sync::mpsc;
use url::Url;

use super::*;
use crate::remembered::{AccountStatus, RememberedAccount, tests::TestVault};
use crate::twitch::{Session, Tokens, Twitch, Viewer};

mod appearance;
mod avatars;
mod badges;
mod better_ttv;
mod filters;
mod focused_time;
mod franker_face_z;
mod guest;
mod joined;
mod name_color;
mod notepad;
mod result_selection;
mod search;
mod seven_tv;
mod streams;
mod viewer_emotes;
mod whispers;

fn emote_replay() -> Value {
    serde_json::from_str(include_str!("../../../tests/fixtures/twitch-emotes.json")).unwrap()
}

struct Desktop {
    app: App<MockRuntime>,
    window: WebviewWindow<MockRuntime>,
    updates: mpsc::UnboundedReceiver<Value>,
}

fn viewer_session(viewer_id: &str) -> Session {
    Session {
        viewer: Viewer {
            can_read_emotes: false,
            can_whisper: false,
            id: viewer_id.into(),
            login: "river".into(),
        },
        tokens: Tokens {
            access_token: "access".into(),
            refresh_token: "refresh".into(),
        },
    }
}

impl Desktop {
    fn launch(directory: &Path, server: &Server, socket: &Url) -> Self {
        Self::launch_at(directory, server, socket, socket)
    }

    fn launch_at(directory: &Path, server: &Server, socket: &Url, guest: &Url) -> Self {
        let base = format!("{}/helix/", server.url()).parse().unwrap();
        let helix = Helix::for_test_server("client".into(), base);
        let chat = Chat {
            franker_face_z: super::franker_face_z::FrankerFaceZ::new(
                format!("{}/v1/", server.url()).parse().unwrap(),
            ),
            better_ttv: super::better_ttv::BetterTtv::new(
                format!("{}/3/cached/", server.url()).parse().unwrap(),
            ),
            seven_tv: super::seven_tv::SevenTv::new(
                helix.http.clone(),
                format!("{}/v3/", server.url()).parse().unwrap(),
            ),
            eventsub: socket::EventSub::for_test_server(helix.clone(), socket.clone()),
            helix,
            rooms: Arc::new(SignedInRooms::new(Workspace::new(directory.to_owned()))),
            guests: Arc::new(GuestReaders::new(guest.as_str())),
        };
        let accounts = Accounts::new(RememberedAccount::new(
            Twitch::for_test_server("client".into(), server.url().parse().unwrap()),
            Arc::new(TestVault::default()),
        ));
        let (send, updates) = mpsc::unbounded_channel();
        let app = crate::desktop_commands(mock_builder())
            .manage(crate::kick::channels::KickChannels::new().unwrap())
            .manage(crate::shell::stream_link_pane::StreamLinkPane::new(
                directory.join("stream-link-profiles"),
            ))
            .manage(chat.rooms.workspace.clone())
            .manage(chat)
            .manage(Arc::new(accounts))
            .channel_interceptor(move |_, _, _, body| {
                if let InvokeResponseBody::Json(text) = body {
                    let _ = send.send(serde_json::from_str(text).unwrap());
                }
                true
            })
            .build(mock_context(noop_assets()))
            .unwrap();
        let window = WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        Self {
            app,
            window,
            updates,
        }
    }

    fn invoke(&self, command: &str, args: Value) -> Value {
        self.try_invoke(command, args).unwrap()
    }

    async fn sign_in_as(&self, viewer_id: &str) {
        self.app
            .state::<Arc<Accounts>>()
            .remembered
            .remember(viewer_session(viewer_id))
            .await
            .unwrap();
    }

    fn try_invoke(&self, command: &str, args: Value) -> Result<Value, Value> {
        invoke_window(&self.window, command, args)
    }

    async fn next_update(&mut self) -> Value {
        tokio::time::timeout(Duration::from_secs(5), self.updates.recv())
            .await
            .expect("desktop command publishes an update")
            .unwrap()
    }
}

pub(crate) fn invoke_window(
    window: &WebviewWindow<MockRuntime>,
    command: &str,
    args: Value,
) -> Result<Value, Value> {
    let request = InvokeRequest {
        cmd: command.into(),
        callback: CallbackFn(0),
        error: CallbackFn(1),
        url: "http://tauri.localhost".parse().unwrap(),
        body: InvokeBody::Json(args),
        headers: Default::default(),
        invoke_key: INVOKE_KEY.to_string(),
    };
    get_ipc_response(window, request).map(|reply| reply.deserialize().unwrap())
}

#[test]
fn stream_link_webview_has_no_app_commands_even_for_a_local_origin() {
    let app = crate::desktop_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    let child = WebviewWindowBuilder::new(&app, "stream-link", Default::default())
        .build()
        .unwrap();
    assert_eq!(
        invoke_window(&child, "list_joined_channels", json!({})),
        Err(json!("This webview has no access to Twigchat commands."))
    );
}

#[tokio::test]
async fn a_late_pane_request_cannot_open_the_previous_viewers_browser_profile() {
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new_async().await;
    let desktop = Desktop::launch(
        directory.path(),
        &server,
        &"ws://127.0.0.1:1".parse().unwrap(),
    );
    desktop.sign_in_as("42").await;
    let earlier =
        json!({"page":{"url":"https://www.twitch.tv/pond","viewerId":"42","bounds":null}});
    desktop
        .app
        .state::<Arc<Accounts>>()
        .remembered
        .remember_after_consent(viewer_session("83"), Some("42"))
        .await
        .unwrap();
    assert_eq!(
        desktop.try_invoke("set_stream_link_pane", earlier),
        Err(json!("The selected stream website profile changed."))
    );
}

#[tokio::test]
async fn a_kick_website_uses_the_guest_profile_with_twitch_signed_in() {
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new_async().await;
    let desktop = Desktop::launch(
        directory.path(),
        &server,
        &"ws://127.0.0.1:1".parse().unwrap(),
    );
    desktop.sign_in_as("42").await;
    let request = |viewer: Option<&str>| json!({"page":{"url":"https://kick.com/pond","platform":"kick","viewerId":viewer,"bounds":null}});
    assert_eq!(
        desktop.try_invoke("set_stream_link_pane", request(Some("42"))),
        Err(json!("The selected stream website profile changed."))
    );
    assert_eq!(
        desktop.try_invoke("set_stream_link_pane", request(None)),
        Ok(Value::Null)
    );
}

#[tokio::test]
async fn the_observed_sign_in_distinguishes_two_grants_for_the_same_viewer() {
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new_async().await;
    let socket = Url::parse("ws://127.0.0.1:1").unwrap();
    let mut desktop = Desktop::launch(directory.path(), &server, &socket);
    desktop.sign_in_as("42").await;
    desktop.invoke("observe_account", json!({"onChange": "__CHANNEL__:2"}));
    let first = desktop.next_update().await;
    let generation = first["generation"]
        .as_u64()
        .expect("observed sign-in generation");
    let first_guest = desktop.invoke("remove_account", json!({"viewerId": "42"}));
    desktop.sign_in_as("42").await;
    let mut latest = desktop.next_update().await;
    if latest["kind"] == "signed-out" {
        latest = desktop.next_update().await;
    }
    assert_eq!(latest["kind"], "signed-in");
    assert_eq!(latest["viewer"], first["viewer"]);
    assert!(latest["generation"].as_u64().unwrap() > generation);
    assert!(
        desktop
            .try_invoke(
                "open_channel",
                json!({
                    "selection": "old-reader", "viewerId": "42", "generation": generation,
                    "login": "pond", "onUpdate": "__CHANNEL__:3"
                })
            )
            .is_err()
    );
    let next_guest = desktop.invoke("remove_account", json!({"viewerId": "42"}));
    assert_ne!(first_guest, next_guest);
    assert!(
        desktop
            .try_invoke(
                "open_guest_channel",
                json!({
                "selection": "old-guest", "generation": first_guest["generation"],
                            "login": "pond", "onUpdate": "__CHANNEL__:4"
                        })
            )
            .is_err()
    );
}

#[tokio::test]
async fn guest_readers_require_a_confirmed_signed_out_workspace() {
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new_async().await;
    let desktop = Desktop::launch(
        directory.path(),
        &server,
        &"ws://127.0.0.1:1".parse().unwrap(),
    );
    let args =
        json!({"selection":"guest", "generation":0, "login":"pond", "onUpdate":"__CHANNEL__:2"});
    let reason = json!("Guest reading is available while signed out of Twitch.");
    assert_eq!(
        desktop.try_invoke("open_guest_channel", args.clone()),
        Err(reason.clone())
    );

    desktop.sign_in_as("42").await;
    assert_eq!(
        desktop.try_invoke("open_guest_channel", args.clone()),
        Err(reason.clone())
    );
    let accounts = desktop.app.state::<Arc<Accounts>>();
    let session = accounts.remembered.viewer_session("42").unwrap();
    session.revoke_if_current(&accounts.remembered).await;
    // Twitch may revoke several subscriptions attached to the same grant.
    session.revoke_if_current(&accounts.remembered).await;
    assert_eq!(desktop.try_invoke("open_guest_channel", args), Err(reason));
}

#[tokio::test]
async fn desktop_commands_restore_a_signed_in_join_and_persist_a_signed_out_leave() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = Server::new_async().await;
    let lookup = server.mock("GET", "/helix/users?login=pond")
        .match_header("authorization", "Bearer test-access")
        .with_body(r#"{"data":[{"id":"19","login":"pond","display_name":"Pond","profile_image_url":"https://example.org/pond.png"}]}"#)
        .create_async().await;
    let saved_lookup = server.mock("GET", "/helix/users?id=19")
        .with_body(r#"{"data":[{"id":"19","login":"pond","display_name":"Pond","profile_image_url":"https://example.org/pond.png"}]}"#)
        .create_async().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let socket = format!("ws://{}", listener.local_addr().unwrap())
        .parse()
        .unwrap();
    let channel;
    {
        let mut desktop = Desktop::launch(directory.path(), &server, &socket);
        desktop
            .app
            .state::<Arc<Accounts>>()
            .remembered
            .remember(Session {
                viewer: Viewer {
                    can_read_emotes: false,
                    can_whisper: false,
                    id: "42".into(),
                    login: "river".into(),
                },
                tokens: Tokens {
                    access_token: "test-access".into(),
                    refresh_token: "test-refresh".into(),
                },
            })
            .await
            .unwrap();
        assert_eq!(desktop.invoke("list_joined_channels", json!({})), json!([]));
        desktop.invoke(
            "open_channel",
            json!({
                "selection":"first", "viewerId":"42", "generation":0, "login":"pond", "onUpdate":"__CHANNEL__:2"
            }),
        );
        let update = desktop.next_update().await;
        let membership_id = update["update"]["channel"]["membershipId"]
            .as_str()
            .unwrap();
        assert!(!membership_id.is_empty());
        channel = json!({"id":"19","membershipId":membership_id,"login":"pond","displayName":"Pond","avatarUrl":"https://example.org/pond.png","streamLinks":[{"url":"https://www.twitch.tv/pond"}]});
        assert_eq!(
            update,
            json!({"channel":"pond", "update":{"kind":"channel-resolved","channel":channel}})
        );
        assert_eq!(
            desktop.invoke("list_joined_channels", json!({})),
            json!([channel])
        );
        desktop.invoke("close_channel", json!({"selection":"first"}));
        desktop.invoke(
            "open_channel",
            json!({
                "selection":"second", "viewerId":"42", "generation":0, "login":"pond",
                "broadcasterId":"19", "membershipId":membership_id, "onUpdate":"__CHANNEL__:3"
            }),
        );
        assert_eq!(desktop.next_update().await, update);
        desktop.invoke("close_channel", json!({"selection":"second"}));
    }
    {
        let desktop = Desktop::launch(directory.path(), &server, &socket);
        let viewer = desktop.app.state::<Arc<Accounts>>();
        viewer.remembered.check_due().await;
        assert_eq!(viewer.remembered.status(), AccountStatus::SignedOut);
        assert_eq!(
            desktop.invoke("list_joined_channels", json!({})),
            json!([channel])
        );
        assert_eq!(
            desktop.invoke(
                "leave_channel",
                json!({"id":"19","membershipId":channel["membershipId"]})
            ),
            true
        );
    }
    let restarted = Desktop::launch(directory.path(), &server, &socket);
    assert_eq!(
        restarted.invoke("list_joined_channels", json!({})),
        json!([])
    );
    lookup.assert_async().await;
    saved_lookup.assert_async().await;
}
