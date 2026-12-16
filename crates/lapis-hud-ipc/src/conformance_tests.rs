//! The HUD's wire code against every one of core's IPC fixtures (P2-hud-01): each line the
//! engine may say decodes as the fixture means it, and each line the HUD sends is the
//! fixture's own.

use std::collections::BTreeSet;
use std::path::PathBuf;

use serde_json::{json, Value};

use crate::client::support::token_of;
use crate::fixtures;
use crate::query::MenuRequest;
use crate::surface::{
    METHODS_SENT, METHOD_ACHIEVEMENT_SUMMARY, METHOD_HELLO, METHOD_SESSION_INFO,
    METHOD_SET_RUN_ATTRIBUTE, METHOD_TAKE_SNAPSHOT, NOTIFICATIONS_CONSUMED,
};
use crate::wire::{decode, encode_hello, encode_query, Incoming, ServerNotification};
use crate::{AchievementUnlock, Rarity, SyncDataset, SyncState, SyncUpdate};

const TOKEN: &str = "fixture-token";

fn line(value: &Value) -> Vec<u8> {
    value.to_string().into_bytes()
}

/// What `expect` must decode to, given whether the hello is still unanswered.
fn check_expect(name: &str, expect: &Value, handshake: bool) {
    let decoded = decode(&line(expect), handshake);
    let id = expect.get("id");
    match (id, handshake) {
        (Some(id), true) if id == 0 => match expect.get("result") {
            Some(result) => {
                let wanted = Incoming::HelloOk {
                    protocol_version: 1,
                    game_id: result["gameId"].as_str().unwrap().to_owned(),
                    platform: result["platform"].as_str().map(str::to_owned),
                    protocol_minor: result["protocolMinor"].as_u64().map(|m| m as u32),
                };
                assert_eq!(decoded, wanted, "{name}");
            }
            None => {
                let code = expect.pointer("/error/data/code").and_then(Value::as_str);
                let code = code.map(str::to_owned);
                assert_eq!(decoded, Incoming::HelloError { code }, "{name}");
            }
        },
        (Some(id), false) if id.is_u64() => {
            let Incoming::Response { id: read, body } = decoded else {
                panic!("{name}: {expect} is no response");
            };
            assert_eq!(Some(read), id.as_u64(), "{name}");
            assert_eq!(body.is_ok(), expect.get("result").is_some(), "{name}");
        }
        (Some(_), _) => assert_eq!(decoded, Incoming::Ignored, "{name}: {expect}"),
        (None, _) => {
            let method = expect["method"].as_str().unwrap_or_default();
            let consumed = NOTIFICATIONS_CONSUMED.contains(&method);
            assert_eq!(
                matches!(decoded, Incoming::Notification(_)),
                consumed,
                "{name}"
            );
        }
    }
}

#[test]
fn every_line_the_engine_says_decodes_as_meant() {
    let fixtures = fixtures::all();
    let mut expects = 0;
    for (name, fixture) in &fixtures {
        let mut handshake = true;
        for (kind, value) in fixtures::steps(fixture) {
            if kind != "expect" {
                continue;
            }
            check_expect(name, &value, handshake);
            expects += 1;
            if handshake && value.get("id").is_some_and(|id| id == 0) {
                handshake = false;
            }
        }
    }
    assert!(expects >= fixtures.len(), "{expects} expects");
}

#[test]
fn the_unlock_notice_is_read_member_by_member() {
    let fixture = fixtures::named("notify-achievement-unlocked");
    let steps = fixtures::steps(&fixture);
    let (_, notice) = steps.last().unwrap();
    let Incoming::Notification(ServerNotification::AchievementUnlocked(unlock)) =
        decode(&line(notice), false)
    else {
        panic!("no unlock");
    };
    let params = &notice["params"];
    let text = |member: &str| params[member].as_str().map(str::to_owned);
    let wanted = AchievementUnlock {
        api_name: text("apiName").unwrap(),
        unlocked_at: text("unlockedAt"),
        title: text("name"),
        description: text("description"),
        rarity: Some(Rarity::Rare),
        icon_path: text("iconPath").map(PathBuf::from),
    };
    assert_eq!(unlock, wanted);
    for name in ["notify-suspended", "notify-resumed"] {
        let steps = fixtures::steps(&fixtures::named(name));
        let (_, told) = steps.last().unwrap();
        assert!(
            matches!(decode(&line(told), false), Incoming::Notification(_)),
            "{name}"
        );
    }
}

#[test]
fn the_sync_notices_are_read_member_by_member() {
    let last = |name: &str| {
        let steps = fixtures::steps(&fixtures::named(name));
        let (_, notice) = steps.last().unwrap().clone();
        let told = decode(&line(&notice), false);
        (notice["params"].clone(), told)
    };
    let text = |params: &Value, member: &str| params[member].as_str().map(str::to_owned);
    let state = |params: &Value| match params["state"].as_str() {
        Some("synced") => SyncState::Synced,
        Some("error") => SyncState::Error,
        other => panic!("a state the fixtures don't have: {other:?}"),
    };
    for name in ["notify-sync-state-changed", "notify-sync-state-error"] {
        let (params, told) = last(name);
        assert_eq!(params["dataset"], "saves", "{name}");
        let wanted = SyncUpdate {
            state: state(&params),
            dataset: Some(SyncDataset::Saves),
            remote: text(&params, "remote"),
            code: text(&params, "code"),
        };
        let wanted = Incoming::Notification(ServerNotification::SyncStateChanged(wanted));
        assert_eq!(told, wanted, "{name}");
    }
    let (_, synced) = last("notify-sync-state-changed");
    let Incoming::Notification(ServerNotification::SyncStateChanged(synced)) = synced else {
        panic!("no sync state");
    };
    assert_eq!(synced.state, SyncState::Synced);
    assert_eq!(synced.remote.as_deref(), Some("My bucket"));
    assert_eq!(synced.code, None);
    let (_, failed) = last("notify-sync-state-error");
    let Incoming::Notification(ServerNotification::SyncStateChanged(failed)) = failed else {
        panic!("no sync state");
    };
    assert_eq!(failed.state, SyncState::Error);
    assert_eq!(failed.code.as_deref(), Some("remote.auth-required"));

    let (params, told) = last("notify-conflict-detected");
    assert_eq!(params["dataset"], "saves");
    let wanted = ServerNotification::ConflictDetected(SyncDataset::Saves);
    assert_eq!(told, Incoming::Notification(wanted));
}

/// The send as the HUD would write it: empty params are always there.
fn with_params(send: &Value) -> Value {
    let mut send = send.clone();
    if send.get("params").is_none() {
        send["params"] = json!({});
    }
    send
}

fn sent(line: &[u8]) -> Value {
    serde_json::from_slice(line).unwrap()
}

#[test]
fn every_line_the_hud_sends_is_the_fixtures_own() {
    let mut covered = BTreeSet::new();
    for (name, fixture) in fixtures::all() {
        for (kind, send) in fixtures::steps(&fixture) {
            let method = send
                .get("method")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let id = send.get("id").and_then(Value::as_u64);
            let (Some(id), "send") = (id, kind) else {
                continue;
            };
            let request = match method {
                METHOD_HELLO => {
                    // The HUD always says its version; a hello without one is not the HUD's.
                    let ours = json!({"token": TOKEN, "protocolVersion": 1});
                    if send["params"] == ours && id == 0 {
                        assert_eq!(sent(&encode_hello(&token_of(TOKEN))), send, "{name}");
                        covered.insert(METHOD_HELLO);
                    }
                    continue;
                }
                METHOD_SESSION_INFO => MenuRequest::SessionInfo,
                METHOD_ACHIEVEMENT_SUMMARY => MenuRequest::AchievementSummary,
                METHOD_TAKE_SNAPSHOT => MenuRequest::TakeSnapshot {
                    label: send
                        .pointer("/params/label")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                },
                METHOD_SET_RUN_ATTRIBUTE => MenuRequest::SetRunAttribute {
                    key: send["params"]["key"].as_str().unwrap().to_owned(),
                    value: send["params"]["value"].as_str().map(str::to_owned),
                },
                _ => continue,
            };
            let refused = refused_by_hud(&request);
            match encode_query(id, &request) {
                Ok(line) => {
                    assert!(!refused, "{name}: what the HUD refuses was encoded");
                    assert_eq!(sent(&line), with_params(&send), "{name}");
                }
                Err(_) => {
                    assert!(refused, "{name}: refused to encode");
                    continue;
                }
            }
            covered.insert(match request {
                MenuRequest::SessionInfo => METHOD_SESSION_INFO,
                MenuRequest::AchievementSummary => METHOD_ACHIEVEMENT_SUMMARY,
                MenuRequest::TakeSnapshot { .. } => METHOD_TAKE_SNAPSHOT,
                MenuRequest::SetRunAttribute { .. } => METHOD_SET_RUN_ATTRIBUTE,
            });
        }
    }
    for method in METHODS_SENT {
        assert!(covered.contains(method), "no fixture sends {method}");
    }
}

/// What the HUD never sends: a label over the bound, an attribute key off the pattern or a
/// value over the bound.
fn refused_by_hud(request: &MenuRequest) -> bool {
    match request {
        MenuRequest::TakeSnapshot { label } => label
            .as_ref()
            .is_some_and(|label| label.len() > lapis_ipc_types::MAX_LABEL),
        MenuRequest::SetRunAttribute { key, value } => {
            !lapis_ipc_types::is_attribute_key(key)
                || value
                    .as_ref()
                    .is_some_and(|value| value.len() > lapis_ipc_types::MAX_ATTRIBUTE_VALUE)
        }
        MenuRequest::SessionInfo | MenuRequest::AchievementSummary => false,
    }
}

#[path = "conformance_attribute_tests.rs"]
mod attributes;
