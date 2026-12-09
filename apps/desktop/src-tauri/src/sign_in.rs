use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::{State, ipc::Channel};
use tokio::sync::oneshot;
use url::Url;

use crate::callback::Callback;
use crate::remembered::{AccountStatus, AccountUpdate, RememberedAccount};
use crate::shell::stream_link_pane::StreamLinkPane;
use crate::twitch::{Session, Twitch, Viewer, random_secret};

const CONSENT_TIMEOUT: Duration = Duration::from_secs(180);

pub(crate) struct Accounts {
    pub(crate) remembered: Arc<RememberedAccount>,
    consent: tokio::sync::Mutex<()>,
    cancellation: Mutex<Option<oneshot::Sender<()>>>,
}

impl Accounts {
    pub(crate) fn new(remembered: RememberedAccount) -> Self {
        Self {
            remembered: Arc::new(remembered),
            consent: tokio::sync::Mutex::new(()),
            cancellation: Mutex::new(None),
        }
    }

    fn cancel(&self) {
        if let Some(cancel) = self.cancellation.lock().expect("consent lock").take() {
            let _ = cancel.send(());
        }
    }

    async fn authorize(
        &self,
        timeout: Duration,
        authenticate: impl Future<Output = Result<Session, String>>,
    ) -> Result<Viewer, String> {
        let _attempt = self
            .consent
            .try_lock()
            .map_err(|_| "Sign-in is already in progress.")?;
        let previous = match self.remembered.status() {
            AccountStatus::SignedIn { viewer } => Some(viewer.id),
            AccountStatus::SignedOut | AccountStatus::ReauthorizationRequired => None,
            _ => {
                return Err(
                    "Twigchat is checking the saved account. Please try again shortly.".into(),
                );
            }
        };

        let (cancel, cancelled) = oneshot::channel();
        *self.cancellation.lock().expect("consent lock") = Some(cancel);
        let grant = tokio::select! {
            biased;
            _ = cancelled => Err("Sign-in cancelled.".into()),
            _ = tokio::time::sleep(timeout) => Err("Sign-in timed out. Please try again.".into()),
            result = authenticate => result,
        };
        self.cancellation.lock().expect("consent lock").take();
        self.remembered
            .remember_after_consent(grant?, previous.as_deref())
            .await
    }

    async fn authorize_with(
        &self,
        deliver_link: impl FnOnce(&Url) -> Result<(), String>,
    ) -> Result<Viewer, String> {
        self.authorize(CONSENT_TIMEOUT, async {
            let callback = Callback::bind().await?;
            complete_sign_in(&self.remembered.twitch, callback, deliver_link).await
        })
        .await
    }
}

async fn complete_sign_in(
    twitch: &Twitch,
    callback: Callback,
    deliver_link: impl FnOnce(&Url) -> Result<(), String>,
) -> Result<Session, String> {
    let state = random_secret();
    let verifier = random_secret();
    deliver_link(&twitch.authorization_url(&state, &verifier))?;
    let code = callback.code(&state).await?;
    drop(callback);
    twitch.exchange(&code, &verifier).await
}

#[tauri::command]
pub(crate) async fn twitch_device_sign_in(
    accounts: State<'_, Arc<Accounts>>,
    on_device_ready: Channel<crate::twitch::DevicePrompt>,
) -> Result<AccountUpdate, String> {
    accounts
        .authorize(
            Duration::from_secs(1860),
            accounts.remembered.twitch.device_sign_in(|prompt| {
                on_device_ready
                    .send(prompt)
                    .map_err(|_| "Couldn't show the Twitch QR code.".into())
            }),
        )
        .await?;
    Ok(accounts.remembered.current_update())
}

#[tauri::command]
pub(crate) async fn copy_sign_in_link(
    accounts: State<'_, Arc<Accounts>>,
    on_link_copied: Channel<()>,
) -> Result<AccountUpdate, String> {
    accounts
        .authorize_with(|url| {
            arboard::Clipboard::new()
                .and_then(|mut clipboard| clipboard.set_text(url.as_str()))
                .map_err(|_| "Couldn't copy the sign-in link. Please try again.")?;
            on_link_copied
                .send(())
                .map_err(|_| "Couldn't update the sign-in window. Please try again.".into())
        })
        .await?;
    Ok(accounts.remembered.current_update())
}

#[tauri::command]
pub(crate) fn cancel_sign_in(accounts: State<'_, Arc<Accounts>>) {
    accounts.cancel();
}

#[tauri::command]
pub(crate) async fn list_saved_accounts(
    accounts: State<'_, Arc<Accounts>>,
) -> Result<Vec<crate::credentials::SavedViewer>, String> {
    accounts.remembered.saved_accounts()
}

#[tauri::command]
pub(crate) async fn select_saved_account(
    accounts: State<'_, Arc<Accounts>>,
    viewer_id: Option<String>,
    expected_viewer_id: Option<String>,
) -> Result<AccountUpdate, String> {
    let _attempt = accounts
        .consent
        .try_lock()
        .map_err(|_| "Finish or cancel the current sign-in first.")?;
    accounts
        .remembered
        .select_saved(viewer_id.as_deref(), expected_viewer_id.as_deref())
        .await?;
    Ok(accounts.remembered.current_update())
}

#[tauri::command]
pub(crate) async fn remove_inactive_account<R: tauri::Runtime>(
    window: tauri::Window<R>,
    pane: State<'_, StreamLinkPane>,
    accounts: State<'_, Arc<Accounts>>,
    viewer_id: String,
) -> Result<(), String> {
    let _attempt = accounts
        .consent
        .try_lock()
        .map_err(|_| "Finish or cancel the current sign-in first.")?;
    accounts
        .remembered
        .remove_saved(&viewer_id, false, pane.clear_profile(&window, &viewer_id))
        .await
}

#[tauri::command]
pub(crate) async fn remove_account<R: tauri::Runtime>(
    window: tauri::Window<R>,
    pane: State<'_, StreamLinkPane>,
    accounts: State<'_, Arc<Accounts>>,
    viewer_id: String,
) -> Result<AccountUpdate, String> {
    accounts.cancel();
    let _attempt = accounts.consent.lock().await;
    accounts
        .remembered
        .remove_saved(&viewer_id, true, pane.clear_profile(&window, &viewer_id))
        .await?;
    Ok(accounts.remembered.current_update())
}

#[tauri::command]
pub(crate) fn observe_account(
    accounts: State<'_, Arc<Accounts>>,
    on_change: Channel<AccountUpdate>,
) -> Result<(), String> {
    let remembered = Arc::clone(&accounts.remembered);
    let mut updates = remembered.observe();
    on_change
        .send(remembered.snapshot(updates.borrow_and_update()))
        .map_err(|_| "Couldn't show the current account.")?;
    tauri::async_runtime::spawn(async move {
        while updates.changed().await.is_ok() {
            if on_change
                .send(remembered.snapshot(updates.borrow_and_update()))
                .is_err()
            {
                break;
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::pending;

    async fn test_accounts() -> Accounts {
        let accounts = Accounts::new(RememberedAccount::new(
            Twitch::new("test-client".into()).unwrap(),
            Arc::new(crate::remembered::tests::TestVault::default()),
        ));
        accounts.remembered.check_due().await;
        accounts
    }

    #[tokio::test]
    async fn clipboard_failure_ends_the_attempt_and_releases_the_callback() {
        let twitch = Twitch::new("test-client".into()).unwrap();
        let (callback, address) = Callback::for_test().await;
        let accounts = test_accounts().await;
        let result = accounts
            .authorize(
                CONSENT_TIMEOUT,
                complete_sign_in(&twitch, callback, |url| {
                    assert_eq!(url.host_str(), Some("id.twitch.tv"));
                    assert!(
                        url.query_pairs()
                            .any(|(key, value)| key == "force_verify" && value == "true")
                    );
                    Err("Clipboard busy".into())
                }),
            )
            .await;
        assert_eq!(result.err().as_deref(), Some("Clipboard busy"));
        assert_eq!(accounts.remembered.status(), AccountStatus::SignedOut);
        let _listener = tokio::net::TcpListener::bind(address).await.unwrap();
    }

    #[tokio::test]
    async fn a_browser_grant_becomes_the_viewer_replayed_by_the_ui() {
        let mut twitch_host = mockito::Server::new_async().await;
        let _exchange = twitch_host
            .mock("POST", "/token")
            .with_body(r#"{"access_token":"recorded-access","refresh_token":"recorded-refresh"}"#)
            .create_async()
            .await;
        let _validation = twitch_host.mock("GET", "/validate")
            .match_header("authorization", "Bearer recorded-access")
            .with_body(r#"{"client_id":"test-client","user_id":"42","login":"riverfern","scopes":["user:read:chat","user:write:chat"]}"#)
            .create_async().await;
        let twitch =
            Twitch::for_test_server("test-client".into(), twitch_host.url().parse().unwrap());
        let (callback, address) = Callback::for_test().await;
        let (open, opened) = oneshot::channel();
        let accounts = test_accounts().await;
        let sign_in = accounts.authorize(
            CONSENT_TIMEOUT,
            complete_sign_in(&twitch, callback, |url| {
                open.send(url.clone()).unwrap();
                Ok(())
            }),
        );
        let browser = async {
            let url = opened.await.unwrap();
            let (_, state) = url.query_pairs().find(|(key, _)| key == "state").unwrap();
            let client = reqwest::Client::builder().no_proxy().build().unwrap();
            let reply = client
                .get(format!("http://{address}/"))
                .header("Host", format!("localhost:{}", address.port()))
                .query(&[("code", "recorded-code"), ("state", state.as_ref())])
                .send()
                .await
                .unwrap();
            assert!(reply.status().is_success());
        };
        let (result, ()) = tokio::join!(sign_in, browser);
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/sign-in.json")).unwrap();
        assert_eq!(
            serde_json::to_value(result.unwrap()).unwrap(),
            fixture["viewer"]
        );
        assert_eq!(
            serde_json::to_value(accounts.remembered.status()).unwrap(),
            serde_json::json!({ "kind": "signed-in", "viewer": fixture["viewer"] })
        );
    }

    #[tokio::test(start_paused = true)]
    async fn unanswered_consent_times_out_and_allows_another_sign_in() {
        let accounts = test_accounts().await;
        let result = accounts.authorize(CONSENT_TIMEOUT, pending()).await;
        assert_eq!(
            result.err().as_deref(),
            Some("Sign-in timed out. Please try again.")
        );
        let retry = accounts
            .authorize(CONSENT_TIMEOUT, async { Err("Consent was denied.".into()) })
            .await;
        assert_eq!(retry.err().as_deref(), Some("Consent was denied."));
    }

    #[tokio::test]
    async fn cancelling_a_pending_sign_in_releases_the_attempt_for_retry() {
        let accounts = test_accounts().await;
        let attempt = accounts.authorize(CONSENT_TIMEOUT, pending());
        tokio::pin!(attempt);
        tokio::select! {
            biased;
            _ = &mut attempt => panic!("still waiting for consent"),
            _ = tokio::task::yield_now() => {}
        }
        let duplicate = accounts.authorize(CONSENT_TIMEOUT, pending()).await;
        assert_eq!(
            duplicate.err().as_deref(),
            Some("Sign-in is already in progress.")
        );
        accounts.cancel();
        assert_eq!(attempt.await.err().as_deref(), Some("Sign-in cancelled."));
        assert_eq!(accounts.remembered.status(), AccountStatus::SignedOut);

        let retry = accounts
            .authorize(CONSENT_TIMEOUT, async { Err("Consent was denied.".into()) })
            .await;
        assert_eq!(retry.err().as_deref(), Some("Consent was denied."));
    }
}
