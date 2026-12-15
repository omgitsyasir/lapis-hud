//! Opening, closing and asking, with a source that records what it is asked.

use std::sync::{Arc, Mutex};

use lapis_hud_ipc::{ClientEvent, SnapshotState};

use super::*;

#[derive(Debug, Default)]
struct FakeSource {
    supported: Vec<MenuRequestKind>,
    asked: Arc<Mutex<Vec<MenuRequest>>>,
}

impl QuickMenuSource for FakeSource {
    fn supports(&self, kind: MenuRequestKind) -> bool {
        self.supported.contains(&kind)
    }

    fn request(&mut self, request: MenuRequest) {
        self.asked.lock().unwrap().push(request);
    }
}

const ALL: [MenuRequestKind; 3] = [
    MenuRequestKind::SessionInfo,
    MenuRequestKind::AchievementSummary,
    MenuRequestKind::TakeSnapshot,
];

fn faked(supported: &[MenuRequestKind]) -> (MenuController, Arc<Mutex<Vec<MenuRequest>>>) {
    let source = FakeSource {
        supported: supported.to_vec(),
        ..FakeSource::default()
    };
    let asked = source.asked.clone();
    let menu = MenuController::new(Setting::On(default_hotkey()), Box::new(source));
    (menu, asked)
}

fn asked(log: &Arc<Mutex<Vec<MenuRequest>>>) -> Vec<MenuRequest> {
    log.lock().unwrap().clone()
}

#[test]
fn toggle_opens_and_closes_and_holds_toasts() {
    let mut hud = HudState::default();
    let mut menu = MenuController::default();
    menu.input(MenuInput::Toggle, &mut hud);
    assert!(menu.is_open() && hud.is_held());
    menu.input(MenuInput::Toggle, &mut hud);
    assert!(!menu.is_open() && !hud.is_held());
    menu.input(MenuInput::Toggle, &mut hud);
    menu.input(MenuInput::Dismiss, &mut hud);
    assert!(!menu.is_open() && !hud.is_held());
}

#[test]
fn dismiss_and_activate_do_nothing_when_closed() {
    let mut hud = HudState::default();
    let (mut menu, log) = faked(&ALL);
    menu.input(MenuInput::Dismiss, &mut hud);
    menu.input(MenuInput::Activate, &mut hud);
    assert!(!menu.is_open() && !hud.is_held());
    assert_eq!(asked(&log), []);
    assert_eq!(menu.view(&hud, Duration::ZERO), None);
}

#[test]
fn opening_queries_only_what_the_source_supports() {
    let mut hud = HudState::default();
    let (mut menu, log) = faked(&[]);
    menu.open(&mut hud);
    assert_eq!(asked(&log), []);

    let (mut menu, log) = faked(&ALL);
    menu.open(&mut hud);
    let both = [MenuRequest::SessionInfo, MenuRequest::AchievementSummary];
    assert_eq!(asked(&log), both);
    // Opening what is open asks nothing more.
    menu.open(&mut hud);
    assert_eq!(asked(&log).len(), 2);
}

#[test]
fn take_snapshot_is_inert_without_support() {
    let mut hud = HudState::default();
    let mut menu = MenuController::default();
    menu.input(MenuInput::Toggle, &mut hud);
    menu.input(MenuInput::Activate, &mut hud);
    let view = menu.view(&hud, Duration::ZERO).unwrap();
    assert_eq!(view.menu.snapshot, SnapshotState::Unavailable);
}

#[test]
fn take_snapshot_is_requested_once_until_answered() {
    let mut hud = HudState::default();
    let (mut menu, log) = faked(&[MenuRequestKind::TakeSnapshot]);
    menu.input(MenuInput::Toggle, &mut hud);
    let snapshot = |menu: &MenuController, hud: &HudState| {
        menu.view(hud, Duration::ZERO).unwrap().menu.snapshot
    };
    assert_eq!(snapshot(&menu, &hud), SnapshotState::Ready);

    menu.input(MenuInput::Activate, &mut hud);
    menu.input(MenuInput::Activate, &mut hud);
    assert_eq!(asked(&log), [MenuRequest::TakeSnapshot { label: None }]);
    assert_eq!(snapshot(&menu, &hud), SnapshotState::Requested);

    menu.answer(MenuAnswer::SnapshotScheduled);
    assert_eq!(snapshot(&menu, &hud), SnapshotState::Scheduled);
}

#[test]
fn a_disabled_hotkey_never_opens() {
    let mut hud = HudState::default();
    let mut menu = MenuController::new(Setting::Off, Box::new(NoQueries));
    menu.input(MenuInput::Toggle, &mut hud);
    menu.open(&mut hud);
    assert!(!menu.is_open() && !hud.is_held());
}

#[test]
fn playtime_is_shown_in_whole_minutes() {
    let mut hud = HudState::default();
    let connected = ClientEvent::Connected {
        game_id: "game".into(),
    };
    hud.apply(connected, Duration::from_secs(10));
    let mut menu = MenuController::default();
    menu.open(&mut hud);

    let at = |seconds| menu.view(&hud, Duration::from_secs(seconds)).unwrap();
    assert_eq!(at(69).menu.session_playtime, Some(Duration::ZERO));
    assert_eq!(at(70).menu.session_playtime, Some(Duration::from_secs(60)));
    assert_eq!(
        at(189).menu.session_playtime,
        Some(Duration::from_secs(120))
    );
    assert_eq!(at(70).hotkey.as_deref(), Some("Ctrl+Shift+L"));
}
