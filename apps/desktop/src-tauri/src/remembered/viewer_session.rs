use tokio::sync::watch;

use super::{AccountStatus, RememberedAccount, Viewer};

#[derive(Clone)]
pub(crate) struct ViewerSession {
    pub viewer: Viewer,
    pub generation: u64,
    changes: watch::Receiver<u64>,
}

impl AccountStatus {
    pub(crate) fn viewer_id(&self) -> Option<&str> {
        match self {
            Self::SignedIn { viewer }
            | Self::Retrying {
                viewer: Some(viewer),
            } => Some(&viewer.id),
            _ => None,
        }
    }
}

impl RememberedAccount {
    pub(crate) fn guest_session(&self, generation: u64) -> Option<watch::Receiver<AccountStatus>> {
        let mut updates = self.observe();
        {
            let status = updates.borrow_and_update();
            if *status != AccountStatus::SignedOut || self.generation() != generation {
                return None;
            }
        }
        Some(updates)
    }

    pub(crate) fn viewer_session(&self, expected: &str) -> Option<ViewerSession> {
        let status = self.status.borrow();
        let AccountStatus::SignedIn { viewer } = &*status else {
            return None;
        };
        if viewer.id != expected {
            return None;
        }
        let changes = self.session_generation.subscribe();
        let generation = *changes.borrow();
        Some(ViewerSession {
            viewer: viewer.clone(),
            generation,
            changes,
        })
    }
}

impl ViewerSession {
    pub async fn access_token(&self, account: &RememberedAccount) -> Option<String> {
        let token = account.access_token(&self.viewer.id).await;
        self.current()?;
        token
    }

    // Holds this sign-in current across a short synchronous operation such as saving a membership.
    pub fn current(&self) -> Option<watch::Ref<'_, u64>> {
        let current = self.changes.borrow();
        (*current == self.generation).then_some(current)
    }

    pub async fn ended(&self) {
        let _ = self
            .changes
            .clone()
            .wait_for(|current| *current != self.generation)
            .await;
    }
}
