use reqwest::{Method, StatusCode};
use serde::Deserialize;
use std::sync::Arc;
use tauri::State;
use unicode_segmentation::UnicodeSegmentation;

use super::{
    KickChannels,
    directory::{Api, RequestError, read_data},
};
use crate::{
    chat::{SendOutcome, statistics::record_confirmed_send},
    kick::KickAccounts,
    workspace::Workspace,
};

#[derive(Deserialize)]
struct Receipt {
    message_id: Option<String>,
    is_sent: bool,
}

fn validate_text(text: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err("Enter a message.".into());
    }
    if text.trim_start().starts_with('/') {
        return Err("Kick commands are unavailable in this composer.".into());
    }
    if text.len() > 2048 || text.graphemes(true).count() > 500 {
        return Err("Kick accepts up to 500 characters and 2,048 UTF-8 bytes per message.".into());
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn send_kick_chat_message(
    kick: State<'_, KickChannels>,
    accounts: State<'_, Arc<KickAccounts>>,
    workspace: State<'_, Arc<Workspace>>,
    selection: String,
    viewer_id: String,
    text: String,
    reply_parent_message_id: Option<String>,
    emote_names: Option<Vec<String>>,
) -> Result<SendOutcome, String> {
    validate_text(&text)?;
    let reader = kick
        .readers
        .lock()
        .expect("Kick readers")
        .get(&selection)
        .cloned()
        .ok_or("This Kick channel is no longer open.")?;
    let _sending = reader
        .sending
        .try_lock()
        .map_err(|_| "A message is already being sent.")?;
    let channel = reader
        .channel
        .get()
        .ok_or("The Kick channel has not been verified yet.")?;
    let broadcaster = channel
        .profile
        .id
        .parse::<u64>()
        .map_err(|_| "Invalid Kick broadcaster ID.")?;
    if reader.viewer_id.as_deref() != Some(viewer_id.as_str()) || *reader.closed.borrow() {
        return Err("The selected Kick viewer or channel changed.".into());
    }
    let token = accounts.viewer_token(&viewer_id).await?;
    let sender = accounts.sender(&viewer_id).await?;
    if *reader.closed.borrow() {
        return Err("This Kick channel is no longer open.".into());
    }
    let mut body =
        serde_json::json!({"type":"user","broadcaster_user_id":broadcaster,"content":text});
    if let Some(parent) = reply_parent_message_id {
        body["reply_to_message_id"] = parent.into()
    }
    let result = post(&kick.api, &token, &body).await;
    let message_id = match result {
        Ok(id) => id,
        Err((unauthorized, outcome)) => {
            if unauthorized {
                accounts.invalidate_viewer_token(&viewer_id, &token).await;
            }
            return Ok(outcome);
        }
    };
    let emote_usage =
        record_confirmed_send(workspace.inner().clone(), emote_names.unwrap_or_default()).await;
    if *reader.closed.borrow() {
        return Ok(SendOutcome::DeliveredAfterClose {
            id: message_id,
            emote_usage,
        });
    }
    Ok(SendOutcome::Accepted {
        id: message_id,
        sender_id: viewer_id,
        sender_name: sender.login,
        action: false,
        text,
        emote_usage,
    })
}

async fn post(
    api: &Api,
    token: &str,
    body: &serde_json::Value,
) -> Result<String, (bool, SendOutcome)> {
    // A lost response can follow a successful send. Never replay this POST automatically.
    let response = api
        .execute(api.request(Method::POST, "chat").json(body), token)
        .await
        .map_err(|error| {
            let outcome = match error {
                RequestError::Limited => SendOutcome::Rejected {
                    reason: error.into(),
                },
                RequestError::Unreachable => SendOutcome::Unknown,
            };
            (false, outcome)
        })?;
    let status = response.status();
    if status.is_client_error() {
        let outcome = match status {
            StatusCode::UNAUTHORIZED => SendOutcome::Rejected {
                reason: "Kick rejected this sign-in. Check your Kick account.".into(),
            },
            StatusCode::FORBIDDEN => SendOutcome::PermissionDenied {
                reason: "Kick denied permission to send in this channel.".into(),
            },
            StatusCode::TOO_MANY_REQUESTS => SendOutcome::Rejected {
                reason: "Kick's chat rate limit is active. Try again shortly.".into(),
            },
            _ => SendOutcome::Dropped,
        };
        return Err((status == StatusCode::UNAUTHORIZED, outcome));
    }
    let sent: Receipt = read_data(response)
        .await
        .map_err(|_| (false, SendOutcome::Unknown))?;
    if !sent.is_sent {
        return Err((false, SendOutcome::Dropped));
    }
    sent.message_id
        .filter(|id| !id.is_empty())
        .ok_or((false, SendOutcome::Unknown))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn permission_denials_end_a_hold_and_generic_http_rejections_are_silent() {
        let mut server = mockito::Server::new_async().await;
        let api = Api::new(format!("{}/", server.url()).parse().unwrap()).unwrap();
        for (status, expected) in [
            (
                403,
                serde_json::json!({"kind":"permission-denied","reason":"Kick denied permission to send in this channel."}),
            ),
            (400, serde_json::json!({"kind":"dropped"})),
            (404, serde_json::json!({"kind":"dropped"})),
            (422, serde_json::json!({"kind":"dropped"})),
            (
                401,
                serde_json::json!({"kind":"rejected","reason":"Kick rejected this sign-in. Check your Kick account."}),
            ),
            (
                429,
                serde_json::json!({"kind":"rejected","reason":"Kick's chat rate limit is active. Try again shortly."}),
            ),
        ] {
            let request = server
                .mock("POST", "/chat")
                .with_status(status)
                .expect(1)
                .create_async()
                .await;
            let (unauthorized, outcome) = post(
                &api,
                "viewer-token",
                &serde_json::json!({"content":"hello"}),
            )
            .await
            .err()
            .expect("send denied");
            assert_eq!(unauthorized, status == 401);
            assert_eq!(serde_json::to_value(outcome).unwrap(), expected);
            request.assert_async().await;
            request.remove_async().await;
        }
    }

    #[tokio::test]
    async fn an_explicitly_unsent_receipt_is_a_silent_drop() {
        let mut server = mockito::Server::new_async().await;
        let api = Api::new(format!("{}/", server.url()).parse().unwrap()).unwrap();
        let request = server
            .mock("POST", "/chat")
            .with_body(r#"{"data":{"is_sent":false,"message_id":null}}"#)
            .expect(1)
            .create_async()
            .await;
        let result = post(
            &api,
            "viewer-token",
            &serde_json::json!({"content":"hello"}),
        )
        .await;
        let (unauthorized, outcome) = result.err().expect("Kick explicitly did not send");
        assert!(!unauthorized);
        assert_eq!(
            serde_json::to_value(outcome).unwrap(),
            serde_json::json!({"kind":"dropped"}),
        );
        request.assert_async().await;
    }

    #[test]
    fn text_limits_count_graphemes_and_bytes_before_submitting() {
        assert!(validate_text(&"e\u{301}".repeat(500)).is_ok());
        assert!(validate_text(&"e\u{301}".repeat(501)).is_err());
        assert!(validate_text(&"😀".repeat(500)).is_ok());
        assert!(validate_text(&"👩‍🔬".repeat(200)).is_err());
        assert!(validate_text("/w pond hi").is_err());
    }
}
