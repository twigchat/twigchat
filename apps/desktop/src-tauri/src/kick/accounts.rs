use super::account_http::{AccessToken, KickAuth};
use super::account_vault::{AccountVault, AppCredentials, Grant};
use crate::shell::stream_link_pane::{StreamLinkPane, kick_profile};
use crate::{callback::Callback, twitch::random_secret};
use serde::Serialize;
use std::{path::PathBuf, sync::Arc, time::Duration};
use tauri::{State, ipc::Channel};
use tokio::sync::{Mutex, oneshot};
use url::Url;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct KickViewer {
    pub(crate) id: String,
    pub(crate) login: String,
    pub(crate) avatar_url: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct KickStatus {
    pub(crate) configured: bool,
    pub(crate) public_client: bool,
    pub(crate) direct_chat: bool,
    pub(crate) client_id: Option<String>,
    pub(crate) selected: Option<KickViewer>,
    pub(crate) saved: Vec<KickViewer>,
}

#[derive(Default)]
struct CachedTokens {
    app: Option<AccessToken>,
    viewer: Option<(String, AccessToken)>,
}

pub(crate) struct KickAccounts {
    vault: AccountVault,
    publisher: Option<Publisher>,
    api: KickAuth,
    tokens: Mutex<CachedTokens>,
    // Account mutations are exclusive. Chat can keep using the current viewer during browser consent.
    change: Mutex<()>,
    cancellation: std::sync::Mutex<Option<oneshot::Sender<()>>>,
}

struct Publisher {
    client_id: String,
    vault: AccountVault,
}

struct Registration<'a> {
    vault: &'a AccountVault,
    config: AppCredentials,
    publisher: bool,
}

impl KickAccounts {
    #[cfg(test)]
    pub(super) fn for_test(directory: PathBuf, base: &str) -> Self {
        Self::with_registration(directory, None, KickAuth::for_test(base))
    }

    pub(crate) fn new(directory: PathBuf) -> Result<Self, String> {
        Ok(Self::with_registration(
            directory,
            option_env!("TWIGCHAT_KICK_PUBLIC_CLIENT_ID"),
            KickAuth::new()?,
        ))
    }

    fn with_registration(directory: PathBuf, client: Option<&str>, api: KickAuth) -> Self {
        let vault = AccountVault::new(&directory);
        let publisher = client
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(|id| Publisher {
                client_id: id.into(),
                vault: vault.publisher(id),
            });
        Self {
            vault,
            publisher,
            api,
            tokens: Mutex::default(),
            change: Mutex::default(),
            cancellation: std::sync::Mutex::default(),
        }
    }

    fn personal_app(&self) -> Result<Option<AppCredentials>, String> {
        let config = self.vault.config()?;
        if config.as_ref().is_some_and(|app| {
            app.secret
                .as_deref()
                .is_none_or(|value| value.trim().is_empty())
        }) {
            return Err("Couldn't read the saved Kick account on this PC.".into());
        }
        Ok(config)
    }

    pub(crate) fn has_personal_app(&self) -> Result<bool, String> {
        self.personal_app().map(|config| config.is_some())
    }

    fn registration(&self) -> Result<Option<Registration<'_>>, String> {
        // Existing personal applications own their grants and webhook subscriptions.
        if let Some(config) = self.personal_app()? {
            return Ok(Some(Registration {
                vault: &self.vault,
                config,
                publisher: false,
            }));
        }
        let Some(publisher) = &self.publisher else {
            return Ok(None);
        };
        let selected = match publisher.vault.config()? {
            Some(saved) if saved.client_id == publisher.client_id => saved.selected,
            Some(_) => return Err("Couldn't load the saved Kick account in this build.".into()),
            None => None,
        };
        // Earlier builds could store a secret here. This registration always uses public PKCE.
        Ok(Some(Registration {
            vault: &publisher.vault,
            config: AppCredentials {
                client_id: publisher.client_id.clone(),
                secret: None,
                selected,
            },
            publisher: true,
        }))
    }

    fn config(&self) -> Result<(&AccountVault, AppCredentials), String> {
        let Registration {
            vault, mut config, ..
        } = self
            .registration()?
            .ok_or("Kick sign-in is unavailable in this build.")?;
        if let Some(id) = &config.selected
            && vault.grant(&config.client_id, id)?.is_none()
        {
            config.selected = None;
        }
        Ok((vault, config))
    }

    pub(crate) fn selected_viewer_id(&self) -> Result<Option<String>, String> {
        Ok(self.selected_viewer()?.map(|viewer| viewer.id))
    }

    pub(super) async fn sender(&self, id: &str) -> Result<KickViewer, String> {
        let _tokens = self.tokens.lock().await;
        self.selected_viewer()?
            .filter(|viewer| viewer.id == id)
            .ok_or_else(|| "Select your Kick viewer before sending.".into())
    }

    fn selected_viewer(&self) -> Result<Option<KickViewer>, String> {
        let Some(registration) = self.registration()? else {
            return Ok(None);
        };
        let config = registration.config;
        let Some(id) = config.selected else {
            return Ok(None);
        };
        Ok(registration
            .vault
            .grant(&config.client_id, &id)?
            .map(|grant| KickViewer {
                id,
                login: grant.login,
                avatar_url: grant.avatar_url,
            }))
    }

    fn begin_change(&self) -> Result<tokio::sync::MutexGuard<'_, ()>, String> {
        self.change
            .try_lock()
            .map_err(|_| "Finish or cancel the pending Kick account change first.".into())
    }

    fn snapshot(&self) -> Result<KickStatus, String> {
        let registration = self.registration()?;
        let mut saved = Vec::new();
        let mut selected = None;
        if let Some(Registration { vault, config, .. }) = &registration {
            for record in vault.viewers(&config.client_id)? {
                if let Some(grant) = vault.grant(&config.client_id, &record.id)? {
                    let viewer = KickViewer {
                        id: record.id,
                        login: grant.login,
                        avatar_url: grant.avatar_url,
                    };
                    if config.selected.as_ref() == Some(&viewer.id) {
                        selected = Some(viewer.clone());
                    }
                    saved.push(viewer);
                }
            }
        }
        Ok(KickStatus {
            configured: registration
                .as_ref()
                .is_some_and(|app| !app.publisher || self.api.worker.is_some()),
            public_client: registration.as_ref().is_some_and(|app| app.publisher),
            direct_chat: super::channels::direct_chat_available(),
            client_id: registration.map(|app| app.config.client_id),
            selected,
            saved,
        })
    }

    pub(crate) async fn status(&self) -> Result<KickStatus, String> {
        let _tokens = self.tokens.lock().await;
        self.snapshot()
    }

    pub(crate) async fn app_token(&self) -> Result<String, String> {
        self.app_grant().await.map(|(_, token)| token)
    }

    pub(crate) async fn app_grant(&self) -> Result<(String, String), String> {
        let mut tokens = self.tokens.lock().await;
        let config = self
            .personal_app()?
            .ok_or("This Kick connection is unavailable.")?;
        if let Some(access) = tokens.app.as_ref().and_then(AccessToken::current) {
            return Ok((config.client_id, access));
        }
        let access = self.api.app(&config).await?;
        let token = access.token.clone();
        tokens.app = Some(access);
        Ok((config.client_id, token))
    }

    pub(crate) async fn invalidate_app_token(&self, rejected: &str) {
        let mut tokens = self.tokens.lock().await;
        if tokens
            .app
            .as_ref()
            .is_some_and(|access| access.token == rejected)
        {
            tokens.app = None;
        }
    }

    pub(crate) async fn invalidate_viewer_token(&self, expected_id: &str, rejected: &str) {
        let mut tokens = self.tokens.lock().await;
        if tokens
            .viewer
            .as_ref()
            .is_some_and(|(id, access)| id == expected_id && access.token == rejected)
        {
            tokens.viewer = None;
        }
    }

    pub(crate) async fn viewer_token(&self, expected_id: &str) -> Result<String, String> {
        let mut tokens = self.tokens.lock().await;
        let (vault, config) = self.config()?;
        check_selection(&config, Some(expected_id))?;
        if let Some((id, access)) = &tokens.viewer
            && id == expected_id
            && let Some(token) = access.current()
        {
            return Ok(token);
        }
        let mut grant = vault
            .grant(&config.client_id, expected_id)?
            .ok_or("Sign in with Kick again to send messages.")?;
        let (access, refresh) = self.api.refresh(&config, &grant.refresh).await?;
        if let Some(replacement) = refresh
            && replacement != grant.refresh
        {
            // A successful refresh can retire the old grant before /users responds.
            grant.refresh = replacement;
            vault.save_grant(&config.client_id, expected_id, &grant)?;
        }
        let identity = self.api.identity(&access.token).await?;
        if identity.user_id.to_string() != expected_id {
            return Err("Kick returned a different viewer. Sign in again.".into());
        }
        if identity.name != grant.login || identity.profile_picture != grant.avatar_url {
            grant.login = identity.name;
            grant.avatar_url = identity.profile_picture;
            vault.save_grant(&config.client_id, expected_id, &grant)?;
        }
        let token = access.token.clone();
        tokens.viewer = Some((expected_id.into(), access));
        Ok(token)
    }

    async fn change_selection(
        &self,
        next: Option<&str>,
        expected: Option<&str>,
        remove: Option<&str>,
    ) -> Result<KickStatus, String> {
        let mut tokens = self.tokens.lock().await;
        let (vault, mut config) = self.config()?;
        check_selection(&config, expected)?;
        if let Some(id) = remove {
            vault.forget(&config.client_id, id)?;
            if config.selected.as_deref() != Some(id) {
                return self.snapshot();
            }
            config.selected = None;
        } else {
            if let Some(id) = next
                && vault.grant(&config.client_id, id)?.is_none()
            {
                return Err("That Kick viewer is no longer saved.".into());
            }
            config.selected = next.map(str::to_owned);
        }
        tokens.viewer = None;
        vault.save_config(&config)?;
        self.snapshot()
    }

    async fn authorize(
        &self,
        deliver: impl FnOnce(&Url) -> Result<(), String>,
    ) -> Result<KickStatus, String> {
        let _change = self.begin_change()?;
        let (cancel, cancelled) = oneshot::channel();
        *self.cancellation.lock().expect("Kick consent lock") = Some(cancel);
        let result = tokio::select! {
            biased;
            _ = cancelled => Err("Kick sign-in cancelled.".into()),
            _ = tokio::time::sleep(Duration::from_secs(180)) => Err("Kick sign-in timed out. Try again.".into()),
            result = self.complete_consent(deliver) => result,
        };
        self.cancellation.lock().expect("Kick consent lock").take();
        result
    }

    async fn complete_consent(
        &self,
        deliver: impl FnOnce(&Url) -> Result<(), String>,
    ) -> Result<KickStatus, String> {
        let (vault, mut config) = self.config()?;
        let verifier = random_secret();
        if config.secret.is_none() && self.api.worker.is_none() {
            return Err("Kick sign-in is unavailable in this build.".into());
        }
        let state = random_secret();
        let callback = Callback::bind_redirect(self.api.redirect.clone()).await?;
        let redirect = callback.redirect().clone();
        deliver(
            &self
                .api
                .consent_url(&config.client_id, &state, &verifier, &redirect),
        )?;
        let code = callback.code(&state).await?;
        drop(callback);
        let (access, refresh) = self
            .api
            .exchange(&config, &code, &verifier, &redirect)
            .await?;
        let viewer = self.api.identity(&access.token).await?;
        let mut tokens = self.tokens.lock().await;
        let id = viewer.user_id.to_string();
        vault.save_grant(
            &config.client_id,
            &id,
            &Grant {
                login: viewer.name,
                avatar_url: viewer.profile_picture,
                refresh,
            },
        )?;
        config.selected = Some(id.clone());
        vault.save_config(&config)?;
        tokens.viewer = Some((id, access));
        self.snapshot()
    }
}

fn check_selection(config: &AppCredentials, expected: Option<&str>) -> Result<(), String> {
    if config.selected.as_deref() != expected {
        return Err("Your selected Kick viewer changed. Reopen Kick accounts.".into());
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn kick_account_status(
    accounts: State<'_, Arc<KickAccounts>>,
) -> Result<KickStatus, String> {
    accounts.status().await
}

#[tauri::command]
pub(crate) async fn kick_sign_in<R: tauri::Runtime>(
    window: tauri::Window<R>,
    pane: State<'_, StreamLinkPane>,
    accounts: State<'_, Arc<KickAccounts>>,
    on_link_ready: Channel<()>,
) -> Result<KickStatus, String> {
    let updated = accounts
        .authorize(|url| {
            arboard::Clipboard::new()
                .and_then(|mut clipboard| clipboard.set_text(url.as_str()))
                .map_err(|_| "Couldn't copy the Kick sign-in link.")?;
            on_link_ready
                .send(())
                .map_err(|_| "Couldn't show Kick sign-in progress.")?;
            Ok(())
        })
        .await?;
    pane.close_stale_kick(&window, &accounts).await;
    Ok(updated)
}

#[tauri::command]
pub(crate) fn cancel_kick_sign_in(accounts: State<'_, Arc<KickAccounts>>) {
    if let Some(cancel) = accounts
        .cancellation
        .lock()
        .expect("Kick consent lock")
        .take()
    {
        let _ = cancel.send(());
    }
}

#[tauri::command]
pub(crate) async fn select_kick_account<R: tauri::Runtime>(
    window: tauri::Window<R>,
    pane: State<'_, StreamLinkPane>,
    accounts: State<'_, Arc<KickAccounts>>,
    viewer_id: Option<String>,
    expected_viewer_id: Option<String>,
) -> Result<KickStatus, String> {
    let _change = accounts.begin_change()?;
    let updated = accounts
        .change_selection(viewer_id.as_deref(), expected_viewer_id.as_deref(), None)
        .await?;
    pane.close_stale_kick(&window, &accounts).await;
    Ok(updated)
}

#[tauri::command]
pub(crate) async fn remove_kick_account<R: tauri::Runtime>(
    window: tauri::Window<R>,
    pane: State<'_, StreamLinkPane>,
    accounts: State<'_, Arc<KickAccounts>>,
    viewer_id: String,
    expected_viewer_id: Option<String>,
) -> Result<KickStatus, String> {
    let _change = accounts.begin_change()?;
    let (vault, config) = accounts.config()?;
    check_selection(&config, expected_viewer_id.as_deref())?;
    if vault.grant(&config.client_id, &viewer_id)?.is_none() {
        return Err("That Kick viewer is no longer saved.".into());
    }
    let _profile = pane
        .clear_profile(&window, &kick_profile(&viewer_id))
        .await?;
    accounts
        .change_selection(None, expected_viewer_id.as_deref(), Some(&viewer_id))
        .await
}

#[cfg(all(test, windows))]
mod tests;
