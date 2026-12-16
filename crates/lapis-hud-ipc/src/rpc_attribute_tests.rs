//! `setRunAttribute` and `sessionInfo.attributes` (IPC 1.3) through [`Calls`].

use std::time::Duration;

use lapis_ipc_types::ErrorObject;
use serde_json::json;

use super::*;
use crate::query::MenuRequestKind::{SessionInfo as Info, SetRunAttribute as Set};
use crate::RunAttributes;

fn calls() -> (Calls, Instant) {
    let now = Instant::now();
    (Calls::new(Duration::from_secs(3), now), now)
}

fn sent(admit: Admit) -> u64 {
    match admit {
        Admit::Send(id) => id,
        other => panic!("not sent: {other:?}"),
    }
}

fn private() -> RunAttributes {
    [("private", "true")].into_iter().collect()
}

fn refused(code: &str) -> QueryFailure {
    QueryFailure::Refused { code: code.into() }
}

fn info(attributes: Option<serde_json::Value>) -> Value {
    let mut info = json!({"startedAt": "s", "playtimeSeconds": 60, "totalPlaytimeSeconds": 120});
    if let Some(attributes) = attributes {
        info["attributes"] = attributes;
    }
    info
}

#[test]
fn a_set_is_answered_with_every_attribute() {
    let (mut calls, now) = calls();
    let id = sent(calls.admit(Set, now));
    let answer = calls.resolve(id, Ok(json!({"attributes": {"private": "true"}})), now);
    assert_eq!(answer, Some(MenuAnswer::RunAttributes(private())));
    let later = now + SET_GAP;
    let id = sent(calls.admit(Set, later));
    let answer = calls.resolve(id, Ok(json!({"scheduled": true})), later);
    assert_eq!(answer, Some(failed(Set, QueryFailure::Unexpected)));
}

#[test]
fn an_invalid_attribute_is_refused_by_its_code_and_paths_are_ignored() {
    let (mut calls, now) = calls();
    let id = sent(calls.admit(Set, now));
    let error: ErrorObject = serde_json::from_value(json!({"code": -32000, "message": "no",
        "data": {"code": "run.invalidAttribute", "paths": ["/key"]}}))
    .unwrap();
    let answer = calls.resolve(id, Err(error), now);
    assert_eq!(answer, Some(failed(Set, refused("run.invalidAttribute"))));
}

#[test]
fn rate_limited_on_a_set_holds_back_every_kind() {
    let (mut calls, now) = calls();
    let id = sent(calls.admit(Set, now));
    let answer = calls.resolve(id, Err(ErrorObject::refused(RATE_LIMITED)), now);
    assert_eq!(answer, Some(failed(Set, refused(RATE_LIMITED))));
    let soon = now + COOLDOWN_FIRST - Duration::from_millis(1);
    for kind in [Set, Info] {
        let held = Admit::Answer(failed(kind, refused(RATE_LIMITED)));
        assert_eq!(calls.admit(kind, soon), held, "{kind:?}");
    }
    assert!(matches!(
        calls.admit(Set, now + COOLDOWN_FIRST),
        Admit::Send(_)
    ));
}

#[test]
fn session_info_carries_its_attributes_when_they_are_well_formed() {
    let (mut calls, start) = calls();
    let cases = [
        (Some(json!({"private": "true"})), Some(private())),
        (Some(json!({})), Some(RunAttributes::default())),
        (None, None),
        (Some(serde_json::Value::Null), None),
    ];
    for (n, (attributes, wanted)) in (1..).zip(cases) {
        let now = start + REFILL * n;
        let id = sent(calls.admit(Info, now));
        let Some(MenuAnswer::SessionInfo(read)) = calls.resolve(id, Ok(info(attributes)), now)
        else {
            panic!("no session info");
        };
        assert_eq!(read.attributes, wanted);
        assert_eq!(read.playtime, Duration::from_secs(60));
    }
}

#[test]
fn a_malformed_attribute_map_makes_session_info_unexpected() {
    let (mut calls, start) = calls();
    for (n, attributes) in (1..).zip([json!({"private": true}), json!(["private"])]) {
        let now = start + REFILL * n;
        let id = sent(calls.admit(Info, now));
        let answer = calls.resolve(id, Ok(info(Some(attributes))), now);
        assert_eq!(answer, Some(failed(Info, QueryFailure::Unexpected)));
    }
}

#[test]
fn set_run_attribute_is_held_to_ten_per_second() {
    let (mut calls, start) = calls();
    // Rested, so the run's budget never gets in the way.
    let now = start + REFILL * 60;
    let id = sent(calls.admit(Set, now));
    calls.resolve(id, Ok(json!({"attributes": {}})), now);
    let soon = now + SET_GAP - Duration::from_millis(1);
    let held = Admit::Answer(failed(Set, refused(RATE_LIMITED)));
    assert_eq!(calls.admit(Set, soon), held);
    // Only sets wait; the other kinds go on.
    assert!(matches!(calls.admit(Info, soon), Admit::Send(_)));
    let id = sent(calls.admit(Set, now + SET_GAP));
    calls.resolve(id, Ok(json!({"attributes": {}})), now + SET_GAP);
    assert_eq!(SET_GAP, Duration::from_millis(100));
    // And a set uses the run's budget like any query.
    let (mut calls, now) = self::calls();
    for n in 0..HUD_BURST {
        let at = now + SET_GAP * n;
        let id = sent(calls.admit(Set, at));
        calls.resolve(id, Ok(json!({"attributes": {}})), at);
    }
    let after = now + SET_GAP * HUD_BURST;
    assert_eq!(calls.admit(Set, after), held);
}
