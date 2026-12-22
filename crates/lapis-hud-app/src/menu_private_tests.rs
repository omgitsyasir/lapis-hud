//! The `private` switch in the menu: focus, activation and what the view shows.

use std::sync::{Arc, Mutex};

use lapis_hud_ipc::{
    ClientEvent, Fetched, MenuRequestKind, PrivateSwitch, SessionInfo, SnapshotState, SwitchState,
};

use super::*;
use crate::hotkey::{default_hotkey, Setting};

/// Asked requests, and whether the queue is full.
type Shared = Arc<Mutex<(Vec<MenuRequest>, bool)>>;

#[derive(Debug, Default)]
struct FakeSource(Shared);

impl QuickMenuSource for FakeSource {
    fn supports(&self, _kind: MenuRequestKind) -> bool {
        true
    }

    fn request(&mut self, request: MenuRequest) -> bool {
        let mut shared = self.0.lock().unwrap();
        if !shared.1 {
            shared.0.push(request);
        }
        !shared.1
    }
}

const ZERO: Duration = Duration::ZERO;

fn live() -> HudState {
    let mut hud = HudState::default();
    let connected = ClientEvent::Connected {
        game_id: "game".into(),
        platform: None,
        protocol_minor: Some(3),
    };
    hud.apply(connected, ZERO);
    hud
}

fn attributes(pairs: &[(&str, &str)]) -> RunAttributes {
    pairs.iter().copied().collect()
}

fn info(attributes: RunAttributes) -> MenuAnswer {
    MenuAnswer::SessionInfo(SessionInfo {
        started_at: String::new(),
        playtime: ZERO,
        total_playtime: ZERO,
        game_name: None,
        game_icon_path: None,
        attributes: Some(attributes),
    })
}

/// An open menu on an engine of IPC 1.3 whose run is private.
fn opened() -> (MenuController, HudState, Shared) {
    let shared = Shared::default();
    let source = FakeSource(shared.clone());
    let mut menu = MenuController::new(Setting::On(default_hotkey()), Box::new(source));
    let mut hud = live();
    menu.connected(Some(3));
    menu.open(&mut hud, ZERO);
    menu.answer(info(attributes(&[("private", "true")])));
    shared.lock().unwrap().0.clear();
    (menu, hud, shared)
}

fn asked(shared: &Shared) -> Vec<MenuRequest> {
    std::mem::take(&mut shared.lock().unwrap().0)
}

fn set(value: Option<&str>) -> MenuRequest {
    MenuRequest::SetRunAttribute {
        key: "private".into(),
        value: value.map(str::to_owned),
    }
}

fn switch(menu: &MenuController, hud: &HudState) -> (Option<PrivateSwitch>, MenuItem) {
    let view = menu.view(hud, ZERO).unwrap();
    (view.menu.private, view.focus)
}

#[test]
fn focus_starts_on_the_button_and_up_reaches_the_switch() {
    let (mut menu, mut hud, shared) = opened();
    let on = PrivateSwitch {
        private: Fetched::Known(true),
        state: SwitchState::Ready,
    };
    assert_eq!(switch(&menu, &hud), (Some(on), MenuItem::Snapshot));
    menu.input(MenuInput::Previous, &mut hud, ZERO);
    menu.input(MenuInput::Previous, &mut hud, ZERO);
    assert_eq!(switch(&menu, &hud).1, MenuItem::Private);
    menu.input(MenuInput::Next, &mut hud, ZERO);
    assert_eq!(switch(&menu, &hud).1, MenuItem::Snapshot);
    assert_eq!(asked(&shared), []);
}

#[test]
fn activating_the_switch_flips_it_once_at_a_time() {
    let (mut menu, mut hud, shared) = opened();
    menu.input(MenuInput::Previous, &mut hud, ZERO);
    menu.input(MenuInput::Activate, &mut hud, ZERO);
    assert_eq!(asked(&shared), [set(None)]);
    menu.input(MenuInput::Activate, &mut hud, ZERO);
    assert_eq!(asked(&shared), []);
    let state = switch(&menu, &hud).0.unwrap().state;
    assert_eq!(state, SwitchState::Requested);

    menu.answer(MenuAnswer::RunAttributes(attributes(&[])));
    let off = PrivateSwitch {
        private: Fetched::Known(false),
        state: SwitchState::Ready,
    };
    assert_eq!(switch(&menu, &hud).0, Some(off));
    menu.input(MenuInput::Activate, &mut hud, ZERO);
    assert_eq!(asked(&shared), [set(Some("true"))]);
    // The snapshot was never taken.
    let view = menu.view(&hud, ZERO).unwrap();
    assert_eq!(view.menu.snapshot, SnapshotState::Ready);
}

#[test]
fn a_full_queue_is_no_answer() {
    let (mut menu, mut hud, shared) = opened();
    shared.lock().unwrap().1 = true;
    menu.input(MenuInput::Previous, &mut hud, ZERO);
    menu.input(MenuInput::Activate, &mut hud, ZERO);
    let state = switch(&menu, &hud).0.unwrap().state;
    assert_eq!(state, SwitchState::NoAnswer);
}

#[test]
fn without_the_switch_the_keys_leave_the_snapshot_alone() {
    let (mut menu, mut hud, shared) = opened();
    menu.input(MenuInput::Previous, &mut hud, ZERO);
    // An engine before IPC 1.3: the switch goes, and so does its focus.
    menu.connected(None);
    assert_eq!(switch(&menu, &hud), (None, MenuItem::Snapshot));
    menu.input(MenuInput::Previous, &mut hud, ZERO);
    assert_eq!(switch(&menu, &hud).1, MenuItem::Snapshot);
    menu.input(MenuInput::Activate, &mut hud, ZERO);
    let snapshot = MenuRequest::TakeSnapshot { label: None };
    assert_eq!(asked(&shared), [snapshot]);
}

#[test]
fn reopening_puts_the_focus_back_on_the_button() {
    let (mut menu, mut hud, _shared) = opened();
    menu.input(MenuInput::Previous, &mut hud, ZERO);
    menu.close(&mut hud);
    menu.open(&mut hud, ZERO);
    assert_eq!(switch(&menu, &hud).1, MenuItem::Snapshot);
}

#[test]
fn a_change_while_closed_shows_on_the_next_open() {
    let (mut menu, mut hud, _shared) = opened();
    menu.close(&mut hud);
    menu.attributes_changed(attributes(&[]));
    assert!(!menu.is_open());
    menu.open(&mut hud, ZERO);
    let private = switch(&menu, &hud).0.unwrap().private;
    assert_eq!(private, Fetched::Known(false));
}
