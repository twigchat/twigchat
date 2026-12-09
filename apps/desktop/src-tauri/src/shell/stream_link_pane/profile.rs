use std::path::PathBuf;

use sha2::{Digest, Sha256};
use tauri::{AppHandle, Runtime, webview::WebviewBuilder};

/// The workspace also scopes acceptance runs away from the viewer's real browser data.
pub(super) struct BrowserProfiles(pub(super) PathBuf);

impl BrowserProfiles {
    #[cfg(not(target_os = "macos"))]
    fn directory(&self, viewer: &str) -> PathBuf {
        let name = format!("{:x}", Sha256::digest(viewer.as_bytes()));
        self.0.join(name)
    }

    #[cfg(target_os = "macos")]
    fn identifier(&self, viewer: &str) -> [u8; 16] {
        let mut hash = Sha256::new();
        hash.update(self.0.as_os_str().as_encoded_bytes());
        hash.update([0]);
        hash.update(viewer.as_bytes());
        hash.finalize()[..16].try_into().expect("16 digest bytes")
    }

    pub(super) fn configure<R: Runtime>(
        &self,
        builder: WebviewBuilder<R>,
        viewer: Option<&str>,
    ) -> Result<WebviewBuilder<R>, String> {
        let Some(viewer) = viewer else {
            #[cfg(windows)]
            let builder = builder.data_directory(self.0.join("guest"));
            return Ok(builder.incognito(true));
        };
        #[cfg(target_os = "macos")]
        {
            if !objc2::available!(macos = 14.0) {
                return Err("Separate website profiles require macOS 14 or later.".into());
            }
            Ok(builder.profile_identifier(self.identifier(viewer)))
        }
        #[cfg(not(target_os = "macos"))]
        {
            Ok(builder.data_directory(self.directory(viewer)))
        }
    }

    pub(super) async fn clear<R: Runtime>(
        &self,
        _app: &AppHandle<R>,
        viewer: &str,
    ) -> Result<(), String> {
        let error =
            "Couldn't clear this account's website data. Close the stream and try Remove again.";
        #[cfg(target_os = "macos")]
        {
            if !objc2::available!(macos = 14.0) {
                return Ok(());
            }
            let id = self.identifier(viewer);
            if _app
                .fetch_profile_identifiers()
                .await
                .map_err(|_| error)?
                .contains(&id)
            {
                _app.remove_profile(id).await.map_err(|_| error)?;
            }
            Ok(())
        }
        #[cfg(not(target_os = "macos"))]
        {
            let path = self.directory(viewer);
            // The webview process may still be releasing files after its last window closes.
            for delay_ms in [150, 300, 450, 600] {
                if remove_directory(&path).is_ok() {
                    return Ok(());
                }
                tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
            }
            remove_directory(&path).map_err(|_| error.into())
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn remove_directory(path: &std::path::Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

#[cfg(all(test, windows))]
mod tests;
