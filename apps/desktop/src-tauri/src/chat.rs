mod actions;
pub(crate) mod better_ttv;
#[cfg(test)]
pub(crate) mod commands_test;
pub(crate) mod directory;
pub(crate) mod filters;
mod fragments;
pub(crate) mod franker_face_z;
mod guest;
mod helix;
pub(crate) mod irc;
mod message_style;
pub(crate) mod name_color;
pub(crate) mod notepad;
mod public_emotes;
mod recovery;
mod room;
mod rooms;
pub(crate) mod seven_tv;
mod socket;
pub(crate) mod statistics;
pub(crate) mod whispers;

use std::sync::Arc;

use serde::Serialize;
use tauri::{State, ipc::Channel};

use crate::sign_in::Accounts;
use crate::workspace::{
    ChannelPreference, ChannelProfile, ChatAppearance, EmoteUsage, JoinedChannel, Platform,
    Workspace,
};
pub(crate) use fragments::MessageFragment;
use guest::GuestReaders;
use helix::{ChannelLookup, Helix};
use message_style::MessageHighlight;
use room::Room;
use rooms::SignedInRooms;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReplyParent {
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    thread_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sender_id: Option<String>,
    sender_name: String,
    text: String,
}

impl ReplyParent {
    pub(crate) fn new(
        id: String,
        thread_id: Option<String>,
        sender_id: Option<String>,
        sender_name: String,
        text: String,
    ) -> Self {
        Self {
            id,
            thread_id,
            sender_id,
            sender_name,
            text,
        }
    }
}

pub(crate) use message_style::sender_color;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct ModerationNotice {
    #[serde(skip)]
    banned: bool,
    text: String,
    exact: bool,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    login: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NoticeChatter {
    sender_id: String,
    sender_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    sender_login: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    starts_notice: Option<bool>,
}

impl NoticeChatter {
    fn new(id: Option<&str>, name: Option<&str>, login: Option<&str>) -> Option<Self> {
        let id = id.filter(|value| !value.is_empty());
        let login = login.filter(|value| !value.is_empty());
        id.or(login)?;

        Some(Self {
            sender_id: id.unwrap_or_default().into(),
            sender_name: name.filter(|value| !value.is_empty()).or(login)?.into(),
            sender_login: login.map(str::to_owned),
            starts_notice: None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub(crate) enum ChatUpdate {
    ChannelResolved {
        channel: JoinedChannel,
    },
    Joined,
    SendingReady,
    ReadOnly {
        reason: ReadRestriction,
    },
    StreamWatch {
        active: bool,
    },
    StreamOnline {
        stream_id: String,
    },
    NotFound,
    Inaccessible,
    Banned,
    Unavailable,
    Unverified,
    Message {
        id: String,
        sender_id: String,
        sender_name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        sender_login: Option<String>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        mentioned_user_ids: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        sender_color: Option<String>,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        action: bool,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        badges: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        highlight: Option<MessageHighlight>,
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        notice: Option<String>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        notice_chatters: Vec<NoticeChatter>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reply_parent: Option<ReplyParent>,
        #[serde(skip_serializing_if = "Option::is_none")]
        fragments: Option<Vec<MessageFragment>>,
        timestamp: String,
    },
    Notice {
        id: String,
        text: String,
        timestamp: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        notice: Option<String>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        notice_chatters: Vec<NoticeChatter>,
    },
    Delete {
        event_id: String,
        id: String,
    },
    ClearSender {
        event_id: String,
        sender_id: String,
        timestamp: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        notice: Option<ModerationNotice>,
    },
    Clear {
        event_id: String,
        timestamp: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ReadRestriction {
    Banned,
    Restricted,
}

impl ChatUpdate {
    fn system_notice(
        id: String,
        notice: Option<String>,
        body: &str,
        timestamp: String,
        notice_chatters: Vec<NoticeChatter>,
    ) -> Option<Self> {
        let (text, notice) = match (notice, body.is_empty()) {
            (Some(notice), false) => (format!("{notice}\n{body}"), Some(notice)),
            (Some(notice), true) => (notice, None),
            (None, false) => (body.into(), None),
            (None, true) => return None,
        };
        Some(Self::Notice {
            id,
            text,
            timestamp,
            notice,
            notice_chatters,
        })
    }
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub(crate) enum SendOutcome {
    Accepted {
        id: String,
        sender_id: String,
        sender_name: String,
        text: String,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        action: bool,
        #[serde(skip_serializing_if = "EmoteUsage::is_empty")]
        emote_usage: EmoteUsage,
    },
    DeliveredAfterClose {
        id: String,
        #[serde(skip_serializing_if = "EmoteUsage::is_empty")]
        emote_usage: EmoteUsage,
    },
    Rejected {
        reason: String,
    },
    PermissionDenied {
        reason: String,
    },
    Held {
        reason: String,
    },
    Banned {
        reason: String,
    },
    Dropped,
    Unknown,
}

#[derive(Serialize)]
pub(crate) struct ChannelUpdate {
    channel: String,
    update: ChatUpdate,
}

pub(crate) struct Chat {
    seven_tv: seven_tv::SevenTv,
    better_ttv: better_ttv::BetterTtv,
    franker_face_z: franker_face_z::FrankerFaceZ,
    helix: Helix,
    eventsub: socket::EventSub,
    rooms: Arc<SignedInRooms>,
    guests: Arc<GuestReaders>,
}

impl Chat {
    pub(crate) fn new(client_id: String, workspace: Arc<Workspace>) -> Result<Self, String> {
        let helix = Helix::new(client_id)?;
        Ok(Self {
            franker_face_z: franker_face_z::FrankerFaceZ::new(
                "https://api.frankerfacez.com/v1/"
                    .parse()
                    .expect("FrankerFaceZ API URL"),
            ),
            better_ttv: better_ttv::BetterTtv::new(
                "https://api.betterttv.net/3/cached/"
                    .parse()
                    .expect("BetterTTV API URL"),
            ),
            seven_tv: seven_tv::SevenTv::new(
                helix.http.clone(),
                "https://7tv.io/v3/".parse().expect("7TV API URL"),
            ),
            eventsub: socket::EventSub::new(helix.clone()),
            helix,
            rooms: Arc::new(SignedInRooms::new(workspace)),
            guests: Arc::default(),
        })
    }
}

impl Drop for Chat {
    fn drop(&mut self) {
        self.rooms.close_all();
    }
}

#[tauri::command]
pub(crate) async fn list_joined_channels(
    chat: State<'_, Chat>,
) -> Result<Vec<JoinedChannel>, String> {
    let workspace = Arc::clone(&chat.rooms.workspace);
    tauri::async_runtime::spawn_blocking(move || workspace.list())
        .await
        .map_err(|_| "Couldn't read the saved channel list on this PC.")?
}

#[tauri::command]
pub(crate) async fn update_joined_channel_profile(
    chat: State<'_, Chat>,
    profile: ChannelProfile,
    membership_id: String,
) -> Result<Option<JoinedChannel>, String> {
    let workspace = Arc::clone(&chat.rooms.workspace);
    tauri::async_runtime::spawn_blocking(move || workspace.resolve(profile, Some(&membership_id)))
        .await
        .map_err(|_| "Couldn't update the saved channel on this PC.")?
}

#[tauri::command]
pub(crate) async fn move_joined_channel(
    chat: State<'_, Chat>,
    membership_id: String,
    target: String,
    after: bool,
) -> Result<(), String> {
    let workspace = Arc::clone(&chat.rooms.workspace);
    tauri::async_runtime::spawn_blocking(move || {
        workspace.move_channel(&membership_id, &target, after)
    })
    .await
    .map_err(|_| "Couldn't save the channel order.")?
}

#[tauri::command]
pub(crate) async fn set_local_slow_mode(
    chat: State<'_, Chat>,
    membership_id: String,
    enabled: bool,
) -> Result<(), String> {
    set_channel_preference(
        chat,
        membership_id,
        ChannelPreference::LocalSlowMode,
        enabled,
    )
    .await
}

#[tauri::command]
pub(crate) async fn set_channel_preference(
    chat: State<'_, Chat>,
    membership_id: String,
    preference: ChannelPreference,
    enabled: bool,
) -> Result<(), String> {
    let workspace = Arc::clone(&chat.rooms.workspace);
    tauri::async_runtime::spawn_blocking(move || {
        workspace.set_channel_preference(&membership_id, preference, enabled)
    })
    .await
    .map_err(|_| "Couldn't save this channel preference on this PC.")?
}

#[tauri::command]
pub(crate) async fn edit_stream_link(
    chat: State<'_, Chat>,
    membership_id: String,
    url: String,
    remove: bool,
) -> Result<(), String> {
    let workspace = Arc::clone(&chat.rooms.workspace);
    tauri::async_runtime::spawn_blocking(move || {
        workspace.edit_stream_link(&membership_id, &url, remove)
    })
    .await
    .map_err(|_| "Couldn't save this stream link on this PC.")?
}

#[tauri::command]
pub(crate) async fn leave_channel(
    chat: State<'_, Chat>,
    kick: State<'_, crate::kick::channels::KickChannels>,
    platform: Option<Platform>,
    id: String,
    membership_id: String,
) -> Result<bool, String> {
    let rooms = Arc::clone(&chat.rooms);
    let guests = Arc::clone(&chat.guests);
    let kick = kick.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        if platform == Some(Platform::Kick) {
            return kick.leave(&rooms.workspace, &id, &membership_id);
        }
        let removed = rooms.leave(&id, &membership_id)?;
        guests.left(&id, &membership_id, removed);
        Ok(removed)
    })
    .await
    .map_err(|_| "Couldn't remove the saved channel on this PC.")?
}

fn channel_target(
    login: &str,
    broadcaster_id: Option<String>,
    membership_id: Option<String>,
) -> Result<(String, ChannelLookup), String> {
    let login = login.trim().to_ascii_lowercase();
    if login.is_empty()
        || login.len() > 25
        || !login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err("Enter an exact Twitch channel login.".into());
    }
    let lookup = match (broadcaster_id, membership_id) {
        (Some(id), Some(membership_id)) => ChannelLookup::Saved { id, membership_id },
        (Some(id), None) if !id.is_empty() => ChannelLookup::BroadcasterId(id),
        (None, None) => ChannelLookup::Login(login.clone()),
        _ => return Err("Reopen this channel from your saved channels.".into()),
    };
    Ok((login, lookup))
}

fn publish_to(login: String, updates: Channel<ChannelUpdate>) -> impl Fn(ChatUpdate) -> bool {
    move |update| {
        updates
            .send(ChannelUpdate {
                channel: login.clone(),
                update,
            })
            .is_ok()
    }
}

#[tauri::command]
pub(crate) fn open_guest_channel(
    chat: State<'_, Chat>,
    accounts: State<'_, Arc<Accounts>>,
    selection: String,
    generation: u64,
    login: String,
    broadcaster_id: Option<String>,
    membership_id: Option<String>,
    on_update: Channel<ChannelUpdate>,
) -> Result<(), String> {
    let (login, lookup) = channel_target(&login, broadcaster_id, membership_id)?;
    let session = accounts
        .remembered
        .guest_session(generation)
        .ok_or("Guest reading is available while signed out of Twitch.")?;
    chat.guests.open(
        selection,
        login.clone(),
        lookup,
        chat.rooms.workspace.clone(),
        session,
        publish_to(login, on_update),
    )
}

#[tauri::command]
pub(crate) fn open_channel(
    chat: State<'_, Chat>,
    accounts: State<'_, Arc<Accounts>>,
    selection: String,
    viewer_id: String,
    generation: u64,
    login: String,
    broadcaster_id: Option<String>,
    membership_id: Option<String>,
    on_update: Channel<ChannelUpdate>,
) -> Result<(), String> {
    let (login, lookup) = channel_target(&login, broadcaster_id, membership_id)?;
    let session = accounts
        .remembered
        .viewer_session(&viewer_id)
        .filter(|session| session.generation == generation)
        .ok_or("Sign in to Twitch before opening a channel.")?;
    let room = Arc::new(Room::new(lookup, session, publish_to(login, on_update)));
    chat.rooms.insert(selection.clone(), Arc::clone(&room));
    let accounts = Arc::clone(accounts.inner());
    let helix = chat.helix.clone();
    let eventsub = chat.eventsub.clone();
    let rooms = Arc::clone(&chat.rooms);
    let guests = Arc::clone(&chat.guests);
    tauri::async_runtime::spawn(async move {
        room.run(accounts, helix, eventsub, &rooms, guests.as_ref())
            .await;
        rooms.finished(&selection, &room);
    });
    Ok(())
}

#[tauri::command]
pub(crate) async fn close_channel(chat: State<'_, Chat>, selection: String) -> Result<(), String> {
    chat.guests.close(&selection);
    chat.rooms.close(&selection);
    Ok(())
}

#[tauri::command]
pub(crate) async fn get_chat_appearance(chat: State<'_, Chat>) -> Result<ChatAppearance, String> {
    let workspace = Arc::clone(&chat.rooms.workspace);
    tauri::async_runtime::spawn_blocking(move || workspace.chat_appearance())
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) async fn save_chat_appearance(
    chat: State<'_, Chat>,
    appearance: ChatAppearance,
) -> Result<(), String> {
    let workspace = Arc::clone(&chat.rooms.workspace);
    tauri::async_runtime::spawn_blocking(move || workspace.save_chat_appearance(&appearance))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) async fn get_emote_usage(chat: State<'_, Chat>) -> Result<EmoteUsage, String> {
    let workspace = Arc::clone(&chat.rooms.workspace);
    let error = "Couldn't read saved emote usage on this PC.";
    tauri::async_runtime::spawn_blocking(move || workspace.emote_usage())
        .await
        .map_err(|_| error)?
        .map_err(|_| error.into())
}

#[tauri::command]
pub(crate) async fn record_emote_usage(
    chat: State<'_, Chat>,
    emote_names: Vec<String>,
) -> Result<EmoteUsage, String> {
    let workspace = Arc::clone(&chat.rooms.workspace);
    let error = "Couldn't save emote usage on this PC.";
    tauri::async_runtime::spawn_blocking(move || workspace.record_emotes(emote_names))
        .await
        .map_err(|_| error)?
        .map_err(|_| error.into())
}

#[tauri::command]
pub(crate) fn retry_chat_sending(chat: State<'_, Chat>, selection: String) -> Result<(), String> {
    chat.rooms
        .reader(&selection)
        .ok_or("This chat has closed.")?
        .retry_sending()
}

#[tauri::command]
pub(crate) async fn send_chat_message(
    chat: State<'_, Chat>,
    accounts: State<'_, Arc<Accounts>>,
    selection: String,
    text: String,
    emote_names: Option<Vec<String>>,
    reply_parent_message_id: Option<String>,
) -> Result<SendOutcome, String> {
    if text.split_whitespace().next().is_some_and(|word| {
        word.eq_ignore_ascii_case("/w") || word.eq_ignore_ascii_case("/whisper")
    }) {
        return Err("Open the whisper to send this message privately.".into());
    }
    let text = if let Some(body) = actions::action_body(&text) {
        format!("/me {body}")
    } else if text.trim_start().starts_with('/') {
        return Err("Choose a supported chat command.".into());
    } else {
        text
    };
    let room = chat
        .rooms
        .reader(&selection)
        .ok_or("This channel is no longer open.")?;
    let mut outcome = room
        .send(
            &accounts,
            &chat.helix,
            text,
            reply_parent_message_id.as_deref(),
        )
        .await;
    if let SendOutcome::Accepted { text, .. } = &mut outcome
        && let Some(body) = actions::action_body(text)
    {
        *text = body.to_owned();
    }
    if let SendOutcome::Accepted { emote_usage, .. }
    | SendOutcome::DeliveredAfterClose { emote_usage, .. } = &mut outcome
    {
        *emote_usage = statistics::record_confirmed_send(
            Arc::clone(&chat.rooms.workspace),
            emote_names.unwrap_or_default(),
        )
        .await;
    }
    Ok(outcome)
}
