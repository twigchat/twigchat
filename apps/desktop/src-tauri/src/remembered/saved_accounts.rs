use super::{AccountStatus, Maintenance, RememberedAccount};
use crate::credentials::SavedViewer;

impl RememberedAccount {
    pub(super) fn check_selection(
        &self,
        maintenance: &mut Maintenance,
        expected: Option<&str>,
    ) -> Result<(), String> {
        if maintenance.pending.is_some() {
            return Err(
                "Twigchat is saving the current Twitch sign-in. Please try again shortly.".into(),
            );
        }
        let saved = self.store.load()?;
        if saved.as_ref().map(|session| session.viewer.id.as_str()) != expected {
            self.resync(maintenance);
            return Err("The selected Twitch account changed. Please try again.".into());
        }
        Ok(())
    }

    pub(crate) fn saved_accounts(&self) -> Result<Vec<SavedViewer>, String> {
        self.store.list()
    }

    pub(crate) async fn select_saved(
        &self,
        viewer_id: Option<&str>,
        expected: Option<&str>,
    ) -> Result<(), String> {
        {
            let mut maintenance = self.maintenance.lock().await;
            let _vault = self.lock_vault(&maintenance)?;
            self.check_selection(&mut maintenance, expected)?;
            self.store.select_saved(viewer_id)?;
            self.resync(&mut maintenance);
        }
        // Restore through the same validation, refresh and revocation path as app startup.
        self.check_due().await;
        if viewer_id.is_some() && self.status() == AccountStatus::ReauthorizationRequired {
            return Err("Twitch needs a new sign-in for that account.".into());
        }
        Ok(())
    }
}
