use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;

use crate::twitch::{Session, Tokens, Viewer};
use serde::Serialize;

#[derive(Debug, Eq, PartialEq, Serialize)]
pub(crate) struct SavedViewer {
    pub id: String,
    pub login: String,
}

pub(crate) trait CredentialStore: Send + Sync {
    /// Keep this guard until any network renewal and its credential write finish.
    fn try_lock(&self) -> Result<Option<fs::File>, String> {
        Ok(None)
    }

    fn load(&self) -> Result<Option<Session>, String>;
    fn save(&self, session: &Session) -> Result<(), String>;
    fn clear(&self) -> Result<(), String>;
    fn list(&self) -> Result<Vec<SavedViewer>, String>;
    fn select_saved(&self, id: Option<&str>) -> Result<(), String>;
    fn remove_inactive(&self, id: &str) -> Result<(), String>;
}

pub(crate) struct WindowsCredentials {
    client_key: String,
    settings_dir: PathBuf,
}

impl WindowsCredentials {
    pub(crate) fn new(credential_key: &str, settings_dir: PathBuf) -> Self {
        Self {
            client_key: url::form_urlencoded::byte_serialize(credential_key.as_bytes()).collect(),
            settings_dir,
        }
    }

    fn selector(&self) -> PathBuf {
        self.settings_dir
            .join(format!("selected-twitch-viewer-{}.txt", self.client_key))
    }

    fn target(&self, viewer_id: &str) -> String {
        let viewer_key: String =
            url::form_urlencoded::byte_serialize(viewer_id.as_bytes()).collect();
        format!("Twigchat/Twitch/{}/{viewer_key}", self.client_key)
    }

    fn selected_viewer(&self) -> Result<Option<String>, String> {
        match fs::read_to_string(self.selector()) {
            Ok(id) => Ok(Some(id)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(_) => Err("Couldn't read the selected Twitch account on this PC.".into()),
        }
    }

    fn credential(&self, id: &str) -> Result<Option<Vec<u8>>, String> {
        wincred::read(&self.target(id)).map_err(|_| {
            "Couldn't read the saved Twitch account from Windows Credential Manager.".into()
        })
    }

    fn select(&self, viewer_id: &str) -> io::Result<()> {
        fs::create_dir_all(&self.settings_dir)?;
        let mut temporary = tempfile::NamedTempFile::new_in(&self.settings_dir)?;
        temporary.write_all(viewer_id.as_bytes())?;
        temporary.as_file().sync_all()?;
        temporary.persist(self.selector())?;
        Ok(())
    }

    fn discard_stale_selector(&self) {
        // Once the vault entry is gone, a leftover viewer ID cannot restore it.
        let _ = fs::remove_file(self.selector());
    }
}

#[derive(Serialize)]
struct CredentialBlob<'a> {
    viewer: &'a Viewer,
    tokens: &'a Tokens,
}

impl CredentialStore for WindowsCredentials {
    fn try_lock(&self) -> Result<Option<fs::File>, String> {
        let open_error = "Couldn't open the Twitch account settings on this PC.";
        fs::create_dir_all(&self.settings_dir).map_err(|_| open_error)?;
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.selector().with_extension("lock"))
            .map_err(|_| open_error)?;
        lock.try_lock().map_err(|error| match error {
            fs::TryLockError::WouldBlock => {
                "Another Twigchat window is updating this account. Please try again."
            }
            fs::TryLockError::Error(_) => open_error,
        })?;
        Ok(Some(lock))
    }

    fn load(&self) -> Result<Option<Session>, String> {
        let Some(id) = self.selected_viewer()? else {
            return Ok(None);
        };
        let Some(bytes) = self.credential(&id)? else {
            self.discard_stale_selector();
            return Ok(None);
        };
        if let Ok(session) = serde_json::from_slice::<Session>(&bytes) {
            if session.viewer.id == id
                && !id.is_empty()
                && !session.viewer.login.is_empty()
                && session.tokens.complete()
            {
                return Ok(Some(session));
            }
        }
        self.clear()?;
        Ok(None)
    }

    fn save(&self, session: &Session) -> Result<(), String> {
        let viewer = &session.viewer;
        let mut bytes = serde_json::to_vec(&CredentialBlob {
            viewer,
            tokens: &session.tokens,
        })
        .map_err(|_| "Couldn't prepare the Twitch credentials for Windows Credential Manager.")?;

        let selected = self.selected_viewer()?;
        let needs_selection = selected.as_deref() != Some(&viewer.id);
        let new_target = needs_selection && self.credential(&viewer.id)?.is_none();
        let target = self.target(&viewer.id);
        wincred::write(&target, &viewer.login, &mut bytes)
            .map_err(|_| "Couldn't save your Twitch account in Windows Credential Manager.")?;
        if needs_selection && self.select(&viewer.id).is_err() {
            // The previous selector still works. A pre-existing grant may just have rotated.
            if new_target {
                let _ = wincred::delete(&target);
            }
            return Err("Couldn't save the selected Twitch account on this PC.".into());
        }
        Ok(())
    }

    fn clear(&self) -> Result<(), String> {
        if let Some(id) = self.selected_viewer()? {
            wincred::delete(&self.target(&id)).map_err(
                |_| "Couldn't remove your Twitch account from Windows Credential Manager.",
            )?;
            self.discard_stale_selector();
        }
        Ok(())
    }

    fn list(&self) -> Result<Vec<SavedViewer>, String> {
        wincred::list(&self.target(""))
            .map_err(|_| "Couldn't list the Twitch accounts saved on this PC.".into())
    }

    fn select_saved(&self, id: Option<&str>) -> Result<(), String> {
        if let Some(id) = id {
            if id.is_empty() || self.credential(id)?.is_none() {
                return Err("That Twitch account is no longer saved on this PC.".into());
            }
            self.select(id)
                .map_err(|_| "Couldn't select that Twitch account on this PC.".into())
        } else {
            match fs::remove_file(self.selector()) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(_) => Err("Couldn't sign out of Twitch on this PC.".into()),
            }
        }
    }

    fn remove_inactive(&self, id: &str) -> Result<(), String> {
        if self.selected_viewer()?.as_deref() == Some(id) {
            return Err("That Twitch account is now active. Reopen Twitch accounts.".into());
        }
        wincred::delete(&self.target(id))
            .map_err(|_| "Couldn't remove the saved Twitch account.".into())
    }
}

#[cfg(windows)]
pub(crate) mod wincred;

#[cfg(not(windows))]
pub(crate) mod wincred {
    use std::io;
    pub(crate) fn list(_: &str) -> io::Result<Vec<super::SavedViewer>> {
        Err(io::ErrorKind::Unsupported.into())
    }
    pub(crate) fn read(_: &str) -> io::Result<Option<Vec<u8>>> {
        Err(io::ErrorKind::Unsupported.into())
    }
    pub(crate) fn write(_: &str, _: &str, _: &mut [u8]) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
    pub(crate) fn delete(_: &str) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

#[cfg(all(test, windows))]
pub(crate) mod tests {
    use super::*;
    use crate::twitch::{Tokens, Viewer, random_secret};
    use tokio::sync::Mutex;

    // Different synthetic targets still share one Windows vault. Hold through fixture teardown.
    pub(crate) static WINDOWS_TEST_VAULT: Mutex<()> = Mutex::const_new(());

    pub(crate) struct TestCredentialCleanup(Vec<String>);

    impl TestCredentialCleanup {
        pub(crate) fn new(store: &WindowsCredentials, viewer_ids: &[&str]) -> Self {
            Self(viewer_ids.iter().map(|id| store.target(id)).collect())
        }
    }

    impl Drop for TestCredentialCleanup {
        fn drop(&mut self) {
            // Several tests remove or lock the selector. Clean up by the exact targets they own.
            for target in &self.0 {
                if let Err(error) = wincred::delete(target) {
                    eprintln!("Couldn't remove a synthetic Twigchat credential: {error}");
                }
            }
        }
    }

    #[test]
    fn a_walkthrough_reopens_its_own_channels_and_can_remove_the_same_viewer_independently() {
        let _vault = WINDOWS_TEST_VAULT.blocking_lock();
        let settings = tempfile::tempdir().unwrap();
        let client = format!("test-{}", random_secret());
        let open = |args: &[&str]| {
            crate::desktop_storage(
                settings.path().into(),
                &client,
                args.iter().map(std::ffi::OsString::from),
            )
            .unwrap()
        };
        let (normal, normal_account) = open(&[]);
        let _normal_cleanup = TestCredentialCleanup::new(&normal_account, &["42"]);
        let mut session = Session {
            viewer: Viewer {
                can_read_emotes: false,
                can_whisper: false,
                id: "42".into(),
                login: "river".into(),
            },
            tokens: Tokens {
                access_token: "ordinary".into(),
                refresh_token: "refresh".into(),
            },
        };
        normal_account.save(&session).unwrap();

        let args = ["--acceptance-run", "1234567890abcdef1234567890abcdef"];
        let (walkthrough, walkthrough_account) = open(&args);
        let _walkthrough_cleanup = TestCredentialCleanup::new(&walkthrough_account, &["42"]);
        assert!(walkthrough_account.load().unwrap().is_none());
        session.tokens.access_token = "walkthrough".into();
        walkthrough_account.save(&session).unwrap();
        let channel = crate::workspace::ChannelProfile {
            platform: crate::workspace::Platform::Twitch,
            id: "19".into(),
            login: "pond".into(),
            display_name: "Pond".into(),
            avatar_url: String::new(),
        };
        let joined = walkthrough.resolve(channel, None).unwrap().unwrap();

        let (reopened, same_vault) = open(&args);
        assert_eq!(reopened.list().unwrap(), [joined]);
        assert_eq!(
            same_vault.load().unwrap().unwrap().tokens.access_token,
            "walkthrough"
        );
        same_vault.clear().unwrap();
        assert!(normal.list().unwrap().is_empty());
        assert_eq!(
            normal_account.load().unwrap().unwrap().tokens.access_token,
            "ordinary"
        );
    }

    #[test]
    fn windows_reopens_replaces_and_removes_the_saved_viewer() {
        let _vault = WINDOWS_TEST_VAULT.blocking_lock();
        let settings = tempfile::tempdir().unwrap();
        let client_id = format!("test-{}", random_secret());
        let open = || WindowsCredentials::new(&client_id, settings.path().into());
        let mut session = Session {
            viewer: Viewer {
                can_read_emotes: false,
                can_whisper: false,
                id: "42".into(),
                login: "test-viewer".into(),
            },
            tokens: Tokens {
                access_token: "initial-access".into(),
                refresh_token: "initial-refresh".into(),
            },
        };

        let store = open();
        let _cleanup = TestCredentialCleanup::new(&store, &["42"]);
        assert!(store.load().unwrap().is_none());
        store.save(&session).unwrap();
        let restored = open().load().unwrap().unwrap();
        assert_eq!(restored.viewer, session.viewer);
        assert!(restored.tokens.refresh_token == "initial-refresh");
        assert_eq!(fs::read_to_string(store.selector()).unwrap(), "42");

        session.tokens = Tokens {
            access_token: "replaced-access".into(),
            refresh_token: "replaced-refresh".into(),
        };
        open().save(&session).unwrap();
        let rotated = open().load().unwrap().unwrap();
        assert!(
            rotated.tokens.access_token == "replaced-access"
                && rotated.tokens.refresh_token == "replaced-refresh"
        );
        session.tokens.access_token = "x".repeat(3000);
        assert!(open().save(&session).is_err());
        let after_failed_write = open().load().unwrap().unwrap();
        assert!(after_failed_write.tokens.access_token == "replaced-access");
        assert!(after_failed_write.tokens.refresh_token == "replaced-refresh");

        open().clear().unwrap();
        assert!(open().load().unwrap().is_none());
    }

    #[test]
    fn two_launches_cannot_rotate_the_same_credential_at_the_same_time() {
        let settings = tempfile::tempdir().unwrap();
        let client_id = format!("test-{}", random_secret());
        let store = || WindowsCredentials::new(&client_id, settings.path().into());

        let first = store().try_lock().unwrap().unwrap();
        assert!(store().try_lock().is_err());
        drop(first);
        assert!(store().try_lock().unwrap().is_some());
    }

    #[test]
    fn removing_the_credential_signs_out_even_while_its_selector_is_locked() {
        use std::os::windows::fs::OpenOptionsExt;

        const FILE_SHARE_READ: u32 = 1;
        let _vault = WINDOWS_TEST_VAULT.blocking_lock();
        let settings = tempfile::tempdir().unwrap();
        let client_id = format!("test-{}", random_secret());
        let open = || WindowsCredentials::new(&client_id, settings.path().into());
        let store = open();
        let cleanup = TestCredentialCleanup::new(&store, &["42", "43"]);
        let mut session = Session {
            viewer: Viewer {
                can_read_emotes: false,
                can_whisper: false,
                id: "42".into(),
                login: "test-viewer".into(),
            },
            tokens: Tokens {
                access_token: "test-access".into(),
                refresh_token: "test-refresh".into(),
            },
        };
        store.save(&session).unwrap();
        session.viewer.id = "43".into();
        session.viewer.login = "second".into();
        open().save(&session).unwrap();
        assert_eq!(
            open().list().unwrap(),
            [
                SavedViewer {
                    id: "43".into(),
                    login: "second".into()
                },
                SavedViewer {
                    id: "42".into(),
                    login: "test-viewer".into()
                },
            ]
        );
        open().select_saved(None).unwrap();
        assert!(open().load().unwrap().is_none());
        assert_eq!(open().list().unwrap().len(), 2);
        open().select_saved(Some("42")).unwrap();
        open().remove_inactive("43").unwrap();
        assert_eq!(open().load().unwrap().unwrap().viewer.id, "42");

        let locked = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(store.selector())
            .unwrap();

        store.clear().unwrap();
        assert!(store.selector().exists());
        assert!(wincred::read(&store.target("42")).unwrap().is_none());
        assert!(open().load().unwrap().is_none());

        assert!(open().save(&session).is_err());
        assert!(wincred::read(&store.target("43")).unwrap().is_none());
        drop(locked);
        open().save(&session).unwrap();
        assert_eq!(open().load().unwrap().unwrap().viewer.id, "43");

        // A failed fixture can lose its selector before its cleanup guard runs.
        fs::remove_file(store.selector()).unwrap();
        drop(cleanup);
        assert!(wincred::read(&store.target("43")).unwrap().is_none());
    }
}
