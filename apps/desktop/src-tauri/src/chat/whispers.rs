use std::sync::{Arc, Mutex};

use reqwest::{Method, StatusCode};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{State, ipc::Channel};
use tokio::sync::oneshot;

use super::Chat;
use super::helix::ChannelLookup;
use super::socket::{SocketEvent, ViewerGrant};
use crate::{
    remembered::{AccountStatus, ViewerSession},
    sign_in::Accounts,
    workspace::ChannelProfile,
};

// Channel routes use Twitch's numeric broadcaster IDs. The viewer inbox has its own route.
pub(super) const TOPIC: &str = "user.whisper.message";
const INACTIVE: &str = "The Twitch account changed. Open this whisper again.";

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Whisper {
    pub(super) id: String,
    sender_id: String,
    sender_login: String,
    sender_name: String,
    text: String,
    timestamp: String,
}

impl Whisper {
    pub(super) fn from_event(event: &Value, timestamp: &str) -> Option<Self> {
        Some(Self {
            id: event["whisper_id"]
                .as_str()
                .filter(|id| !id.is_empty())?
                .into(),
            sender_id: event["from_user_id"]
                .as_str()
                .filter(|id| !id.is_empty())?
                .into(),
            sender_login: event["from_user_login"].as_str()?.into(),
            sender_name: event["from_user_name"].as_str()?.into(),
            text: event["whisper"]["text"].as_str()?.into(),
            timestamp: timestamp.into(),
        })
    }
}

fn session(accounts: &Accounts, viewer_id: &str, generation: u64) -> Result<ViewerSession, String> {
    let session = accounts
        .remembered
        .viewer_session(viewer_id)
        .filter(|session| session.generation == generation)
        .ok_or(INACTIVE)?;
    if !session.viewer.can_whisper {
        return Err("Authorize this Twitch account again to enable whispers.".into());
    }
    Ok(session)
}

#[derive(Default)]
pub(crate) struct InboxListener(Mutex<Option<oneshot::Sender<()>>>);

#[tauri::command]
pub(crate) async fn observe_whispers(
    chat: State<'_, Chat>,
    accounts: State<'_, Arc<Accounts>>,
    listener: State<'_, InboxListener>,
    viewer_id: String,
    generation: u64,
    on_message: Channel<Whisper>,
) -> Result<(), String> {
    let session = session(&accounts, &viewer_id, generation)?;
    let mut status = accounts.remembered.observe();
    let (cancel, cancelled) = oneshot::channel();
    let grant = ViewerGrant::verified(session.clone(), accounts.remembered.clone());
    let deliveries = {
        let _current = session.current().ok_or(INACTIVE)?;
        // A renderer reload replaces its listener, including when the account stays the same.
        listener.0.lock().expect("whisper listener").replace(cancel);
        chat.eventsub
            .listen(TOPIC, TOPIC, grant, |event| match event {
                SocketEvent::Whisper(message) => {
                    if let Some(_current) = session.current() {
                        let _ = on_message.send(message);
                    }
                }
                SocketEvent::Unauthorized { access_token } => {
                    drop(session.recheck_rejected_token(&accounts.remembered, access_token));
                }
                SocketEvent::Revoked | SocketEvent::Update(_) => {}
            })
    };
    tokio::select! {
        biased;
        _ = session.ended() => Ok(()),
        _ = status.wait_for(|state| !matches!(state,
            AccountStatus::SignedIn { viewer } | AccountStatus::Retrying { viewer: Some(viewer) }
            if viewer.id == viewer_id && viewer.can_whisper)) => Ok(()),
        _ = cancelled => Ok(()),
        _ = deliveries => Err("Twitch stopped delivering whispers. Reconnect your account to try again.".into())
    }
}

#[tauri::command]
pub(crate) async fn resolve_whisper_recipient(
    chat: State<'_, Chat>,
    accounts: State<'_, Arc<Accounts>>,
    viewer_id: String,
    generation: u64,
    login: String,
) -> Result<ChannelProfile, String> {
    let session = session(&accounts, &viewer_id, generation)?;
    let login = login.to_ascii_lowercase();
    if login.is_empty()
        || login.len() > 25
        || !login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err("Enter an exact Twitch login.".into());
    }
    let token = session
        .access_token(&accounts.remembered)
        .await
        .ok_or(INACTIVE)?;
    let recipient = chat
        .helix
        .resolve(&token, &ChannelLookup::Login(login))
        .await
        .map_err(|_| "Couldn't look up that Twitch user.")?
        .ok_or("Twitch user not found.")?;
    session.current().ok_or(INACTIVE)?;
    if recipient.id == viewer_id {
        return Err("Choose someone other than yourself.".into());
    }
    Ok(recipient)
}

#[tauri::command]
pub(crate) async fn send_whisper(
    chat: State<'_, Chat>,
    accounts: State<'_, Arc<Accounts>>,
    viewer_id: String,
    generation: u64,
    recipient_id: String,
    text: String,
) -> Result<(), String> {
    let session = session(&accounts, &viewer_id, generation)?;
    if recipient_id == viewer_id
        || recipient_id.is_empty()
        || !recipient_id.bytes().all(|b| b.is_ascii_digit())
    {
        return Err("Choose another Twitch user.".into());
    }
    if text.trim().is_empty() || text.chars().count() > 10_000 {
        return Err("Enter a whisper of up to 10,000 characters.".into());
    }
    let token = session
        .access_token(&accounts.remembered)
        .await
        .ok_or(INACTIVE)?;
    // The captured token binds this one submission to its original viewer. Never replay a POST.
    let response = chat
        .helix
        .request(Method::POST, "whispers", &token)
        .query(&[("from_user_id", viewer_id), ("to_user_id", recipient_id)])
        .json(&json!({"message": text}))
        .send()
        .await
        .map_err(|_| "Couldn't confirm this whisper. Check before sending again.")?;
    session.current().ok_or(INACTIVE)?;
    match response.status() {
        StatusCode::NO_CONTENT => Ok(()),
        StatusCode::UNAUTHORIZED => {
            Err("Check your verified phone number and Twitch whisper permission.".into())
        }
        StatusCode::TOO_MANY_REQUESTS => {
            Err("Twitch's whisper limit was reached. Try again later.".into())
        }
        StatusCode::BAD_REQUEST | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND => Err(
            "Twitch declined this whisper. Check the recipient and their privacy settings.".into(),
        ),
        _ => Err("Couldn't confirm this whisper. Check before sending again.".into()),
    }
}
