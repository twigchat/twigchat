use std::fs::File;
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tokio::sync::{Mutex, Notify, watch};
use tokio::time::Instant;

use crate::credentials::CredentialStore;
use crate::twitch::{RefreshError, Session, Twitch, ValidationError, Viewer};

#[cfg(all(test, windows))]
mod live_acceptance;
mod revocation;
mod saved_accounts;
mod viewer_session;
pub(crate) use viewer_session::ViewerSession;

const VALIDATE_AFTER: Duration = Duration::from_secs(60 * 60);
const RETRY_AFTER: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub(crate) enum AccountStatus {
    Checking,
    SignedOut,
    ReauthorizationRequired,
    SignedIn { viewer: Viewer },
    Retrying { viewer: Option<Viewer> },
}

#[derive(Serialize)]
pub(crate) struct AccountUpdate {
    #[serde(flatten)]
    status: AccountStatus,
    generation: u64,
}

enum PendingWrite {
    Rotation {
        previous: Session,
        replacement: Session,
    },
    ClearRejected(Session),
}

#[derive(Default)]
enum StoredCredential {
    #[default]
    Missing,
    // A revocation can still identify the saved pair while validation or renewal is pending.
    AwaitingValidation(Session),
    Verified(Session),
}

impl StoredCredential {
    fn verified(&self) -> Option<&Session> {
        match self {
            Self::Verified(session) => Some(session),
            _ => None,
        }
    }
}

struct Maintenance {
    due: Option<Instant>,
    pending: Option<PendingWrite>,
    credential: StoredCredential,
    rotation_lock: Option<File>,
}

pub(crate) struct RememberedAccount {
    pub(crate) twitch: Twitch,
    store: Arc<dyn CredentialStore>,
    maintenance: Mutex<Maintenance>,
    status: watch::Sender<AccountStatus>,
    session_generation: watch::Sender<u64>,
    wake: Notify,
}

impl RememberedAccount {
    pub(crate) fn new(twitch: Twitch, store: Arc<dyn CredentialStore>) -> Self {
        Self {
            twitch,
            store,
            maintenance: Mutex::new(Maintenance {
                due: Some(Instant::now()),
                pending: None,
                credential: StoredCredential::Missing,
                rotation_lock: None,
            }),
            status: watch::channel(AccountStatus::Checking).0,
            session_generation: watch::channel(0).0,
            wake: Notify::new(),
        }
    }

    pub(crate) fn status(&self) -> AccountStatus {
        self.status.borrow().clone()
    }

    pub(crate) fn observe(&self) -> watch::Receiver<AccountStatus> {
        self.status.subscribe()
    }

    pub(crate) fn generation(&self) -> u64 {
        *self.session_generation.borrow()
    }

    pub(crate) fn snapshot(&self, status: watch::Ref<'_, AccountStatus>) -> AccountUpdate {
        // publish holds the status write lock while advancing the generation.
        AccountUpdate {
            status: status.clone(),
            generation: self.generation(),
        }
    }

    pub(crate) fn current_update(&self) -> AccountUpdate {
        self.snapshot(self.status.borrow())
    }

    pub(crate) async fn access_token(&self, viewer_id: &str) -> Option<String> {
        let maintenance = self.maintenance.lock().await;
        maintenance
            .credential
            .verified()
            .filter(|session| session.viewer.id == viewer_id)
            .map(|session| session.tokens.access_token.clone())
    }

    #[cfg(test)]
    pub(crate) async fn remember(&self, session: Session) -> Result<Viewer, String> {
        self.remember_after_consent(session, None).await
    }

    pub(crate) async fn remember_after_consent(
        &self,
        session: Session,
        expected: Option<&str>,
    ) -> Result<Viewer, String> {
        let mut maintenance = self.maintenance.lock().await;
        let _vault = self
            .lock_vault(&maintenance)
            .inspect_err(|_| self.resync(&mut maintenance))?;
        self.check_selection(&mut maintenance, expected)?;
        self.store.save(&session)?;
        let viewer = session.viewer.clone();
        let recheck = self.validated(&mut maintenance, session, viewer.clone());
        maintenance.due = recheck.map(|delay| Instant::now() + delay);
        maintenance.pending = None;
        self.wake.notify_one();
        Ok(viewer)
    }

    #[cfg(test)]
    pub(crate) async fn forget(&self, expected_viewer: &str) -> Result<(), String> {
        self.remove_saved(expected_viewer, true, std::future::ready(Ok(())))
            .await
    }

    pub(crate) async fn remove_saved<G>(
        &self,
        expected_viewer: &str,
        active: bool,
        clear_profile: impl Future<Output = Result<G, String>>,
    ) -> Result<(), String> {
        let mut maintenance = self.maintenance.lock().await;
        let _vault = self.lock_vault(&maintenance)?;
        let selected = self.store.load()?;
        if !active {
            if selected
                .as_ref()
                .is_some_and(|s| s.viewer.id == expected_viewer)
            {
                return Err("That Twitch account is now active. Reopen Twitch accounts.".into());
            }
            let _profile = clear_profile.await?;
            return self.store.remove_inactive(expected_viewer);
        }
        if selected
            .as_ref()
            .is_some_and(|s| s.viewer.id != expected_viewer)
        {
            self.resync(&mut maintenance);
            return Err(
                "The saved Twitch account changed. Twigchat is checking the current account."
                    .into(),
            );
        }
        let _profile = clear_profile.await?;
        if selected.is_some() {
            self.store.clear()?;
        }
        self.publish(AccountStatus::SignedOut);
        maintenance.due = None;
        maintenance.pending = None;
        maintenance.credential = StoredCredential::Missing;
        maintenance.rotation_lock = None;
        self.wake.notify_one();
        Ok(())
    }

    fn resync(&self, maintenance: &mut Maintenance) {
        maintenance.credential = StoredCredential::Missing;
        maintenance.due = Some(Instant::now());
        self.publish(AccountStatus::Checking);
        self.wake.notify_one();
    }

    fn lock_vault(&self, maintenance: &Maintenance) -> Result<Option<File>, String> {
        if maintenance.rotation_lock.is_some() {
            return Ok(None);
        }
        self.store.try_lock()
    }

    pub(crate) async fn check_due(&self) -> Option<Instant> {
        // Hold the gate through validation, rotation and persistence. A second caller
        // sees the new deadline after the first finishes, even if both woke at startup.
        let mut maintenance = self.maintenance.lock().await;
        if maintenance
            .due
            .is_none_or(|deadline| deadline > Instant::now())
        {
            return maintenance.due;
        }

        let delay = self.check(&mut maintenance).await;
        maintenance.due = delay.map(|d| Instant::now() + d);
        maintenance.due
    }

    async fn check(&self, maintenance: &mut Maintenance) -> Option<Duration> {
        let Ok(vault) = self.lock_vault(maintenance) else {
            return self.storage_unavailable();
        };
        let delay = self.check_locked(maintenance).await;
        // A rotating public-client refresh token can be spent only once. Other
        // processes must wait while we hold its replacement in memory for a retry.
        if matches!(maintenance.pending, Some(PendingWrite::Rotation { .. })) {
            if vault.is_some() {
                maintenance.rotation_lock = vault;
            }
        } else {
            maintenance.rotation_lock = None;
        }
        delay
    }

    async fn check_locked(&self, maintenance: &mut Maintenance) -> Option<Duration> {
        let session = match self.store.load() {
            Ok(Some(session)) => session,
            Ok(None) => {
                let retired = matches!(maintenance.pending, Some(PendingWrite::ClearRejected(_)));
                maintenance.pending = None;
                maintenance.credential = StoredCredential::Missing;
                if retired {
                    self.publish(AccountStatus::ReauthorizationRequired);
                } else if self.status() != AccountStatus::ReauthorizationRequired {
                    self.publish(AccountStatus::SignedOut);
                }
                return None;
            }
            Err(_) => return self.storage_unavailable(),
        };
        // A different process may have renewed or removed this grant between retries.
        match maintenance.pending.take() {
            Some(PendingWrite::ClearRejected(previous)) if same_grant(&previous, &session) => {
                return self.reject(maintenance, session);
            }
            Some(PendingWrite::Rotation {
                previous,
                replacement,
            }) if same_grant(&previous, &session) => {
                return self
                    .persist_rotation(maintenance, session, replacement)
                    .await;
            }
            _ => {}
        }
        match self
            .twitch
            .validate(&session.tokens, &session.viewer.id)
            .await
        {
            Ok(viewer) => return self.validated(maintenance, session, viewer),
            Err(ValidationError::Reauthorize) => return self.reject(maintenance, session),
            Err(ValidationError::Temporary) => {
                if maintenance
                    .credential
                    .verified()
                    .is_some_and(|known| same_grant(known, &session))
                {
                    return Some(RETRY_AFTER);
                }
                return self.retry_validation(maintenance, session);
            }
            Err(ValidationError::InvalidAccess) => {
                maintenance.credential = StoredCredential::AwaitingValidation(session.clone());
                self.publish(AccountStatus::Retrying {
                    viewer: Some(session.viewer.clone()),
                });
            }
        }
        self.renew(maintenance, session).await
    }

    async fn renew(&self, maintenance: &mut Maintenance, session: Session) -> Option<Duration> {
        match self.twitch.refresh(&session.tokens).await {
            Ok(tokens) => {
                let replacement = Session {
                    viewer: session.viewer.clone(),
                    tokens,
                };
                self.persist_rotation(maintenance, session, replacement)
                    .await
            }
            Err(RefreshError::Reauthorize) => self.reject(maintenance, session),
            Err(RefreshError::Temporary) => self.retry(Some(session.viewer)),
        }
    }

    async fn persist_rotation(
        &self,
        maintenance: &mut Maintenance,
        previous: Session,
        session: Session,
    ) -> Option<Duration> {
        // Twitch can retire the previous refresh token during rotation. Retain the
        // new pair even if the vault write or the subsequent network check fails.
        if self.store.save(&session).is_err() {
            let viewer = session.viewer.clone();
            maintenance.pending = Some(PendingWrite::Rotation {
                previous,
                replacement: session,
            });
            return self.retry(Some(viewer));
        }
        maintenance.pending = None;
        match self
            .twitch
            .validate(&session.tokens, &session.viewer.id)
            .await
        {
            Ok(viewer) => self.validated(maintenance, session, viewer),
            Err(ValidationError::Temporary) => self.retry_validation(maintenance, session),
            Err(ValidationError::InvalidAccess | ValidationError::Reauthorize) => {
                self.reject(maintenance, session)
            }
        }
    }

    fn reject(&self, maintenance: &mut Maintenance, rejected: Session) -> Option<Duration> {
        maintenance.credential = StoredCredential::Missing;
        self.publish(AccountStatus::ReauthorizationRequired);
        if self.store.clear().is_err() {
            maintenance.pending = Some(PendingWrite::ClearRejected(rejected));
            return Some(RETRY_AFTER);
        }
        maintenance.pending = None;
        None
    }

    fn retry(&self, viewer: Option<Viewer>) -> Option<Duration> {
        self.publish(AccountStatus::Retrying { viewer });
        Some(RETRY_AFTER)
    }

    fn retry_validation(
        &self,
        maintenance: &mut Maintenance,
        session: Session,
    ) -> Option<Duration> {
        let viewer = session.viewer.clone();
        maintenance.credential = StoredCredential::AwaitingValidation(session);
        self.retry(Some(viewer))
    }

    fn storage_unavailable(&self) -> Option<Duration> {
        if self.status() == AccountStatus::Checking {
            return self.retry(None);
        }
        Some(RETRY_AFTER)
    }

    fn validated(
        &self,
        maintenance: &mut Maintenance,
        mut session: Session,
        viewer: Viewer,
    ) -> Option<Duration> {
        self.publish(AccountStatus::SignedIn {
            viewer: viewer.clone(),
        });
        let renamed = session.viewer.login != viewer.login;
        session.viewer = viewer;
        if renamed {
            // Refresh the chooser's saved label. Validation already established this identity.
            let _ = self.store.save(&session);
        }
        maintenance.credential = StoredCredential::Verified(session);
        Some(VALIDATE_AFTER)
    }

    fn publish(&self, status: AccountStatus) {
        self.status.send_if_modified(|previous| {
            if *previous == status {
                return false;
            }
            if *previous == AccountStatus::SignedOut
                || (previous.viewer_id().is_some() && previous.viewer_id() != status.viewer_id())
            {
                self.session_generation
                    .send_modify(|generation| *generation += 1);
            }
            *previous = status;
            true
        });
    }

    pub(crate) async fn maintain(&self) {
        loop {
            let deadline = self.check_due().await;
            if let Some(deadline) = deadline {
                tokio::select! {
                    _ = tokio::time::sleep_until(deadline) => {},
                    _ = self.wake.notified() => {},
                }
            } else {
                self.wake.notified().await;
            }
        }
    }
}

fn same_grant(first: &Session, second: &Session) -> bool {
    first.viewer.id == second.viewer.id
        && first.tokens.access_token == second.tokens.access_token
        && first.tokens.refresh_token == second.tokens.refresh_token
}

#[cfg(test)]
pub(crate) mod tests;
