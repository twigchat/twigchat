use std::sync::Arc;

use super::{
    AccountStatus, Instant, PendingWrite, RememberedAccount, StoredCredential, ViewerSession,
};

impl ViewerSession {
    pub(crate) fn recheck_rejected_token(
        &self,
        account: &Arc<RememberedAccount>,
        token: String,
    ) -> tokio::task::JoinHandle<()> {
        // A refresh already sent to Twitch must finish saving its replacement even if the room closes.
        let session = self.clone();
        let account = Arc::clone(account);
        tokio::spawn(async move {
            let mut maintenance = account.maintenance.lock().await;
            if session.current().is_some()
                && maintenance
                    .credential
                    .verified()
                    .is_some_and(|saved| saved.tokens.access_token == token)
            {
                let delay = account.check(&mut maintenance).await;
                maintenance.due = delay.map(|d| Instant::now() + d);
                account.wake.notify_one();
            }
        })
    }

    pub(crate) async fn revoke_if_current(&self, account: &RememberedAccount) {
        let mut maintenance = account.maintenance.lock().await;
        if self.current().is_none() {
            return;
        }
        let saved = match std::mem::take(&mut maintenance.credential) {
            StoredCredential::Missing => return,
            StoredCredential::Verified(saved) | StoredCredential::AwaitingValidation(saved) => {
                saved
            }
        };
        // EventSub revokes the viewer's authorization, including tokens renewed since the subscription.
        // Retire its readers now. The vault retry removes only the credential we last observed there.
        maintenance.pending = Some(PendingWrite::ClearRejected(saved));
        account.publish(AccountStatus::ReauthorizationRequired);
        let delay = account.check(&mut maintenance).await;
        maintenance.due = delay.map(|delay| Instant::now() + delay);
        account.wake.notify_one();
    }
}
