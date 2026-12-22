//! Opening, closing and asking, with a source that records what it is asked.

use std::sync::{Arc, Mutex};

use lapis_hud_ipc::{
    ClientEvent, Fetched, MenuRequestKind, SnapshotState, REASK_AFTER, REFRESH_EVERY,
};

use super::*;

#[derive(Debug, Default)]
struct FakeSource {
    supported: Vec<MenuRequestKind>,
    asked: Arc<Mutex<Vec<MenuRequest>>>,
    /// Refuses every request, as a full queue does.
    full: bool,
}

impl QuickMenuSource for FakeSource {
    fn supports(&self, kind: MenuRequestKind) -> bool {
        self.supported.contains(&kind)
    }

    fn request(&mut self, request: MenuRequest) -> bool {
        if !self.full {
            self.asked.lock().unwrap().push(request);
        }
        !self.full
    }
}

const ALL: [MenuRequestKind; 3] = [
    MenuRequestKind::SessionInfo,
    MenuRequestKind::AchievementSummary,
    MenuRequestKind::TakeSnapshot,
];

const BOTH: [MenuRequest; 2] = [MenuRequest::SessionInfo, MenuRequest::AchievementSummary];
const ZERO: Duration = Duration::ZERO;

type Log = Arc<Mutex<Vec<MenuRequest>>>;

fn faked_with(supported: &[MenuRequestKind], full: bool) -> (MenuController, Log) {
    let source = FakeSource {
        supported: supported.to_vec(),
        full,
        ..FakeSource::default()
    };
    let asked = source.asked.clone();
    let menu = MenuController::new(Setting::On(default_hotkey()), Box::new(source));
    (menu, asked)
}

fn faked(supported: &[MenuRequestKind]) -> (MenuController, Log) {
    faked_with(supported, false)
}

/// Takes what was asked so far.
fn asked(log: &Log) -> Vec<MenuRequest> {
    std::mem::take(&mut *log.lock().unwrap())
}

fn secs(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn live() -> HudState {
    let mut hud = HudState::default();
    let connected = ClientEvent::Connected {
        game_id: "game".into(),
        platform: None,
        protocol_minor: None,
    };
    hud.apply(connected, secs(10));
    hud
}

fn answer_both(menu: &mut MenuController, failure: QueryFailure) {
    for kind in [
        MenuRequestKind::SessionInfo,
        MenuRequestKind::AchievementSummary,
    ] {
        let failure = failure.clone();
        menu.answer(MenuAnswer::Failed { kind, failure });
    }
}

#[test]
fn toggle_opens_and_closes_and_holds_toasts() {
    let mut hud = HudState::default();
    let mut menu = MenuController::default();
    menu.input(MenuInput::Toggle, &mut hud, ZERO);
    assert!(menu.is_open() && hud.is_held());
    menu.input(MenuInput::Toggle, &mut hud, ZERO);
    assert!(!menu.is_open() && !hud.is_held());
    menu.input(MenuInput::Toggle, &mut hud, ZERO);
    menu.input(MenuInput::Dismiss, &mut hud, ZERO);
    assert!(!menu.is_open() && !hud.is_held());
}

#[test]
fn dismiss_activate_and_ticks_do_nothing_when_closed() {
    let mut hud = HudState::default();
    let (mut menu, log) = faked(&ALL);
    menu.input(MenuInput::Dismiss, &mut hud, ZERO);
    menu.input(MenuInput::Activate, &mut hud, ZERO);
    menu.tick(secs(60));
    assert!(!menu.is_open() && !hud.is_held());
    assert_eq!(asked(&log), []);
    assert_eq!(menu.view(&hud, ZERO), None);
}

#[test]
fn opening_asks_both_but_only_what_the_source_supports() {
    let mut hud = HudState::default();
    let (mut menu, log) = faked(&[]);
    menu.open(&mut hud, ZERO);
    assert_eq!(asked(&log), []);

    let (mut menu, log) = faked(&ALL);
    menu.open(&mut hud, ZERO);
    assert_eq!(asked(&log), BOTH);
    // Opening what is open asks nothing more.
    menu.open(&mut hud, ZERO);
    assert_eq!(asked(&log), []);
}

#[test]
fn an_open_menu_refreshes_every_ten_seconds() {
    let mut hud = HudState::default();
    let (mut menu, log) = faked(&ALL);
    menu.open(&mut hud, ZERO);
    asked(&log);
    answer_both(&mut menu, QueryFailure::TimedOut);
    menu.tick(REFRESH_EVERY - Duration::from_millis(1));
    assert_eq!(asked(&log), []);
    menu.tick(REFRESH_EVERY);
    assert_eq!(asked(&log), BOTH);
}

#[test]
fn toggling_over_and_over_asks_once() {
    let mut hud = HudState::default();
    let (mut menu, log) = faked(&ALL);
    for n in 0..10 {
        menu.input(MenuInput::Toggle, &mut hud, Duration::from_millis(n * 100));
    }
    assert_eq!(asked(&log), BOTH);
    answer_both(&mut menu, QueryFailure::TimedOut);
    menu.input(MenuInput::Toggle, &mut hud, REASK_AFTER);
    assert_eq!(asked(&log), BOTH);
}

#[test]
fn an_engine_before_ipc_1_1_is_asked_no_more() {
    let mut hud = live();
    let (mut menu, log) = faked(&ALL);
    menu.open(&mut hud, secs(10));
    asked(&log);
    answer_both(&mut menu, QueryFailure::Unsupported);
    menu.tick(secs(60));
    menu.input(MenuInput::Activate, &mut hud, secs(60));
    assert_eq!(asked(&log), []);
    let view = menu.view(&hud, secs(60)).unwrap().menu;
    assert_eq!(view.total_playtime, Fetched::Unavailable);
    assert_eq!(view.progress, Fetched::Unavailable);
    assert_eq!(view.snapshot, SnapshotState::Unavailable);

    // Another engine may know them.
    menu.connected(None);
    menu.tick(secs(70));
    assert_eq!(asked(&log), BOTH);
}

#[test]
fn values_load_then_show_in_whole_minutes() {
    let mut hud = live();
    let (mut menu, _log) = faked(&ALL);
    menu.open(&mut hud, secs(10));
    let view = menu.view(&hud, secs(10)).unwrap().menu;
    assert_eq!(view.total_playtime, Fetched::Loading);
    menu.answer(MenuAnswer::SessionInfo(lapis_hud_ipc::SessionInfo {
        started_at: String::new(),
        playtime: secs(119),
        total_playtime: secs(3_659),
        game_name: None,
        game_icon_path: None,
        attributes: None,
    }));
    let view = menu.view(&hud, secs(10)).unwrap().menu;
    assert_eq!(view.total_playtime, Fetched::Known(secs(3_600)));
    assert_eq!(view.session_playtime, Some(secs(60)));
}

#[test]
fn take_snapshot_is_inert_without_support() {
    let mut hud = HudState::default();
    let mut menu = MenuController::default();
    menu.input(MenuInput::Toggle, &mut hud, ZERO);
    menu.input(MenuInput::Activate, &mut hud, ZERO);
    let view = menu.view(&hud, ZERO).unwrap();
    assert_eq!(view.menu.snapshot, SnapshotState::Unavailable);
}

#[test]
fn take_snapshot_is_requested_once_until_answered() {
    let mut hud = HudState::default();
    let (mut menu, log) = faked(&[MenuRequestKind::TakeSnapshot]);
    menu.input(MenuInput::Toggle, &mut hud, ZERO);
    let snapshot =
        |menu: &MenuController, hud: &HudState| menu.view(hud, ZERO).unwrap().menu.snapshot;
    assert_eq!(snapshot(&menu, &hud), SnapshotState::Ready);

    menu.input(MenuInput::Activate, &mut hud, ZERO);
    menu.input(MenuInput::Activate, &mut hud, ZERO);
    assert_eq!(asked(&log), [MenuRequest::TakeSnapshot { label: None }]);
    assert_eq!(snapshot(&menu, &hud), SnapshotState::Requested);

    menu.answer(MenuAnswer::SnapshotScheduled);
    assert_eq!(snapshot(&menu, &hud), SnapshotState::Scheduled);
    menu.input(MenuInput::Activate, &mut hud, ZERO);
    assert_eq!(asked(&log), [MenuRequest::TakeSnapshot { label: None }]);
}

#[test]
fn a_snapshot_that_cannot_be_sent_has_no_answer() {
    let mut hud = live();
    let (mut menu, _log) = faked_with(&ALL, true);
    menu.open(&mut hud, secs(10));
    menu.input(MenuInput::Activate, &mut hud, secs(10));
    let view = menu.view(&hud, secs(10)).unwrap().menu;
    assert_eq!(view.snapshot, SnapshotState::NoAnswer);
    // Data asks that could not be sent are not left loading.
    assert_eq!(view.progress, Fetched::Unavailable);
}

#[test]
fn a_disabled_hotkey_never_opens() {
    let mut hud = HudState::default();
    let mut menu = MenuController::new(Setting::Off, Box::new(NoQueries));
    menu.input(MenuInput::Toggle, &mut hud, ZERO);
    menu.open(&mut hud, ZERO);
    assert!(!menu.is_open() && !hud.is_held());
}

#[test]
fn playtime_is_shown_in_whole_minutes() {
    let mut hud = live();
    let mut menu = MenuController::default();
    menu.open(&mut hud, ZERO);

    let at = |seconds| menu.view(&hud, secs(seconds)).unwrap();
    assert_eq!(at(69).menu.session_playtime, Some(ZERO));
    assert_eq!(at(70).menu.session_playtime, Some(secs(60)));
    assert_eq!(at(189).menu.session_playtime, Some(secs(120)));
    assert_eq!(at(70).hotkey.as_deref(), Some("Ctrl+Shift+L"));
}
