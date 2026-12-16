//! IPC 1.3 against core's fixtures, member by member: `protocolMinor` in every hello,
//! `setRunAttribute` and its refusal, `runAttributesChanged`, `sessionInfo.attributes`.

use std::time::Duration;

use lapis_ipc_types::{PROTOCOL_MINOR, REFUSED, RUN_INVALID_ATTRIBUTE};
use serde_json::Value;
use tokio::time::Instant;

use super::line;
use crate::fixtures;
use crate::query::{MenuAnswer, MenuRequest, MenuRequestKind, QueryFailure};
use crate::rpc::{Admit, Calls};
use crate::wire::{decode, encode_query, Incoming, ServerNotification};
use crate::RunAttributes;

/// The `attributes` member of `object`, as the HUD keeps it.
fn attributes_of(object: &Value) -> RunAttributes {
    let members = object["attributes"]
        .as_object()
        .expect("an attributes object");
    members
        .iter()
        .map(|(key, value)| (key.clone(), value.as_str().unwrap().to_owned()))
        .collect()
}

fn calls() -> (Calls, Instant) {
    let now = Instant::now();
    (Calls::new(Duration::from_secs(3), now), now)
}

/// Admits `kind` at `id` and resolves it with the fixture's `expect`.
fn resolved(calls: &mut Calls, kind: MenuRequestKind, expect: &Value, now: Instant) -> MenuAnswer {
    let id = expect["id"].as_u64().unwrap();
    assert_eq!(calls.admit(kind, now), Admit::Send(id));
    let Incoming::Response { id: read, body } = decode(&line(expect), false) else {
        panic!("no response: {expect}");
    };
    assert_eq!(read, id);
    calls.resolve(id, body, now).expect("an answer")
}

fn last_expect(name: &str) -> Value {
    let steps = fixtures::steps(&fixtures::named(name));
    let found = steps.into_iter().rev().find(|(kind, _)| *kind == "expect");
    found.expect("an expect").1
}

#[test]
fn every_hello_fixture_says_minor_3() {
    let mut hellos = 0;
    for (name, fixture) in fixtures::all() {
        for (kind, expect) in fixtures::steps(&fixture) {
            if kind != "expect" || expect["id"] != 0 || expect.get("result").is_none() {
                continue;
            }
            let read = decode(&line(&expect), true);
            assert!(
                matches!(read, Incoming::HelloOk { protocol_minor: Some(minor), .. }
                    if minor == PROTOCOL_MINOR),
                "{name}: {read:?}"
            );
            hellos += 1;
        }
    }
    assert!(hellos >= 30, "only {hellos} hello answers");
}

#[test]
fn the_new_fixtures_are_there() {
    for name in [
        "set-run-attribute",
        "set-run-attribute-invalid",
        "notify-run-attributes-changed",
    ] {
        assert!(fixtures::named(name)["exchange"].is_array(), "{name}");
    }
    assert!(fixtures::all().len() >= 43);
}

#[test]
fn the_set_run_attribute_exchange_is_read_member_by_member() {
    let fixture = fixtures::named("set-run-attribute");
    let (mut calls, start) = calls();
    let mut answers = Vec::new();
    let mut notices = Vec::new();
    let mut pending: Option<MenuRequestKind> = None;
    for (n, (kind, value)) in (0..).zip(fixtures::steps(&fixture)) {
        let now = start + crate::rpc::REFILL * n;
        match (kind, value["method"].as_str()) {
            ("send", Some("setRunAttribute")) => {
                let request = MenuRequest::SetRunAttribute {
                    key: value["params"]["key"].as_str().unwrap().to_owned(),
                    value: value["params"]["value"].as_str().map(str::to_owned),
                };
                let id = value["id"].as_u64().unwrap();
                let wrote: Value = serde_json::from_slice(&encode_query(id, &request).unwrap())
                    .expect("a JSON line");
                assert_eq!(wrote, value);
                pending = Some(MenuRequestKind::SetRunAttribute);
            }
            ("send", Some("sessionInfo")) => pending = Some(MenuRequestKind::SessionInfo),
            ("expect", Some("runAttributesChanged")) => {
                let read = decode(&line(&value), false);
                let wanted =
                    ServerNotification::RunAttributesChanged(attributes_of(&value["params"]));
                assert_eq!(read, Incoming::Notification(wanted.clone()));
                notices.push(wanted);
            }
            ("expect", None) if value["id"] != 0 => {
                let kind = pending.take().expect("an answer to a send");
                answers.push(resolved(&mut calls, kind, &value, now));
            }
            _ => {}
        }
    }
    let private = attributes_of(&serde_json::json!({"attributes": {"private": "true"}}));
    let [MenuAnswer::RunAttributes(first), MenuAnswer::SessionInfo(info), MenuAnswer::RunAttributes(last)] =
        answers.as_slice()
    else {
        panic!("not the answers of the fixture: {answers:?}");
    };
    assert_eq!(first, &private);
    assert!(first.is_private());
    assert_eq!(info.attributes, Some(private.clone()));
    assert_eq!(info.game_name.as_deref(), Some("Example Game"));
    assert_eq!(last, &RunAttributes::default());
    assert!(!last.is_private());
    assert_eq!(notices.len(), 2);
}

#[test]
fn the_invalid_attribute_error_is_refused_by_its_code() {
    let fixture = fixtures::named("set-run-attribute-invalid");
    let steps = fixtures::steps(&fixture);
    let error = last_expect("set-run-attribute-invalid");
    let Incoming::Response {
        id: 1,
        body: Err(read),
    } = decode(&line(&error), false)
    else {
        panic!("no refusal: {error}");
    };
    assert_eq!(read.code, REFUSED);
    let data = read.data.as_ref().expect("its data");
    assert_eq!(data.code, RUN_INVALID_ATTRIBUTE);
    assert_eq!(data.paths, ["/key"]);

    let (mut calls, now) = calls();
    let answer = resolved(&mut calls, MenuRequestKind::SetRunAttribute, &error, now);
    let failure = QueryFailure::Refused {
        code: RUN_INVALID_ATTRIBUTE.into(),
    };
    let kind = MenuRequestKind::SetRunAttribute;
    assert_eq!(answer, MenuAnswer::Failed { kind, failure });

    let (_, send) = steps
        .iter()
        .find(|(kind, value)| *kind == "send" && value["method"] == "setRunAttribute")
        .unwrap();
    let own = MenuRequest::SetRunAttribute {
        key: send["params"]["key"].as_str().unwrap().to_owned(),
        value: send["params"]["value"].as_str().map(str::to_owned),
    };
    assert!(encode_query(1, &own).is_err());
}

#[test]
fn the_attributes_notice_is_read_member_by_member() {
    let notice = last_expect("notify-run-attributes-changed");
    let wanted =
        ServerNotification::RunAttributesChanged([("private", "true")].into_iter().collect());
    assert_eq!(attributes_of(&notice["params"]).len(), 1);
    assert_eq!(
        decode(&line(&notice), false),
        Incoming::Notification(wanted)
    );
}

#[test]
fn session_info_ok_has_empty_attributes() {
    let result = last_expect("session-info-ok");
    let (mut calls, now) = calls();
    let answer = resolved(&mut calls, MenuRequestKind::SessionInfo, &result, now);
    let MenuAnswer::SessionInfo(info) = answer else {
        panic!("no session info: {answer:?}");
    };
    assert_eq!(info.attributes, Some(RunAttributes::default()));
}
