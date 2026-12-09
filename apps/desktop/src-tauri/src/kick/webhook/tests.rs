use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use chrono::{SecondsFormat, Utc};
use hyper::StatusCode;
use mockito::Server;
use reqwest::Client;
use rsa::{
    Pkcs1v15Sign, RsaPrivateKey,
    pkcs8::{EncodePublicKey, LineEnding},
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

pub(super) fn test_key() -> &'static RsaPrivateKey {
    static KEY: OnceLock<RsaPrivateKey> = OnceLock::new();
    KEY.get_or_init(|| RsaPrivateKey::new(&mut rand::thread_rng(), 2048).unwrap())
}

fn stamp() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn signed(
    http: &Client,
    url: &str,
    body: &str,
    id: &str,
    timestamp: &str,
    kind: &str,
    version: &str,
) -> reqwest::RequestBuilder {
    let signed = format!("{id}.{timestamp}.{body}");
    let signature = test_key()
        .sign(Pkcs1v15Sign::new::<Sha256>(), &Sha256::digest(signed))
        .unwrap();
    http.post(url)
        .header("kick-event-message-id", id)
        .header("kick-event-type", kind)
        .header("kick-event-version", version)
        .header("kick-event-message-timestamp", timestamp)
        .header("kick-event-signature", STANDARD.encode(signature))
        .body(body.to_owned())
}

async fn unused_address() -> SocketAddr {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap()
        .local_addr()
        .unwrap()
}

#[tokio::test]
async fn verified_chat_reaches_native_readers_once_and_only_within_the_delivery_window() {
    let mut keys = Server::new_async().await;
    let key = keys.mock("GET", "/public/v1/public-key")
        .with_body(json!({"data":{"public_key":test_key().to_public_key().to_public_key_pem(LineEnding::LF).unwrap()}}).to_string())
        .expect(1).create_async().await;
    let workspace = tempfile::tempdir().unwrap();
    let mut receiver = KickWebhook::new(workspace.path().into());
    Arc::get_mut(&mut receiver.deliveries).unwrap().keys =
        SigningKeys::testing(format!("{}/public/v1/public-key", keys.url()));
    receiver.address = unused_address().await;
    let mut messages = receiver.subscribe();
    let status = receiver.observe();
    std::fs::write(workspace.path().join("kick-webhook-enabled"), []).unwrap();
    receiver.restore(true).await;
    assert!(status.borrow().listening);
    let http = Client::builder().no_proxy().build().unwrap();
    let url = format!("http://{}/kick/events", receiver.address);
    let time = stamp();
    let body = serde_json::to_string_pretty(&json!({
        "message_id":"chat-id", "content":"A 🦋  Wave", "created_at":time,
        "broadcaster":{"user_id":51,"username":"Pond","channel_slug":"pond"},
        "sender":{"user_id":12,"username":"Fern","identity":{"badges":[{"type":"moderator","text":"Moderator"}]}},
        "replies_to":{"message_id":"parent","content":"hey","sender":{"user_id":14,"username":"River"}},
        "emotes":[{"emote_id":"4","positions":[{"s":4,"e":8}]}]
    })).unwrap();
    let post = |id, time, kind, version| signed(&http, &url, &body, id, time, kind, version);
    let valid = || post("delivery-1", &time, "chat.message.sent", "1");
    let changed = valid().body(format!("{body} ")).send().await.unwrap();
    assert_eq!(changed.status(), StatusCode::FORBIDDEN);
    let old = (Utc::now() - chrono::Duration::minutes(10)).to_rfc3339();
    assert_eq!(
        post("expired", &old, "chat.message.sent", "1")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    for (kind, version) in [("chat.message.sent", "2"), ("channel.followed", "1")] {
        assert_eq!(
            post("unrelated", &time, kind, version)
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::NO_CONTENT
        );
    }
    assert!(messages.try_recv().is_err());
    assert!(status.borrow().last_event_at.is_none());
    let other_payload = r#"{"broadcaster":{"user_id":51},"follower":{"user_id":12}}"#;
    let mislabeled = signed(
        &http,
        &url,
        other_payload,
        "other-event",
        &time,
        "chat.message.sent",
        "1",
    )
    .send()
    .await
    .unwrap();
    assert_eq!(mislabeled.status(), StatusCode::BAD_REQUEST);
    assert!(messages.try_recv().is_err());
    assert_eq!(
        valid().send().await.unwrap().status(),
        StatusCode::NO_CONTENT
    );
    let message = messages.try_recv().unwrap();
    assert_eq!(message.broadcaster.user_id, 51);
    assert_eq!(message.sender.user_id, 12);
    assert_eq!(message.content, "A 🦋  Wave");
    assert_eq!(message.replies_to.as_ref().unwrap().message_id, "parent");
    assert!(status.borrow().last_event_at.is_some());
    assert_eq!(
        valid().send().await.unwrap().status(),
        StatusCode::NO_CONTENT
    );
    assert!(messages.try_recv().is_err());
    let wrong = http.post(format!("{url}/wrong")).send().await.unwrap();
    assert_eq!(wrong.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        http.get(&url).send().await.unwrap().status(),
        StatusCode::METHOD_NOT_ALLOWED
    );
    assert_eq!(
        http.post(&url)
            .body(vec![0; 65537])
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::PAYLOAD_TOO_LARGE
    );
    key.assert_async().await;
}

#[tokio::test]
async fn receiver_stays_off_by_default_and_retries_a_saved_opt_in_after_a_bind_failure() {
    let workspace = tempfile::tempdir().unwrap();
    let occupied = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let address = occupied.local_addr().unwrap();
    let mut receiver = KickWebhook::new(workspace.path().into());
    receiver.address = address;
    receiver.restore(true).await;
    assert_eq!(*receiver.observe().borrow(), WebhookStatus::default());
    std::fs::write(workspace.path().join("kick-webhook-enabled"), []).unwrap();
    receiver.restore(true).await;
    let failed = receiver.observe().borrow().clone();
    assert!(failed.enabled && !failed.listening && failed.error.is_some());
    drop(receiver);
    drop(occupied);
    let mut reopened = KickWebhook::new(workspace.path().into());
    reopened.address = address;
    reopened.restore(false).await;
    assert_eq!(*reopened.observe().borrow(), WebhookStatus::default());
    assert!(TcpListener::bind(address).await.is_ok());
    reopened.restore(true).await;
    assert!(reopened.observe().borrow().listening);
    reopened.restore(true).await;
    assert!(reopened.observe().borrow().listening);
    assert!(TcpListener::bind(address).await.is_err());
    let mut unfinished = tokio::net::TcpStream::connect(address).await.unwrap();
    drop(reopened);
    use tokio::io::AsyncReadExt;
    let mut byte = [0];
    let closed = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        unfinished.read(&mut byte),
    )
    .await
    .unwrap();
    assert!(matches!(closed, Ok(0) | Err(_)));
    assert!(TcpListener::bind(address).await.is_ok());
}
