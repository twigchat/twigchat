use std::{collections::BTreeMap, fs, io};

use super::Workspace;

const FILE: &str = "emote-usage.json";
pub(crate) type EmoteUsage = BTreeMap<String, u64>;

impl Workspace {
    pub(crate) fn emote_usage(&self) -> io::Result<EmoteUsage> {
        match fs::read(self.directory.join(FILE)) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(EmoteUsage::new()),
            Err(error) => Err(error),
        }
    }

    /// Return the new totals for just the names in this accepted message.
    pub(crate) fn record_emotes(&self, occurrences: Vec<String>) -> io::Result<EmoteUsage> {
        let _lock = self.lock_file("emote-usage.lock")?;
        let mut counts = self.emote_usage()?;
        let mut changed = EmoteUsage::new();
        for name in occurrences {
            let count = counts.entry(name.clone()).or_default();
            *count = count.saturating_add(1);
            changed.insert(name, *count);
        }
        self.stage_json(&counts)?
            .persist(self.directory.join(FILE))?;
        Ok(changed)
    }
}
