use super::*;

#[tokio::test]
async fn an_explicit_revocation_ends_the_session_without_contacting_twitch() {
    let mut server = mockito::Server::new_async().await;
    let validation = server
        .mock("GET", "/validate")
        .expect(0)
        .create_async()
        .await;
    let vault = Arc::new(TestVault::default());
    let account = launch(&server, &vault);
    account.remember(granted_session()).await.unwrap();

    let session = account.viewer_session("42").unwrap();
    session.revoke_if_current(&account).await;

    assert_eq!(account.status(), AccountStatus::ReauthorizationRequired);
    assert!(account.access_token("42").await.is_none());
    assert!(vault.load().unwrap().is_none());
    validation.assert_async().await;
}

#[tokio::test]
async fn revoking_the_viewers_authorization_also_retires_a_rotated_token_pair() {
    for rotation_saved in [true, false] {
        let mut server = mockito::Server::new_async().await;
        let expired = server
            .mock("GET", "/validate")
            .match_header("authorization", "Bearer first-access")
            .with_status(401)
            .create_async()
            .await;
        let refresh = server
            .mock("POST", "/token")
            .with_body(r#"{"access_token":"replacement","refresh_token":"rotated"}"#)
            .expect(1)
            .create_async()
            .await;
        let validation = server
            .mock("GET", "/validate")
            .match_header("authorization", "Bearer replacement")
            .with_body(VALID_VIEWER)
            .expect(usize::from(rotation_saved))
            .create_async()
            .await;
        let vault = Arc::new(TestVault::default());
        let account = Arc::new(launch(&server, &vault));
        account.remember(granted_session()).await.unwrap();
        let reader = account.viewer_session("42").unwrap();
        vault.fail_writes.store(!rotation_saved, Ordering::Relaxed);
        reader
            .recheck_rejected_token(&account, "first-access".into())
            .await
            .unwrap();

        // The EventSub subscription predates the token renewal.
        reader.revoke_if_current(&account).await;
        assert_eq!(account.status(), AccountStatus::ReauthorizationRequired);
        assert!(reader.access_token(&account).await.is_none());
        vault.fail_writes.store(false, Ordering::Relaxed);
        advance_clock(RETRY_AFTER).await;
        account.check_due().await;
        assert!(vault.load().unwrap().is_none());
        expired.assert_async().await;
        refresh.assert_async().await;
        validation.assert_async().await;
    }
}

#[tokio::test]
async fn a_busy_vault_retries_revocation_without_deleting_a_newer_grant() {
    let mut server = mockito::Server::new_async().await;
    let validation = server
        .mock("GET", "/validate")
        .match_header("authorization", "Bearer replacement")
        .with_body(VALID_VIEWER)
        .expect(1)
        .create_async()
        .await;
    let vault = Arc::new(TestVault {
        lock_file: Some(tempfile::NamedTempFile::new().unwrap()),
        ..TestVault::default()
    });
    let account = launch(&server, &vault);
    account.remember(granted_session()).await.unwrap();
    let lock = vault.try_lock().unwrap();
    let session = account.viewer_session("42").unwrap();
    session.revoke_if_current(&account).await;
    assert_eq!(account.status(), AccountStatus::ReauthorizationRequired);
    assert!(account.access_token("42").await.is_none());

    let mut newer = granted_session();
    newer.tokens.access_token = "replacement".into();
    newer.tokens.refresh_token = "replacement-refresh".into();
    vault.save(&newer).unwrap();
    drop(lock);
    advance_clock(RETRY_AFTER).await;
    account.check_due().await;
    session.revoke_if_current(&account).await;
    assert_eq!(
        account.access_token("42").await.as_deref(),
        Some("replacement")
    );
    assert!(same_grant(&vault.load().unwrap().unwrap(), &newer));
    validation.assert_async().await;
}

#[tokio::test]
async fn revocation_removes_a_saved_grant_while_refresh_is_waiting_to_retry() {
    let mut server = mockito::Server::new_async().await;
    let _expired = server
        .mock("GET", "/validate")
        .with_status(401)
        .create_async()
        .await;
    let _outage = server
        .mock("POST", "/token")
        .with_status(503)
        .create_async()
        .await;
    let vault = Arc::new(TestVault::default());
    let account = Arc::new(launch(&server, &vault));
    account.remember(granted_session()).await.unwrap();
    let session = account.viewer_session("42").unwrap();
    session
        .recheck_rejected_token(&account, "first-access".into())
        .await
        .unwrap();
    assert!(account.access_token("42").await.is_none());
    assert!(vault.load().unwrap().is_some());

    session.revoke_if_current(&account).await;
    assert_eq!(account.status(), AccountStatus::ReauthorizationRequired);
    assert!(vault.load().unwrap().is_none());
}

#[tokio::test]
async fn delayed_auth_errors_cannot_recheck_or_remove_a_later_sign_in_using_the_same_token() {
    let mut server = mockito::Server::new_async().await;
    let validation = server
        .mock("GET", "/validate")
        .expect(0)
        .create_async()
        .await;
    let vault = Arc::new(TestVault::default());
    let account = Arc::new(launch(&server, &vault));
    account.remember(granted_session()).await.unwrap();
    let retired = account.viewer_session("42").unwrap();
    account.forget("42").await.unwrap();
    account.remember(granted_session()).await.unwrap();

    retired
        .recheck_rejected_token(&account, "first-access".into())
        .await
        .unwrap();
    retired.revoke_if_current(&account).await;

    let current = account
        .viewer_session("42")
        .expect("replacement stays signed in");
    assert_eq!(
        current.access_token(&account).await.as_deref(),
        Some("first-access")
    );
    assert!(vault.load().unwrap().is_some());
    validation.assert_async().await;
}
