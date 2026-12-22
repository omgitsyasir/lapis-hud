use super::*;

const fn secs(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

const BOTH: [MenuRequest; 2] = [MenuRequest::SessionInfo, MenuRequest::AchievementSummary];

fn all() -> MenuRefresh {
    MenuRefresh::new(|_| true)
}

fn answer_both(refresh: &mut MenuRefresh) {
    for kind in [
        MenuRequestKind::SessionInfo,
        MenuRequestKind::AchievementSummary,
    ] {
        let failure = QueryFailure::TimedOut;
        refresh.answered(&MenuAnswer::Failed { kind, failure });
    }
}

#[test]
fn opening_asks_both_and_spam_asks_once() {
    let mut refresh = all();
    assert_eq!(refresh.opened(secs(10)), BOTH);
    answer_both(&mut refresh);
    let soon = secs(10) + REASK_AFTER - Duration::from_millis(1);
    assert_eq!(refresh.opened(soon), []);
    assert_eq!(refresh.opened(secs(10) + REASK_AFTER), BOTH);
}

#[test]
fn an_open_menu_refreshes_every_ten_seconds() {
    let mut refresh = all();
    refresh.opened(secs(0));
    answer_both(&mut refresh);
    assert_eq!(refresh.due(secs(9)), []);
    assert_eq!(refresh.due(REFRESH_EVERY), BOTH);
}

#[test]
fn nothing_is_asked_while_waiting_unless_stuck() {
    let mut refresh = all();
    refresh.opened(secs(0));
    assert_eq!(refresh.opened(secs(3)), []);
    let info = crate::SessionInfo {
        started_at: String::new(),
        playtime: secs(0),
        total_playtime: secs(0),
        game_name: None,
        game_icon_path: None,
        attributes: None,
    };
    refresh.answered(&MenuAnswer::SessionInfo(info));
    assert_eq!(refresh.opened(secs(3)), [MenuRequest::SessionInfo]);
    // The summary never came back.
    assert_eq!(
        refresh.opened(STUCK_AFTER),
        [MenuRequest::AchievementSummary]
    );
}

#[test]
fn an_engine_without_the_queries_is_asked_no_more_until_a_new_connection() {
    let mut refresh = all();
    refresh.opened(secs(0));
    let kind = MenuRequestKind::TakeSnapshot;
    refresh.answered(&MenuAnswer::Failed {
        kind,
        failure: QueryFailure::Unsupported,
    });
    assert_eq!(refresh.opened(secs(60)), []);
    assert_eq!(refresh.due(secs(60)), []);
    refresh.connected();
    assert_eq!(refresh.opened(secs(60)), BOTH);
}

#[test]
fn what_the_source_cannot_ask_is_never_scheduled() {
    let mut refresh = MenuRefresh::new(|kind| kind == MenuRequestKind::AchievementSummary);
    assert_eq!(refresh.opened(secs(0)), [MenuRequest::AchievementSummary]);
    let mut none = MenuRefresh::new(|_| false);
    assert_eq!(none.opened(secs(0)), []);
    none.connected();
    assert_eq!(none.due(secs(100)), []);
}

#[test]
fn a_set_the_engine_does_not_know_leaves_the_queries_alone() {
    let mut refresh = all();
    let kind = MenuRequestKind::SetRunAttribute;
    let failure = QueryFailure::Unsupported;
    refresh.answered(&MenuAnswer::Failed { kind, failure });
    assert_eq!(refresh.opened(secs(0)), BOTH);
    let attributes = crate::RunAttributes::default();
    refresh.answered(&MenuAnswer::RunAttributes(attributes));
    answer_both(&mut refresh);
    assert_eq!(refresh.opened(secs(3)), BOTH);
}
