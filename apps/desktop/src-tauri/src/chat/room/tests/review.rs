use super::highlights::{accept_irc, accept_irc_login};
use super::*;

async fn saved_reader(
    chat: &Conversation,
) -> (
    Arc<Room>,
    mpsc::UnboundedReceiver<ChatUpdate>,
    JoinHandle<()>,
    TcpListener,
) {
    let saved = chat.room.channel().unwrap().clone();
    let wire = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let guests = GuestReaders::new(&format!("ws://{}", wire.local_addr().unwrap()));
    let (publish, updates) = mpsc::unbounded_channel();
    let room = Arc::new(Room::new(
        ChannelLookup::Saved {
            id: saved.profile.id,
            membership_id: saved.membership_id,
        },
        chat.accounts.remembered.viewer_session("42").unwrap(),
        move |update| publish.send(update).is_ok(),
    ));
    chat.rooms.insert("review".into(), room.clone());
    let task = {
        let (room, accounts, helix, rooms) = (
            room.clone(),
            chat.accounts.clone(),
            chat.helix.clone(),
            chat.rooms.clone(),
        );
        tokio::spawn(async move {
            let eventsub =
                EventSub::for_test_server(helix.clone(), "ws://127.0.0.1:9".parse().unwrap());
            room.run(accounts, helix, eventsub, &rooms, &guests).await;
        })
    };
    (room, updates, task, wire)
}

#[tokio::test]
async fn a_saved_public_room_reads_through_a_temporary_directory_failure() {
    let mut chat = Conversation::join().await;
    chat.room.close();
    timeout(WAIT, &mut chat.session).await.unwrap().unwrap();
    let outage = chat
        .http
        .mock("GET", "/helix/users?id=19")
        .with_status(503)
        .expect(1)
        .create_async()
        .await;
    let (room, mut updates, task, wire) = saved_reader(&chat).await;
    assert!(
        matches!(timeout(WAIT, updates.recv()).await.unwrap().unwrap(), ChatUpdate::ChannelResolved { channel } if channel.profile.id == "19")
    );
    let mut socket = accept_irc(&wire, "19").await;
    assert_eq!(
        timeout(WAIT, updates.recv()).await.unwrap().unwrap(),
        ChatUpdate::Joined
    );
    socket.send(Message::text("@id=public;room-id=19;user-id=8;tmi-sent-ts=1000 :creek!c@c PRIVMSG #pond :Still reading\r\n")).await.unwrap();
    assert!(
        matches!(timeout(WAIT, updates.recv()).await.unwrap().unwrap(), ChatUpdate::Message { id, .. } if id == "public")
    );
    room.close();
    timeout(WAIT, task).await.unwrap().unwrap();
    outage.assert_async().await;
}

#[tokio::test]
async fn a_canonical_rename_rebinds_the_saved_reader_and_its_reconnect() {
    let mut chat = Conversation::join().await;
    chat.room.close();
    timeout(WAIT, &mut chat.session).await.unwrap().unwrap();
    let canonical = chat
        .http
        .mock("GET", "/helix/users?id=19")
        .with_body(r#"{"data":[{"id":"19","login":"riverbank","display_name":"Riverbank"}]}"#)
        .expect(1)
        .create_async()
        .await;
    let (room, mut updates, task, wire) = saved_reader(&chat).await;
    assert!(
        matches!(timeout(WAIT, updates.recv()).await.unwrap().unwrap(), ChatUpdate::ChannelResolved { channel } if channel.profile.login == "riverbank")
    );
    let mut socket = accept_irc_login(&wire, "riverbank", "19").await;
    assert_eq!(
        timeout(WAIT, updates.recv()).await.unwrap().unwrap(),
        ChatUpdate::Joined
    );
    socket.close(None).await.unwrap();
    let mut restored = accept_irc_login(&wire, "riverbank", "19").await;
    assert_eq!(
        timeout(WAIT, updates.recv()).await.unwrap().unwrap(),
        ChatUpdate::Joined
    );
    restored.send(Message::text(concat!(
        "@id=wrong;room-id=99;user-id=8;tmi-sent-ts=1000 :creek!c@c PRIVMSG #pond :Reused old login\r\n",
        "@id=current;room-id=19;user-id=8;tmi-sent-ts=1000 :creek!c@c PRIVMSG #riverbank :Canonical room\r\n"
    ))).await.unwrap();
    assert!(
        matches!(timeout(WAIT, updates.recv()).await.unwrap().unwrap(), ChatUpdate::Message { id, .. } if id == "current")
    );
    room.close();
    timeout(WAIT, task).await.unwrap().unwrap();
    canonical.assert_async().await;
}

#[tokio::test]
async fn a_roomstate_timeout_reports_a_retryable_verification_failure() {
    let mut chat = Conversation::join().await;
    chat.socket.close(None).await.unwrap();
    let _silent = accept_irc(&chat.wire, "").await;
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(16)).await;
    assert_eq!(chat.next_update().await["update"]["kind"], "unverified");
    timeout(WAIT, &mut chat.session).await.unwrap().unwrap();
    tokio::time::resume();
}

#[tokio::test]
async fn a_lifted_or_mirrored_ban_can_be_retried_without_a_permission_probe() {
    let mut chat = Conversation::join().await;
    chat.socket.send(Message::text("@room-id=19;target-user-id=42;tmi-sent-ts=1000 :tmi.twitch.tv CLEARCHAT #pond :riverfern\r\n")).await.unwrap();
    for kind in ["banned", "read-only", "clear-sender"] {
        assert_eq!(chat.next_update().await["update"]["kind"], kind);
    }
    let probe = chat
        .http
        .mock("POST", "/helix/chat/messages")
        .expect(0)
        .create_async()
        .await;
    chat.room.retry_sending().unwrap();
    assert_eq!(chat.next_update().await["update"]["kind"], "sending-ready");
    probe.assert_async().await;
    probe.remove_async().await;
    let send = chat
        .http
        .mock("POST", "/helix/chat/messages")
        .with_body(r#"{"data":[{"is_sent":true,"message_id":"after-lift"}]}"#)
        .expect(1)
        .create_async()
        .await;
    assert_eq!(
        chat.send("Viewer explicitly sends after retry").await["kind"],
        "accepted"
    );
    send.assert_async().await;
    chat.accounts.remembered.forget("42").await.unwrap();
    assert!(chat.room.retry_sending().is_err());
    timeout(WAIT, &mut chat.session).await.unwrap().unwrap();
}

#[tokio::test]
async fn a_delayed_directory_outage_cannot_revert_a_peers_canonical_profile() {
    let mut chat = Conversation::join().await;
    chat.room.close();
    timeout(WAIT, &mut chat.session).await.unwrap().unwrap();
    let (requested, mut requests) = mpsc::unbounded_channel();
    let (release, response) = std::sync::mpsc::channel();
    let response = Mutex::new(response);
    let outage = chat
        .http
        .mock("GET", "/helix/users?id=19")
        .with_status(503)
        .with_body_from_request(move |_| {
            requested.send(()).unwrap();
            response.lock().unwrap().recv_timeout(WAIT).unwrap();
            Vec::new()
        })
        .expect(1)
        .create_async()
        .await;
    let (room, mut updates, task, wire) = saved_reader(&chat).await;
    timeout(WAIT, requests.recv()).await.unwrap().unwrap();
    let saved = chat.room.channel().unwrap();
    let mut canonical = saved.profile.clone();
    canonical.login = "riverbank".into();
    canonical.display_name = "Riverbank".into();
    let latest = chat
        .rooms
        .workspace
        .resolve(canonical, Some(&saved.membership_id))
        .unwrap()
        .unwrap();
    let path = chat.directory.path().join("joined-channels.json");
    let before = std::fs::read(&path).unwrap();
    release.send(()).unwrap();
    assert!(
        matches!(timeout(WAIT, updates.recv()).await.unwrap().unwrap(), ChatUpdate::ChannelResolved { channel } if channel == latest)
    );
    let _socket = accept_irc_login(&wire, "riverbank", "19").await;
    assert_eq!(
        timeout(WAIT, updates.recv()).await.unwrap().unwrap(),
        ChatUpdate::Joined
    );
    assert_eq!(
        std::fs::read(&path).unwrap(),
        before,
        "a fallback is a read, not a stale profile write"
    );
    room.close();
    timeout(WAIT, task).await.unwrap().unwrap();
    outage.assert_async().await;
}

#[tokio::test]
async fn a_waiting_peer_observer_cannot_restore_a_cleared_restriction() {
    let mut chat = Conversation::join().await;
    let saved = chat.room.channel().unwrap().clone();
    let (publish, mut updates) = mpsc::unbounded_channel();
    let peer = Arc::new(Room::new(
        ChannelLookup::Saved {
            id: saved.profile.id.clone(),
            membership_id: saved.membership_id.clone(),
        },
        chat.accounts.remembered.viewer_session("42").unwrap(),
        move |update| publish.send(update).is_ok(),
    ));
    peer.confirm(&chat.rooms, saved.profile, |current| {
        current == Some(saved.membership_id.as_str())
    })
    .unwrap();
    assert!(peer.public_verified());
    assert_eq!(updates.try_recv().unwrap(), ChatUpdate::Joined);
    chat.room.deliver(ChatUpdate::Banned);
    peer.reconcile_restriction();
    assert!(matches!(
        updates.try_recv().unwrap(),
        ChatUpdate::ReadOnly { .. }
    ));
    let blocked = peer.access.lock().unwrap();
    let (started, wait) = std::sync::mpsc::channel();
    let observer = {
        let peer = peer.clone();
        std::thread::spawn(move || {
            started.send(()).unwrap();
            peer.reconcile_restriction();
        })
    };
    wait.recv_timeout(WAIT).unwrap();
    chat.room.retry_sending().unwrap();
    drop(blocked);
    observer.join().unwrap();
    assert_eq!(peer.membership.get().unwrap().denied(), None);
    assert_eq!(updates.try_recv().unwrap(), ChatUpdate::SendingReady);
    assert!(matches!(*peer.access.lock().unwrap(), Access::Joined));
    chat.room.close();
    timeout(WAIT, &mut chat.session).await.unwrap().unwrap();
}

#[tokio::test]
async fn sending_retry_waits_for_a_replacement_roomstate() {
    let mut chat = Conversation::join().await;
    chat.room.deliver(ChatUpdate::Banned);
    assert_eq!(chat.next_update().await["update"]["kind"], "banned");
    assert_eq!(chat.next_update().await["update"]["kind"], "read-only");
    chat.socket.close(None).await.unwrap();
    let mut pending = accept_irc(&chat.wire, "").await;
    assert!(!chat.room.public_ready.load(Ordering::Acquire));
    assert!(chat.room.retry_sending().is_err());
    pending
        .send(Message::text(
            "@room-id=19 :tmi.twitch.tv ROOMSTATE #pond\r\n",
        ))
        .await
        .unwrap();
    assert_eq!(chat.next_update().await["update"]["kind"], "read-only");
    chat.room.retry_sending().unwrap();
    assert_eq!(chat.next_update().await["update"]["kind"], "sending-ready");
    chat.room.close();
    timeout(WAIT, &mut chat.session).await.unwrap().unwrap();
}
