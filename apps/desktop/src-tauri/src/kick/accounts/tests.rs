use super::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use mockito::{Matcher, Server};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, sync::OnceLock};

struct TestVault(AccountVault);

impl Drop for TestVault {
    fn drop(&mut self) {
        self.0.forget("test-app", "42").unwrap();
        self.0.forget("test-app", "84").unwrap();
        self.0.clear_test_config();
    }
}

#[tokio::test]
async fn browser_consent_reopens_as_the_same_kick_viewer_and_refreshes_in_isolation() {
    check_account_lifecycle(TestRegistration::Personal).await
}

#[tokio::test]
async fn publisher_sign_in_needs_no_viewer_setup_or_client_secret_and_restores_its_own_grant() {
    check_account_lifecycle(TestRegistration::Public).await
}

#[tokio::test]
async fn upgrade_ignores_saved_publisher_secret_for_existing_refresh_and_new_browser_consent() {
    check_account_lifecycle(TestRegistration::UpgradeWithSavedSecret).await
}

#[tokio::test]
async fn fresh_install_offers_browser_consent_for_the_bundled_registration() {
    let dir = tempfile::tempdir().unwrap();
    let mut accounts = KickAccounts::new(dir.path().into()).unwrap();
    let registration = option_env!("TWIGCHAT_KICK_PUBLIC_CLIENT_ID")
        .map(str::trim)
        .filter(|id| !id.is_empty());
    let status = accounts.status().await.unwrap();
    assert_eq!(status.client_id.as_deref(), registration);
    assert_eq!(status.public_client, registration.is_some());
    assert_eq!(
        status.configured,
        registration.is_some() && accounts.api.worker.is_some()
    );
    if !status.configured {
        return;
    }
    assert!(status.selected.is_none() && status.saved.is_empty());
    let Some(client_id) = registration else {
        return;
    };

    assert_eq!(
        accounts.api.redirect.as_str(),
        "http://localhost:3001/kick/callback"
    );
    // Exercise the real consent entry point without occupying a viewer's callback port
    // or opening their browser. Stop at the point where the URL would be handed off.
    accounts.api.redirect.set_port(Some(0)).unwrap();
    let result = accounts
        .authorize(|url| {
            assert_eq!(url.origin().ascii_serialization(), "https://id.kick.com");
            assert_eq!(url.path(), "/oauth/authorize");
            let query: HashMap<_, _> = url.query_pairs().collect();
            assert_eq!(query["client_id"], client_id);
            assert_eq!(query["scope"], "user:read chat:write");
            assert_eq!(query["code_challenge_method"], "S256");
            assert!(!query.contains_key("client_secret"));
            Err("Stopped before opening a browser".into())
        })
        .await;
    assert_eq!(
        result.err().as_deref(),
        Some("Stopped before opening a browser")
    );
}

fn token_form(request: &mockito::Request) -> HashMap<String, String> {
    url::form_urlencoded::parse(request.body().unwrap())
        .into_owned()
        .collect()
}

#[derive(Clone, Copy, PartialEq)]
enum TestRegistration {
    Personal,
    Public,
    UpgradeWithSavedSecret,
}

async fn check_account_lifecycle(mode: TestRegistration) {
    let publisher = mode != TestRegistration::Personal;
    let _vault = crate::credentials::tests::WINDOWS_TEST_VAULT.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let legacy = TestVault(AccountVault::new(dir.path()));
    let bundled = TestVault(legacy.0.publisher("test-app"));
    let grants = if publisher { &bundled.0 } else { &legacy.0 };
    if mode != TestRegistration::Public {
        grants
            .save_config(&AppCredentials {
                client_id: "test-app".into(),
                secret: Some("synthetic+secret".into()),
                selected: (mode == TestRegistration::UpgradeWithSavedSecret).then(|| "42".into()),
            })
            .unwrap();
    }
    if mode == TestRegistration::UpgradeWithSavedSecret {
        grants
            .save_grant(
                "test-app",
                "42",
                &Grant {
                    login: "River".into(),
                    avatar_url: None,
                    refresh: "previous-build-grant".into(),
                },
            )
            .unwrap();
    }
    let mut server = Server::new_async().await;
    let open = |base: &str| {
        KickAccounts::with_registration(
            dir.path().into(),
            publisher.then_some("test-app"),
            KickAuth::for_test(base),
        )
    };
    let accounts = open(&server.url());
    let token_path = if publisher { "/worker/token" } else { "/token" };
    let app = server
        .mock("POST", "/token")
        .match_body(Matcher::UrlEncoded(
            "grant_type".into(),
            "client_credentials".into(),
        ))
        .match_request(move |request| {
            if publisher {
                return true;
            }
            let form = token_form(request);
            form.get("client_id").is_some_and(|id| id == "test-app")
                && form
                    .get("client_secret")
                    .is_some_and(|secret| secret == "synthetic+secret")
        })
        .with_body(r#"{"access_token":"app-token","expires_in":86400}"#)
        .expect(if publisher { 0 } else { 1 })
        .create_async()
        .await;
    let status = accounts.status().await.unwrap();
    if publisher {
        assert!(accounts.app_token().await.is_err());
    } else {
        assert_eq!(accounts.app_token().await.unwrap(), "app-token");
        accounts.invalidate_app_token("some-older-token").await;
        assert_eq!(accounts.app_token().await.unwrap(), "app-token");
    }
    assert!(status.configured);
    assert_eq!(status.client_id.as_deref(), Some("test-app"));
    assert_eq!(status.public_client, publisher);
    if mode == TestRegistration::UpgradeWithSavedSecret {
        assert_eq!(status.selected.as_ref().unwrap().id, "42");
        assert_eq!(status.saved[0].login, "River");
        let refresh = server
            .mock("POST", token_path)
            .match_header("authorization", Matcher::Missing)
            .match_request(|request| {
                token_form(request)
                    == HashMap::from([
                        ("client_id".into(), "test-app".into()),
                        ("grant_type".into(), "refresh_token".into()),
                        ("refresh_token".into(), "previous-build-grant".into()),
                    ])
            })
            .with_body(r#"{"access_token":"restored-access","expires_in":3600}"#)
            .create_async()
            .await;
        let profile = server
            .mock("GET", "/users")
            .match_header("authorization", "Bearer restored-access")
            .with_body(r#"{"data":[{"user_id":42,"name":"River"}]}"#)
            .create_async()
            .await;
        assert_eq!(
            accounts.viewer_token("42").await.unwrap(),
            "restored-access"
        );
        refresh.assert_async().await;
        profile.assert_async().await;
        // A read or refresh does not rewrite previous installations' credentials.
        assert_eq!(
            grants.config().unwrap().unwrap().secret.as_deref(),
            Some("synthetic+secret")
        );
        assert_eq!(
            grants.grant("test-app", "42").unwrap().unwrap().refresh,
            "previous-build-grant"
        );
    } else {
        assert!(status.selected.is_none() && status.saved.is_empty());
    }
    assert!(
        !serde_json::to_string(&status)
            .unwrap()
            .contains("synthetic+secret")
    );
    assert_eq!(accounts.has_personal_app().unwrap(), !publisher);
    app.assert_async().await;

    let authorization = Arc::new(OnceLock::new());
    let requested = authorization.clone();
    let response = serde_json::json!({
        "access_token": "first-access",
        "refresh_token": "first-refresh",
        "expires_in": 86400,
        "scope": "chat:write user:read"
    });
    let expected_secret = (!publisher).then_some("synthetic+secret");
    let exchange = server
        .mock("POST", token_path)
        .match_header("authorization", Matcher::Missing)
        .match_body(Matcher::UrlEncoded("code".into(), "test-code".into()))
        .match_request(move |request| {
            let form = token_form(request);
            let Some(verifier) = form.get("code_verifier") else {
                return false;
            };
            let Some((challenge, redirect)) = requested.get() else {
                return false;
            };
            form.get("client_id").is_some_and(|id| id == "test-app")
                && form
                    .get("grant_type")
                    .is_some_and(|kind| kind == "authorization_code")
                && form.get("client_secret").map(String::as_str) == expected_secret
                && form.get("redirect_uri") == Some(redirect)
                && &URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())) == challenge
        })
        .with_body(response.to_string())
        .create_async()
        .await;
    let profile = r#"{"data":[{"user_id":42,"name":"River","profile_picture":"https://files.kick.com/river.png"}]}"#;
    let identity = server
        .mock("GET", "/users")
        .match_header("authorization", "Bearer first-access")
        .with_body(profile)
        .create_async()
        .await;
    let (link, browser) = oneshot::channel();
    let consent = accounts.authorize(|url| {
        link.send(url.clone()).unwrap();
        Ok(())
    });
    let finish = async {
        let url = browser.await.unwrap();
        assert_eq!(url.path(), "/authorize");
        let params: std::collections::HashMap<_, _> = url.query_pairs().collect();
        assert_eq!(params["response_type"], "code");
        assert!(!params["state"].is_empty());
        assert_eq!(params["client_id"], "test-app");
        assert_eq!(params["code_challenge_method"], "S256");
        assert_eq!(params["scope"], "user:read chat:write");
        assert!(!params.contains_key("client_secret") && !params.contains_key("code_verifier"));
        let callback = Url::parse(&params["redirect_uri"]).unwrap();
        assert_eq!(callback.path(), "/kick/callback");
        assert_eq!(callback.host_str(), Some("localhost"));
        authorization
            .set((
                params["code_challenge"].to_string(),
                params["redirect_uri"].to_string(),
            ))
            .unwrap();
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let wrong = client
            .get(callback.clone())
            .query(&[("code", "unused"), ("state", "old-attempt")])
            .send()
            .await
            .unwrap();
        assert_eq!(wrong.status().as_u16(), 400);
        assert!(accounts.begin_change().is_err());
        let accepted = client
            .get(callback)
            .query(&[("code", "test-code"), ("state", params["state"].as_ref())])
            .send()
            .await
            .unwrap();
        assert!(accepted.status().is_success());
    };
    let (status, ()) = tokio::join!(consent, finish);
    let viewer = status.unwrap().selected.unwrap();
    assert_eq!(viewer.id, "42");
    assert_eq!(viewer.login, "River");
    assert_eq!(
        viewer.avatar_url.as_deref(),
        Some("https://files.kick.com/river.png")
    );
    exchange.assert_async().await;
    identity.assert_async().await;
    assert_eq!(accounts.viewer_token("42").await.unwrap(), "first-access");
    assert!(accounts.viewer_token("84").await.is_err());

    let restored = open(&server.url());
    assert_eq!(
        restored.selected_viewer_id().unwrap().as_deref(),
        Some("42")
    );
    let refresh = server
        .mock("POST", token_path)
        .match_header("authorization", Matcher::Missing)
        .match_body(Matcher::AllOf(vec![
            Matcher::UrlEncoded("grant_type".into(), "refresh_token".into()),
            Matcher::UrlEncoded("refresh_token".into(), "first-refresh".into()),
        ]))
        .match_request(move |request| {
            let form = token_form(request);
            form.get("client_id").is_some_and(|id| id == "test-app")
                && form.get("client_secret").map(String::as_str) == expected_secret
                && !form.contains_key("code_verifier")
        })
        .with_body(
            r#"{"access_token":"next-access","refresh_token":"next-refresh","expires_in":3600}"#,
        )
        .create_async()
        .await;
    let _identity = server
        .mock("GET", "/users")
        .match_header("authorization", "Bearer next-access")
        .with_body(profile)
        .create_async()
        .await;
    assert_eq!(restored.viewer_token("42").await.unwrap(), "next-access");
    restored.invalidate_viewer_token("42", "first-access").await;
    assert_eq!(restored.viewer_token("42").await.unwrap(), "next-access");
    refresh.assert_async().await;
    assert_eq!(
        grants.grant("test-app", "42").unwrap().unwrap().refresh,
        "next-refresh"
    );
    restored.invalidate_viewer_token("42", "next-access").await;
    let rotated_again = server
        .mock("POST", token_path)
        .match_body(Matcher::UrlEncoded(
            "refresh_token".into(),
            "next-refresh".into(),
        ))
        .with_body(r#"{"access_token":"pending","refresh_token":"recoverable","expires_in":3600}"#)
        .create_async()
        .await;
    let _unavailable = server
        .mock("GET", "/users")
        .match_header("authorization", "Bearer pending")
        .with_status(503)
        .create_async()
        .await;
    assert!(restored.viewer_token("42").await.is_err());
    rotated_again.assert_async().await;
    assert_eq!(
        grants.grant("test-app", "42").unwrap().unwrap().refresh,
        "recoverable"
    );
    let wrong_viewer = server
        .mock("POST", token_path)
        .match_body(Matcher::UrlEncoded(
            "refresh_token".into(),
            "recoverable".into(),
        ))
        .with_body(r#"{"access_token":"other-viewer","expires_in":3600}"#)
        .create_async()
        .await;
    let _wrong_identity = server
        .mock("GET", "/users")
        .match_header("authorization", "Bearer other-viewer")
        .with_body(r#"{"data":[{"user_id":84,"name":"Sky"}]}"#)
        .create_async()
        .await;
    assert!(
        restored
            .viewer_token("42")
            .await
            .unwrap_err()
            .contains("different viewer")
    );
    wrong_viewer.assert_async().await;
    if publisher {
        assert!(legacy.0.grant("test-app", "42").unwrap().is_none());
        assert!(legacy.0.config().unwrap().is_none());
        let other = KickAccounts::with_registration(
            dir.path().into(),
            Some("another-publisher-id"),
            KickAuth::for_test(&server.url()),
        );
        let other_status = other.status().await.unwrap();
        assert!(other_status.saved.is_empty());
        assert!(other.viewer_token("42").await.is_err());
    } else {
        let upgrade = KickAccounts::with_registration(
            dir.path().into(),
            Some("test-app"),
            KickAuth::for_test(&server.url()),
        );
        let status = upgrade.status().await.unwrap();
        assert!(!status.public_client);
        assert_eq!(status.selected.unwrap().id, "42");
    }
    assert!(
        restored
            .change_selection(None, Some("84"), None)
            .await
            .is_err()
    );
    let signed_out = restored
        .change_selection(None, Some("42"), None)
        .await
        .unwrap();
    assert!(signed_out.selected.is_none() && signed_out.saved.len() == 1);
    assert_eq!(
        signed_out.saved[0].avatar_url.as_deref(),
        Some("https://files.kick.com/river.png")
    );
    assert!(restored.viewer_token("42").await.is_err());
    grants
        .save_grant(
            "test-app",
            "84",
            &Grant {
                login: "Sky".into(),
                avatar_url: None,
                refresh: "second-viewer-refresh".into(),
            },
        )
        .unwrap();
    let switched = restored
        .change_selection(Some("84"), None, None)
        .await
        .unwrap();
    assert_eq!(switched.selected.unwrap().id, "84");
    assert!(restored.viewer_token("42").await.is_err());
    let removed = restored
        .change_selection(None, Some("84"), Some("42"))
        .await
        .unwrap();
    assert_eq!(removed.selected.unwrap().id, "84");
    assert_eq!(removed.saved.len(), 1);
    let forgotten = restored
        .change_selection(None, Some("84"), Some("84"))
        .await
        .unwrap();
    assert!(forgotten.saved.is_empty() && forgotten.selected.is_none());
}
