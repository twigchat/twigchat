use std::collections::HashSet;
use std::sync::Arc;

use tauri::State;

use crate::sign_in::Accounts;

use super::Chat;
use super::helix::{
    HelixError,
    directory::{AvatarBatch, ChannelSearchResult, StreamBatch},
};

async fn read_for_viewer<T>(
    accounts: &Accounts,
    viewer_id: &str,
    request: impl AsyncFnOnce(&crate::remembered::ViewerSession, &str) -> Result<T, HelixError>,
) -> Result<T, String> {
    let mut account = accounts.remembered.observe();
    let sign_in = "Sign in to Twitch to use this lookup.";
    let session = accounts
        .remembered
        .viewer_session(viewer_id)
        .ok_or(sign_in)?;
    let token = session
        .access_token(&accounts.remembered)
        .await
        .ok_or(sign_in)?;
    let result = tokio::select! {
        biased;
        _ = account.changed() => return Err("The Twitch account changed during the lookup.".into()),
        result = request(&session, &token) => result,
    };
    match result {
        Ok(data) => Ok(data),
        Err(HelixError::Unauthorized) => {
            drop(session.recheck_rejected_token(&accounts.remembered, token));
            Err("Twitch couldn't authorize this lookup.".into())
        }
        Err(_) => Err("Couldn't complete the Twitch lookup.".into()),
    }
}

#[tauri::command]
pub(crate) async fn search_twitch_channels(
    chat: State<'_, Chat>,
    accounts: State<'_, Arc<Accounts>>,
    viewer_id: String,
    query: String,
) -> Result<Vec<ChannelSearchResult>, String> {
    read_for_viewer(&accounts, &viewer_id, async |_, token| {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        chat.helix.search_channels(&viewer_id, token, query).await
    })
    .await
}

#[tauri::command]
pub(crate) async fn get_channel_streams(
    chat: State<'_, Chat>,
    accounts: State<'_, Arc<Accounts>>,
    viewer_id: String,
    broadcaster_ids: Vec<String>,
    detail_ids: Option<Vec<String>>,
) -> Result<StreamBatch, String> {
    let mut unique = HashSet::new();
    if !(1..=100).contains(&broadcaster_ids.len())
        || broadcaster_ids
            .iter()
            .any(|id| id.trim().is_empty() || !unique.insert(id))
    {
        return Err("Choose between 1 and 100 distinct broadcaster IDs.".into());
    }
    let detail_ids = detail_ids.unwrap_or_default();
    if detail_ids.iter().any(|id| !unique.remove(id)) {
        return Err("Choose channel details from the requested broadcaster IDs.".into());
    }
    read_for_viewer(&accounts, &viewer_id, async |_, token| {
        chat.helix
            .streams(&viewer_id, token, &broadcaster_ids, &detail_ids)
            .await
    })
    .await
}

#[tauri::command]
pub(crate) async fn get_chatter_profile(
    chat: State<'_, Chat>,
    accounts: State<'_, Arc<Accounts>>,
    viewer_id: String,
    user_id: Option<String>,
    login: Option<String>,
) -> Result<Option<super::helix::directory::ChatterProfile>, String> {
    read_for_viewer(&accounts, &viewer_id, async |_, token| {
        chat.helix
            .chatter_profile(&viewer_id, token, user_id.as_deref(), login.as_deref())
            .await
    })
    .await
}

#[tauri::command]
pub(crate) async fn get_profile_avatars(
    chat: State<'_, Chat>,
    accounts: State<'_, Arc<Accounts>>,
    viewer_id: String,
    user_ids: Vec<String>,
) -> Result<AvatarBatch, String> {
    let mut unique = HashSet::new();
    if !(1..=100).contains(&user_ids.len())
        || user_ids
            .iter()
            .any(|id| id.trim().is_empty() || !unique.insert(id))
    {
        return Err("Choose between 1 and 100 distinct Twitch user IDs.".into());
    }
    read_for_viewer(&accounts, &viewer_id, async |_, token| {
        chat.helix
            .profile_avatars(&viewer_id, token, &user_ids)
            .await
    })
    .await
}

#[tauri::command]
pub(crate) async fn get_chat_badges(
    chat: State<'_, Chat>,
    accounts: State<'_, Arc<Accounts>>,
    viewer_id: String,
    broadcaster_id: Option<String>,
) -> Result<super::helix::badges::BadgeCatalogue, String> {
    read_for_viewer(&accounts, &viewer_id, async |_, token| {
        chat.helix
            .chat_badges(token, broadcaster_id.as_deref())
            .await
    })
    .await
}

#[tauri::command]
pub(crate) async fn get_viewer_emotes(
    chat: State<'_, Chat>,
    accounts: State<'_, Arc<Accounts>>,
    viewer_id: String,
    generation: u64,
    broadcaster_id: String,
) -> Result<Vec<super::MessageFragment>, String> {
    read_for_viewer(&accounts, &viewer_id, async |session, token| {
        if !session.viewer.can_read_emotes
            || session.generation != generation
            || broadcaster_id.is_empty()
        {
            return Err(HelixError::Denied);
        }
        chat.helix
            .viewer_emotes(&viewer_id, &broadcaster_id, token)
            .await
    })
    .await
}
