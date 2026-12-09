//! Ticket 10 checks the installed app's saved grant on a consenting viewer's Windows PC.
//! The normal test suite uses isolated credentials and recorded Twitch responses.
use super::*;
use crate::credentials::WindowsCredentials;
use std::{env, path::PathBuf, process::Command};

fn installed_account() -> RememberedAccount {
    assert!(
        env::var("TWIGCHAT_VERIFY_LIVE_RENEWAL").as_deref() == Ok("1"),
        "Live acceptance requires explicit opt-in"
    );
    let client = env::var("TWIGCHAT_TWITCH_CLIENT_ID")
        .unwrap_or_else(|_| env!("TWIGCHAT_TWITCH_CLIENT_ID").to_owned());
    let directory = PathBuf::from(env::var_os("LOCALAPPDATA").expect("Windows app data"))
        .join("dev.twigchat.desktop");
    assert!(
        directory.is_dir(),
        "Start the Windows app and sign in before this check"
    );
    let vault = WindowsCredentials::new(&client, directory);
    RememberedAccount::new(Twitch::new(client).expect("Twitch client"), Arc::new(vault))
}

#[tokio::test]
#[ignore = "renews the installed viewer's grant against live Twitch"]
async fn renew_and_reopen_the_installed_account() {
    let account = installed_account();
    let viewer_id = {
        let mut maintenance = account.maintenance.lock().await;
        let _vault = account
            .lock_vault(&maintenance)
            .expect("Acquire Twigchat's credential lock");
        let saved = account
            .store
            .load()
            .expect("Read saved account")
            .expect("Sign in first");
        let viewer_id = saved.viewer.id.clone();
        let previous_access = saved.tokens.access_token.clone();
        let restored = account.twitch.validate(&saved.tokens, &viewer_id).await;
        assert!(
            restored.is_ok(),
            "The starting grant must validate before the live renewal"
        );
        account.renew(&mut maintenance, saved).await;
        // Preserve a rotated pair in memory and hold the interprocess lock until
        // Windows accepts the replacement, just as scheduled account maintenance does.
        while matches!(maintenance.pending, Some(PendingWrite::Rotation { .. })) {
            tokio::time::sleep(RETRY_AFTER).await;
            account.check_locked(&mut maintenance).await;
        }
        let saved = account
            .store
            .load()
            .expect("Read replacement")
            .expect("Missing replacement grant");
        assert!(
            saved.tokens.access_token != previous_access,
            "Twitch did not supply a replacement access token"
        );
        assert!(
            matches!(account.status(), AccountStatus::SignedIn { viewer } if viewer.id == viewer_id),
            "Twitch must validate the replacement for the same viewer"
        );
        viewer_id
    };
    drop(account);

    let status = Command::new(env::current_exe().expect("Native test executable"))
        .args([
            "--exact",
            "remembered::live_acceptance::restore_in_fresh_process",
            "--ignored",
        ])
        .env("TWIGCHAT_LIVE_EXPECTED_VIEWER", viewer_id)
        .status()
        .expect("Launch fresh native process");
    assert!(
        status.success(),
        "A fresh process must restore the renewed viewer"
    );
}

#[tokio::test]
#[ignore = "child process of the live renewal check"]
async fn restore_in_fresh_process() {
    let expected = env::var("TWIGCHAT_LIVE_EXPECTED_VIEWER").expect("Run the parent renewal check");
    let account = installed_account();
    account.check_due().await;
    assert!(
        matches!(account.status(), AccountStatus::SignedIn { viewer } if viewer.id == expected),
        "Twitch did not restore the expected viewer"
    );
}
