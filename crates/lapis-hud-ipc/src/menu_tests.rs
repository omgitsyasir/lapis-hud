use super::*;
use crate::{
    ClientEvent, HudOptions, MenuRequest, NoQueries, QuickMenuSource, Rarity, SyncDataset,
    SyncState, RECENT_LIMIT,
};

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

fn connected(platform: Option<&str>) -> ClientEvent {
    ClientEvent::Connected {
        game_id: "game-1".into(),
        platform: platform.map(str::to_owned),
        protocol_minor: None,
    }
}

fn names<'a>(unlocks: impl Iterator<Item = &'a AchievementUnlock>) -> Vec<String> {
    unlocks.map(|unlock| unlock.api_name.clone()).collect()
}

fn info() -> SessionInfo {
    SessionInfo {
        started_at: "2026-12-15T10:00:00Z".into(),
        playtime: secs(600),
        total_playtime: secs(36_000),
        game_name: Some("A Game".into()),
        game_icon_path: None,
        attributes: None,
    }
}

fn failed(kind: MenuRequestKind, failure: QueryFailure) -> MenuAnswer {
    MenuAnswer::Failed { kind, failure }
}

fn refused(code: &str) -> QueryFailure {
    QueryFailure::Refused { code: code.into() }
}

fn live() -> HudState {
    let mut hud = HudState::new(HudOptions::default());
    hud.apply(connected(Some("steam")), secs(10));
    hud
}

#[test]
fn the_session_log_starts_at_the_first_connection_and_survives_reconnects() {
    let mut log = crate::SessionLog::default();
    assert_eq!(log.started_at(), None);
    log.observe(&ClientEvent::Disconnected, secs(1));
    assert_eq!(log.started_at(), None);
    log.observe(&connected(None), secs(3));
    log.observe(&ClientEvent::Disconnected, secs(10));
    log.observe(&connected(None), secs(12));
    assert_eq!(log.started_at(), Some(secs(3)));
    for n in 0..12 {
        log.observe(&unlock(&format!("a{n}")), secs(n));
    }
    log.observe(&unlock("a5"), secs(20));
    let recent = names(log.recent());
    assert_eq!(recent.len(), RECENT_LIMIT);
    assert_eq!((recent[0].as_str(), recent[9].as_str()), ("a5", "a2"));
}

#[test]
fn without_a_source_engine_fields_are_unavailable() {
    let mut hud = HudState::new(HudOptions::default());
    let answers = MenuAnswers::new(|kind| NoQueries.supports(kind));
    let before = QuickMenu::build(&hud, &answers, secs(1));
    assert_eq!((before.session_playtime, before.title), (None, None));

    hud.apply(connected(None), secs(10));
    for n in 0..7 {
        hud.apply(unlock(&format!("a{n}")), secs(11 + n));
    }
    let menu = QuickMenu::build(&hud, &answers, secs(100));
    assert_eq!(menu.id.as_deref(), Some("game-1"));
    // The raw id is never shown in place of the game's name.
    assert_eq!(menu.title, None);
    assert_eq!(menu.platform, None);
    assert_eq!(menu.session_playtime, Some(secs(90)));
    assert_eq!(menu.total_playtime, Fetched::Unavailable);
    assert_eq!(menu.progress, Fetched::Unavailable);
    assert_eq!(menu.in_progress, Fetched::Unavailable);
    assert_eq!(menu.snapshot, SnapshotState::Unavailable);
    assert_eq!(names(menu.recent.iter()), ["a6", "a5", "a4", "a3", "a2"]);
}

#[test]
fn the_session_icon_path_reaches_the_menu() {
    let mut answers = MenuAnswers::new(|_| true);
    let mut info = info();
    info.game_icon_path = Some(std::path::PathBuf::from("/icons/game.png"));
    answers.apply(MenuAnswer::SessionInfo(info));
    let menu = QuickMenu::build(&live(), &answers, secs(20));
    assert_eq!(
        menu.game_icon_path.as_deref(),
        Some(std::path::Path::new("/icons/game.png"))
    );
}

#[test]
fn values_load_while_connected_then_are_known() {
    let mut answers = MenuAnswers::new(|_| true);
    let offline = QuickMenu::build(&HudState::default(), &answers, secs(1));
    assert_eq!(offline.total_playtime, Fetched::Unavailable);

    let hud = live();
    let loading = QuickMenu::build(&hud, &answers, secs(20));
    assert_eq!(loading.platform.as_deref(), Some("steam"));
    assert_eq!(loading.total_playtime, Fetched::Loading);
    assert_eq!(loading.progress, Fetched::Loading);
    assert_eq!(loading.in_progress, Fetched::Loading);

    answers.apply(MenuAnswer::SessionInfo(info()));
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
    assert_eq!(menu.id.as_deref(), Some("game-1"));
    assert_eq!(menu.title.as_deref(), Some("A Game"));
    assert_eq!(menu.session_playtime, Some(secs(600)));
    assert_eq!(menu.total_playtime, Fetched::Known(secs(36_000)));
    let progress = Progress {
        unlocked: 4,
        total: 40,
    };
    assert_eq!(menu.progress, Fetched::Known(progress));
    assert_eq!(menu.in_progress, Fetched::Known(in_progress));
    assert_eq!(names(menu.recent.iter()), ["engine"]);
    assert_eq!(menu.snapshot, SnapshotState::Ready);
}

#[test]
fn a_failure_keeps_what_is_known_and_ends_loading() {
    let hud = live();
    let mut answers = MenuAnswers::new(|_| true);
    answers.apply(MenuAnswer::SessionInfo(info()));
    answers.apply(failed(
        MenuRequestKind::SessionInfo,
        refused("ipc.rateLimited"),
    ));
    let summary = MenuRequestKind::AchievementSummary;
    answers.apply(failed(summary, QueryFailure::TimedOut));
    let menu = QuickMenu::build(&hud, &answers, secs(20));
    assert_eq!(menu.total_playtime, Fetched::Known(secs(36_000)));
    assert_eq!(menu.progress, Fetched::Unavailable);
    // A new connection asks again.
    answers.connected(None);
    let menu = QuickMenu::build(&hud, &answers, secs(20));
    assert_eq!(menu.progress, Fetched::Loading);
}

#[test]
fn an_engine_without_the_queries_makes_all_three_unavailable_until_reconnected() {
    let hud = live();
    let mut answers = MenuAnswers::new(|_| true);
    answers.apply(failed(
        MenuRequestKind::SessionInfo,
        QueryFailure::Unsupported,
    ));
    let menu = QuickMenu::build(&hud, &answers, secs(20));
    assert_eq!(menu.total_playtime, Fetched::Unavailable);
    assert_eq!(menu.in_progress, Fetched::Unavailable);
    assert_eq!(menu.snapshot, SnapshotState::Unavailable);
    assert!(!answers.snapshot_requested());

    answers.connected(None);
    assert_eq!(answers.snapshot(), &SnapshotState::Ready);
    assert_eq!(
        QuickMenu::build(&hud, &answers, secs(20)).progress,
        Fetched::Loading
    );
}

#[test]
fn snapshot_state_machine() {
    let mut unavailable = MenuAnswers::new(|_| false);
    assert!(!unavailable.snapshot_requested());
    assert_eq!(unavailable.snapshot(), &SnapshotState::Unavailable);

    let mut answers = MenuAnswers::new(|_| true);
    assert_eq!(answers.snapshot(), &SnapshotState::Ready);
    let snapshot = MenuRequestKind::TakeSnapshot;
    let ends = [
        (MenuAnswer::SnapshotScheduled, SnapshotState::Scheduled),
        (
            failed(snapshot, refused("ipc.runOver")),
            SnapshotState::Refused {
                code: "ipc.runOver".into(),
            },
        ),
        (
            failed(snapshot, QueryFailure::TimedOut),
            SnapshotState::NoAnswer,
        ),
        (
            failed(snapshot, QueryFailure::Lost),
            SnapshotState::NoAnswer,
        ),
    ];
    for (answer, state) in ends {
        assert!(answers.snapshot_requested());
        assert_eq!(answers.snapshot(), &SnapshotState::Requested);
        assert!(!answers.snapshot_requested());
        answers.apply(answer);
        assert_eq!(answers.snapshot(), &state);
    }
    assert!(answers.snapshot_requested());
    answers.snapshot_not_sent();
    assert_eq!(answers.snapshot(), &SnapshotState::NoAnswer);
    // A late answer changes nothing once settled.
    answers.apply(MenuAnswer::SnapshotScheduled);
    assert_eq!(answers.snapshot(), &SnapshotState::NoAnswer);
}

#[test]
fn an_unsupported_snapshot_answer_settles_a_requested_one() {
    let mut answers = MenuAnswers::new(|_| true);
    assert!(answers.snapshot_requested());
    answers.apply(failed(
        MenuRequestKind::SessionInfo,
        QueryFailure::Unsupported,
    ));
    assert_eq!(answers.snapshot(), &SnapshotState::Requested);
    answers.apply(failed(
        MenuRequestKind::TakeSnapshot,
        QueryFailure::Unsupported,
    ));
    assert_eq!(answers.snapshot(), &SnapshotState::Unavailable);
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
    let request = MenuRequest::TakeSnapshot { label: None };
    assert_eq!(request.kind(), MenuRequestKind::TakeSnapshot);
    assert!(!source.request(request));
}

#[test]
fn the_menu_shows_the_latest_saves_state() {
    let answers = MenuAnswers::new(|_| true);
    let mut hud = live();
    assert_eq!(QuickMenu::build(&hud, &answers, secs(11)).saves_sync, None);

    let sync = |state, dataset| {
        ClientEvent::SyncStateChanged(crate::SyncUpdate {
            state,
            dataset: Some(dataset),
            remote: Some("My bucket".into()),
            code: None,
        })
    };
    hud.apply(sync(SyncState::Synced, SyncDataset::Saves), secs(12));
    let synced = SavesSync {
        state: SyncState::Synced,
        remote: Some("My bucket".into()),
        code: None,
    };
    let menu = QuickMenu::build(&hud, &answers, secs(12));
    assert_eq!(menu.saves_sync.as_ref(), Some(&synced));

    hud.apply(sync(SyncState::Syncing, SyncDataset::Playtime), secs(13));
    hud.apply(ClientEvent::Disconnected, secs(14));
    let menu = QuickMenu::build(&hud, &answers, secs(14));
    assert_eq!(menu.saves_sync, Some(synced));
}
