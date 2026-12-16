//! Run attributes (IPC 1.3) end to end against the in-memory engine.

use serde_json::{json, Value};

use super::support::*;
use super::*;
use crate::query::{MenuRequest, MenuRequestKind, QueryFailure};
use crate::rpc::{COOLDOWN_FIRST, SET_GAP};
use crate::QuickMenuSource;

const SET: MenuRequestKind = MenuRequestKind::SetRunAttribute;

fn private() -> RunAttributes {
    [("private", "true")].into_iter().collect()
}

fn set(value: Option<&str>) -> MenuRequest {
    MenuRequest::SetRunAttribute {
        key: "private".into(),
        value: value.map(str::to_owned),
    }
}

fn failed(kind: MenuRequestKind, failure: QueryFailure) -> Option<ClientEvent> {
    Some(ClientEvent::MenuAnswer(MenuAnswer::Failed {
        kind,
        failure,
    }))
}

fn limited() -> QueryFailure {
    QueryFailure::Refused {
        code: "ipc.rateLimited".into(),
    }
}

/// A client connected to an engine of IPC 1.3, its arrival over: the boundary `sessionInfo`
/// took id 1, so the menu's queries start at 2.
async fn connected_client() -> (Engine, ClientHandle, mpsc::Receiver<ClientEvent>, Server) {
    let (mut engine, handle, mut events) = start(UP, ClientOptions::default());
    let mut server = engine.welcome_minor(3).await;
    let ClientEvent::Connected { protocol_minor, .. } = events.recv().await.unwrap() else {
        panic!("not connected");
    };
    assert_eq!(protocol_minor, Some(3));
    server.answer_boundary().await;
    assert_eq!(events.recv().await, Some(ClientEvent::ArrivalEnded));
    let answer = events.recv().await;
    assert!(matches!(
        answer,
        Some(ClientEvent::MenuAnswer(MenuAnswer::SessionInfo(_)))
    ));
    (engine, handle, events, server)
}

#[tokio::test(start_paused = true)]
async fn connected_says_the_minor_version_only_when_hello_did() {
    let _ = connected_client().await;
    let (mut engine, _handle, mut events) = start(UP, ClientOptions::default());
    let _server = engine.welcome().await;
    assert_eq!(events.recv().await, Some(connected()));
}

#[tokio::test(start_paused = true)]
async fn a_set_writes_its_value_and_reads_back_every_attribute() {
    let (_engine, handle, mut events, mut server) = connected_client().await;
    let mut queries = handle.queries();
    assert!(queries.request(set(Some("true"))));
    let line = server.read_line().await;
    let wanted = json!({"jsonrpc": "2.0", "id": 2, "method": "setRunAttribute",
        "params": {"key": "private", "value": "true"}});
    assert_eq!(line, wanted);
    server
        .answer(2, json!({"attributes": {"private": "true"}}))
        .await;
    let answer = ClientEvent::MenuAnswer(MenuAnswer::RunAttributes(private()));
    assert_eq!(events.recv().await, Some(answer));

    // At most ten a second: the next one waits its turn.
    tokio::time::sleep(SET_GAP).await;
    assert!(queries.request(set(None)));
    let line = server.read_line().await;
    assert_eq!(line["params"], json!({"key": "private", "value": null}));
    assert_eq!(line["params"].get("value"), Some(&Value::Null));
}

#[tokio::test(start_paused = true)]
async fn an_invalid_attribute_is_refused_with_its_code() {
    let (_engine, handle, mut events, mut server) = connected_client().await;
    assert!(handle.queries().request(set(Some("true"))));
    server.read_line().await;
    let error = json!({"code": -32000, "message": "no",
        "data": {"code": "run.invalidAttribute", "paths": ["/key"]}});
    let line = json!({"jsonrpc": "2.0", "id": 2, "error": error});
    server.send(&line.to_string()).await;
    let refused = QueryFailure::Refused {
        code: "run.invalidAttribute".into(),
    };
    assert_eq!(events.recv().await, failed(SET, refused));
}

#[tokio::test(start_paused = true)]
async fn rate_limited_on_a_set_holds_back_every_query_unwritten() {
    let (_engine, handle, mut events, mut server) = connected_client().await;
    let mut queries = handle.queries();
    assert!(queries.request(set(Some("true"))));
    server.read_line().await;
    server.refuse(2, -32000, Some("ipc.rateLimited")).await;
    assert_eq!(events.recv().await, failed(SET, limited()));

    assert!(queries.request(set(Some("true"))));
    assert_eq!(events.recv().await, failed(SET, limited()));
    assert!(queries.request(MenuRequest::SessionInfo));
    let info = MenuRequestKind::SessionInfo;
    assert_eq!(events.recv().await, failed(info, limited()));
    // After the pause the next line is id 3: nothing was written meanwhile.
    tokio::time::sleep(COOLDOWN_FIRST).await;
    assert!(queries.request(MenuRequest::AchievementSummary));
    let line = server.read_line().await;
    assert_eq!(
        (&line["id"], &line["method"]),
        (&json!(3), &json!("achievementSummary"))
    );
}

#[tokio::test(start_paused = true)]
async fn the_notification_becomes_an_event_and_a_malformed_one_nothing() {
    let (_engine, _handle, mut events, mut server) = connected_client().await;
    let changed = |params: Value| notification("runAttributesChanged", params);
    server
        .send(&changed(json!({"attributes": {"private": 1}})))
        .await;
    server
        .send(&changed(json!({"attributes": {"private": "true"}})))
        .await;
    let told = Some(ClientEvent::RunAttributesChanged(private()));
    assert_eq!(events.recv().await, told);
}

#[tokio::test(start_paused = true)]
async fn session_info_brings_the_attributes() {
    let (_engine, handle, mut events, mut server) = connected_client().await;
    assert!(handle.queries().request(MenuRequest::SessionInfo));
    server.read_line().await;
    let result = json!({"startedAt": "2026-01-02T03:04:05Z", "playtimeSeconds": 60,
        "totalPlaytimeSeconds": 600, "attributes": {"private": "true"}});
    server.answer(2, result).await;
    let Some(ClientEvent::MenuAnswer(MenuAnswer::SessionInfo(info))) = events.recv().await else {
        panic!("no session info");
    };
    assert_eq!(info.attributes, Some(private()));
}

#[tokio::test(start_paused = true)]
async fn a_bad_key_is_never_written() {
    let (_engine, handle, mut events, mut server) = connected_client().await;
    let mut queries = handle.queries();
    let bad = MenuRequest::SetRunAttribute {
        key: "Not-A-Key".into(),
        value: Some("true".into()),
    };
    assert!(queries.request(bad));
    assert_eq!(events.recv().await, failed(SET, QueryFailure::Unexpected));
    assert!(queries.request(MenuRequest::SessionInfo));
    let line = server.read_line().await;
    assert_eq!(
        (&line["id"], &line["method"]),
        (&json!(3), &json!("sessionInfo"))
    );
}

#[tokio::test(start_paused = true)]
async fn a_set_times_out_or_is_lost_with_the_connection() {
    let (_engine, handle, mut events, mut server) = connected_client().await;
    let mut queries = handle.queries();
    assert!(queries.request(set(Some("true"))));
    server.read_line().await;
    assert_eq!(events.recv().await, failed(SET, QueryFailure::TimedOut));

    assert!(queries.request(set(None)));
    server.read_line().await;
    drop(server);
    assert_eq!(events.recv().await, failed(SET, QueryFailure::Lost));
    assert_eq!(events.recv().await, Some(ClientEvent::Disconnected));
}

#[tokio::test(start_paused = true)]
async fn a_second_set_within_a_tenth_of_a_second_is_held_back_unwritten() {
    let (_engine, handle, mut events, mut server) = connected_client().await;
    let mut queries = handle.queries();
    assert!(queries.request(set(Some("true"))));
    server.read_line().await;
    server
        .answer(2, json!({"attributes": {"private": "true"}}))
        .await;
    events.recv().await;
    assert!(queries.request(set(None)));
    assert_eq!(events.recv().await, failed(SET, limited()));
    tokio::time::sleep(SET_GAP).await;
    assert!(queries.request(set(None)));
    assert_eq!(server.read_line().await["id"], 3);
}
