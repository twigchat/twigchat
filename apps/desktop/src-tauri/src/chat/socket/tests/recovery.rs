use super::*;

#[tokio::test]
async fn a_restored_room_waits_for_the_old_socket_subscription_to_expire() {
    let mut replay = Replay::start().await;
    let original = replay.joined("original").await;
    let conflict = replay
        .http
        .mock("POST", "/helix/eventsub/subscriptions")
        .match_body(Matcher::PartialJson(
            json!({"type":"channel.chat.message","transport":{"session_id":"fresh"}}),
        ))
        .with_status(409)
        .expect(1)
        .create_async()
        .await;
    let previous = replay.http.mock("GET", "/helix/eventsub/subscriptions?user_id=42")
        .with_body(json!({"data":[{"id":"previous","status":"enabled","type":"channel.chat.message","version":"1",
            "condition":{"broadcaster_user_id":"42","user_id":"19"},"transport":{"method":"websocket","session_id":"original"}}]}).to_string())
        .expect(1).create_async().await;
    let no_delete = replay
        .http
        .mock("DELETE", "/helix/eventsub/subscriptions?id=previous")
        .expect(0)
        .create_async()
        .await;
    let subscriptions = replay.subscriptions("fresh").await;

    drop(original);
    let mut fresh = replay.accept().await;
    welcome(&mut fresh, "fresh", 10).await;
    timeout(Duration::from_secs(4), async {
        while !subscriptions.last().unwrap().matched_async().await {
            assert!(
                replay.events.try_recv().is_err(),
                "recovery must stay quiet"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("restored all four topics on the new socket");
    message(&mut fresh, "after-conflict").await;
    assert_eq!(replay.update().await, expected_message("after-conflict"));
    for request in [conflict, previous, no_delete]
        .into_iter()
        .chain(subscriptions)
    {
        request.assert_async().await;
    }
}
