use std::sync::Arc;

use serde::Deserialize;
use tauri::State;

use super::{Chat, EmoteSet, LookupError, SevenTv, UNAVAILABLE, valid_set_id};
use crate::{
    chat::public_emotes::Catalogue, kick::KickAccounts, sign_in::Accounts, workspace::Platform,
};

const PERSONAL_SET: u32 = 1 << 2;

#[derive(Deserialize)]
struct Connection {
    user: User,
}

#[derive(Deserialize)]
struct User {
    #[serde(default)]
    emote_sets: Vec<SetSummary>,
}

#[derive(Deserialize)]
struct SetSummary {
    id: String,
    flags: u32,
}

impl SevenTv {
    async fn personal(
        &self,
        platform: Platform,
        viewer_id: &str,
    ) -> Result<Catalogue, LookupError> {
        let connection = self
            .get::<Connection>(&["users", platform.as_str(), viewer_id])
            .await?;
        let Some(connection) = connection else {
            return Ok(Catalogue::new());
        };
        // 7TV omits personal sets here when the user lacks personal-use permission.
        // The top-level emote_set_id is the broadcaster's channel set.
        let mut personal = connection
            .user
            .emote_sets
            .into_iter()
            .filter(|set| set.flags & PERSONAL_SET != 0);
        let Some(set) = personal.next() else {
            return Ok(Catalogue::new());
        };
        if personal.next().is_some() || !valid_set_id(&set.id) {
            return Err(UNAVAILABLE);
        }
        match self.get::<EmoteSet>(&["emote-sets", &set.id]).await? {
            Some(full) if full.id == set.id => Ok(full.personal_catalogue()),
            Some(_) => Err(UNAVAILABLE),
            None => Ok(Catalogue::new()),
        }
    }
}

#[tauri::command]
pub(crate) async fn get_personal_seven_tv_emotes(
    chat: State<'_, Chat>,
    accounts: State<'_, Arc<Accounts>>,
    viewer_id: String,
    generation: u64,
) -> Result<Catalogue, LookupError> {
    let session = accounts
        .remembered
        .viewer_session(&viewer_id)
        .filter(|session| session.generation == generation)
        .ok_or(UNAVAILABLE)?;
    let emotes = chat.seven_tv.personal(Platform::Twitch, &viewer_id).await?;
    session.current().ok_or(UNAVAILABLE)?;
    Ok(emotes)
}

#[tauri::command]
pub(crate) async fn get_kick_personal_seven_tv_emotes(
    chat: State<'_, Chat>,
    accounts: State<'_, Arc<KickAccounts>>,
    viewer_id: String,
) -> Result<Catalogue, LookupError> {
    let current =
        || accounts.selected_viewer_id().ok().flatten().as_deref() == Some(viewer_id.as_str());
    if !current() {
        return Err(UNAVAILABLE);
    }
    let emotes = chat.seven_tv.personal(Platform::Kick, &viewer_id).await?;
    if !current() {
        return Err(UNAVAILABLE);
    }
    Ok(emotes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "reads a public 7TV personal set and one CDN image"]
    async fn reads_live_personal_seven_tv_artwork() {
        let http = crate::chat::helix::Helix::new(String::new()).unwrap().http;
        let api = SevenTv::new(http.clone(), "https://7tv.io/v3/".parse().unwrap());
        let viewer = std::env::var("TWIGCHAT_TEST_7TV_VIEWER")
            .expect("set TWIGCHAT_TEST_7TV_VIEWER to a consenting viewer's ID (or kick:ID)");
        let (platform, id) = match viewer.strip_prefix("kick:") {
            Some(id) => (Platform::Kick, id),
            None => (Platform::Twitch, viewer.as_str()),
        };
        let emotes = api
            .personal(platform, id)
            .await
            .map_err(|error| error.message)
            .unwrap();
        let art = emotes
            .values()
            .flatten()
            .next()
            .expect("select a viewer with approved personal emotes");
        let image = http
            .get(&art.src)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        assert!(
            image.headers()[reqwest::header::CONTENT_TYPE]
                .to_str()
                .unwrap()
                .starts_with("image/")
        );
        assert!(!image.bytes().await.unwrap().is_empty());
    }
}
