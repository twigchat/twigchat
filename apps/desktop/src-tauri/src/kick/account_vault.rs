use crate::credentials::{SavedViewer, wincred};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::path::Path;

#[derive(Serialize, Deserialize)]
pub(super) struct AppCredentials {
    pub client_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secret: Option<String>,
    pub selected: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Grant {
    pub login: String,
    pub avatar_url: Option<String>,
    pub refresh: String,
}

/// Each workspace, including an isolated acceptance run, has its own entries.
pub(super) struct AccountVault {
    prefix: String,
}

impl AccountVault {
    pub fn new(workspace: &Path) -> Self {
        let scope = Sha256::digest(workspace.as_os_str().as_encoded_bytes());
        Self {
            prefix: format!("Twigchat/Kick/{scope:x}/"),
        }
    }

    pub fn publisher(&self, client_id: &str) -> Self {
        let client = Sha256::digest(client_id.as_bytes());
        Self {
            prefix: format!("{}publisher/{client:x}/", self.prefix),
        }
    }

    fn viewer_prefix(&self, client_id: &str) -> String {
        let client = Sha256::digest(client_id.as_bytes());
        format!("{}{client:x}/", self.prefix)
    }

    pub fn config(&self) -> Result<Option<AppCredentials>, String> {
        read(&format!("{}app", self.prefix))
    }

    pub fn save_config(&self, config: &AppCredentials) -> Result<(), String> {
        write(&format!("{}app", self.prefix), &config.client_id, config)
    }

    pub fn viewers(&self, client_id: &str) -> Result<Vec<SavedViewer>, String> {
        wincred::list(&self.viewer_prefix(client_id))
            .map_err(|_| "Couldn't list your saved Kick viewers.".into())
    }

    fn target(&self, client_id: &str, viewer: &str) -> Result<String, String> {
        if viewer.is_empty() || !viewer.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err("Invalid Kick viewer ID.".into());
        }
        Ok(format!("{}{viewer}", self.viewer_prefix(client_id)))
    }

    pub fn grant(&self, client_id: &str, viewer: &str) -> Result<Option<Grant>, String> {
        read(&self.target(client_id, viewer)?)
    }

    pub fn save_grant(&self, client_id: &str, viewer: &str, grant: &Grant) -> Result<(), String> {
        write(&self.target(client_id, viewer)?, &grant.login, grant)
    }

    pub fn forget(&self, client_id: &str, viewer: &str) -> Result<(), String> {
        wincred::delete(&self.target(client_id, viewer)?)
            .map_err(|_| "Couldn't remove the saved Kick viewer.".into())
    }

    #[cfg(all(test, windows))]
    pub fn clear_test_config(&self) {
        wincred::delete(&format!("{}app", self.prefix)).unwrap();
    }
}

fn read<T: DeserializeOwned>(target: &str) -> Result<Option<T>, String> {
    let bytes = wincred::read(target)
        .map_err(|_| "Couldn't read Kick credentials from Windows Credential Manager.")?;
    bytes
        .map(|value| {
            serde_json::from_slice(&value)
                .map_err(|_| "Couldn't read the saved Kick credential.".into())
        })
        .transpose()
}

fn write(target: &str, name: &str, value: &impl Serialize) -> Result<(), String> {
    let mut bytes =
        serde_json::to_vec(value).map_err(|_| "Couldn't prepare the Kick credential.")?;
    wincred::write(target, name, &mut bytes)
        .map_err(|_| "Couldn't save the Kick credential in Windows Credential Manager.".into())
}
