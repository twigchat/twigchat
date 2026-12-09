use super::account_vault::AppCredentials;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::{Client, Response, StatusCode, redirect::Policy};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};
use url::Url;

pub(super) const REDIRECT_URI: &str = "http://localhost:3001/kick/callback";
const SCOPES: &str = "user:read chat:write";

pub(super) struct KickAuth {
    http: Client,
    oauth: Url,
    pub(super) worker: Option<Url>,
    users: Url,
    pub redirect: Url,
}

pub(super) struct AccessToken {
    pub token: String,
    expires: Instant,
}

impl AccessToken {
    pub fn current(&self) -> Option<String> {
        (self.expires > Instant::now()).then(|| self.token.clone())
    }
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    expires_in: u64,
    refresh_token: Option<String>,
    scope: Option<String>,
}

impl TokenResponse {
    fn access(&self) -> Result<AccessToken, String> {
        let lifetime = Duration::from_secs(self.expires_in.saturating_sub(30));
        let expires = Instant::now()
            .checked_add(lifetime)
            .ok_or("Kick returned an invalid token lifetime.")?;
        if self.expires_in == 0 || self.access_token.trim().is_empty() {
            return Err("Kick returned an unusable access token.".into());
        }
        Ok(AccessToken {
            token: self.access_token.clone(),
            expires,
        })
    }

    fn viewer_access(&self) -> Result<AccessToken, String> {
        if let Some(scope) = &self.scope {
            check_viewer_scope(scope)?;
        }
        self.access()
    }
}

fn check_viewer_scope(granted: &str) -> Result<(), String> {
    if SCOPES
        .split_whitespace()
        .all(|scope| granted.split_whitespace().any(|value| value == scope))
    {
        return Ok(());
    }
    Err("Kick sign-in needs permission to read your identity and send chat messages.".into())
}

async fn token_error(response: Response) -> String {
    #[derive(Deserialize)]
    struct OAuthError {
        error: String,
    }

    let status = response.status();
    let temporary = "Kick sign-in is temporarily unavailable. Try again later.";
    if status.is_server_error()
        || matches!(
            status,
            StatusCode::TOO_MANY_REQUESTS | StatusCode::REQUEST_TIMEOUT
        )
    {
        return temporary.into();
    }
    let code = response
        .json::<OAuthError>()
        .await
        .ok()
        .map(|body| body.error);
    match code.as_deref() {
        Some("invalid_client" | "unauthorized_client" | "unsupported_grant_type") => {
            "Kick sign-in is unavailable in this version of Twigchat.".into()
        }
        Some("invalid_grant") => {
            "This Kick authorization is no longer valid. Sign in with Kick again.".into()
        }
        Some("access_denied") => "Kick sign-in was declined.".into(),
        Some("invalid_scope") => {
            "Kick declined the permissions Twigchat requested for sign-in.".into()
        }
        Some("temporarily_unavailable" | "server_error") => temporary.into(),
        // Kick documents a generic 400 for token requests. The status alone cannot
        // establish which field the provider rejected.
        _ if status == StatusCode::BAD_REQUEST => {
            "Kick declined the sign-in request (HTTP 400).".into()
        }
        _ => format!(
            "Kick couldn't complete desktop sign-in (HTTP {}).",
            status.as_u16()
        ),
    }
}

#[derive(Deserialize)]
pub(super) struct Identity {
    pub user_id: u64,
    pub name: String,
    pub profile_picture: Option<String>,
}

impl KickAuth {
    pub fn new() -> Result<Self, String> {
        let worker = option_env!("TWIGCHAT_KICK_AUTH_URL")
            .and_then(|base| Url::parse(base).ok())
            .filter(|url| {
                url.scheme() == "https"
                    && url.has_host()
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.path() == "/"
                    && url.query().is_none()
                    && url.fragment().is_none()
            })
            .and_then(|url| url.join("token").ok());
        Ok(Self {
            worker,
            http: Client::builder()
                .user_agent(concat!("Twigchat/", env!("CARGO_PKG_VERSION")))
                .redirect(Policy::none())
                .timeout(Duration::from_secs(12))
                .build()
                .map_err(|_| "Couldn't start the Kick HTTP client.")?,
            oauth: Url::parse("https://id.kick.com/oauth/").unwrap(),
            users: Url::parse("https://api.kick.com/public/v1/users").unwrap(),
            redirect: Url::parse(REDIRECT_URI).unwrap(),
        })
    }

    #[cfg(test)]
    pub fn for_test(base: &str) -> Self {
        Self {
            worker: Some(Url::parse(base).unwrap().join("/worker/token").unwrap()),
            http: Client::builder()
                .redirect(Policy::none())
                .no_proxy()
                .build()
                .unwrap(),
            oauth: Url::parse(base).unwrap(),
            users: Url::parse(base).unwrap().join("/users").unwrap(),
            redirect: Url::parse("http://localhost:0/kick/callback").unwrap(),
        }
    }

    pub fn consent_url(&self, client: &str, state: &str, verifier: &str, redirect: &Url) -> Url {
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let mut url = self.oauth.join("authorize").unwrap();
        url.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", client)
            .append_pair("redirect_uri", redirect.as_str())
            .append_pair("state", state)
            .append_pair("scope", SCOPES)
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256");
        url
    }

    async fn token(
        &self,
        config: &AppCredentials,
        values: &[(&str, &str)],
    ) -> Result<TokenResponse, String> {
        let mut params = vec![("client_id", config.client_id.as_str())];
        let endpoint = if let Some(secret) = config.secret.as_deref() {
            params.push(("client_secret", secret));
            self.oauth.join("token").unwrap()
        } else {
            self.worker
                .clone()
                .ok_or("Kick sign-in is unavailable in this build.")?
        };
        params.extend_from_slice(values);
        let response = self
            .http
            .post(endpoint)
            .form(&params)
            .send()
            .await
            .map_err(|_| "Couldn't reach Kick for authorization. Try again.")?;
        if !response.status().is_success() {
            return Err(token_error(response).await);
        }
        response
            .json()
            .await
            .map_err(|_| "Couldn't read Kick's authorization response.".into())
    }

    pub async fn app(&self, config: &AppCredentials) -> Result<AccessToken, String> {
        if config.secret.is_none() {
            return Err("This Kick connection is unavailable.".into());
        }
        self.token(config, &[("grant_type", "client_credentials")])
            .await?
            .access()
    }

    pub async fn exchange(
        &self,
        config: &AppCredentials,
        code: &str,
        verifier: &str,
        redirect: &Url,
    ) -> Result<(AccessToken, String), String> {
        let result = self
            .token(
                config,
                &[
                    ("grant_type", "authorization_code"),
                    ("code", code),
                    ("code_verifier", verifier),
                    ("redirect_uri", redirect.as_str()),
                ],
            )
            .await?;
        let access = result.viewer_access()?;
        if result.scope.is_none() {
            self.check_viewer_grant(&access.token, &config.client_id)
                .await?;
        }
        let refresh = result
            .refresh_token
            .filter(|value| !value.is_empty())
            .ok_or("Kick did not return a viewer refresh token.")?;
        Ok((access, refresh))
    }

    async fn check_viewer_grant(&self, token: &str, client_id: &str) -> Result<(), String> {
        #[derive(Deserialize)]
        struct Introspection {
            data: GrantInfo,
        }
        #[derive(Deserialize)]
        struct GrantInfo {
            active: bool,
            client_id: Option<String>,
            token_type: Option<String>,
            scope: Option<String>,
        }
        let error = "Couldn't verify the permissions granted by Kick. Try signing in again.";
        let response = self
            .http
            .post(self.oauth.join("token/introspect").unwrap())
            .bearer_auth(token)
            .send()
            .await
            .map_err(|_| error)?
            .error_for_status()
            .map_err(|_| error)?;
        let grant = response
            .json::<Introspection>()
            .await
            .map_err(|_| error)?
            .data;
        if !grant.active
            || grant.client_id.as_deref() != Some(client_id)
            || grant.token_type.as_deref() != Some("user")
        {
            return Err(error.into());
        }
        check_viewer_scope(grant.scope.as_deref().unwrap_or_default())
    }

    pub async fn refresh(
        &self,
        config: &AppCredentials,
        refresh: &str,
    ) -> Result<(AccessToken, Option<String>), String> {
        let result = self
            .token(
                config,
                &[("grant_type", "refresh_token"), ("refresh_token", refresh)],
            )
            .await?;
        Ok((
            result.viewer_access()?,
            result.refresh_token.filter(|value| !value.is_empty()),
        ))
    }

    pub async fn identity(&self, access: &str) -> Result<Identity, String> {
        #[derive(Deserialize)]
        struct Users {
            data: Vec<Identity>,
        }
        let response = self
            .http
            .get(self.users.clone())
            .bearer_auth(access)
            .send()
            .await
            .map_err(|_| "Couldn't reach Kick to check the signed-in viewer.")?;
        if !response.status().is_success() {
            return Err(format!(
                "Kick couldn't identify the signed-in viewer (HTTP {}).",
                response.status().as_u16()
            ));
        }
        let users: Users = response
            .json()
            .await
            .map_err(|_| "Couldn't read the Kick viewer.")?;
        users
            .data
            .into_iter()
            .next()
            .filter(|viewer| viewer.user_id > 0 && !viewer.name.trim().is_empty())
            .ok_or_else(|| "Kick did not identify a viewer.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mockito::{Matcher, Server};

    #[tokio::test]
    async fn desktop_sign_in_distinguishes_registration_grant_and_temporary_failures() {
        let mut server = Server::new_async().await;
        let api = KickAuth::for_test(&server.url());
        let config = AppCredentials {
            client_id: "desktop-app".into(),
            secret: None,
            selected: None,
        };
        for (status, code, message) in [
            (
                401,
                "invalid_client",
                "unavailable in this version of Twigchat",
            ),
            (
                400,
                "unauthorized_client",
                "unavailable in this version of Twigchat",
            ),
            (400, "invalid_grant", "Sign in with Kick again"),
            (403, "access_denied", "sign-in was declined"),
            (400, "invalid_scope", "permissions"),
            (400, "temporarily_unavailable", "Try again later"),
            (429, "Bad Request", "Try again later"),
            (503, "Gateway error", "Try again later"),
            (
                400,
                "Invalid request",
                "Kick declined the sign-in request (HTTP 400).",
            ),
            (
                400,
                "invalid_request",
                "Kick declined the sign-in request (HTTP 400).",
            ),
            (
                400,
                "Bad Request",
                "Kick declined the sign-in request (HTTP 400).",
            ),
        ] {
            let rejection = server
                .mock("POST", "/worker/token")
                .expect(2)
                .with_status(status)
                .with_body(
                    serde_json::json!({"error":code,"error_description":"private details"})
                        .to_string(),
                )
                .create_async()
                .await;
            let exchange = api
                .exchange(&config, "code", "verifier", &api.redirect)
                .await
                .err()
                .unwrap();
            let refresh = api.refresh(&config, "saved-grant").await.err().unwrap();
            assert!(exchange.contains(message), "{exchange}");
            assert!(!exchange.contains("private details"));
            assert_eq!(refresh, exchange);
            rejection.assert_async().await;
            rejection.remove_async().await;
        }
    }

    #[tokio::test]
    async fn local_app_sign_in_distinguishes_invalid_credentials_from_an_expired_consent() {
        let mut server = Server::new_async().await;
        let api = KickAuth::for_test(&server.url());
        let config = AppCredentials {
            client_id: "local-app".into(),
            secret: Some("local-test-secret".into()),
            selected: None,
        };
        for (error, expected) in [
            ("invalid_client", "unavailable in this version of Twigchat"),
            ("invalid_grant", "Sign in with Kick again"),
            (
                "Invalid request",
                "Kick declined the sign-in request (HTTP 400).",
            ),
        ] {
            let rejected = server
                .mock("POST", "/token")
                .match_header("content-type", "application/x-www-form-urlencoded")
                .match_body(Matcher::UrlEncoded(
                    "client_secret".into(),
                    "local-test-secret".into(),
                ))
                .with_status(400)
                .with_body(
                    serde_json::json!({"error":error,"error_description":"private details"})
                        .to_string(),
                )
                .create_async()
                .await;
            let failure = api
                .exchange(&config, "code", "verifier", &api.redirect)
                .await
                .err()
                .unwrap();
            assert!(failure.contains(expected), "{failure}");
            assert!(!failure.contains("private details"));
            rejected.assert_async().await;
            rejected.remove_async().await;
        }
    }

    #[tokio::test]
    async fn consent_without_scope_checks_the_active_user_grant_for_this_app() {
        let mut server = Server::new_async().await;
        let api = KickAuth::for_test(&server.url());
        let config = AppCredentials {
            client_id: "local-app".into(),
            secret: Some("test-secret".into()),
            selected: None,
        };
        let exchange = server
            .mock("POST", "/token")
            .expect(5)
            .with_body(r#"{"access_token":"token","refresh_token":"refresh","expires_in":3600}"#)
            .create_async()
            .await;
        for (active, kind, app, scope, accepted) in [
            (true, "user", "local-app", "chat:write user:read", true),
            (true, "user", "local-app", "user:read", false),
            (true, "user", "other-app", SCOPES, false),
            (true, "app", "local-app", SCOPES, false),
            (false, "user", "local-app", SCOPES, false),
        ] {
            let grant = serde_json::json!({
                "active": active, "token_type": kind, "client_id": app, "scope": scope,
            });
            let introspect = server
                .mock("POST", "/token/introspect")
                .match_header("authorization", "Bearer token")
                .with_body(serde_json::json!({"data":grant,"message":"OK"}).to_string())
                .create_async()
                .await;
            let result = api
                .exchange(&config, "code", "verifier", &api.redirect)
                .await;
            assert_eq!(result.is_ok(), accepted);
            introspect.assert_async().await;
            introspect.remove_async().await;
        }
        exchange.assert_async().await;
    }

    #[tokio::test]
    async fn pkce_binds_the_original_redirect_and_verifier_and_rejects_missing_permissions() {
        let mut server = Server::new_async().await;
        let api = KickAuth::for_test(&server.url());
        let config = AppCredentials {
            client_id: "id".into(),
            secret: Some("test-secret".into()),
            selected: None,
        };
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let redirect = Url::parse(REDIRECT_URI).unwrap();
        let url = api.consent_url("id", "state", verifier, &redirect);
        assert!(
            url.query_pairs().any(|(k, v)| k == "code_challenge"
                && v == "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM")
        );
        let exchange = server.mock("POST", "/token")
            .match_body(Matcher::AllOf(vec![
                Matcher::UrlEncoded("client_secret".into(), "test-secret".into()),
                Matcher::UrlEncoded("code".into(), "code".into()),
                Matcher::UrlEncoded("grant_type".into(), "authorization_code".into()),
                Matcher::UrlEncoded("code_verifier".into(), verifier.into()),
                Matcher::UrlEncoded("redirect_uri".into(), REDIRECT_URI.into()),
            ]))
            .with_body(r#"{"access_token":"token","refresh_token":"refresh","expires_in":3600,"scope":"user:read"}"#)
            .create_async().await;
        assert!(
            api.exchange(&config, "code", verifier, &redirect)
                .await
                .err()
                .unwrap()
                .contains("permission")
        );
        exchange.assert_async().await;
    }
}
