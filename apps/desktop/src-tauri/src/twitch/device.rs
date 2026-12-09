use super::{Session, TokenExchangeError, Twitch, requested_scopes};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio::time::{sleep, timeout};
use url::Url;

#[derive(Deserialize)]
struct DeviceGrant {
    device_code: String,
    user_code: String,
    expires_in: u64,
    interval: u64,
    verification_uri: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DevicePrompt {
    pub(crate) verification_uri: String,
    pub(crate) user_code: String,
}

impl Twitch {
    pub(crate) async fn device_sign_in(
        &self,
        show: impl FnOnce(DevicePrompt) -> Result<(), String>,
    ) -> Result<Session, String> {
        let scopes = requested_scopes();
        let unavailable = "Couldn't start Twitch QR sign-in. Please try again.";
        let grant = self
            .http
            .post(self.oauth_base.join("device").unwrap())
            .form(&[("client_id", &self.client_id), ("scopes", &scopes)])
            .send()
            .await
            .map_err(|_| unavailable)?
            .error_for_status()
            .map_err(|_| unavailable)?
            .json::<DeviceGrant>()
            .await
            .map_err(|_| unavailable)?;
        let uri = Url::parse(&grant.verification_uri).map_err(|_| unavailable)?;
        if uri.scheme() != "https"
            || !matches!(uri.host_str(), Some("www.twitch.tv" | "twitch.tv"))
            || uri.port().is_some()
            || !uri.username().is_empty()
            || uri.password().is_some()
            || uri.path() != "/activate"
            || grant.verification_uri.len() > 512
            || grant.user_code.is_empty()
            || grant.user_code.len() > 32
            || !grant
                .user_code
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            || grant.device_code.is_empty()
            || grant.expires_in == 0
        {
            return Err(unavailable.into());
        }
        show(DevicePrompt {
            verification_uri: grant.verification_uri,
            user_code: grant.user_code,
        })?;
        let expired = "This Twitch QR code expired. Start QR sign-in again.";
        let mut interval = Duration::from_secs(grant.interval.clamp(1, 1800));
        timeout(Duration::from_secs(grant.expires_in.min(1800)), async {
            loop {
                sleep(interval).await;
                let response = self
                    .http
                    .post(self.oauth_base.join("token").unwrap())
                    .form(&[
                        ("client_id", self.client_id.as_str()),
                        ("scopes", &scopes),
                        ("device_code", &grant.device_code),
                        ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                    ])
                    .send()
                    .await
                    .map_err(|_| "Couldn't reach Twitch to finish QR sign-in.")?;
                if response.status().is_success() {
                    return self.finish_sign_in(response).await;
                }
                if response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
                    interval += Duration::from_secs(5);
                    continue;
                }
                if response.status() == reqwest::StatusCode::BAD_REQUEST {
                    let error = response.json::<TokenExchangeError>().await.ok();
                    match error.as_ref().map(|e| e.message.as_str()) {
                        Some("authorization_pending") => continue,
                        Some("slow_down") => {
                            interval += Duration::from_secs(5);
                            continue;
                        }
                        Some("access_denied") => return Err("Twitch sign-in was declined.".into()),
                        Some("expired_token" | "invalid device code") => return Err(expired.into()),
                        _ => {}
                    }
                }
                return Err("Twitch couldn't complete QR sign-in. Please try again.".into());
            }
        })
        .await
        .map_err(|_| expired)?
    }
}
