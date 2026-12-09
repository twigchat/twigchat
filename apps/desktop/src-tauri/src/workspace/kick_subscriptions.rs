use std::{collections::BTreeMap, io};

use super::Workspace;

const FILE: &str = "kick-subscriptions.json";

type Owned = BTreeMap<String, BTreeMap<String, u64>>;

impl Workspace {
    pub(crate) fn kick_subscriptions(&self, app: &str) -> io::Result<BTreeMap<String, u64>> {
        Ok(self
            .read_settings::<Owned>(FILE)?
            .remove(app)
            .unwrap_or_default())
    }

    pub(crate) fn record_kick_subscription(
        &self,
        app: &str,
        subscription: &str,
        broadcaster: Option<u64>,
    ) -> io::Result<()> {
        let _file = self.lock_file("kick-subscriptions.lock")?;
        let mut owned: Owned = self.read_settings(FILE)?;
        let entries = owned.entry(app.into()).or_default();
        if let Some(id) = broadcaster {
            entries.insert(subscription.into(), id);
        } else {
            entries.remove(subscription);
            if entries.is_empty() {
                owned.remove(app);
            }
        }
        self.save_settings(FILE, &owned)
    }
}
