mod avatars;
pub(crate) use avatars::AvatarBatch;

#[derive(Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub(crate) struct ChatterProfile {
    id: String,
    login: String,
    display_name: String,
    description: String,
    created_at: String,
    broadcaster_type: String,
    profile_image_url: String,
}

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use reqwest::{Method, RequestBuilder, Response, StatusCode};
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};

use super::{ChannelProfile, Helix, HelixError, TwitchUser, response_data};

fn profile_from_twitch<'de, D: Deserializer<'de>>(data: D) -> Result<ChannelProfile, D::Error> {
    TwitchUser::deserialize(data).map(ChannelProfile::from)
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub(crate) struct ChannelSearchResult {
    #[serde(flatten, deserialize_with = "profile_from_twitch")]
    profile: ChannelProfile,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_live: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    game_name: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub(crate) struct ChannelInfo {
    #[serde(rename(deserialize = "broadcaster_id"), alias = "user_id")]
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    game_name: Option<String>,
}

impl ChannelInfo {
    fn has_description(&self) -> bool {
        self.title
            .as_ref()
            .is_some_and(|title| !title.trim().is_empty())
            && self
                .game_name
                .as_ref()
                .is_some_and(|game| !game.trim().is_empty())
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub(crate) struct Stream {
    #[serde(rename(deserialize = "id"), skip_serializing_if = "Option::is_none")]
    stream_id: Option<String>,
    #[serde(flatten)]
    channel: ChannelInfo,
    #[serde(skip_serializing_if = "Option::is_none")]
    viewer_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    started_at: Option<String>,
    #[serde(
        rename(deserialize = "thumbnail_url", serialize = "thumbnail"),
        skip_serializing_if = "Option::is_none"
    )]
    thumbnail: Option<String>,
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub(crate) enum StreamBatch {
    Ready {
        streams: Vec<Stream>,
        #[serde(skip_serializing_if = "Option::is_none")]
        channel_info: Option<Vec<ChannelInfo>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        retry_at: Option<u64>,
    },
    RateLimited {
        retry_at: u64,
    },
}

#[derive(Default)]
pub(super) struct DirectoryLimits(Mutex<HashMap<String, u64>>);

enum DirectoryRead<T> {
    Available { rows: Vec<T>, retry_at: Option<u64> },
    RateLimited(u64),
}

fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl DirectoryLimits {
    fn pending(&self, viewer: &str) -> Option<u64> {
        let mut limits = self.0.lock().expect("directory rate limits");
        let now = now_seconds();
        limits.retain(|_, until| *until > now);
        limits.get(viewer).copied()
    }

    fn hold_until(&self, viewer: &str, reset: u64) -> u64 {
        let mut limits = self.0.lock().expect("directory rate limits");
        let until = limits.entry(viewer.to_owned()).or_default();
        *until = (*until).max(reset);
        *until
    }
}

fn numeric_header(response: &Response, name: &str) -> Option<u64> {
    response.headers().get(name)?.to_str().ok()?.parse().ok()
}

impl Helix {
    pub(crate) async fn chatter_profile(
        &self,
        viewer: &str,
        token: &str,
        id: Option<&str>,
        login: Option<&str>,
    ) -> Result<Option<ChatterProfile>, HelixError> {
        let key = match (id, login) {
            (Some(id), _) => ("id", id),
            (None, Some(login))
                if (1..=25).contains(&login.len())
                    && login
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'_') =>
            {
                ("login", login)
            }
            _ => return Ok(None),
        };
        let request = self.request(Method::GET, "users", token).query(&[key]);
        match self
            .directory_read::<ChatterProfile>(viewer, request)
            .await?
        {
            DirectoryRead::Available { rows, .. } => Ok(rows.into_iter().find(|row| match key.0 {
                "id" => row.id == key.1,
                _ => row.login.eq_ignore_ascii_case(key.1),
            })),
            DirectoryRead::RateLimited(_) => Err(HelixError::Temporary),
        }
    }

    async fn directory_read<T: DeserializeOwned>(
        &self,
        viewer: &str,
        request: RequestBuilder,
    ) -> Result<DirectoryRead<T>, HelixError> {
        if let Some(until) = self.directory_limits.pending(viewer) {
            return Ok(DirectoryRead::RateLimited(until));
        }
        let response = request.send().await.map_err(|_| HelixError::Temporary)?;
        let limited = response.status() == StatusCode::TOO_MANY_REQUESTS;
        let retry_at = if limited || numeric_header(&response, "Ratelimit-Remaining") == Some(0) {
            let reset =
                numeric_header(&response, "Ratelimit-Reset").unwrap_or_else(|| now_seconds() + 60);
            let until = self.directory_limits.hold_until(viewer, reset);
            if limited {
                return Ok(DirectoryRead::RateLimited(until));
            }
            Some(until)
        } else {
            self.directory_limits.pending(viewer)
        };
        let rows = response_data(response, StatusCode::OK).await?;
        Ok(DirectoryRead::Available { rows, retry_at })
    }

    pub(crate) async fn search_channels(
        &self,
        viewer: &str,
        token: &str,
        query: &str,
    ) -> Result<Vec<ChannelSearchResult>, HelixError> {
        let request = self
            .request(Method::GET, "search/channels", token)
            .query(&[("query", query), ("live_only", "false")]);
        match self.directory_read(viewer, request).await? {
            DirectoryRead::Available { rows, .. } => Ok(rows),
            DirectoryRead::RateLimited(_) => Err(HelixError::Temporary),
        }
    }

    async fn missing_channel_info(
        &self,
        viewer: &str,
        token: &str,
        detail_ids: &[String],
        streams: &[Stream],
    ) -> Option<Vec<ChannelInfo>> {
        let missing: Vec<_> = detail_ids
            .iter()
            .filter(|id| {
                !streams
                    .iter()
                    .any(|stream| &stream.channel.id == *id && stream.channel.has_description())
            })
            .map(String::as_str)
            .collect();
        if missing.is_empty() {
            return None;
        }
        let query: Vec<_> = missing.iter().map(|id| ("broadcaster_id", id)).collect();
        let request = self.request(Method::GET, "channels", token).query(&query);
        match self.directory_read::<ChannelInfo>(viewer, request).await {
            Ok(DirectoryRead::Available { mut rows, .. }) => {
                rows.retain(|row| missing.contains(&row.id.as_str()));
                Some(rows)
            }
            // The live observations remain useful even if the title lookup fails.
            Ok(DirectoryRead::RateLimited(_)) | Err(_) => None,
        }
    }

    pub(crate) async fn streams(
        &self,
        viewer: &str,
        token: &str,
        broadcaster_ids: &[String],
        detail_ids: &[String],
    ) -> Result<StreamBatch, HelixError> {
        let mut query = vec![("first", "100")];
        query.extend(broadcaster_ids.iter().map(|id| ("user_id", id.as_str())));
        let request = self.request(Method::GET, "streams", token).query(&query);
        let (mut streams, retry_at) = match self.directory_read::<Stream>(viewer, request).await? {
            DirectoryRead::Available { rows, retry_at } => (rows, retry_at),
            DirectoryRead::RateLimited(retry_at) => {
                return Ok(StreamBatch::RateLimited { retry_at });
            }
        };
        streams.retain(|stream| broadcaster_ids.contains(&stream.channel.id));
        let channel_info = self
            .missing_channel_info(viewer, token, detail_ids, &streams)
            .await;
        Ok(StreamBatch::Ready {
            streams,
            channel_info,
            retry_at: self.directory_limits.pending(viewer).or(retry_at),
        })
    }
}
