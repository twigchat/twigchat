use std::{collections::BTreeMap, fs, io};

use super::Workspace;

pub(crate) type Notepad = BTreeMap<String, String>;
const FILE: &str = "notepad.json";

impl Workspace {
    pub(crate) fn notepad(&self) -> io::Result<Notepad> {
        match fs::read(self.directory.join(FILE)) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Notepad::new()),
            Err(error) => Err(error),
        }
    }

    pub(crate) fn edit_notepad(
        &self,
        command: String,
        text: Option<String>,
    ) -> io::Result<Notepad> {
        let _lock = self.lock_file("notepad.lock")?;
        let mut notes = self.notepad()?;
        if let Some(text) = text {
            let valid_name = command.strip_prefix('!').is_some_and(|name| {
                !name.is_empty()
                    && name
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            });
            if !valid_name || text.trim().is_empty() {
                return Err(io::Error::other("Enter a command name and text."));
            }
            if notes.contains_key(&command) {
                return Err(io::Error::other("That command already exists."));
            }
            notes.insert(command, text);
        } else {
            notes.remove(&command);
        }
        self.stage_json(&notes)?
            .persist(self.directory.join(FILE))?;
        Ok(notes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_read_preserves_the_existing_file() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(FILE);
        fs::write(&path, b"incomplete").unwrap();
        let workspace = Workspace::new(directory.path().to_owned());
        assert!(
            workspace
                .edit_notepad("!xd".into(), Some("test".into()))
                .is_err()
        );
        assert_eq!(fs::read(path).unwrap(), b"incomplete");
    }
}
