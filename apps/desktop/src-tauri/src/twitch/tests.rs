use std::collections::HashMap;

use mockito::{Matcher, Server};

use super::{Session, Twitch};

// RFC 7636, Appendix B.
const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";

#[test]
fn opens_twitch_with_the_chat_permissions_and_a_proof_key() {
    let twitch = Twitch::new("twigchat-test".into()).unwrap();
    let url = twitch.authorization_url("attempt-state", VERIFIER);

    assert_eq!(url.scheme(), "https");
    assert_eq!(url.host_str(), Some("id.twitch.tv"));
    assert_eq!(url.path(), "/oauth2/authorize");
    let query: HashMap<_, _> = url.query_pairs().collect();
    assert_eq!(query["client_id"], "twigchat-test");
    assert_eq!(query["response_type"], "code");
    assert_eq!(query["redirect_uri"], "http://localhost:3000/");
    assert_eq!(
        query["scope"],
        "user:read:chat user:write:chat user:read:emotes user:manage:whispers user:manage:chat_color"
    );
    assert_eq!(query["state"], "attempt-state");
    assert_eq!(query["code_challenge_method"], "S256");
    assert_eq!(
        query["code_challenge"],
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
    assert!(!url.as_str().contains(VERIFIER));
}

const TOKEN_RESPONSE: &str = r#"{
    "access_token":"test-access","refresh_token":"test-refresh","expires_in":14124,
    "scope":["user:read:chat","user:write:chat"],"token_type":"bearer"
}"#;
const VIEWER_RESPONSE: &str = r#"{
    "client_id":"twigchat-test","login":"river","user_id":"42",
    "scopes":["user:read:chat","user:write:chat"],"expires_in":14123
}"#;

fn test_client(server: &Server) -> Twitch {
    let base = format!("{}/oauth2/", server.url()).parse().unwrap();
    Twitch::for_test_server("twigchat-test".into(), base)
}

#[tokio::test]
async fn phone_approval_polls_twitch_then_validates_the_viewer() {
    let mut server = Server::new_async().await;
    let twitch = test_client(&server);
    let activate = "https://www.twitch.tv/activate?public=true&device-code=ABCDEFGH";
    let start = server
        .mock("POST", "/oauth2/device")
        .match_body(Matcher::UrlEncoded(
            "scopes".into(),
            super::requested_scopes(),
        ))
        .with_body(
            serde_json::json!({"verification_uri":activate,"device_code":"desktop-only",
            "user_code":"ABCDEFGH","interval":1,"expires_in":30})
            .to_string(),
        )
        .create_async()
        .await;
    let pending = server
        .mock("POST", "/oauth2/token")
        .match_body(Matcher::UrlEncoded(
            "device_code".into(),
            "desktop-only".into(),
        ))
        .with_status(400)
        .with_body(r#"{"message":"authorization_pending"}"#)
        .create_async()
        .await;
    let approved = server
        .mock("POST", "/oauth2/token")
        .match_body(Matcher::UrlEncoded(
            "grant_type".into(),
            "urn:ietf:params:oauth:grant-type:device_code".into(),
        ))
        .with_body(TOKEN_RESPONSE)
        .create_async()
        .await;
    let validate = server
        .mock("GET", "/oauth2/validate")
        .with_body(VIEWER_RESPONSE)
        .create_async()
        .await;
    let session = twitch
        .device_sign_in(|prompt| {
            assert_eq!(prompt.user_code, "ABCDEFGH");
            assert_eq!(prompt.verification_uri, activate);
            assert!(
                !serde_json::to_string(&prompt)
                    .unwrap()
                    .contains("desktop-only")
            );
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(session.viewer.id, "42");
    for request in [start, pending, approved, validate] {
        request.assert_async().await;
    }
}

#[tokio::test]
async fn exchanges_the_code_then_returns_the_validated_viewer() {
    let mut server = Server::new_async().await;
    let twitch = test_client(&server);
    let exchange = server
        .mock("POST", "/oauth2/token")
        .match_header("content-type", "application/x-www-form-urlencoded")
        .match_body(Matcher::AllOf(vec![
            Matcher::UrlEncoded("client_id".into(), "twigchat-test".into()),
            Matcher::UrlEncoded("code".into(), "callback+code".into()),
            Matcher::UrlEncoded("code_verifier".into(), VERIFIER.into()),
            Matcher::UrlEncoded("grant_type".into(), "authorization_code".into()),
            Matcher::UrlEncoded("redirect_uri".into(), "http://localhost:3000/".into()),
        ]))
        .with_body(TOKEN_RESPONSE)
        .create_async()
        .await;
    let validate = server
        .mock("GET", "/oauth2/validate")
        .match_header("authorization", "Bearer test-access")
        .with_body(VIEWER_RESPONSE)
        .create_async()
        .await;

    let session = twitch.exchange("callback+code", VERIFIER).await.unwrap();
    assert_eq!(session.viewer.id, "42");
    assert_eq!(session.viewer.login, "river");
    exchange.assert_async().await;
    validate.assert_async().await;
}

async fn replay_validation(status: usize, body: &str) -> Result<Session, String> {
    let mut server = Server::new_async().await;
    let twitch = test_client(&server);
    let _exchange = server
        .mock("POST", "/oauth2/token")
        .with_body(TOKEN_RESPONSE)
        .create_async()
        .await;
    let _validate = server
        .mock("GET", "/oauth2/validate")
        .with_status(status)
        .with_body(body)
        .create_async()
        .await;
    twitch.exchange("test-code", VERIFIER).await
}

#[tokio::test]
async fn personal_emotes_follow_the_validated_grant_while_chat_only_sign_ins_stay_valid() {
    let old = replay_validation(200, VIEWER_RESPONSE).await.unwrap();
    assert!(!old.viewer.can_read_emotes);
    assert!(!old.viewer.can_whisper);
    let mut validated: serde_json::Value = serde_json::from_str(VIEWER_RESPONSE).unwrap();
    validated["scopes"]
        .as_array_mut()
        .unwrap()
        .push("user:read:emotes".into());
    let new = replay_validation(200, &validated.to_string())
        .await
        .unwrap();
    assert!(new.viewer.can_read_emotes);
    assert!(!new.viewer.can_whisper);
    validated["scopes"]
        .as_array_mut()
        .unwrap()
        .push("user:manage:whispers".into());
    assert!(
        replay_validation(200, &validated.to_string())
            .await
            .unwrap()
            .viewer
            .can_whisper
    );
}

#[tokio::test]
async fn identifies_a_client_secret_requirement_without_exposing_twitch_error_bodies() {
    for (message, expects_registration_hint) in [
        ("missing client secret", true),
        ("client_secret is required", true),
        ("invalid authorization code: private-code", false),
    ] {
        let mut server = Server::new_async().await;
        let _exchange = server
            .mock("POST", "/oauth2/token")
            .with_status(400)
            .with_body(serde_json::json!({ "status": 400, "message": message }).to_string())
            .create_async()
            .await;
        let error = test_client(&server)
            .exchange("private-code", VERIFIER)
            .await
            .err()
            .expect("a rejected exchange must not create a session");

        assert_eq!(error.contains("Public"), expects_registration_hint);
        assert!(!error.contains(message));
    }
}

#[tokio::test]
async fn accepts_only_a_viewer_for_this_client_with_both_chat_permissions() {
    for (field, replacement) in [
        ("client_id", serde_json::json!("another-client")),
        ("user_id", serde_json::json!("")),
        ("login", serde_json::json!("")),
        ("scopes", serde_json::json!(["user:read:chat"])),
        ("scopes", serde_json::json!(["user:write:chat"])),
    ] {
        let mut response: serde_json::Value = serde_json::from_str(VIEWER_RESPONSE).unwrap();
        response[field] = replacement;
        assert!(
            replay_validation(200, &response.to_string()).await.is_err(),
            "{field}"
        );
    }
}

#[tokio::test]
async fn failed_validation_returns_a_retryable_message_without_the_response_body() {
    let error = replay_validation(401, r#"{"message":"untrusted-private-detail"}"#)
        .await
        .err()
        .expect("a rejected token cannot establish a session");
    assert!(error.contains("try again"));
    assert!(!error.contains("untrusted-private-detail"));
}

#[tokio::test]
async fn a_refresh_uses_the_public_client_and_rotates_both_credentials() {
    use super::Tokens;

    let mut server = Server::new_async().await;
    let refresh = server
        .mock("POST", "/oauth2/token")
        .match_body(Matcher::AllOf(vec![
            Matcher::UrlEncoded("client_id".into(), "twigchat-test".into()),
            Matcher::UrlEncoded("grant_type".into(), "refresh_token".into()),
            Matcher::UrlEncoded("refresh_token".into(), "refresh+/%=".into()),
        ]))
        .with_body(TOKEN_RESPONSE)
        .create_async()
        .await;
    let old = Tokens {
        access_token: "expired".into(),
        refresh_token: "refresh+/%=".into(),
    };

    let replacement = test_client(&server).refresh(&old).await.unwrap();
    assert!(replacement.access_token == "test-access");
    assert!(replacement.refresh_token == "test-refresh");
    refresh.assert_async().await;
}
