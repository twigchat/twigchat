use super::*;
use futures_util::{SinkExt, StreamExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{WebSocketStream, accept_async, tungstenite::Message};

mod emotes;

async fn open_reader(
    desktop: &Desktop,
    peer: &TcpListener,
    selection: &str,
    login: &str,
    saved: Option<&Value>,
) -> WebSocketStream<TcpStream> {
    desktop.invoke(
        "open_guest_channel",
        json!({
            "selection": selection, "login": login, "onUpdate": "__CHANNEL__:2",
            "generation": desktop.app.state::<Arc<Accounts>>().remembered.generation(),
            "broadcasterId": saved.map(|channel| &channel["id"]),
            "membershipId": saved.map(|channel| &channel["membershipId"]),
        }),
    );
    guest_socket(peer).await
}

async fn guest_socket(peer: &TcpListener) -> WebSocketStream<TcpStream> {
    let (tcp, _) = tokio::time::timeout(Duration::from_secs(5), peer.accept())
        .await
        .unwrap()
        .unwrap();
    let mut socket = accept_async(tcp).await.unwrap();
    socket
        .send(Message::text(":tmi.twitch.tv 001 guest :Welcome"))
        .await
        .unwrap();
    socket
}

async fn expect_closed(mut socket: WebSocketStream<TcpStream>) {
    // The anonymous handshake may already have reached the peer before cancellation.
    tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(Ok(frame)) = socket.next().await {
            if frame.is_close() {
                break;
            }
        }
    })
    .await
    .expect("the retired guest reader drops its socket");
}

#[tokio::test]
async fn a_guest_reconnects_quietly_and_requires_the_same_room_on_each_socket() {
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new_async().await;
    let peer = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("ws://{}", peer.local_addr().unwrap())
        .parse()
        .unwrap();
    let mut desktop = Desktop::launch(directory.path(), &server, &endpoint);
    desktop
        .app
        .state::<Arc<Accounts>>()
        .remembered
        .check_due()
        .await;

    let mut original = open_reader(&desktop, &peer, "guest", "pond", None).await;
    let saved = verify(&mut desktop, &mut original, "pond", "19").await;
    original
        .send(Message::text(
            "@id=m1;room-id=19;user-id=6;tmi-sent-ts=1000 :fern!f@f PRIVMSG #pond :before",
        ))
        .await
        .unwrap();
    assert_eq!(desktop.next_update().await["update"]["id"], "m1");
    original.close(None).await.unwrap();

    let mut replacement = guest_socket(&peer).await;
    replacement.send(Message::text(concat!(
        "@id=early;room-id=19;user-id=6;tmi-sent-ts=2000 :fern!f@f PRIVMSG #pond :too early\r\n",
        "@target-msg-id=m1 :tmi.twitch.tv CLEARMSG #pond :before\r\n",
        "@room-id=19 :tmi.twitch.tv ROOMSTATE #pond\r\n",
        "@id=m2;room-id=19;user-id=6;tmi-sent-ts=2000 :fern!f@f PRIVMSG #pond :after"
    ))).await.unwrap();
    assert_eq!(desktop.next_update().await["update"]["id"], "m2");

    replacement
        .send(Message::text(":tmi.twitch.tv RECONNECT"))
        .await
        .unwrap();
    let mut reused_login = guest_socket(&peer).await;
    reused_login
        .send(Message::text(concat!(
            "@room-id=99 :tmi.twitch.tv ROOMSTATE #pond\r\n",
            "@id=wrong;room-id=99;user-id=6;tmi-sent-ts=3000 :fern!f@f PRIVMSG #pond :wrong room"
        )))
        .await
        .unwrap();
    assert_eq!(
        desktop.next_update().await,
        json!({"channel":"pond","update":{"kind":"unverified"}})
    );
    expect_closed(reused_login).await;
    assert!(desktop.updates.try_recv().is_err());
    assert_eq!(
        desktop.invoke("list_joined_channels", json!({})),
        json!([saved])
    );
}

async fn verify(
    desktop: &mut Desktop,
    socket: &mut WebSocketStream<TcpStream>,
    login: &str,
    id: &str,
) -> Value {
    socket
        .send(Message::text(format!(
            "@room-id={id} :tmi.twitch.tv ROOMSTATE #{login}"
        )))
        .await
        .unwrap();
    let resolved = desktop.next_update().await;
    assert_eq!(resolved["channel"], login);
    assert_eq!(resolved["update"]["kind"], "channel-resolved");
    assert_eq!(resolved["update"]["channel"]["id"], id);
    assert_eq!(
        desktop.next_update().await,
        json!({"channel":login,"update":{"kind":"joined"}})
    );
    resolved["update"]["channel"].clone()
}

#[tokio::test]
async fn a_pending_search_result_joins_as_a_guest_only_if_its_broadcaster_id_still_matches() {
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new_async().await;
    let peer = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("ws://{}", peer.local_addr().unwrap())
        .parse()
        .unwrap();
    let mut desktop = Desktop::launch(directory.path(), &server, &endpoint);
    desktop
        .app
        .state::<Arc<Accounts>>()
        .remembered
        .check_due()
        .await;
    let target = json!({"id":"19"});
    let mut renamed = open_reader(&desktop, &peer, "reassigned", "pond", Some(&target)).await;
    renamed
        .send(Message::text("@room-id=88 :tmi.twitch.tv ROOMSTATE #pond"))
        .await
        .unwrap();
    assert_eq!(desktop.next_update().await["update"]["kind"], "unverified");
    assert_eq!(desktop.invoke("list_joined_channels", json!({})), json!([]));

    let mut same = open_reader(&desktop, &peer, "original", "pond", Some(&target)).await;
    let saved = verify(&mut desktop, &mut same, "pond", "19").await;
    assert_eq!(
        desktop.invoke("list_joined_channels", json!({})),
        json!([saved])
    );
}

#[tokio::test]
async fn leaving_kick_during_a_guest_join_preserves_the_twitch_reader_with_the_same_id() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = Workspace::new(directory.path().into());
    let join_kick = |id: &str, login: &str| {
        let profile = ChannelProfile {
            platform: Platform::Kick,
            id: id.into(),
            login: login.into(),
            display_name: login.into(),
            avatar_url: String::new(),
        };
        workspace.resolve(profile, None).unwrap().unwrap()
    };
    let same_id = join_kick("19", "fern");
    let same_login = join_kick("72", "pond");
    let server = Server::new_async().await;
    let peer = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("ws://{}", peer.local_addr().unwrap())
        .parse()
        .unwrap();
    let mut desktop = Desktop::launch(directory.path(), &server, &endpoint);
    desktop
        .app
        .state::<Arc<Accounts>>()
        .remembered
        .check_due()
        .await;

    let mut reader = open_reader(&desktop, &peer, "guest", "pond", None).await;
    assert_eq!(
        desktop.invoke(
            "leave_channel",
            json!({
                "id":"19", "membershipId":same_id.membership_id, "platform":"kick"
            })
        ),
        true
    );
    let twitch = verify(&mut desktop, &mut reader, "pond", "19").await;
    assert_eq!(
        desktop.invoke("list_joined_channels", json!({})),
        json!([same_login, twitch])
    );
}

#[tokio::test]
async fn two_signed_out_readers_verify_their_own_room_and_deliver_background_moderation() {
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new_async().await;
    let peer = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("ws://{}", peer.local_addr().unwrap())
        .parse()
        .unwrap();
    let mut desktop = Desktop::launch(directory.path(), &server, &endpoint);
    desktop
        .app
        .state::<Arc<Accounts>>()
        .remembered
        .check_due()
        .await;
    let mut pond = open_reader(&desktop, &peer, "first", "pond", None).await;
    assert_eq!(desktop.invoke("list_joined_channels", json!({})), json!([]));
    pond.send(Message::text(
        "@id=early;room-id=19;user-id=6;tmi-sent-ts=1000 :fern!f@f PRIVMSG #pond :early",
    ))
    .await
    .unwrap();
    let channel = verify(&mut desktop, &mut pond, "pond", "19").await;
    let mut second = open_reader(&desktop, &peer, "second", "snail", None).await;
    let other = verify(&mut desktop, &mut second, "snail", "72").await;

    pond.send(Message::text(concat!(
        "@id=m1;room-id=19;user-id=6;tmi-sent-ts=1000 :fern!f@f PRIVMSG #pond :message in A\r\n",
        "@target-msg-id=m1 :tmi.twitch.tv CLEARMSG #pond :message in A"
    )))
    .await
    .unwrap();
    let message = desktop.next_update().await;
    assert_eq!(message["channel"], "pond");
    assert_eq!(message["update"]["text"], "message in A");
    let deleted = desktop.next_update().await;
    assert_eq!(deleted["channel"], "pond");
    assert_eq!(deleted["update"]["kind"], "delete");
    assert_eq!(deleted["update"]["id"], message["update"]["id"]);
    assert!(
        desktop
            .try_invoke(
                "send_chat_message",
                json!({"selection":"first","text":"unavailable"})
            )
            .is_err()
    );

    pond.close(None).await.unwrap();
    let mut rejoining = guest_socket(&peer).await;
    assert_eq!(
        desktop.invoke(
            "leave_channel",
            json!({"id":"19","membershipId":channel["membershipId"]})
        ),
        true
    );
    // The room may have closed before its replacement socket returns the channel ID.
    let _ = rejoining
        .send(Message::text(concat!(
            "@room-id=19 :tmi.twitch.tv ROOMSTATE #pond\r\n",
            "@id=late;room-id=19;user-id=6;tmi-sent-ts=2000 :fern!f@f PRIVMSG #pond :already left"
        )))
        .await;
    expect_closed(rejoining).await;
    second
        .send(Message::text(
            "@id=m2;room-id=72;user-id=6;tmi-sent-ts=2000 :fern!f@f PRIVMSG #snail :still joined",
        ))
        .await
        .unwrap();
    let message = desktop.next_update().await;
    assert_eq!(message["channel"], "snail");
    assert_eq!(message["update"]["text"], "still joined");
    second
        .send(Message::text(
            "@msg-id=no_permission :tmi.twitch.tv NOTICE #snail :Denied",
        ))
        .await
        .unwrap();
    assert_eq!(
        desktop.next_update().await,
        json!({"channel":"snail","update":{"kind":"inaccessible"}})
    );
    expect_closed(second).await;
    assert_eq!(
        desktop.invoke("list_joined_channels", json!({})),
        json!([other])
    );
}

#[tokio::test]
async fn restored_guest_membership_refuses_a_reused_login_and_survives_a_network_loss() {
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new_async().await;
    let peer = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("ws://{}", peer.local_addr().unwrap())
        .parse()
        .unwrap();
    let saved = {
        let mut desktop = Desktop::launch(directory.path(), &server, &endpoint);
        desktop
            .app
            .state::<Arc<Accounts>>()
            .remembered
            .check_due()
            .await;
        let mut socket = open_reader(&desktop, &peer, "first", "pond", None).await;
        verify(&mut desktop, &mut socket, "pond", "19").await
    };
    let mut reopened = Desktop::launch(directory.path(), &server, &endpoint);
    reopened
        .app
        .state::<Arc<Accounts>>()
        .remembered
        .check_due()
        .await;
    let mut socket = open_reader(&reopened, &peer, "restored", "pond", Some(&saved)).await;
    socket.send(Message::text(concat!(
        "@room-id=999 :tmi.twitch.tv ROOMSTATE #pond\r\n",
        "@id=wrong;room-id=999;user-id=6;tmi-sent-ts=1000 :fern!f@f PRIVMSG #pond :another channel"
    ))).await.unwrap();
    assert_eq!(
        reopened.next_update().await,
        json!({"channel":"pond","update":{"kind":"unverified"}})
    );

    let mut missing = open_reader(&reopened, &peer, "missing", "unknown", None).await;
    missing.close(None).await.unwrap();
    assert_eq!(
        reopened.next_update().await,
        json!({"channel":"unknown","update":{"kind":"unverified"}})
    );
    assert_eq!(
        reopened.invoke("list_joined_channels", json!({})),
        json!([saved])
    );
}

#[tokio::test]
async fn closing_a_guest_reader_or_signing_in_cancels_pending_room_verification() {
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new_async().await;
    let peer = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("ws://{}", peer.local_addr().unwrap())
        .parse()
        .unwrap();
    let desktop = Desktop::launch(directory.path(), &server, &endpoint);
    let accounts = desktop.app.state::<Arc<Accounts>>();
    accounts.remembered.check_due().await;

    let first = open_reader(&desktop, &peer, "closed", "pond", None).await;
    let second = open_reader(&desktop, &peer, "guest", "snail", None).await;
    desktop.invoke("close_channel", json!({"selection":"closed"}));
    accounts
        .remembered
        .remember(Session {
            viewer: Viewer {
                can_read_emotes: false,
                can_whisper: false,
                id: "42".into(),
                login: "river".into(),
            },
            tokens: Tokens {
                access_token: "access".into(),
                refresh_token: "refresh".into(),
            },
        })
        .await
        .unwrap();

    for socket in [first, second] {
        expect_closed(socket).await;
    }
    assert_eq!(desktop.invoke("list_joined_channels", json!({})), json!([]));
}

#[tokio::test]
async fn a_slow_guest_lookup_cannot_claim_a_login_already_saved_by_another_window() {
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new_async().await;
    let peer = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("ws://{}", peer.local_addr().unwrap())
        .parse()
        .unwrap();
    let mut first = Desktop::launch(directory.path(), &server, &endpoint);
    let mut second = Desktop::launch(directory.path(), &server, &endpoint);
    first
        .app
        .state::<Arc<Accounts>>()
        .remembered
        .check_due()
        .await;
    second
        .app
        .state::<Arc<Accounts>>()
        .remembered
        .check_due()
        .await;
    let mut slow = open_reader(&first, &peer, "first", "pond", None).await;
    let mut fast = open_reader(&second, &peer, "second", "pond", None).await;
    let saved = verify(&mut second, &mut fast, "pond", "19").await;

    slow.send(Message::text("@room-id=72 :tmi.twitch.tv ROOMSTATE #pond"))
        .await
        .unwrap();
    assert_eq!(
        first.next_update().await,
        json!({"channel":"pond","update":{"kind":"unverified"}})
    );
    assert_eq!(
        first.invoke("list_joined_channels", json!({})),
        json!([saved])
    );
}

#[tokio::test]
async fn an_occupied_workspace_lock_does_not_hold_guest_close_or_account_changes() {
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new_async().await;
    let peer = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("ws://{}", peer.local_addr().unwrap())
        .parse()
        .unwrap();
    let mut desktop = Desktop::launch(directory.path(), &server, &endpoint);
    let accounts = desktop.app.state::<Arc<Accounts>>().inner().clone();
    accounts.remembered.check_due().await;
    let mut first = open_reader(&desktop, &peer, "first", "pond", None).await;
    let mut second = open_reader(&desktop, &peer, "second", "snail", None).await;

    // Emulate another Twigchat process holding the workspace transaction open.
    let lock = std::fs::File::create(directory.path().join("joined-channels.lock")).unwrap();
    lock.lock().unwrap();
    let (release, wait) = std::sync::mpsc::channel();
    let blocker = std::thread::spawn(move || {
        let ready = wait.recv_timeout(Duration::from_secs(5));
        drop(lock);
        ready.expect("Close and sign-in both finished before the storage lock was released");
    });
    for (socket, login, id) in [(&mut first, "pond", "19"), (&mut second, "snail", "72")] {
        socket
            .send(Message::text(format!(
                "PING :seen\r\n@room-id={id} :tmi.twitch.tv ROOMSTATE #{login}"
            )))
            .await
            .unwrap();
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                let frame = socket.next().await.unwrap().unwrap();
                if frame.to_text().is_ok_and(|line| line == "PONG :seen") {
                    break;
                }
            }
        })
        .await
        .expect("the guest reader reached the frame carrying ROOMSTATE");
    }
    desktop.invoke("close_channel", json!({"selection":"first"}));
    accounts
        .remembered
        .remember(Session {
            viewer: Viewer {
                can_read_emotes: false,
                can_whisper: false,
                id: "42".into(),
                login: "river".into(),
            },
            tokens: Tokens {
                access_token: "access".into(),
                refresh_token: "refresh".into(),
            },
        })
        .await
        .unwrap();
    release.send(()).unwrap();
    blocker.join().unwrap();
    accounts.remembered.forget("42").await.unwrap();

    // A fresh join after releasing the lock must be the only one saved or delivered.
    let mut fresh = open_reader(&desktop, &peer, "fresh", "fern", None).await;
    let saved = verify(&mut desktop, &mut fresh, "fern", "91").await;
    assert_eq!(
        desktop.invoke("list_joined_channels", json!({})),
        json!([saved])
    );
}
