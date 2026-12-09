use std::time::Duration;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use rand::{RngCore, rngs::OsRng};
use reqwest::{Client, redirect::Policy};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;

mod device;
pub(crate) use device::DevicePrompt;

pub(crate) const REDIRECT_URI: &str = "http://localhost:3000/";
const CHAT_SCOPES: [&str; 2] = ["user:read:chat", "user:write:chat"];
const EMOTE_SCOPE: &str = "user:read:emotes";
const WHISPER_SCOPE: &str = "user:manage:whispers";
const COLOR_SCOPE: &str = "user:manage:chat_color";

fn requested_scopes() -> String {
    format!(
        "{} {EMOTE_SCOPE} {WHISPER_SCOPE} {COLOR_SCOPE}",
        CHAT_SCOPES.join(" ")
    )
}

pub(crate) fn random_secret() -> String {
    let mut bytes = [0_u8; 32];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

pub(crate) struct Twitch {
    client_id: String,
    oauth_base: Url,
    http: Client,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Viewer {
    pub id: String,
    pub login: String,
    #[serde(
        default,
        rename = "canReadEmotes",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub can_read_emotes: bool,
    #[serde(
        default,
        rename = "canWhisper",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub can_whisper: bool,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Tokens {
    pub(crate) access_token: String,
    pub(crate) refresh_token: String,
}

impl Tokens {
    pub(crate) fn complete(&self) -> bool {
        !self.access_token.is_empty() && !self.refresh_token.is_empty()
    }
}

#[derive(Clone, Deserialize)]
pub(crate) struct Session {
    pub viewer: Viewer,
    pub(crate) tokens: Tokens,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ValidationError {
    InvalidAccess,
    Reauthorize,
    Temporary,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum RefreshError {
    Reauthorize,
    Temporary,
}

#[derive(Deserialize)]
struct ValidatedToken {
    client_id: String,
    user_id: Option<String>,
    login: Option<String>,
    scopes: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct TokenExchangeError {
    message: String,
}

async fn exchange_error(response: reqwest::Response) -> String {
    const RETRY: &str = "Twitch didn't accept this sign-in. Please try again.";
    if !matches!(
        response.status(),
        reqwest::StatusCode::BAD_REQUEST | reqwest::StatusCode::UNAUTHORIZED
    ) {
        return RETRY.into();
    }
    let Ok(error) = response.json::<TokenExchangeError>().await else {
        return RETRY.into();
    };
    let message = error
        .message
        .trim()
        .trim_end_matches('.')
        .to_ascii_lowercase()
        .replace('_', " ");
    match message.as_str() {
        "missing client secret" | "client secret required" | "client secret is required" | "client secret is required for confidential clients" =>
            "Twigchat needs a Public Twitch application. Set TWIGCHAT_TWITCH_CLIENT_ID to its client ID and restart Twigchat.".into(),
        _ => RETRY.into(),
    }
}

impl Twitch {
    #[cfg(test)]
    pub(crate) fn for_test_server(client_id: String, base: Url) -> Self {
        Self {
            oauth_base: base,
            ..Self::new(client_id).unwrap()
        }
    }

    pub fn new(client_id: String) -> Result<Self, String> {
        let http = Client::builder()
            .redirect(Policy::none())
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|_| "Twigchat couldn't start its Twitch connection.")?;
        Ok(Self {
            client_id,
            oauth_base: Url::parse("https://id.twitch.tv/oauth2/").expect("fixed Twitch URL"),
            http,
        })
    }

    pub fn authorization_url(&self, state: &str, verifier: &str) -> Url {
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let mut url = self.oauth_base.join("authorize").expect("fixed endpoint");
        url.query_pairs_mut()
            .append_pair("client_id", &self.client_id)
            .append_pair("response_type", "code")
            .append_pair("force_verify", "true")
            .append_pair("redirect_uri", REDIRECT_URI)
            .append_pair("scope", &requested_scopes())
            .append_pair("state", state)
            .append_pair("code_challenge_method", "S256")
            .append_pair("code_challenge", &challenge);
        url
    }

    pub async fn exchange(&self, code: &str, verifier: &str) -> Result<Session, String> {
        let token_response = self
            .http
            .post(self.oauth_base.join("token").expect("fixed endpoint"))
            .form(&[
                ("client_id", self.client_id.as_str()),
                ("grant_type", "authorization_code"),
                ("redirect_uri", REDIRECT_URI),
                ("code", code),
                ("code_verifier", verifier),
            ])
            .send()
            .await
            .map_err(|_| "Couldn't reach Twitch to finish signing in.")?;
        if !token_response.status().is_success() {
            return Err(exchange_error(token_response).await);
        }
        self.finish_sign_in(token_response).await
    }

    async fn finish_sign_in(&self, token_response: reqwest::Response) -> Result<Session, String> {
        let tokens: Tokens = token_response
            .json()
            .await
            .map_err(|_| "Twitch returned incomplete sign-in credentials.")?;
        if !tokens.complete() {
            return Err("Twitch returned incomplete sign-in credentials.".into());
        }

        let viewer = self.viewer(&tokens).await.map_err(|error| match error {
            ValidationError::InvalidAccess => "Twitch couldn't verify this sign-in. Please try again.",
            ValidationError::Reauthorize => "Sign in again with a Twitch viewer account and allow chat access to read and send messages.",
            ValidationError::Temporary => "Couldn't reach Twitch to verify this account. Please try again.",
        })?;
        Ok(Session { viewer, tokens })
    }

    pub(crate) async fn validate(
        &self,
        tokens: &Tokens,
        expected_viewer: &str,
    ) -> Result<Viewer, ValidationError> {
        let viewer = self.viewer(tokens).await?;
        if viewer.id != expected_viewer {
            return Err(ValidationError::Reauthorize);
        }
        Ok(viewer)
    }

    async fn viewer(&self, tokens: &Tokens) -> Result<Viewer, ValidationError> {
        let validation = self
            .http
            .get(self.oauth_base.join("validate").expect("fixed endpoint"))
            .bearer_auth(&tokens.access_token)
            .send()
            .await
            .map_err(|_| ValidationError::Temporary)?;
        if validation.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err(ValidationError::InvalidAccess);
        }
        if !validation.status().is_success() {
            return Err(ValidationError::Temporary);
        }
        let validated: ValidatedToken = validation
            .json()
            .await
            .map_err(|_| ValidationError::Temporary)?;
        let id = validated
            .user_id
            .filter(|id| !id.is_empty())
            .ok_or(ValidationError::Reauthorize)?;
        let login = validated
            .login
            .filter(|login| !login.is_empty())
            .ok_or(ValidationError::Reauthorize)?;
        let scopes = validated.scopes.unwrap_or_default();
        if validated.client_id != self.client_id
            || !CHAT_SCOPES
                .iter()
                .all(|required| scopes.iter().any(|scope| scope == required))
        {
            return Err(ValidationError::Reauthorize);
        }
        Ok(Viewer {
            id,
            login,
            can_read_emotes: scopes.iter().any(|scope| scope == EMOTE_SCOPE),
            can_whisper: scopes.iter().any(|scope| scope == WHISPER_SCOPE),
        })
    }

    pub(crate) async fn refresh(&self, tokens: &Tokens) -> Result<Tokens, RefreshError> {
        let response = self
            .http
            .post(self.oauth_base.join("token").expect("fixed endpoint"))
            .form(&[
                ("grant_type", "refresh_token"),
                ("client_id", self.client_id.as_str()),
                ("refresh_token", tokens.refresh_token.as_str()),
            ])
            .send()
            .await
            .map_err(|_| RefreshError::Temporary)?;
        if matches!(
            response.status(),
            reqwest::StatusCode::BAD_REQUEST | reqwest::StatusCode::UNAUTHORIZED
        ) {
            return Err(RefreshError::Reauthorize);
        }
        if !response.status().is_success() {
            return Err(RefreshError::Temporary);
        }
        let replacement: Tokens = response.json().await.map_err(|_| RefreshError::Temporary)?;
        if !replacement.complete() {
            return Err(RefreshError::Temporary);
        }
        Ok(replacement)
    }
}

#[cfg(test)]
mod tests;
