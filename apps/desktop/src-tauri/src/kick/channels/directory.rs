use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
    time::{Duration, Instant},
};

use reqwest::{Client, Method, RequestBuilder, Response, StatusCode};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use url::Url;

use crate::{
    kick::KickAccounts,
    workspace::{ChannelProfile, Platform},
};

pub(super) struct Api {
    pub(super) http: Client,
    base: Url,
    limited_until: Mutex<Option<Instant>>,
}

pub(super) enum RequestError {
    Limited,
    Unreachable,
}

impl From<RequestError> for String {
    fn from(error: RequestError) -> Self {
        match error {
            RequestError::Limited => "Kick's request limit is active. Try again shortly.".into(),
            RequestError::Unreachable => "Couldn't reach Kick.".into(),
        }
    }
}

#[derive(Deserialize)]
struct Data<T> {
    data: T,
}

impl Api {
    pub(super) fn new(base: Url) -> Result<Self, String> {
        let http = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(12))
            .build()
            .map_err(|_| "Couldn't start the Kick connection.")?;
        Ok(Self {
            http,
            base,
            limited_until: Mutex::default(),
        })
    }

    pub(super) fn request(&self, method: Method, path: &str) -> RequestBuilder {
        self.http
            .request(method, self.base.join(path).expect("Kick API path"))
    }

    pub(super) async fn execute(
        &self,
        request: RequestBuilder,
        token: &str,
    ) -> Result<Response, RequestError> {
        if self
            .limited_until
            .lock()
            .expect("Kick limit")
            .is_some_and(|until| until > Instant::now())
        {
            return Err(RequestError::Limited);
        }
        let response = request
            .bearer_auth(token)
            .send()
            .await
            .map_err(|_| RequestError::Unreachable)?;
        if response.status() == StatusCode::TOO_MANY_REQUESTS {
            let seconds = response
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(60);
            let until = Instant::now() + Duration::from_secs(seconds.clamp(1, 86400));
            let mut limit = self.limited_until.lock().expect("Kick limit");
            *limit = Some(limit.map_or(until, |existing| existing.max(until)));
        }
        Ok(response)
    }

    pub(super) async fn app_read<T: DeserializeOwned>(
        &self,
        accounts: &KickAccounts,
        request: RequestBuilder,
    ) -> Result<T, String> {
        let repeat = request.try_clone().expect("Kick GET request");
        let token = accounts.app_token().await?;
        let mut response = self.execute(request, &token).await?;
        if response.status() == StatusCode::UNAUTHORIZED {
            accounts.invalidate_app_token(&token).await;
            response = self.execute(repeat, &accounts.app_token().await?).await?;
        }
        read_data(response).await
    }

    pub(super) async fn viewer_avatars(
        &self,
        accounts: &KickAccounts,
        viewer_id: &str,
        ids: &[String],
    ) -> Result<HashMap<String, String>, String> {
        let query: Vec<_> = ids.iter().map(|id| ("id", id)).collect();
        let request = || self.request(Method::GET, "users").query(&query);
        let token = accounts.viewer_token(viewer_id).await?;
        let mut response = self.execute(request(), &token).await?;
        if response.status() == StatusCode::UNAUTHORIZED {
            accounts.invalidate_viewer_token(viewer_id, &token).await;
            response = self
                .execute(request(), &accounts.viewer_token(viewer_id).await?)
                .await?;
        }
        let rows: Vec<UserRow> = read_data(response).await?;
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let id = row.user_id.to_string();
                if !ids.contains(&id) {
                    return None;
                }
                Some((id, image_url(row.profile_picture)?))
            })
            .collect())
    }

    pub(super) async fn channels(
        &self,
        accounts: &KickAccounts,
        key: &str,
        values: &[String],
        with_photo: bool,
    ) -> Result<Vec<ChannelResult>, String> {
        let params: Vec<_> = values.iter().map(|value| (key, value)).collect();
        let rows: Vec<ChannelRow> = self
            .app_read(
                accounts,
                self.request(Method::GET, "channels").query(&params),
            )
            .await?;
        let mut channels: Vec<_> = rows
            .into_iter()
            .filter(|row| row.broadcaster_user_id > 0 && valid_slug(&row.slug))
            .map(ChannelResult::from)
            .filter(|row| {
                values.contains(if key == "slug" {
                    &row.profile.login
                } else {
                    &row.profile.id
                })
            })
            .collect();
        if with_photo && !channels.is_empty() {
            let ids: Vec<_> = channels.iter().map(|c| ("id", &c.profile.id)).collect();
            let response = self
                .app_read::<Vec<UserRow>>(accounts, self.request(Method::GET, "users").query(&ids))
                .await;
            for user in response.into_iter().flatten() {
                if let Some(row) = channels
                    .iter_mut()
                    .find(|row| row.profile.id == user.user_id.to_string())
                {
                    if !user.name.trim().is_empty() {
                        row.profile.display_name = user.name;
                    }
                    row.profile.avatar_url = image_url(user.profile_picture).unwrap_or_default();
                }
            }
        }
        Ok(channels)
    }
}

pub(super) async fn read_data<T: DeserializeOwned>(response: Response) -> Result<T, String> {
    let status = response.status();
    if !status.is_success() {
        return Err(format!("Kick returned HTTP {}.", status.as_u16()));
    }
    response
        .json::<Data<T>>()
        .await
        .map(|row| row.data)
        .map_err(|_| "Kick returned an unreadable response.".into())
}

pub(super) fn valid_slug(input: &str) -> bool {
    !input.is_empty()
        && input.len() <= 25
        && input
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

pub(super) fn valid_id(input: &str) -> bool {
    input
        .parse::<i64>()
        .is_ok_and(|n| n > 0 && input == n.to_string())
}

pub(super) fn valid_batch(ids: &[String]) -> bool {
    (1..=50).contains(&ids.len())
        && ids.iter().all(|id| valid_id(id))
        && ids.iter().collect::<HashSet<_>>().len() == ids.len()
}

pub(super) fn image_url(value: Option<String>) -> Option<String> {
    value.filter(|s| {
        Url::parse(s).is_ok_and(|url| {
            url.scheme() == "https" && url.username().is_empty() && url.password().is_none()
        })
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChannelResult {
    #[serde(flatten)]
    pub(super) profile: ChannelProfile,
    pub(super) is_live: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) game_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) thumbnail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) viewer_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) started_at: Option<String>,
}

#[derive(Deserialize)]
struct ChannelRow {
    broadcaster_user_id: u64,
    slug: String,
    stream_title: Option<String>,
    category: Option<Category>,
    stream: Option<Stream>,
}

#[derive(Deserialize)]
struct Category {
    name: Option<String>,
}

#[derive(Default, Deserialize)]
struct Stream {
    #[serde(default)]
    is_live: bool,
    start_time: Option<String>,
    viewer_count: Option<u64>,
    thumbnail: Option<String>,
}

#[derive(Deserialize)]
struct UserRow {
    user_id: u64,
    name: String,
    profile_picture: Option<String>,
}

impl From<ChannelRow> for ChannelResult {
    fn from(row: ChannelRow) -> Self {
        let stream = row.stream.unwrap_or_default();
        Self {
            profile: ChannelProfile {
                platform: Platform::Kick,
                id: row.broadcaster_user_id.to_string(),
                display_name: row.slug.clone(),
                login: row.slug,
                avatar_url: String::new(),
            },
            is_live: stream.is_live,
            title: row.stream_title.filter(|s| !s.is_empty()),
            game_name: row
                .category
                .and_then(|cat| cat.name)
                .filter(|s| !s.is_empty()),
            viewer_count: stream.viewer_count.filter(|_| stream.is_live),
            started_at: stream
                .start_time
                .filter(|s| stream.is_live && chrono::DateTime::parse_from_rfc3339(s).is_ok()),
            thumbnail: image_url(stream.thumbnail).filter(|_| stream.is_live),
        }
    }
}
