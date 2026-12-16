//! The handshake, the events and reconnecting.

use serde_json::json;

use super::support::*;
use super::*;

fn unlock(name: &str) -> String {
    let params = json!({"apiName": name, "unlockedAt": "2026-01-02T03:04:05Z"});
    notification("achievementUnlocked", params)
}

fn unlocked(name: &str) -> Option<ClientEvent> {
    Some(ClientEvent::AchievementUnlocked(AchievementUnlock {
        api_name: name.into(),
        unlocked_at: Some("2026-01-02T03:04:05Z".into()),
        ..Default::default()
    }))
}

#[tokio::test(start_paused = true)]
async fn hello_comes_first_and_events_keep_their_order() {
    let (mut engine, _handle, mut events) = start(UP, ClientOptions::default());
    let mut server = engine.accept().await;

    let hello = server.read_hello().await;
    assert_eq!(hello["method"], "hello");
    assert_eq!(
        hello["params"],
        json!({"token": SECRET, "protocolVersion": 1})
    );
    // The engine can queue an unlock just ahead of its answer.
    server.send(&unlock("early")).await;
    server.send(&hello_ok(1)).await;
    server.send("not json").await;
    server.send(&unlock("later")).await;
    server.send(&notification("suspended", json!({}))).await;
    server.send(&notification("resumed", json!({}))).await;

    assert_eq!(events.recv().await, Some(connected()));
    assert_eq!(events.recv().await, unlocked("early"));
    assert_eq!(events.recv().await, unlocked("later"));
    assert_eq!(events.recv().await, Some(ClientEvent::Suspended));
    assert_eq!(events.recv().await, Some(ClientEvent::Resumed));
}

#[tokio::test(start_paused = true)]
async fn a_closed_connection_is_taken_up_again_with_the_same_token() {
    let (mut engine, _handle, mut events) = start(UP, ClientOptions::default());

    for _ in 0..3 {
        let mut server = engine.accept().await;
        let hello = server.read_hello().await;
        assert_eq!(hello["params"]["token"], SECRET);
        server.send(&hello_ok(1)).await;
        assert_eq!(events.recv().await, Some(connected()));
        drop(server);
        assert_eq!(events.recv().await, Some(ClientEvent::Disconnected));
    }
}

/// For tests of an engine that takes its time before the first connection.
fn patient() -> ClientOptions {
    ClientOptions {
        give_up_after: Duration::from_secs(5 * 60),
        ..ClientOptions::default()
    }
}

#[tokio::test(start_paused = true)]
async fn the_time_to_reconnect_starts_when_a_connection_is_lost() {
    let options = ClientOptions::default();
    let (mut engine, _handle, mut events) = start(UP, options);
    let server = engine.welcome().await;
    assert_eq!(events.recv().await, Some(connected()));
    // Longer connected than the client would ever keep trying.
    tokio::time::sleep(options.give_up_after * 2).await;

    engine.mode.store(DOWN, std::sync::atomic::Ordering::SeqCst);
    drop(server);
    assert_eq!(events.recv().await, Some(ClientEvent::Disconnected));
    tokio::time::sleep(options.reconnect_window / 2).await;
    engine.mode.store(UP, std::sync::atomic::Ordering::SeqCst);

    let _server = engine.welcome().await;
    assert_eq!(events.recv().await, Some(connected()));
}

#[tokio::test(start_paused = true)]
async fn an_over_long_line_ends_the_connection() {
    let (mut engine, _handle, mut events) = start(UP, ClientOptions::default());
    let mut server = engine.welcome().await;
    assert_eq!(events.recv().await, Some(connected()));

    server.send(&"x".repeat(crate::frame::MAX_LINE + 1)).await;

    assert_eq!(events.recv().await, Some(ClientEvent::Disconnected));
    server.closed().await;
}

#[tokio::test(start_paused = true)]
async fn a_run_with_too_many_connections_is_waited_out() {
    let (mut engine, _handle, mut events) = start(UP, patient());

    // More often than a refusal would be borne.
    for _ in 0..8 {
        let mut server = engine.accept().await;
        server.read_hello().await;
        server.send(&hello_refused("ipc.tooManyConnections")).await;
    }
    let _server = engine.welcome().await;

    assert_eq!(events.recv().await, Some(connected()));
}

#[tokio::test(start_paused = true)]
async fn a_silent_engine_is_tried_again() {
    let (mut engine, _handle, mut events) = start(UP, patient());

    let mut silent = Vec::new();
    for _ in 0..8 {
        silent.push(engine.accept().await);
    }
    let _server = engine.welcome().await;

    assert_eq!(events.recv().await, Some(connected()));
}

#[tokio::test(start_paused = true)]
async fn an_engine_that_comes_back_is_found() {
    let (mut engine, _handle, mut events) = start(DOWN, patient());

    tokio::time::sleep(Duration::from_secs(60)).await;
    engine.mode.store(UP, std::sync::atomic::Ordering::SeqCst);
    let _server = engine.welcome().await;

    assert_eq!(events.recv().await, Some(connected()));
}

#[tokio::test(start_paused = true)]
async fn the_state_on_arrival_comes_right_after_connected() {
    let (mut engine, _handle, mut events) = start(UP, ClientOptions::default());
    let mut server = engine.welcome_minor(3).await;
    // IPC 1.3: the saves' state, before any other notice, when it is not `synced`.
    let params = json!({"state": "offline", "dataset": "saves"});
    server.send(&notification("syncStateChanged", params)).await;
    let connected = ClientEvent::Connected {
        game_id: "game-1".into(),
        platform: Some("steam".into()),
        protocol_minor: Some(3),
    };
    assert_eq!(events.recv().await, Some(connected));
    let offline = ClientEvent::SyncStateChanged(crate::SyncUpdate {
        state: crate::SyncState::Offline,
        dataset: Some(crate::SyncDataset::Saves),
        remote: None,
        code: None,
    });
    assert_eq!(events.recv().await, Some(offline));
    // IPC 1.3: the client's own sessionInfo comes right after hello, left unanswered here.
    server.read_boundary().await;
}
