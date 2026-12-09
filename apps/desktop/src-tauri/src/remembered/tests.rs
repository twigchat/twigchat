mod revocation;

use super::*;
use crate::credentials::SavedViewer;
use crate::twitch::Tokens;
use std::collections::BTreeMap;
use std::sync::Mutex as StdMutex;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Default)]
pub(crate) struct TestVault {
    saved: StdMutex<Option<Session>>,
    inactive: StdMutex<BTreeMap<String, Session>>,
    fail_writes: AtomicBool,
    lock_file: Option<tempfile::NamedTempFile>,
}

impl CredentialStore for TestVault {
    fn try_lock(&self) -> Result<Option<File>, String> {
        let Some(lock_file) = &self.lock_file else {
            return Ok(None);
        };
        let handle = lock_file.reopen().unwrap();
        handle
            .try_lock()
            .map_err(|_| "The credential vault is busy.".to_string())?;
        Ok(Some(handle))
    }

    fn load(&self) -> Result<Option<Session>, String> {
        Ok(self.saved.lock().unwrap().clone())
    }

    fn save(&self, session: &Session) -> Result<(), String> {
        if self.fail_writes.load(Ordering::Relaxed) {
            return Err("The credential vault is unavailable.".into());
        }
        let mut saved = self.saved.lock().unwrap();
        let mut inactive = self.inactive.lock().unwrap();
        if let Some(previous) = saved.replace(session.clone()) {
            inactive.insert(previous.viewer.id.clone(), previous);
        }
        inactive.remove(&session.viewer.id);
        Ok(())
    }

    fn clear(&self) -> Result<(), String> {
        if self.fail_writes.load(Ordering::Relaxed) {
            return Err("The credential vault is unavailable.".into());
        }
        *self.saved.lock().unwrap() = None;
        Ok(())
    }

    fn list(&self) -> Result<Vec<SavedViewer>, String> {
        let saved = self.saved.lock().unwrap();
        let inactive = self.inactive.lock().unwrap();
        Ok(saved
            .iter()
            .chain(inactive.values())
            .map(|s| SavedViewer {
                id: s.viewer.id.clone(),
                login: s.viewer.login.clone(),
            })
            .collect())
    }

    fn select_saved(&self, id: Option<&str>) -> Result<(), String> {
        let mut saved = self.saved.lock().unwrap();
        let mut inactive = self.inactive.lock().unwrap();
        if saved.as_ref().map(|s| s.viewer.id.as_str()) == id {
            return Ok(());
        }
        let next = id
            .map(|id| inactive.remove(id).ok_or("Unknown viewer"))
            .transpose()?;
        if let Some(previous) = std::mem::replace(&mut *saved, next) {
            inactive.insert(previous.viewer.id.clone(), previous);
        }
        Ok(())
    }

    fn remove_inactive(&self, id: &str) -> Result<(), String> {
        if self
            .saved
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|saved| saved.viewer.id == id)
        {
            return Err("That viewer is active".into());
        }
        self.inactive.lock().unwrap().remove(id);
        Ok(())
    }
}

const VALID_VIEWER: &str = r#"{"client_id":"client","user_id":"42","login":"river","scopes":["user:read:chat","user:write:chat"]}"#;

fn granted_session() -> Session {
    Session {
        viewer: Viewer {
            can_read_emotes: false,
            can_whisper: false,
            id: "42".into(),
            login: "river".into(),
        },
        tokens: Tokens {
            access_token: "first-access".into(),
            refresh_token: "first-refresh".into(),
        },
    }
}

#[tokio::test]
async fn switching_validates_the_selected_grant_and_retires_only_its_previous_chat_session() {
    let mut server = mockito::Server::new_async().await;
    let validation = server
        .mock("GET", "/validate")
        .match_header("authorization", "Bearer first-access")
        .with_body(VALID_VIEWER)
        .expect(2)
        .create_async()
        .await;
    let revoked = server
        .mock("GET", "/validate")
        .match_header("authorization", "Bearer brook-access")
        .with_status(401)
        .create_async()
        .await;
    let expired = server
        .mock("POST", "/token")
        .with_status(400)
        .with_body(r#"{"message":"Invalid refresh token"}"#)
        .create_async()
        .await;
    let vault = Arc::new(TestVault::default());
    let account = launch(&server, &vault);
    account.remember(granted_session()).await.unwrap();
    let river = account.viewer_session("42").unwrap();

    let mut second = granted_session();
    second.viewer.id = "43".into();
    second.viewer.login = "brook".into();
    second.tokens.access_token = "brook-access".into();
    account
        .remember_after_consent(second, Some("42"))
        .await
        .unwrap();
    let brook = account.viewer_session("43").unwrap();
    assert!(river.current().is_none());
    assert_eq!(account.saved_accounts().unwrap().len(), 2);
    account.select_saved(Some("42"), Some("43")).await.unwrap();
    assert!(brook.current().is_none());
    brook.revoke_if_current(&account).await;
    assert!(account.viewer_session("42").is_some());
    assert!(account.access_token("43").await.is_none());

    let reopened = launch(&server, &vault);
    reopened.check_due().await;
    assert!(reopened.viewer_session("42").is_some());
    reopened.select_saved(None, Some("42")).await.unwrap();
    assert_eq!(reopened.status(), AccountStatus::SignedOut);
    assert_eq!(reopened.saved_accounts().unwrap().len(), 2);
    assert!(reopened.select_saved(Some("43"), None).await.is_err());
    assert_eq!(
        reopened.saved_accounts().unwrap(),
        [SavedViewer {
            id: "42".into(),
            login: "river".into()
        }]
    );
    validation.assert_async().await;
    revoked.assert_async().await;
    expired.assert_async().await;
}

fn launch(server: &mockito::Server, vault: &Arc<TestVault>) -> RememberedAccount {
    RememberedAccount::new(
        Twitch::for_test_server("client".into(), server.url().parse().unwrap()),
        vault.clone(),
    )
}

#[tokio::test]
async fn a_failed_sign_in_followed_by_an_empty_vault_restarts_public_readers() {
    let server = mockito::Server::new_async().await;
    let vault = Arc::new(TestVault {
        lock_file: Some(tempfile::NamedTempFile::new().unwrap()),
        ..Default::default()
    });
    let account = launch(&server, &vault);
    account.check_due().await;
    let first = account.generation();
    assert!(account.guest_session(first).is_some());
    let lock = vault.try_lock().unwrap();
    assert!(account.remember(granted_session()).await.is_err());
    drop(lock);
    account.check_due().await;
    assert_eq!(account.status(), AccountStatus::SignedOut);
    assert!(account.guest_session(first).is_none());
    assert!(account.guest_session(account.generation()).is_some());
}

#[tokio::test]
async fn chat_uses_only_the_selected_viewers_verified_access_and_rechecks_a_rejected_grant() {
    let mut server = mockito::Server::new_async().await;
    let validation = server
        .mock("GET", "/validate")
        .match_header("authorization", "Bearer first-access")
        .with_body(VALID_VIEWER)
        .expect(1)
        .create_async()
        .await;
    let account = Arc::new(launch(&server, &Arc::new(TestVault::default())));
    account.remember(granted_session()).await.unwrap();
    let session = account.viewer_session("42").unwrap();
    assert!(account.access_token("someone-else").await.is_none());
    assert_eq!(
        account.access_token("42").await.as_deref(),
        Some("first-access")
    );
    session
        .recheck_rejected_token(&account, "old-access".into())
        .await
        .unwrap();
    session
        .recheck_rejected_token(&account, "first-access".into())
        .await
        .unwrap();
    validation.assert_async().await;
    account.forget("42").await.unwrap();
    assert!(account.access_token("42").await.is_none());
}

async fn advance_clock(duration: Duration) {
    tokio::time::pause();
    tokio::time::advance(duration).await;
    tokio::time::resume();
}

#[tokio::test]
async fn leaving_the_requesting_room_does_not_cancel_refresh_or_lose_its_replacement() {
    let mut server = mockito::Server::new_async().await;
    let _expired = server
        .mock("GET", "/validate")
        .match_header("authorization", "Bearer first-access")
        .with_status(401)
        .create_async()
        .await;
    let refresh_started = Arc::new(Notify::new());
    let started = Arc::clone(&refresh_started);
    let _refresh = server
        .mock("POST", "/token")
        .with_chunked_body(move |out| {
            started.notify_one();
            out.write_all(br#"{"access_token":"replacement","refresh_token":"rotated"}"#)
        })
        .create_async()
        .await;
    let _verified = server
        .mock("GET", "/validate")
        .match_header("authorization", "Bearer replacement")
        .with_body(VALID_VIEWER)
        .create_async()
        .await;
    let vault = Arc::new(TestVault::default());
    let account = Arc::new(launch(&server, &vault));
    account.remember(granted_session()).await.unwrap();

    let session = account.viewer_session("42").unwrap();
    drop(session.recheck_rejected_token(&account, "first-access".into()));
    tokio::time::timeout(Duration::from_secs(5), refresh_started.notified())
        .await
        .expect("refresh request");
    assert!(account.access_token("42").await.as_deref() == Some("replacement"));
    assert!(vault.load().unwrap().unwrap().tokens.refresh_token == "rotated");
}

#[tokio::test]
async fn reopening_validates_and_restores_the_viewer_saved_by_a_previous_launch() {
    let mut server = mockito::Server::new_async().await;
    let validation = server
        .mock("GET", "/validate")
        .match_header("authorization", "Bearer first-access")
        .with_body(VALID_VIEWER)
        .create_async()
        .await;
    let vault = Arc::new(TestVault::default());

    let previous = launch(&server, &vault);
    let mut previously_scoped = granted_session();
    previously_scoped.viewer.can_read_emotes = true;
    previous.remember(previously_scoped).await.unwrap();
    drop(previous);

    let reopened = launch(&server, &vault);
    reopened.check_due().await;
    assert_eq!(
        reopened.status(),
        AccountStatus::SignedIn {
            viewer: granted_session().viewer
        }
    );
    validation.assert_async().await;
}

#[tokio::test]
async fn overlapping_startup_checks_renew_once_and_the_rotated_pair_survives_another_restart() {
    let mut server = mockito::Server::new_async().await;
    let expired = server
        .mock("GET", "/validate")
        .match_header("authorization", "Bearer first-access")
        .with_status(401)
        .expect(1)
        .create_async()
        .await;
    let refresh = server
        .mock("POST", "/token")
        .match_body(mockito::Matcher::UrlEncoded(
            "refresh_token".into(),
            "first-refresh".into(),
        ))
        .with_body(r#"{"access_token":"second-access","refresh_token":"second-refresh"}"#)
        .expect(1)
        .create_async()
        .await;
    let validated = server
        .mock("GET", "/validate")
        .match_header("authorization", "Bearer second-access")
        .with_body(VALID_VIEWER)
        .expect(2)
        .create_async()
        .await;
    let vault = Arc::new(TestVault::default());
    vault.save(&granted_session()).unwrap();

    let restored = launch(&server, &vault);
    tokio::join!(restored.check_due(), restored.check_due());
    assert_eq!(
        restored.status(),
        AccountStatus::SignedIn {
            viewer: granted_session().viewer
        }
    );
    drop(restored);

    let reopened = launch(&server, &vault);
    reopened.check_due().await;
    assert_eq!(
        reopened.status(),
        AccountStatus::SignedIn {
            viewer: granted_session().viewer
        }
    );
    assert_eq!(
        vault.load().unwrap().unwrap().tokens.refresh_token,
        "second-refresh"
    );
    expired.assert_async().await;
    refresh.assert_async().await;
    validated.assert_async().await;
}

#[cfg(windows)]
#[tokio::test]
async fn new_windows_app_sessions_restore_then_forget_the_remembered_viewer() {
    use crate::credentials::{
        WindowsCredentials,
        tests::{TestCredentialCleanup, WINDOWS_TEST_VAULT},
    };

    let _vault = WINDOWS_TEST_VAULT.lock().await;
    let settings = tempfile::tempdir().unwrap();
    let isolated_client = format!("test-{}", crate::twitch::random_secret());
    let open_store = || WindowsCredentials::new(&isolated_client, settings.path().into());
    let _cleanup = TestCredentialCleanup::new(&open_store(), &["42"]);
    let mut server = mockito::Server::new_async().await;
    let validation = server
        .mock("GET", "/validate")
        .match_header("authorization", "Bearer first-access")
        .with_body(VALID_VIEWER.replace("\"client\"", &format!("\"{isolated_client}\"")))
        .expect(1)
        .create_async()
        .await;
    let open = || {
        RememberedAccount::new(
            Twitch::for_test_server(isolated_client.clone(), server.url().parse().unwrap()),
            Arc::new(open_store()),
        )
    };

    open().remember(granted_session()).await.unwrap();
    let reopened = open();
    reopened.check_due().await;
    assert_eq!(
        reopened.status(),
        AccountStatus::SignedIn {
            viewer: granted_session().viewer
        }
    );
    reopened.forget("42").await.unwrap();
    drop(reopened);

    let after_removal = open();
    after_removal.check_due().await;
    assert_eq!(after_removal.status(), AccountStatus::SignedOut);
    validation.assert_async().await;
}

#[tokio::test]
async fn offline_startup_recovers_and_a_later_service_failure_keeps_the_valid_viewer() {
    let mut server = mockito::Server::new_async().await;
    let outage = server
        .mock("GET", "/validate")
        .with_status(503)
        .create_async()
        .await;
    let vault = Arc::new(TestVault::default());
    vault.save(&granted_session()).unwrap();
    let restored = launch(&server, &vault);
    restored.check_due().await;
    assert_eq!(
        restored.status(),
        AccountStatus::Retrying {
            viewer: Some(granted_session().viewer)
        }
    );
    outage.remove_async().await;
    let recovered = server
        .mock("GET", "/validate")
        .with_body(VALID_VIEWER)
        .create_async()
        .await;

    advance_clock(RETRY_AFTER).await;
    restored.check_due().await;
    assert_eq!(
        restored.status(),
        AccountStatus::SignedIn {
            viewer: granted_session().viewer
        }
    );
    recovered.remove_async().await;
    let later_outage = server
        .mock("GET", "/validate")
        .with_status(503)
        .create_async()
        .await;

    advance_clock(VALIDATE_AFTER).await;
    restored.check_due().await;
    assert_eq!(
        restored.status(),
        AccountStatus::SignedIn {
            viewer: granted_session().viewer
        }
    );
    assert!(vault.load().unwrap().is_some());
    later_outage.assert_async().await;
}

#[tokio::test]
async fn hourly_maintenance_detects_revocation_without_an_open_account_screen() {
    let mut server = mockito::Server::new_async().await;
    let invalid = server
        .mock("GET", "/validate")
        .with_status(401)
        .create_async()
        .await;
    let revoked = server
        .mock("POST", "/token")
        .with_status(400)
        .with_body(r#"{"message":"Invalid refresh token"}"#)
        .create_async()
        .await;
    let vault = Arc::new(TestVault::default());
    let account = Arc::new(launch(&server, &vault));
    account.remember(granted_session()).await.unwrap();
    let mut updates = account.observe();
    let owner = account.clone();
    let worker = tokio::spawn(async move { owner.maintain().await });
    tokio::task::yield_now().await;
    advance_clock(VALIDATE_AFTER).await;

    tokio::time::timeout(
        Duration::from_secs(5),
        updates.wait_for(|s| *s == AccountStatus::ReauthorizationRequired),
    )
    .await
    .unwrap()
    .unwrap();
    worker.abort();
    let reopened = launch(&server, &vault);
    reopened.check_due().await;
    assert_eq!(reopened.status(), AccountStatus::SignedOut);
    invalid.assert_async().await;
    revoked.assert_async().await;
}

#[tokio::test]
async fn a_saved_credential_for_the_wrong_viewer_requires_consent() {
    let mut server = mockito::Server::new_async().await;
    let validated = server
        .mock("GET", "/validate")
        .with_body(VALID_VIEWER.replace("\"42\"", "\"999\""))
        .create_async()
        .await;
    let vault = Arc::new(TestVault::default());
    vault.save(&granted_session()).unwrap();
    let reopened = launch(&server, &vault);
    reopened.check_due().await;
    assert_eq!(reopened.status(), AccountStatus::ReauthorizationRequired);
    assert!(vault.load().unwrap().is_none());
    validated.assert_async().await;
}

#[tokio::test]
async fn failed_vault_writes_do_not_claim_an_account_is_remembered_or_removed() {
    let server = mockito::Server::new_async().await;
    let vault = Arc::new(TestVault::default());
    let account = launch(&server, &vault);
    account.check_due().await;
    vault.fail_writes.store(true, Ordering::Relaxed);
    assert!(account.remember(granted_session()).await.is_err());
    assert_eq!(account.status(), AccountStatus::SignedOut);

    vault.fail_writes.store(false, Ordering::Relaxed);
    account.remember(granted_session()).await.unwrap();
    vault.fail_writes.store(true, Ordering::Relaxed);
    assert!(account.forget("42").await.is_err());
    assert_eq!(
        account.status(),
        AccountStatus::SignedIn {
            viewer: granted_session().viewer
        }
    );
}

#[tokio::test]
async fn a_rotated_refresh_token_is_retained_until_the_vault_accepts_it() {
    let mut server = mockito::Server::new_async().await;
    let expired = server
        .mock("GET", "/validate")
        .match_header("authorization", "Bearer first-access")
        .with_status(401)
        .expect(1)
        .create_async()
        .await;
    let refresh = server
        .mock("POST", "/token")
        .with_body(r#"{"access_token":"second-access","refresh_token":"second-refresh"}"#)
        .expect(1)
        .create_async()
        .await;
    let second_access = server
        .mock("GET", "/validate")
        .match_header("authorization", "Bearer second-access")
        .with_body(VALID_VIEWER)
        .create_async()
        .await;
    let vault = Arc::new(TestVault {
        lock_file: Some(tempfile::NamedTempFile::new().unwrap()),
        ..TestVault::default()
    });
    vault.save(&granted_session()).unwrap();
    vault.fail_writes.store(true, Ordering::Relaxed);

    let account = launch(&server, &vault);
    account.check_due().await;
    assert_eq!(
        account.status(),
        AccountStatus::Retrying {
            viewer: Some(granted_session().viewer)
        }
    );
    let competing_window = launch(&server, &vault);
    competing_window.check_due().await;
    assert_eq!(
        competing_window.status(),
        AccountStatus::Retrying { viewer: None }
    );
    vault.fail_writes.store(false, Ordering::Relaxed);
    advance_clock(RETRY_AFTER).await;
    account.check_due().await;

    assert_eq!(
        account.status(),
        AccountStatus::SignedIn {
            viewer: granted_session().viewer
        }
    );
    assert_eq!(
        vault.load().unwrap().unwrap().tokens.refresh_token,
        "second-refresh"
    );
    expired.assert_async().await;
    refresh.assert_async().await;
    second_access.assert_async().await;
    assert!(vault.try_lock().is_ok());
}

#[tokio::test]
async fn removing_a_stale_viewer_preserves_and_restores_the_account_selected_in_another_window() {
    let mut server = mockito::Server::new_async().await;
    let alice = server
        .mock("GET", "/validate")
        .match_header("authorization", "Bearer first-access")
        .with_body(VALID_VIEWER)
        .create_async()
        .await;
    let bob = server
        .mock("GET", "/validate")
        .match_header("authorization", "Bearer bob-access")
        .with_body(VALID_VIEWER.replace("42", "43").replace("river", "brook"))
        .create_async()
        .await;
    let vault = Arc::new(TestVault::default());
    let first = launch(&server, &vault);
    first.remember(granted_session()).await.unwrap();
    let second = launch(&server, &vault);
    second.check_due().await;
    second.forget("42").await.unwrap();
    let replacement = Session {
        viewer: Viewer {
            can_read_emotes: false,
            can_whisper: false,
            id: "43".into(),
            login: "brook".into(),
        },
        tokens: Tokens {
            access_token: "bob-access".into(),
            refresh_token: "bob-refresh".into(),
        },
    };
    second.remember(replacement.clone()).await.unwrap();

    assert!(first.forget("42").await.is_err());
    assert_eq!(vault.load().unwrap().unwrap().viewer, replacement.viewer);
    first.check_due().await;
    assert_eq!(
        first.status(),
        AccountStatus::SignedIn {
            viewer: replacement.viewer
        }
    );
    alice.assert_async().await;
    bob.assert_async().await;
}

#[tokio::test]
async fn account_removal_by_the_rotation_owner_releases_its_retry_lock() {
    let mut server = mockito::Server::new_async().await;
    let _invalid = server
        .mock("GET", "/validate")
        .with_status(401)
        .create_async()
        .await;
    let refresh = server
        .mock("POST", "/token")
        .with_body(r#"{"access_token":"second-access","refresh_token":"second-refresh"}"#)
        .create_async()
        .await;
    let vault = Arc::new(TestVault {
        lock_file: Some(tempfile::NamedTempFile::new().unwrap()),
        ..TestVault::default()
    });
    vault.save(&granted_session()).unwrap();
    vault.fail_writes.store(true, Ordering::Relaxed);
    let owner = launch(&server, &vault);
    owner.check_due().await;
    assert!(vault.try_lock().is_err());

    vault.fail_writes.store(false, Ordering::Relaxed);
    owner.forget("42").await.unwrap();
    assert_eq!(owner.status(), AccountStatus::SignedOut);
    let reopened = launch(&server, &vault);
    reopened.check_due().await;
    assert_eq!(reopened.status(), AccountStatus::SignedOut);
    refresh.assert_async().await;
}

#[tokio::test]
async fn a_late_consent_result_cannot_replace_a_newer_grant_for_the_same_viewer() {
    let mut server = mockito::Server::new_async().await;
    let valid = server
        .mock("GET", "/validate")
        .match_header("authorization", "Bearer newer-access")
        .with_body(VALID_VIEWER)
        .create_async()
        .await;
    let vault = Arc::new(TestVault::default());
    let waiting = launch(&server, &vault);
    waiting.check_due().await;
    let second = launch(&server, &vault);
    let mut newer = granted_session();
    newer.tokens.access_token = "newer-access".into();
    second.remember(newer).await.unwrap();

    assert!(waiting.remember(granted_session()).await.is_err());
    waiting.check_due().await;
    assert_eq!(
        waiting.status(),
        AccountStatus::SignedIn {
            viewer: granted_session().viewer
        }
    );
    valid.assert_async().await;
}
