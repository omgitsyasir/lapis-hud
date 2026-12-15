//! Queries over a connection: ids, answers, limits, timeouts and connections that end.

use std::sync::atomic::Ordering;

use serde_json::json;

use super::support::*;
use super::*;
use crate::query::{MenuRequest, MenuRequestKind, QueryFailure};
use crate::rpc::COOLDOWN_FIRST;
use crate::QuickMenuSource;

const INFO: MenuRequestKind = MenuRequestKind::SessionInfo;

fn info() -> serde_json::Value {
    json!({"startedAt": "2026-01-02T03:04:05Z", "playtimeSeconds": 60, "totalPlaytimeSeconds": 600})
}

fn failed(kind: MenuRequestKind, failure: QueryFailure) -> Option<ClientEvent> {
    Some(ClientEvent::MenuAnswer(MenuAnswer::Failed {
        kind,
        failure,
    }))
}

async fn connected_client() -> (Engine, ClientHandle, mpsc::Receiver<ClientEvent>, Server) {
    let (mut engine, handle, mut events) = start(UP, ClientOptions::default());
    let server = engine.welcome().await;
    assert_eq!(events.recv().await, Some(connected()));
    (engine, handle, events, server)
}

#[tokio::test(start_paused = true)]
async fn a_query_is_answered_and_ids_restart_with_each_connection() {
    let (mut engine, handle, mut events, mut server) = connected_client().await;
    let mut queries = handle.queries();
    for id in 1..=2 {
        assert!(queries.request(MenuRequest::SessionInfo));
        let line = server.read_line().await;
        assert_eq!(line["id"], id);
        assert_eq!(line["method"], "sessionInfo");
        server.answer(id, info()).await;
        let Some(ClientEvent::MenuAnswer(MenuAnswer::SessionInfo(read))) = events.recv().await
        else {
            panic!("no session info");
        };
        assert_eq!(read.playtime, Duration::from_secs(60));
    }
    drop(server);
    assert_eq!(events.recv().await, Some(ClientEvent::Disconnected));
    let mut server = engine.welcome().await;
    assert_eq!(events.recv().await, Some(connected()));
    assert!(queries.request(MenuRequest::AchievementSummary));
    assert_eq!(server.read_line().await["id"], 1);
}

#[tokio::test(start_paused = true)]
async fn an_engine_before_ipc_1_1_answers_unsupported() {
    let (_engine, handle, mut events, mut server) = connected_client().await;
    assert!(handle
        .queries()
        .request(MenuRequest::TakeSnapshot { label: None }));
    let line = server.read_line().await;
    assert_eq!(line["params"], json!({}));
    server.refuse(1, -32601, None).await;
    let kind = MenuRequestKind::TakeSnapshot;
    assert_eq!(events.recv().await, failed(kind, QueryFailure::Unsupported));
}

#[tokio::test(start_paused = true)]
async fn rate_limited_holds_back_the_next_query_without_writing_it() {
    let (_engine, handle, mut events, mut server) = connected_client().await;
    let mut queries = handle.queries();
    assert!(queries.request(MenuRequest::SessionInfo));
    server.read_line().await;
    server.refuse(1, -32000, Some("ipc.rateLimited")).await;
    let limited = QueryFailure::Refused {
        code: "ipc.rateLimited".into(),
    };
    assert_eq!(events.recv().await, failed(INFO, limited.clone()));

    assert!(queries.request(MenuRequest::SessionInfo));
    assert_eq!(events.recv().await, failed(INFO, limited));
    // After the pause the next one goes out, as id 2: nothing was written meanwhile.
    tokio::time::sleep(COOLDOWN_FIRST).await;
    assert!(queries.request(MenuRequest::SessionInfo));
    assert_eq!(server.read_line().await["id"], 2);
}

#[tokio::test(start_paused = true)]
async fn an_unanswered_query_times_out_and_its_late_answer_is_dropped() {
    let options = ClientOptions::default();
    let (_engine, handle, mut events, mut server) = connected_client().await;
    let from = Instant::now();
    assert!(handle.queries().request(MenuRequest::SessionInfo));
    server.read_line().await;

    assert_eq!(events.recv().await, failed(INFO, QueryFailure::TimedOut));
    assert_eq!(from.elapsed(), options.request_timeout);
    server.answer(1, info()).await;
    server.send(&notification("resumed", json!({}))).await;
    assert_eq!(events.recv().await, Some(ClientEvent::Resumed));
}

#[tokio::test(start_paused = true)]
async fn a_lost_connection_answers_its_queries_before_saying_so() {
    let (engine, handle, mut events, mut server) = connected_client().await;
    let mut queries = handle.queries();
    assert!(queries.request(MenuRequest::SessionInfo));
    server.read_line().await;
    engine.mode.store(DOWN, Ordering::SeqCst);
    drop(server);

    assert_eq!(events.recv().await, failed(INFO, QueryFailure::Lost));
    assert_eq!(events.recv().await, Some(ClientEvent::Disconnected));
    // Asked with no connection: answered lost too, before the client gives up.
    assert!(queries.request(MenuRequest::AchievementSummary));
    let summary = MenuRequestKind::AchievementSummary;
    assert_eq!(events.recv().await, failed(summary, QueryFailure::Lost));
    let stopped = Some(ClientEvent::Stopped(StopReason::Unreachable));
    assert_eq!(events.recv().await, stopped);
    assert_eq!(events.recv().await, None);
    // Nobody reads queries any more: refused at once, never a panic.
    assert!(!queries.request(MenuRequest::SessionInfo));
}

#[tokio::test(start_paused = true)]
async fn a_notification_between_a_query_and_its_answer_is_delivered() {
    let (_engine, handle, mut events, mut server) = connected_client().await;
    assert!(handle.queries().request(MenuRequest::SessionInfo));
    server.read_line().await;
    server.send(&notification("suspended", json!({}))).await;
    // Split across two writes, so the read is midway when the answer completes it.
    let answer = json!({"jsonrpc": "2.0", "id": 1, "result": info()}).to_string();
    let (head, tail) = answer.split_at(10);
    server.send_raw(head).await;
    tokio::time::sleep(Duration::from_millis(10)).await;
    server.send(tail).await;

    assert_eq!(events.recv().await, Some(ClientEvent::Suspended));
    let answer = events.recv().await;
    assert!(
        matches!(
            answer,
            Some(ClientEvent::MenuAnswer(MenuAnswer::SessionInfo(_)))
        ),
        "{answer:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn the_same_kind_waits_once_and_its_answer_serves() {
    let (_engine, handle, mut events, mut server) = connected_client().await;
    let mut queries = handle.queries();
    assert!(queries.request(MenuRequest::SessionInfo));
    assert!(queries.request(MenuRequest::SessionInfo));
    assert!(queries.request(MenuRequest::AchievementSummary));
    assert_eq!(server.read_line().await["method"], "sessionInfo");
    assert_eq!(server.read_line().await["method"], "achievementSummary");
    server.answer(1, info()).await;
    assert!(matches!(
        events.recv().await,
        Some(ClientEvent::MenuAnswer(MenuAnswer::SessionInfo(_)))
    ));
}

#[tokio::test(start_paused = true)]
async fn a_query_that_waited_too_long_for_a_connection_is_not_sent() {
    let (mut engine, handle, mut events) = start(UP, ClientOptions::default());
    let mut queries = handle.queries();
    let mut server = engine.accept().await;
    server.read_hello().await;
    assert!(queries.request(MenuRequest::SessionInfo));
    // A slow hello: the query waits for the session longer than it may.
    tokio::time::sleep(Duration::from_secs(4)).await;
    server.send(&hello_ok(1)).await;

    assert_eq!(events.recv().await, Some(connected()));
    assert_eq!(events.recv().await, failed(INFO, QueryFailure::TimedOut));
    assert!(queries.request(MenuRequest::AchievementSummary));
    let line = server.read_line().await;
    assert_eq!(
        (&line["id"], &line["method"]),
        (&json!(1), &json!("achievementSummary"))
    );
}
