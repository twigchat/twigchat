mod artwork;
pub(crate) mod personal;
pub(crate) mod presence;

use std::sync::Mutex;

use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use tauri::State;
use url::Url;

use super::Chat;
use super::public_emotes::{Catalogue, now_ms, retry_deadline};
use crate::workspace::Platform;
use artwork::EmoteSet;

#[derive(Deserialize)]
struct Connection {
    emote_set_id: Option<String>,
    // A malformed optional preview can still identify a valid standalone set.
    emote_set: Option<serde_json::Value>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LookupError {
    message: &'static str,
    retry_at: Option<u64>,
}

const UNAVAILABLE: LookupError = LookupError {
    message: "The 7TV emote catalogue is unavailable.",
    retry_at: None,
};

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum Lookup {
    Ready {
        set_id: Option<String>,
        emotes: Catalogue,
    },
    Bound {
        set_id: String,
    },
}

fn valid_set_id(id: &str) -> bool {
    !matches!(id, "" | "." | ".." | "global") && !id.contains(['/', '\\'])
}

pub(super) struct SevenTv {
    http: Client,
    base: Url,
    retry_at: Mutex<u64>,
}

impl SevenTv {
    pub(super) fn new(http: Client, base: Url) -> Self {
        Self {
            http,
            base,
            retry_at: Mutex::default(),
        }
    }

    async fn get<T: DeserializeOwned>(&self, segments: &[&str]) -> Result<Option<T>, LookupError> {
        let until = *self.retry_at.lock().unwrap();
        if until > now_ms() {
            return Err(LookupError {
                retry_at: Some(until),
                ..UNAVAILABLE
            });
        }
        let mut url = self.base.clone();
        url.path_segments_mut()
            .expect("7TV API path")
            .pop_if_empty()
            .extend(segments);
        let response = self
            .http
            .get(url)
            .header("X-7tv-Missing-EmoteSet-Aware", "1")
            .send()
            .await
            .map_err(|_| UNAVAILABLE)?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !response.status().is_success()
            && let Some(until) = response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|header| header.to_str().ok())
                .and_then(retry_deadline)
        {
            let mut retry_at = self.retry_at.lock().unwrap();
            *retry_at = (*retry_at).max(until);
            return Err(LookupError {
                retry_at: Some(*retry_at),
                ..UNAVAILABLE
            });
        }
        response
            .error_for_status()
            .map_err(|_| UNAVAILABLE)?
            .json()
            .await
            .map(Some)
            .map_err(|_| UNAVAILABLE)
    }

    async fn read(
        &self,
        platform: Platform,
        broadcaster: Option<&str>,
    ) -> Result<Lookup, LookupError> {
        let Some(id) = broadcaster else {
            return Ok(Lookup::Ready {
                set_id: Some("global".into()),
                emotes: self.set("global").await?,
            });
        };
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            return Err(UNAVAILABLE);
        }
        let connection = self
            .get::<Connection>(&["users", platform.as_str(), id])
            .await?;
        let Some(Connection {
            emote_set_id: Some(set_id),
            emote_set,
        }) = connection
        else {
            return Ok(Lookup::Ready {
                set_id: None,
                emotes: Catalogue::new(),
            });
        };
        if !valid_set_id(&set_id) {
            return Err(UNAVAILABLE);
        }
        if let Some(set) = emote_set
            .and_then(|value| serde_json::from_value::<EmoteSet>(value).ok())
            .filter(|set| set.id == set_id && set.is_complete())
        {
            return Ok(Lookup::Ready {
                set_id: Some(set_id),
                emotes: set.catalogue(),
            });
        }
        Ok(Lookup::Bound { set_id })
    }

    async fn set(&self, id: &str) -> Result<Catalogue, LookupError> {
        match self.get::<EmoteSet>(&["emote-sets", id]).await? {
            Some(set) if id == "global" || set.id == id => Ok(set.catalogue()),
            Some(_) => Err(UNAVAILABLE),
            None => Ok(Catalogue::new()),
        }
    }
}

#[tauri::command]
pub(crate) async fn get_seven_tv_emotes(
    chat: State<'_, Chat>,
    broadcaster_id: Option<String>,
    platform: Option<Platform>,
) -> Result<Lookup, LookupError> {
    chat.seven_tv
        .read(platform.unwrap_or_default(), broadcaster_id.as_deref())
        .await
}

#[tauri::command]
pub(crate) async fn get_seven_tv_set(
    chat: State<'_, Chat>,
    set_id: String,
) -> Result<Catalogue, LookupError> {
    if !valid_set_id(&set_id) {
        return Err(UNAVAILABLE);
    }
    chat.seven_tv.set(&set_id).await
}
