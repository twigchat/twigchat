use super::Workspace;
use serde::{Deserialize, Serialize};
mod metadata;
#[cfg(test)]
mod tests;
pub(crate) use metadata::Metadata;

const FILE: &str = "user-scripts.json";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(crate) struct UserScript {
    pub(crate) name: String,
    pub(crate) source: String,
    pub(crate) enabled: bool,
}

#[derive(Deserialize)]
#[serde(transparent)]
struct SavedScripts(Vec<UserScript>);

impl Default for SavedScripts {
    fn default() -> Self {
        Self(vec![UserScript {
            name: "Hide collapsed Twitch sidebar".into(),
            source: include_str!("user_scripts/hide_collapsed_twitch_sidebar.js").into(),
            enabled: true,
        }])
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub(crate) enum Edit {
    Add { name: String, source: String },
    Enable { name: String, enabled: bool },
    Remove { name: String },
}

impl Workspace {
    pub(crate) fn user_scripts(&self) -> Result<Vec<UserScript>, String> {
        self.read_settings::<SavedScripts>(FILE)
            .map(|scripts| scripts.0)
            .map_err(|_| "Couldn't read the user scripts on this PC.".into())
    }

    pub(crate) fn edit_user_scripts(&self, edit: Edit) -> Result<Vec<UserScript>, String> {
        let error = "Couldn't save the user scripts on this PC.";
        let _lock = self.lock_file("user-scripts.lock").map_err(|_| error)?;
        let mut scripts = self.user_scripts()?;
        match edit {
            Edit::Add { name, source } => {
                let name = name.trim();
                if name.is_empty() || source.trim().is_empty() {
                    return Err("Enter a name and paste a script.".into());
                }
                if scripts.iter().any(|script| script.name == name) {
                    return Err("A script with that name already exists.".into());
                }
                Metadata::parse(&source)?;
                scripts.push(UserScript {
                    name: name.into(),
                    source,
                    enabled: true,
                });
            }
            Edit::Enable { name, enabled } => {
                let script = scripts
                    .iter_mut()
                    .find(|script| script.name == name)
                    .ok_or("That user script has been removed.")?;
                script.enabled = enabled;
            }
            Edit::Remove { name } => scripts.retain(|script| script.name != name),
        }
        self.save_settings(FILE, &scripts).map_err(|_| error)?;
        Ok(scripts)
    }
}
