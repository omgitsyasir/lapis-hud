//! Where arrival ends (IPC 1.3): the client's own `sessionInfo` right after `hello`, and
//! [`ClientEvent::ArrivalEnded`] at the first answer with a result.

use std::time::Duration;

use serde_json::json;

use super::support::*;
use super::*;
use crate::query::{MenuRequest, MenuRequestKind, QueryFailure};
use crate::QuickMenuSource;

fn connected_minor(minor: u32) -> Option<ClientEvent> {
    Some(ClientEvent::Connected {
        game_id: "game-1".into(),
        platform: Some("steam".into()),
        protocol_minor: Some(minor),
    })
}

/// Whether the next event is the answer to a `sessionInfo` with a result.
fn is_info(event: Option<ClientEvent>) -> bool {
    matches!(
        event,
        Some(ClientEvent::MenuAnswer(MenuAnswer::SessionInfo(_)))
    )
}

/// Lets the client take up everything given to it so far.
async fn settle() {
    tokio::time::sleep(Duration::from_millis(1)).await;
}

/// Asserts that nothing more is written for a while.
async fn nothing_written(server: &mut Server) {
    let read = tokio::time::timeout(Duration::from_secs(1), server.read_line()).await;
    assert!(read.is_err(), "a line was written: {read:?}");
}

#[tokio::test(start_paused = true)]
async fn the_boundary_is_sent_right_after_hello_at_minor_3() {
    let (mut engine, _handle, mut events) = start(UP, ClientOptions::default());
    let mut server = engine.welcome_minor(3).await;
    assert_eq!(events.recv().await, connected_minor(3));
    // No query asked: the line is the client's own.
    server.answer_boundary().await;
    assert_eq!(events.recv().await, Some(ClientEvent::ArrivalEnded));
    assert!(is_info(events.recv().await));
    nothing_written(&mut server).await;
}

#[tokio::test(start_paused = true)]
async fn arrival_notices_come_before_the_boundary_answer() {
    let (mut engine, _handle, mut events) = start(UP, ClientOptions::default());
    let mut server = engine.welcome_minor(3).await;
    let params = json!({"state": "error", "dataset": "saves", "code": "remote.auth-required"});
    server.send(&notification("syncStateChanged", params)).await;
    server.answer_boundary().await;
    assert_eq!(events.recv().await, connected_minor(3));
    let told = events.recv().await;
    assert!(
        matches!(told, Some(ClientEvent::SyncStateChanged(_))),
        "{told:?}"
    );
    assert_eq!(events.recv().await, Some(ClientEvent::ArrivalEnded));
    assert!(is_info(events.recv().await));
}

#[tokio::test(start_paused = true)]
async fn nothing_new_is_sent_below_minor_3() {
    for minor in [None, Some(2)] {
        let (mut engine, handle, mut events) = start(UP, ClientOptions::default());
        let mut server = match minor {
            None => engine.welcome().await,
            Some(minor) => engine.welcome_minor(minor).await,
        };
        let Some(ClientEvent::Connected { protocol_minor, .. }) = events.recv().await else {
            panic!("not connected");
        };
        assert_eq!(protocol_minor, minor.map(|minor| minor as u32));
        nothing_written(&mut server).await;
        assert!(handle.queries().request(MenuRequest::SessionInfo));
        let line = server.read_line().await;
        assert_eq!(
            (&line["id"], &line["method"]),
            (&json!(1), &json!("sessionInfo"))
        );
        server.answer(1, boundary_info()).await;
        // The answer alone: no end of arrival below IPC 1.3.
        assert!(is_info(events.recv().await), "{minor:?}");
        drop(server);
        assert_eq!(events.recv().await, Some(ClientEvent::Disconnected));
    }
}

#[tokio::test(start_paused = true)]
async fn a_failed_boundary_is_silent_and_a_later_result_ends_arrival() {
    let (mut engine, handle, mut events) = start(UP, ClientOptions::default());
    let mut server = engine.welcome_minor(3).await;
    assert_eq!(events.recv().await, connected_minor(3));
    server.read_boundary().await;
    server.refuse(1, -32000, Some("ipc.busy")).await;
    settle().await;
    // Not sent again: the menu's next query is the next line.
    assert!(handle.queries().request(MenuRequest::SessionInfo));
    let line = server.read_line().await;
    assert_eq!(
        (&line["id"], &line["method"]),
        (&json!(2), &json!("sessionInfo"))
    );
    server.answer(2, boundary_info()).await;
    // Nothing came of the refusal.
    assert_eq!(events.recv().await, Some(ClientEvent::ArrivalEnded));
    assert!(is_info(events.recv().await));
}

#[tokio::test(start_paused = true)]
async fn a_timed_out_or_lost_boundary_says_nothing() {
    let options = ClientOptions::default();
    let (mut engine, _handle, mut events) = start(UP, options);
    let mut server = engine.welcome_minor(3).await;
    assert_eq!(events.recv().await, connected_minor(3));
    server.read_boundary().await;
    tokio::time::sleep(options.request_timeout * 2).await;
    drop(server);
    assert_eq!(events.recv().await, Some(ClientEvent::Disconnected));

    // Lost with the connection: no answer for it either.
    let mut server = engine.welcome_minor(3).await;
    assert_eq!(events.recv().await, connected_minor(3));
    server.read_boundary().await;
    drop(server);
    assert_eq!(events.recv().await, Some(ClientEvent::Disconnected));
}

#[tokio::test(start_paused = true)]
async fn a_menu_session_info_while_the_boundary_waits_is_served_by_it() {
    let (mut engine, handle, mut events) = start(UP, ClientOptions::default());
    let mut queries = handle.queries();
    let mut server = engine.welcome_minor(3).await;
    assert_eq!(events.recv().await, connected_minor(3));
    server.read_boundary().await;
    assert!(queries.request(MenuRequest::SessionInfo));
    settle().await;
    server.answer(1, boundary_info()).await;
    assert_eq!(events.recv().await, Some(ClientEvent::ArrivalEnded));
    assert!(is_info(events.recv().await));
    nothing_written(&mut server).await;
    drop(server);
    assert_eq!(events.recv().await, Some(ClientEvent::Disconnected));

    // Refused, it answers the menu's query that joined it: no longer quiet.
    let mut server = engine.welcome_minor(3).await;
    assert_eq!(events.recv().await, connected_minor(3));
    server.read_boundary().await;
    assert!(queries.request(MenuRequest::SessionInfo));
    settle().await;
    server.refuse(1, -32000, Some("ipc.busy")).await;
    let failure = QueryFailure::Refused {
        code: "ipc.busy".into(),
    };
    let kind = MenuRequestKind::SessionInfo;
    let refused = ClientEvent::MenuAnswer(MenuAnswer::Failed { kind, failure });
    assert_eq!(events.recv().await, Some(refused));
    nothing_written(&mut server).await;
}

#[tokio::test(start_paused = true)]
async fn arrival_ends_once_per_connection_and_again_after_a_reconnect() {
    let (mut engine, handle, mut events) = start(UP, ClientOptions::default());
    let mut queries = handle.queries();
    let mut server = engine.welcome_minor(3).await;
    assert_eq!(events.recv().await, connected_minor(3));
    server.answer_boundary().await;
    assert_eq!(events.recv().await, Some(ClientEvent::ArrivalEnded));
    assert!(is_info(events.recv().await));
    assert!(queries.request(MenuRequest::SessionInfo));
    assert_eq!(server.read_line().await["id"], 2);
    server.answer(2, boundary_info()).await;
    assert!(is_info(events.recv().await));
    drop(server);
    assert_eq!(events.recv().await, Some(ClientEvent::Disconnected));

    let mut server = engine.welcome_minor(3).await;
    assert_eq!(events.recv().await, connected_minor(3));
    server.answer_boundary().await;
    assert_eq!(events.recv().await, Some(ClientEvent::ArrivalEnded));
    assert!(is_info(events.recv().await));
}
