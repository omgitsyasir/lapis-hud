use std::time::Duration;

use lapis_ipc_types::ErrorObject;
use serde_json::json;

use super::*;
use crate::query::MenuRequestKind::{
    AchievementSummary as Summary, SessionInfo as Info, TakeSnapshot as Snap,
};

const TIMEOUT: Duration = Duration::from_secs(3);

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

fn refused(kind: MenuRequestKind, code: &str) -> Admit {
    Admit::Answer(failed(kind, QueryFailure::Refused { code: code.into() }))
}

fn error(code: i64, data: Option<&str>) -> Result<Value, ErrorObject> {
    let mut error = ErrorObject::plain(code, "no");
    if let Some(data) = data {
        error = ErrorObject {
            code,
            ..ErrorObject::refused(data)
        };
    }
    Err(error)
}

#[test]
fn ids_count_up_from_1_and_a_kind_waits_once() {
    let (mut calls, now) = calls();
    assert_eq!(sent(calls.admit(Info, now)), 1);
    assert_eq!(calls.admit(Info, now), Admit::Drop);
    assert_eq!(sent(calls.admit(Summary, now)), 2);
    assert_eq!(sent(calls.admit(Snap, now)), 3);
    assert!(calls.resolve(1, Ok(json!({})), now).is_some());
    assert_eq!(sent(calls.admit(Info, now)), 4);
}

#[test]
fn results_are_read_by_the_kind_asked() {
    let (mut calls, start) = calls();
    // Far enough on that the limits never get in the way.
    let now = start + REFILL * 60;
    let info = json!({"startedAt": "s", "playtimeSeconds": 60, "totalPlaytimeSeconds": 120});
    let id = sent(calls.admit(Info, now));
    let Some(MenuAnswer::SessionInfo(read)) = calls.resolve(id, Ok(info), now) else {
        panic!("no session info");
    };
    assert_eq!(
        (read.playtime, read.game_name),
        (Duration::from_secs(60), None)
    );

    let id = sent(calls.admit(Snap, now));
    let scheduled = calls.resolve(id, Ok(json!({"scheduled": true})), now);
    assert_eq!(scheduled, Some(MenuAnswer::SnapshotScheduled));
    for (n, odd) in (1..).zip([json!({"scheduled": false}), json!({}), json!(null)]) {
        let now = now + REFILL * n;
        let id = sent(calls.admit(Snap, now));
        let answer = calls.resolve(id, Ok(odd), now);
        assert_eq!(answer, Some(failed(Snap, QueryFailure::Unexpected)));
    }
    let now = now + REFILL * 10;
    let id = sent(calls.admit(Summary, now));
    let answer = calls.resolve(id, Ok(json!({"unlocked": "2"})), now);
    assert_eq!(answer, Some(failed(Summary, QueryFailure::Unexpected)));
}

#[test]
fn errors_are_told_apart() {
    let cases = [
        (error(-32601, None), QueryFailure::Unsupported),
        (
            error(-32000, Some("ipc.runOver")),
            QueryFailure::Refused {
                code: "ipc.runOver".into(),
            },
        ),
        (
            error(-32000, None),
            QueryFailure::Refused {
                code: "-32000".into(),
            },
        ),
        (
            error(-32602, None),
            QueryFailure::Refused {
                code: "-32602".into(),
            },
        ),
    ];
    for (body, failure) in cases {
        let (mut calls, now) = calls();
        let id = sent(calls.admit(Info, now));
        assert_eq!(calls.resolve(id, body, now), Some(failed(Info, failure)));
    }
}

#[test]
fn an_answer_nobody_waits_for_is_dropped() {
    let (mut calls, now) = calls();
    assert_eq!(calls.resolve(1, Ok(json!({})), now), None);
    let id = sent(calls.admit(Info, now));
    assert!(calls.resolve(id, Ok(json!({})), now).is_some());
    assert_eq!(calls.resolve(id, Ok(json!({})), now), None);
}

#[test]
fn the_burst_then_one_a_second() {
    let (mut calls, now) = calls();
    let kinds = [Info, Summary, Snap];
    for n in 0..HUD_BURST {
        let kind = kinds[n as usize % 3];
        let id = sent(calls.admit(kind, now));
        calls.resolve(id, Ok(json!({})), now);
    }
    assert_eq!(calls.admit(Info, now), refused(Info, RATE_LIMITED));
    let later = now + REFILL;
    let id = sent(calls.admit(Info, later));
    calls.resolve(id, Ok(json!({})), later);
    assert_eq!(calls.admit(Info, later), refused(Info, RATE_LIMITED));
    // A long pause refills the burst, and no more.
    let rested = later + REFILL * 60;
    for _ in 0..HUD_BURST {
        let id = sent(calls.admit(Info, rested));
        calls.resolve(id, Ok(json!({})), rested);
    }
    assert_eq!(calls.admit(Info, rested), refused(Info, RATE_LIMITED));
}

#[test]
fn rate_limited_cools_down_doubling_until_a_success() {
    let (mut calls, mut now) = calls();
    for expected in [2, 4, 8, 16, 30, 30] {
        let id = sent(calls.admit(Info, now));
        calls.resolve(id, error(-32000, Some(RATE_LIMITED)), now);
        let cooldown = Duration::from_secs(expected);
        let almost = now + cooldown - Duration::from_millis(1);
        assert_eq!(
            calls.admit(Info, almost),
            refused(Info, RATE_LIMITED),
            "{expected}"
        );
        now += cooldown;
    }
    let id = sent(calls.admit(Info, now));
    calls.resolve(id, Ok(json!({})), now);
    let id = sent(calls.admit(Info, now + REFILL));
    calls.resolve(id, error(-32000, Some(RATE_LIMITED)), now + REFILL);
    let back = now + REFILL + COOLDOWN_FIRST;
    assert!(matches!(calls.admit(Info, back), Admit::Send(_)));
}

#[test]
fn waiting_queries_time_out_or_are_lost() {
    let (mut calls, now) = calls();
    assert_eq!(calls.next_deadline(), None);
    sent(calls.admit(Info, now));
    let later = now + Duration::from_secs(1);
    let id = sent(calls.admit(Summary, later));
    assert_eq!(calls.next_deadline(), Some(now + TIMEOUT));
    assert_eq!(
        calls.expired(now + TIMEOUT),
        [failed(Info, QueryFailure::TimedOut)]
    );
    assert_eq!(calls.next_deadline(), Some(later + TIMEOUT));
    sent(calls.admit(Snap, later));
    let lost = calls.lost();
    assert_eq!(
        lost,
        [
            failed(Summary, QueryFailure::Lost),
            failed(Snap, QueryFailure::Lost)
        ]
    );
    assert_eq!(calls.resolve(id, Ok(json!({})), later), None);
    assert_eq!(calls.next_deadline(), None);
}

#[test]
fn a_cancelled_query_is_answered_once() {
    let (mut calls, now) = calls();
    let id = sent(calls.admit(Snap, now));
    let answer = calls.cancel(id, QueryFailure::Unexpected);
    assert_eq!(answer, Some(failed(Snap, QueryFailure::Unexpected)));
    assert_eq!(calls.cancel(id, QueryFailure::Unexpected), None);
}

/// Fills the queue by hand: one query of each kind waits at most, so `admit` never fills it.
fn wait(calls: &mut Calls, kind: MenuRequestKind, deadline: Instant, quiet: bool) {
    let id = calls.next_id;
    calls.next_id += 1;
    calls.waiting.push(Waiting {
        id,
        kind,
        deadline,
        quiet,
    });
}

#[test]
fn a_full_queue_past_its_deadline_does_not_spin() {
    let (mut calls, start) = calls();
    let set = MenuRequestKind::SetRunAttribute;
    let kinds = [Summary, Snap, set];
    for n in 0..MAX_IN_FLIGHT {
        wait(&mut calls, kinds[n % 3], start + REFILL, n == 0);
    }
    let now = start + REFILL * 2;
    // Before the sweep the queue is full and its first deadline is gone: a retry armed now
    // fires at once and is refused again.
    assert_eq!(calls.free_at(now), now);
    assert_eq!(calls.admit_quiet(Info, now), refused(Info, RATE_LIMITED));
    let timed_out = calls.expired(now);
    assert_eq!(
        timed_out.len(),
        MAX_IN_FLIGHT - 1,
        "the quiet one answers nobody"
    );
    assert!(timed_out
        .iter()
        .all(|answer| matches!(answer, MenuAnswer::Failed { failure, .. } if *failure == QueryFailure::TimedOut)));
    assert_eq!(calls.free_at(now), now);
    assert!(matches!(calls.admit_quiet(Info, now), Admit::Send(_)));

    // Still full after the sweep: the retry waits for the first deadline left, after `now`.
    let (mut calls, start) = self::calls();
    wait(&mut calls, Summary, start + REFILL, false);
    for n in 0..MAX_IN_FLIGHT {
        wait(&mut calls, kinds[n % 3], start + REFILL * 5, false);
    }
    let now = start + REFILL * 2;
    assert_eq!(
        calls.expired(now),
        [failed(Summary, QueryFailure::TimedOut)]
    );
    assert_eq!(calls.free_at(now), start + REFILL * 5);
    assert!(calls.free_at(now) > now);
}
