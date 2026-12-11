pub(super) mod badges;
pub(super) mod directory;
mod subscriptions;
mod viewer_emotes;

use std::sync::Arc;
use std::time::Duration;

use reqwest::{Client, Method, RequestBuilder, StatusCode, redirect::Policy};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::json;
use url::Url;

use crate::workspace::{ChannelProfile, JoinedChannel, Platform};

pub(super) enum ChannelLookup {
    Login(String),
    BroadcasterId(String),
    Saved { id: String, membership_id: String },
}

impl ChannelLookup {
    fn query(&self) -> (&str, &str) {
        match self {
            Self::Login(login) => ("login", login),
            Self::BroadcasterId(id) | Self::Saved { id, .. } => ("id", id),
        }
    }

    pub(super) fn saved_membership(&self) -> Option<&str> {
        match self {
            Self::Saved { membership_id, .. } => Some(membership_id),
            Self::Login(_) | Self::BroadcasterId(_) => None,
        }
    }

    pub(super) fn still_saved(&self, twitch_channels: &[JoinedChannel]) -> bool {
        match self {
            Self::Saved { id, membership_id } => twitch_channels
                .iter()
                .any(|entry| &entry.profile.id == id && &entry.membership_id == membership_id),
            _ => true,
        }
    }
}

#[derive(Deserialize)]
struct TwitchUser {
    id: String,
    #[serde(alias = "broadcaster_login")]
    login: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default, alias = "thumbnail_url")]
    profile_image_url: Option<String>,
}

impl From<TwitchUser> for ChannelProfile {
    fn from(user: TwitchUser) -> Self {
        Self {
            platform: Platform::Twitch,
            id: user.id,
            login: user.login,
            display_name: user.display_name.unwrap_or_default(),
            avatar_url: user.profile_image_url.unwrap_or_default(),
        }
    }
}

#[derive(Clone)]
pub(crate) struct Helix {
    pub(super) http: Client,
    base: Url,
    client_id: String,
    directory_limits: Arc<directory::DirectoryLimits>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum HelixError {
    Unauthorized,
    Denied,
    MissingBroadcaster,
    UnconfirmedCreate,
    ConflictingSubscription,
    Temporary,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SendResult {
    Accepted { message_id: String },
    Duplicate { reason: String },
    Rejected { reason: String },
    PermissionDenied { reason: String },
    Held { reason: String },
    Banned { reason: String },
    Dropped,
    Unauthorized,
    Unknown,
}

impl HelixError {
    fn from_status(status: StatusCode) -> Self {
        match status {
            StatusCode::UNAUTHORIZED => Self::Unauthorized,
            StatusCode::FORBIDDEN => Self::Denied,
            _ => Self::Temporary,
        }
    }
}

#[derive(Deserialize)]
struct ResponseData<T> {
    data: Vec<T>,
}

#[derive(Deserialize)]
struct SendReceipt {
    is_sent: bool,
    message_id: Option<String>,
    drop_reason: Option<DropReason>,
}

#[derive(Deserialize)]
struct DropReason {
    code: String,
    message: Option<String>,
}

#[derive(Deserialize)]
struct SendError {
    message: String,
}

impl SendReceipt {
    fn outcome(self) -> SendResult {
        if self.is_sent {
            return match self.message_id.filter(|id| !id.is_empty()) {
                Some(message_id) => SendResult::Accepted { message_id },
                None => SendResult::Unknown,
            };
        }

        let Some(drop) = self.drop_reason else {
            return SendResult::Rejected {
                reason: "Twitch declined this message.".into(),
            };
        };
        let reason = drop.message.filter(|message| !message.trim().is_empty());
        match drop.code.as_str() {
            "msg_rejected" => SendResult::Dropped,
            "msg_duplicate" => SendResult::Duplicate {
                reason: reason.unwrap_or_else(|| "Twitch declined this repeated message.".into()),
            },
            "user_banned" => SendResult::Banned {
                reason: reason.unwrap_or_else(|| "You're banned from this channel.".into()),
            },
            "automod_held" => SendResult::Held {
                reason: reason.unwrap_or_else(|| "Twitch held this message for review.".into()),
            },
            _ => SendResult::Rejected {
                reason: reason.unwrap_or_else(|| "Twitch declined this message.".into()),
            },
        }
    }
}

async fn response_data<T: DeserializeOwned>(
    response: reqwest::Response,
    expected: StatusCode,
) -> Result<Vec<T>, HelixError> {
    if response.status() != expected {
        return Err(HelixError::from_status(response.status()));
    }

    let body: ResponseData<T> = response.json().await.map_err(|_| HelixError::Temporary)?;
    Ok(body.data)
}

impl Helix {
    pub(crate) fn new(client_id: String) -> Result<Self, String> {
        let http = Client::builder()
            .redirect(Policy::none())
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|_| "Twigchat couldn't start its Twitch connection.")?;

        Ok(Self {
            http,
            base: Url::parse("https://api.twitch.tv/helix/").expect("fixed Helix URL"),
            client_id,
            directory_limits: Arc::default(),
        })
    }

    #[cfg(test)]
    pub(crate) fn for_test_server(client_id: String, base: Url) -> Self {
        Self {
            base,
            ..Self::new(client_id).unwrap()
        }
    }

    pub(super) fn request(
        &self,
        method: Method,
        endpoint: &str,
        access_token: &str,
    ) -> RequestBuilder {
        let url = self.base.join(endpoint).expect("fixed Helix endpoint");
        self.http
            .request(method, url)
            .header("Client-Id", &self.client_id)
            .bearer_auth(access_token)
    }

    async fn users(
        &self,
        access_token: &str,
        selector: (&str, &str),
    ) -> Result<Vec<TwitchUser>, HelixError> {
        let response = self
            .request(Method::GET, "users", access_token)
            .query(&[selector])
            .send()
            .await
            .map_err(|_| HelixError::Temporary)?;
        response_data(response, StatusCode::OK).await
    }

    pub(super) async fn resolve(
        &self,
        access_token: &str,
        lookup: &ChannelLookup,
    ) -> Result<Option<ChannelProfile>, HelixError> {
        let users = self.users(access_token, lookup.query()).await?;
        let channel = users.into_iter().find(|user| {
            !user.id.is_empty()
                && !user.login.is_empty()
                && match lookup {
                    ChannelLookup::Login(login) => user.login.eq_ignore_ascii_case(login),
                    ChannelLookup::BroadcasterId(id) | ChannelLookup::Saved { id, .. } => {
                        user.id == *id
                    }
                }
        });
        Ok(channel.map(ChannelProfile::from))
    }

    pub(crate) async fn send(
        &self,
        access_token: &str,
        broadcaster_id: &str,
        viewer_id: &str,
        text: &str,
        reply_parent_message_id: Option<&str>,
    ) -> SendResult {
        let mut body =
            json!({ "broadcaster_id": broadcaster_id, "sender_id": viewer_id, "message": text });
        if let Some(id) = reply_parent_message_id {
            body["reply_parent_message_id"] = json!(id);
        }
        let request = self
            .request(Method::POST, "chat/messages", access_token)
            .json(&body);
        let Ok(response) = request.send().await else {
            return SendResult::Unknown;
        };
        let status = response.status();
        let fallback = match status {
            StatusCode::OK => {
                let Ok(body) = response.json::<ResponseData<SendReceipt>>().await else {
                    return SendResult::Unknown;
                };
                return body
                    .data
                    .into_iter()
                    .next()
                    .map_or(SendResult::Unknown, SendReceipt::outcome);
            }
            StatusCode::UNAUTHORIZED => return SendResult::Unauthorized,
            StatusCode::FORBIDDEN => "Twitch did not permit this account to send to this channel.",
            StatusCode::UNPROCESSABLE_ENTITY => "The message is too long for Twitch.",
            StatusCode::TOO_MANY_REQUESTS => {
                "Twitch's rate limit was reached. Try again in a little while."
            }
            status if status.is_client_error() => "Twitch declined this message.",
            _ => return SendResult::Unknown,
        };
        let reason = response
            .json::<SendError>()
            .await
            .ok()
            .map(|error| error.message)
            .filter(|message| !message.trim().is_empty())
            .unwrap_or_else(|| fallback.to_owned());
        if status == StatusCode::FORBIDDEN {
            SendResult::PermissionDenied { reason }
        } else {
            SendResult::Rejected { reason }
        }
    }
}

#[cfg(test)]
mod tests;
