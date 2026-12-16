//! The boundary `sessionInfo` against the HUD's own limits, and the HUD state's watch.

use std::time::Duration;

use lapis_ipc_types::ErrorObject;
use serde_json::{json, Value};

use super::*;
use crate::query::{MenuAnswer, QueryFailure};
use crate::rpc::{failed, COOLDOWN_FIRST, REFILL};

const TIMEOUT: Duration = Duration::from_secs(3);
const INFO: MenuRequestKind = MenuRequestKind::SessionInfo;

fn calls() -> (Calls, Instant) {
    let now = Instant::now();
    (Calls::new(TIMEOUT, now), now)
}

fn sent(admit: Admit) -> u64 {
    match admit {
        Admit::Send(id) => id,
        other => panic!("not sent: {other:?}"),
    }
}

fn refused() -> Result<Value, ErrorObject> {
    Err(ErrorObject::refused("ipc.rateLimited"))
}

fn info() -> Value {
    json!({"startedAt": "s", "playtimeSeconds": 1, "totalPlaytimeSeconds": 2})
}

#[test]
fn a_held_back_boundary_waits_for_the_cooldown() {
    let (mut calls, now) = calls();
    let id = sent(calls.admit(MenuRequestKind::AchievementSummary, now));
    assert!(calls.resolve(id, refused(), now).is_some());

    let mut boundary = Boundary::new(Some(3));
    assert_eq!(boundary.send(&mut calls, now), None);
    assert_eq!(boundary, Boundary::Due);
    let end = now + COOLDOWN_FIRST;
    assert_eq!(boundary.retry_at(&calls, now), Some(end));
    assert_eq!(boundary.send(&mut calls, end), Some(2));
    assert_eq!(boundary, Boundary::Done);
    assert_eq!(boundary.retry_at(&calls, end), None);
    assert_eq!(boundary.send(&mut calls, end), None);
    // Nothing to send below IPC 1.3.
    for minor in [None, Some(2)] {
        assert_eq!(Boundary::new(minor), Boundary::Done);
    }
}

#[test]
fn a_boundary_failure_is_quiet_unless_a_menu_query_joined() {
    let (mut calls, start) = calls();
    let at = |n: u32| start + REFILL * (n * 10);
    let id = sent(calls.admit_quiet(INFO, at(1)));
    assert!(calls.waits(id));
    assert_eq!(calls.resolve(id, refused(), at(1)), None);
    assert!(!calls.waits(id));

    let id = sent(calls.admit_quiet(INFO, at(2)));
    assert_eq!(calls.admit(INFO, at(2)), Admit::Drop);
    let limited = QueryFailure::Refused {
        code: "ipc.rateLimited".into(),
    };
    assert_eq!(
        calls.resolve(id, refused(), at(2)),
        Some(failed(INFO, limited))
    );

    // A result is heard either way.
    let id = sent(calls.admit_quiet(INFO, at(3)));
    let answer = calls.resolve(id, Ok(info()), at(3));
    assert!(matches!(answer, Some(MenuAnswer::SessionInfo(_))));

    sent(calls.admit_quiet(INFO, at(4)));
    assert!(calls.expired(at(4) + TIMEOUT).is_empty());
    sent(calls.admit_quiet(INFO, at(5)));
    assert_eq!(calls.admit(INFO, at(5)), Admit::Drop);
    let timed_out = calls.expired(at(5) + TIMEOUT);
    assert_eq!(timed_out, [failed(INFO, QueryFailure::TimedOut)]);

    sent(calls.admit_quiet(INFO, at(6)));
    assert!(calls.lost().is_empty());
    sent(calls.admit_quiet(INFO, at(7)));
    assert_eq!(calls.admit(INFO, at(7)), Admit::Drop);
    assert_eq!(calls.lost(), [failed(INFO, QueryFailure::Lost)]);
}

#[test]
fn the_boundary_takes_one_token() {
    let (mut calls, now) = calls();
    let mut boundary = Boundary::new(Some(3));
    assert_eq!(boundary.send(&mut calls, now), Some(1));
    let summary = MenuRequestKind::AchievementSummary;
    let snapshot = MenuRequestKind::TakeSnapshot;
    let set = MenuRequestKind::SetRunAttribute;
    let first = sent(calls.admit(summary, now));
    let snap = sent(calls.admit(snapshot, now));
    sent(calls.admit(set, now));
    assert!(calls.resolve(first, Ok(json!({})), now).is_some());
    sent(calls.admit(summary, now));
    // Four after the boundary: the sixth of the burst is held back.
    assert!(calls
        .resolve(snap, Ok(json!({"scheduled": true})), now)
        .is_some());
    let limited = QueryFailure::Refused {
        code: "ipc.rateLimited".into(),
    };
    assert_eq!(
        calls.admit(snapshot, now),
        Admit::Answer(failed(snapshot, limited))
    );
    assert_eq!(calls.free_at(now), now + REFILL);
}

#[test]
fn the_watch_settles_once_per_connection_from_ipc_1_3() {
    let mut watch = ArrivalWatch::default();
    assert!(!watch.ended());
    for minor in [None, Some(2)] {
        watch.connected(minor);
        assert!(!watch.ended(), "{minor:?}");
    }
    watch.connected(Some(3));
    assert!(watch.ended());
    assert!(!watch.ended());

    watch.connected(Some(3));
    watch.told_saves();
    assert!(!watch.ended());

    watch.connected(Some(4));
    watch.disconnected();
    assert!(!watch.ended());
}
