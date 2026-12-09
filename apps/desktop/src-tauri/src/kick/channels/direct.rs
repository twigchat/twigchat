mod history;
mod protocol;
#[cfg(test)]
mod tests;

use super::{
    ChannelResult, Reader,
    directory::{image_url, valid_slug},
};
use crate::workspace::{ChannelProfile, JoinedChannel, Platform};
use futures_util::{StreamExt, TryStreamExt, stream};
use reqwest::{Client, RequestBuilder, Response, StatusCode};
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::{HashMap, VecDeque},
    sync::Mutex,
    time::{Duration, Instant},
};
use tokio::sync::watch;
use url::Url;

pub(super) struct Endpoints {
    channels: Url,
    realtime: Url,
    #[cfg(test)]
    loopback: bool,
}

fn kick_host(url: &Url) -> bool {
    url.host_str()
        .is_some_and(|host| host == "kick.com" || host.ends_with(".kick.com"))
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
}

impl Endpoints {
    pub(super) fn bundled() -> Option<Self> {
        Self::parse(
            option_env!("TWIGCHAT_KICK_DIRECT_CHANNELS_URL")?,
            option_env!("TWIGCHAT_KICK_DIRECT_REALTIME_URL")?,
        )
    }

    fn parse(channels: &str, realtime: &str) -> Option<Self> {
        let directory = |input: &str| {
            let url = Url::parse(input).ok()?;
            (kick_host(&url) && url.scheme() == "https" && url.path().ends_with('/')).then_some(url)
        };
        Some(Self {
            channels: directory(channels)?,
            realtime: directory(realtime)?,
            #[cfg(test)]
            loopback: false,
        })
    }

    fn socket_allowed(&self, url: &Url) -> bool {
        #[cfg(test)]
        if self.loopback {
            return url.scheme() == "ws" && url.host_str() == Some("127.0.0.1");
        }
        url.scheme() == "wss" && kick_host(url)
    }
}

pub(super) struct DirectFeed {
    http: Client,
    endpoints: Endpoints,
    limited_until: Mutex<Option<Instant>>,
    pub(super) selected_chat: watch::Sender<Option<String>>,
    history_budget: Mutex<history::RequestBudget>,
    // Stream polling accepts broadcaster IDs, including results the viewer hasn't joined.
    searched_slugs: Mutex<VecDeque<(String, String)>>,
}

#[derive(Clone, Copy)]
pub(super) struct Room {
    channel: u64,
    chatroom: u64,
}

pub(super) enum Failure {
    Retry,
    Limited,
    Denied,
    Unsupported,
    InvalidChannel,
}

impl Failure {
    fn reason(&self) -> &'static str {
        match self {
            Self::Retry => "Couldn't reach Kick.",
            Self::Limited => "Kick's request limit is active.",
            Self::Denied => "Kick declined this app's connection.",
            Self::Unsupported => "Kick returned an unsupported chat connection.",
            Self::InvalidChannel => "Kick couldn't confirm the identity of this channel.",
        }
    }

    fn retryable(&self) -> bool {
        matches!(self, Self::Retry | Self::Limited)
    }
}

impl From<Failure> for String {
    fn from(error: Failure) -> Self {
        error.reason().into()
    }
}

#[derive(Deserialize)]
struct Channel {
    id: u64,
    user_id: u64,
    slug: String,
    user: Option<User>,
    chatroom: Chatroom,
    livestream: Option<Stream>,
}

#[derive(Deserialize)]
struct User {
    username: Option<String>,
    profile_pic: Option<String>,
}

#[derive(Deserialize)]
struct Chatroom {
    id: u64,
}

#[derive(Deserialize)]
struct Stream {
    session_title: Option<String>,
    viewer_count: Option<u64>,
    start_time: Option<String>,
    created_at: Option<String>,
    thumbnail: Option<Thumbnail>,
    categories: Option<Vec<Category>>,
}

#[derive(Deserialize)]
struct Thumbnail {
    #[serde(alias = "src")]
    url: Option<String>,
}

fn stream_start(raw: &str) -> Option<String> {
    if chrono::DateTime::parse_from_rfc3339(raw).is_ok() {
        return Some(raw.to_owned());
    }
    chrono::NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S%.f")
        .ok()
        .map(|date| {
            date.and_utc()
                .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)
        })
}

#[derive(Deserialize)]
struct Category {
    name: Option<String>,
}

#[derive(Deserialize)]
struct Data<T> {
    data: T,
}

#[derive(Deserialize)]
struct Connections {
    connections: Vec<Connection>,
}

#[derive(Deserialize)]
struct Connection {
    provider: String,
    credentials: Option<Credentials>,
}

#[derive(Deserialize)]
struct Credentials {
    url: Option<String>,
}

#[derive(Deserialize)]
struct GuestToken {
    token: String,
}

struct Ticket {
    url: Url,
    client_id: String,
    token: String,
}

impl DirectFeed {
    pub(super) fn new(endpoints: Endpoints) -> Result<Self, String> {
        let http = Client::builder()
            .user_agent(concat!("Twigchat/", env!("CARGO_PKG_VERSION")))
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(12))
            .build()
            .map_err(|_| "Couldn't start the Kick connection.")?;
        Ok(Self {
            http,
            endpoints,
            limited_until: Mutex::default(),
            selected_chat: watch::Sender::default(),
            history_budget: Mutex::default(),
            searched_slugs: Mutex::default(),
        })
    }

    fn check_rate_limit(&self) -> Result<(), Failure> {
        if self
            .limited_until
            .lock()
            .expect("Kick guest rate limit")
            .is_some_and(|until| until > Instant::now())
        {
            return Err(Failure::Limited);
        }
        Ok(())
    }

    async fn request(&self, request: RequestBuilder) -> Result<Response, Failure> {
        self.check_rate_limit()?;
        let response = request.send().await.map_err(|_| Failure::Retry)?;
        match response.status() {
            StatusCode::TOO_MANY_REQUESTS => {
                let seconds = response
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(60)
                    .clamp(1, 86400);
                let until = Instant::now() + Duration::from_secs(seconds);
                let mut limit = self.limited_until.lock().expect("Kick guest rate limit");
                *limit = Some(limit.map_or(until, |existing| existing.max(until)));
                Err(Failure::Limited)
            }
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(Failure::Denied),
            status if status.is_server_error() => Err(Failure::Retry),
            StatusCode::NOT_FOUND => Ok(response),
            status if status.is_success() => Ok(response),
            _ => Err(Failure::Unsupported),
        }
    }

    pub(super) async fn lookup(
        &self,
        slug: &str,
    ) -> Result<Option<(ChannelResult, Room)>, Failure> {
        if !valid_slug(slug) {
            return Ok(None);
        }
        let url = self
            .endpoints
            .channels
            .join(slug)
            .expect("validated Kick slug");
        let response = self.request(self.http.get(url)).await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let channel: Channel = response.json().await.map_err(|_| Failure::InvalidChannel)?;
        if channel.id == 0
            || channel.user_id == 0
            || channel.chatroom.id == 0
            || !channel.slug.eq_ignore_ascii_case(slug)
        {
            return Err(Failure::InvalidChannel);
        }
        let room = Room {
            channel: channel.id,
            chatroom: channel.chatroom.id,
        };
        let stream = channel.livestream.as_ref();
        let row = ChannelResult {
            profile: ChannelProfile {
                platform: Platform::Kick,
                id: channel.user_id.to_string(),
                login: slug.to_owned(),
                display_name: channel
                    .user
                    .as_ref()
                    .and_then(|u| u.username.clone())
                    .filter(|name| !name.is_empty())
                    .unwrap_or(channel.slug),
                avatar_url: image_url(channel.user.and_then(|u| u.profile_pic)).unwrap_or_default(),
            },
            is_live: stream.is_some(),
            title: stream.and_then(|s| s.session_title.clone()),
            game_name: stream.and_then(|s| s.categories.as_ref()?.first()?.name.clone()),
            viewer_count: stream.and_then(|s| s.viewer_count),
            thumbnail: stream.map(|s| {
                image_url(s.thumbnail.as_ref().and_then(|thumb| thumb.url.clone())).unwrap_or_else(
                    || {
                        format!(
                            "https://web.kick.com/api/v1/channels/{}/thumbnail.jpeg",
                            channel.id
                        )
                    },
                )
            }),
            started_at: stream.and_then(|s| {
                [s.start_time.as_deref(), s.created_at.as_deref()]
                    .into_iter()
                    .flatten()
                    .find_map(stream_start)
            }),
        };
        Ok(Some((row, room)))
    }

    pub(super) async fn search(&self, slug: &str) -> Result<Vec<ChannelResult>, String> {
        let Some((row, _)) = self.lookup(slug).await? else {
            return Ok(Vec::new());
        };
        let mut recent = self.searched_slugs.lock().expect("Kick search results");
        recent.retain(|(id, _)| id != &row.profile.id);
        recent.push_front((row.profile.id.clone(), row.profile.login.clone()));
        recent.truncate(50);
        Ok(vec![row])
    }

    pub(super) async fn streams(
        &self,
        channels: Vec<JoinedChannel>,
        ids: Vec<String>,
    ) -> Result<Vec<ChannelResult>, String> {
        let mut slugs: HashMap<_, _> = channels
            .into_iter()
            .map(|c| (c.profile.id, c.profile.login))
            .collect();
        slugs.extend(
            self.searched_slugs
                .lock()
                .expect("Kick search results")
                .iter()
                .cloned(),
        );
        let selected = ids
            .into_iter()
            .filter_map(|id| slugs.remove(&id).map(|slug| (id, slug)));
        stream::iter(selected)
            .map(|(id, slug)| async move {
                let row = self
                    .lookup(&slug)
                    .await?
                    .filter(|(row, _)| row.profile.id == id)
                    .map(|(row, _)| row);
                Ok::<_, String>(row)
            })
            .buffer_unordered(4)
            .try_filter_map(|row| async move { Ok(row) })
            .try_collect()
            .await
    }

    async fn ticket(&self, room: Room) -> Result<Ticket, Failure> {
        let client_id = uuid::Uuid::new_v4().to_string();
        let path = format!("channels/{}/chat/connection", room.channel);
        let endpoint = self
            .endpoints
            .realtime
            .join(&path)
            .expect("Kick connection path");
        let request = self.http.post(endpoint).json(&json!({
            "client":{"id":client_id,"type":"desktop"},
            "capabilities":{"accepted_providers":[{"provider":"centrifugo"}]}
        }));
        let response: Data<Connections> = self
            .request(request)
            .await?
            .json()
            .await
            .map_err(|_| Failure::Unsupported)?;
        let url = response
            .data
            .connections
            .into_iter()
            .filter(|c| c.provider == "centrifugo")
            .filter_map(|c| Url::parse(&c.credentials?.url?).ok())
            .find(|url| self.endpoints.socket_allowed(url))
            .ok_or(Failure::Unsupported)?;
        let token = self.guest_token(&client_id).await?;
        Ok(Ticket {
            url,
            client_id,
            token,
        })
    }

    async fn guest_token(&self, client_id: &str) -> Result<String, Failure> {
        let endpoint = self
            .endpoints
            .realtime
            .join("auth/connection")
            .expect("Kick guest token path");
        let request = self
            .http
            .post(endpoint)
            .json(&json!({"client_id":client_id}));
        let response: Data<GuestToken> = self
            .request(request)
            .await?
            .json()
            .await
            .map_err(|_| Failure::Unsupported)?;
        if response.data.token.is_empty() {
            return Err(Failure::Unsupported);
        }
        Ok(response.data.token)
    }

    pub(super) async fn listen(&self, reader: &Reader, mut room: Option<Room>) {
        let mut seen = protocol::RecentMessages::default();
        let mut history: Option<history::History> = None;
        let mut loaded_history = false;
        let mut retry = Duration::from_secs(1);
        reader.reception(Some("Connecting to Kick chat…"));
        loop {
            let result = async {
                let resolved = match room {
                    Some(room) => room,
                    None => {
                        // The room may have originally been opened using the official API.
                        let profile = &reader
                            .channel
                            .get()
                            .expect("confirmed Kick channel")
                            .profile;
                        let found = self
                            .lookup(&profile.login)
                            .await?
                            .filter(|(row, _)| row.profile.id == profile.id)
                            .ok_or(Failure::InvalidChannel)?
                            .1;
                        room = Some(found);
                        found
                    }
                };
                if history.is_none() {
                    match self.ticket(resolved).await {
                        Ok(ticket) => {
                            return protocol::read(
                                self,
                                ticket,
                                resolved,
                                reader,
                                &mut seen,
                                &mut retry,
                                &mut loaded_history,
                            )
                            .await;
                        }
                        Err(Failure::Unsupported) => history = Some(history::History::default()),
                        Err(other) => return Err(other),
                    }
                }
                history
                    .as_mut()
                    .expect("history reader")
                    .listen(self, resolved, reader, &mut seen, &mut retry)
                    .await
            }
            .await;
            let Err(error) = result else { break };
            if !error.retryable() {
                reader.reception(Some(error.reason()));
                // Keep the composer available until the room closes or the transport changes.
                std::future::pending::<()>().await;
            }
            reader.reception(Some(&format!("{} Reconnecting to chat.", error.reason())));
            tokio::time::sleep(retry).await;
            retry = (retry * 2).min(Duration::from_secs(60));
        }
    }
}
