use super::*;
use crate::{HudOptions, Rarity};

const fn secs(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn achievement(name: &str) -> AchievementUnlock {
    AchievementUnlock {
        api_name: name.into(),
        ..Default::default()
    }
}

fn unlock(name: &str) -> ClientEvent {
    ClientEvent::AchievementUnlocked(achievement(name))
}

fn connected() -> ClientEvent {
    ClientEvent::Connected {
        game_id: "game-1".into(),
    }
}

fn names<'a>(unlocks: impl Iterator<Item = &'a AchievementUnlock>) -> Vec<String> {
    unlocks.map(|unlock| unlock.api_name.clone()).collect()
}

#[test]
fn the_session_starts_at_the_first_connection_and_survives_reconnects() {
    let mut log = SessionLog::default();
    assert_eq!(log.started_at(), None);
    log.observe(&ClientEvent::Disconnected, secs(1));
    assert_eq!(log.started_at(), None);
    log.observe(&connected(), secs(3));
    log.observe(&ClientEvent::Disconnected, secs(10));
    log.observe(&connected(), secs(12));
    assert_eq!(log.started_at(), Some(secs(3)));
}

#[test]
fn recent_unlocks_are_newest_first_deduplicated_and_bounded() {
    let mut log = SessionLog::default();
    for n in 0..12 {
        log.observe(&unlock(&format!("a{n}")), secs(n));
    }
    assert_eq!(log.recent().len(), RECENT_LIMIT);
    let recent = names(log.recent());
    assert_eq!(recent.first().map(String::as_str), Some("a11"));
    assert_eq!(recent.last().map(String::as_str), Some("a2"));

    log.observe(&unlock("a5"), secs(20));
    let recent = names(log.recent());
    assert_eq!(recent.len(), RECENT_LIMIT);
    assert_eq!(recent[0], "a5");
    assert_eq!(recent.iter().filter(|name| *name == "a5").count(), 1);
}

#[test]
fn without_engine_answers_engine_fields_are_unavailable() {
    let mut hud = HudState::new(HudOptions::default());
    let answers = MenuAnswers::new(false);
    let before = QuickMenu::build(&hud, &answers, secs(1));
    assert_eq!(before.session_playtime, None);
    assert_eq!(before.title, None);

    hud.apply(connected(), secs(10));
    for n in 0..7 {
        hud.apply(unlock(&format!("a{n}")), secs(11 + n));
    }
    let menu = QuickMenu::build(&hud, &answers, secs(100));
    assert_eq!(menu.title.as_deref(), Some("game-1"));
    assert_eq!(menu.session_playtime, Some(secs(90)));
    assert_eq!(menu.total_playtime, None);
    assert_eq!(menu.progress, None);
    assert_eq!(menu.in_progress, None);
    assert_eq!(menu.snapshot, SnapshotState::Unavailable);
    assert_eq!(names(menu.recent.iter()), ["a6", "a5", "a4", "a3", "a2"]);
}

#[test]
fn engine_answers_take_precedence() {
    let mut hud = HudState::new(HudOptions::default());
    hud.apply(connected(), secs(10));
    hud.apply(unlock("local"), secs(11));
    let mut answers = MenuAnswers::new(true);
    answers.apply(MenuAnswer::SessionInfo(SessionInfo {
        started_at: Some("2026-12-15T10:00:00Z".into()),
        playtime: secs(600),
        total_playtime: secs(36_000),
        game_name: Some("A Game".into()),
    }));
    let in_progress = vec![InProgress {
        api_name: "p".into(),
        title: None,
        current: 3,
        max: 10,
    }];
    let rare = AchievementUnlock {
        rarity: Some(Rarity::Rare),
        ..achievement("engine")
    };
    answers.apply(MenuAnswer::AchievementSummary(AchievementSummary {
        unlocked: 4,
        total: 40,
        recent: vec![rare],
        in_progress: in_progress.clone(),
    }));
    let menu = QuickMenu::build(&hud, &answers, secs(20));
    assert_eq!(menu.title.as_deref(), Some("A Game"));
    assert_eq!(menu.session_playtime, Some(secs(600)));
    assert_eq!(menu.total_playtime, Some(secs(36_000)));
    let progress = Progress {
        unlocked: 4,
        total: 40,
    };
    assert_eq!(menu.progress, Some(progress));
    assert_eq!(menu.in_progress, Some(in_progress));
    assert_eq!(names(menu.recent.iter()), ["engine"]);
    assert_eq!(menu.snapshot, SnapshotState::Ready);
}

#[test]
fn snapshot_state_machine() {
    let mut unavailable = MenuAnswers::new(false);
    assert!(!unavailable.snapshot_requested());
    assert_eq!(unavailable.snapshot(), SnapshotState::Unavailable);

    let mut answers = MenuAnswers::new(true);
    assert_eq!(answers.snapshot(), SnapshotState::Ready);
    assert!(answers.snapshot_requested());
    assert_eq!(answers.snapshot(), SnapshotState::Requested);
    assert!(!answers.snapshot_requested());
    answers.apply(MenuAnswer::SnapshotScheduled);
    assert_eq!(answers.snapshot(), SnapshotState::Scheduled);
    assert!(answers.snapshot_requested());
    answers.apply(MenuAnswer::SnapshotFailed);
    assert_eq!(answers.snapshot(), SnapshotState::Failed);
    assert!(answers.snapshot_requested());
    assert_eq!(answers.snapshot(), SnapshotState::Requested);
}

#[test]
fn no_queries_supports_nothing() {
    let mut source = NoQueries;
    for kind in [
        MenuRequestKind::SessionInfo,
        MenuRequestKind::AchievementSummary,
        MenuRequestKind::TakeSnapshot,
    ] {
        assert!(!source.supports(kind));
    }
    source.request(MenuRequest::TakeSnapshot { label: None });
    let request = MenuRequest::TakeSnapshot { label: None };
    assert_eq!(request.kind(), MenuRequestKind::TakeSnapshot);
}
