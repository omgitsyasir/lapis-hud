//! The saves' state the engine tells on arrival (IPC 1.3, right after `hello`): it sets the
//! menu's Saves row, and toasts only when it is news.

use std::time::Duration;

use crate::{
    ClientEvent, HudOptions, HudState, MenuAnswers, QuickMenu, SavesSync, SyncDataset, SyncState,
    SyncToast, SyncUpdate, ToastContent,
};

const NOW: Duration = Duration::from_secs(1);

fn hud() -> HudState {
    HudState::new(HudOptions {
        max_visible: 64,
        toast_duration: Duration::from_secs(3600),
        ..HudOptions::default()
    })
}

fn connected() -> ClientEvent {
    ClientEvent::Connected {
        game_id: "game".into(),
        platform: None,
        protocol_minor: Some(3),
    }
}

fn saves(state: SyncState, code: Option<&str>) -> ClientEvent {
    ClientEvent::SyncStateChanged(SyncUpdate {
        state,
        dataset: Some(SyncDataset::Saves),
        remote: Some("My bucket".into()),
        code: code.map(str::to_owned),
    })
}

fn toasts(hud: &HudState) -> usize {
    hud.visible().len() + hud.pending_len()
}

/// Drops the connection and makes a new one, as a reconnect does.
fn reconnect(hud: &mut HudState) {
    hud.apply(ClientEvent::Disconnected, NOW);
    hud.apply(connected(), NOW);
}

fn arrived(events: impl IntoIterator<Item = ClientEvent>) -> HudState {
    let mut hud = hud();
    hud.apply(connected(), NOW);
    for event in events {
        hud.apply(event, NOW);
    }
    hud
}

#[test]
fn offline_on_arrival_shows_in_the_menu_but_does_not_toast() {
    let hud = arrived([saves(SyncState::Offline, None)]);
    assert_eq!(toasts(&hud), 0);
    let offline = SavesSync {
        state: SyncState::Offline,
        remote: Some("My bucket".into()),
        code: None,
    };
    assert_eq!(hud.saves_sync(), Some(&offline));
    let menu = QuickMenu::build(&hud, &MenuAnswers::new(|_| true), NOW);
    assert_eq!(menu.saves_sync, Some(offline));
}

#[test]
fn an_error_on_arrival_toasts() {
    let hud = arrived([saves(SyncState::Error, Some("remote.auth-required"))]);
    let shown: Vec<_> = hud.visible().map(|toast| toast.content().clone()).collect();
    let [ToastContent::Sync(SyncToast::Saves(told))] = shown.as_slice() else {
        panic!("not one saves toast: {shown:?}");
    };
    assert_eq!(told.state, SyncState::Error);
    assert_eq!(told.code.as_deref(), Some("remote.auth-required"));
}

#[test]
fn syncing_on_arrival_toasts_only_its_end() {
    let mut hud = arrived([saves(SyncState::Syncing, None)]);
    assert_eq!(toasts(&hud), 0);
    assert_eq!(hud.saves_sync().unwrap().state, SyncState::Syncing);
    hud.apply(saves(SyncState::Synced, None), NOW);
    assert_eq!(toasts(&hud), 1);
}

#[test]
fn a_reconnect_repeating_the_known_state_does_not_toast() {
    let auth = || saves(SyncState::Error, Some("remote.auth-required"));
    let mut hud = arrived([saves(SyncState::Syncing, None), auth()]);
    assert_eq!(toasts(&hud), 1);
    reconnect(&mut hud);
    hud.apply(auth(), NOW);
    assert_eq!(toasts(&hud), 1);
    hud.apply(saves(SyncState::Error, Some("remote.locked")), NOW);
    assert_eq!(toasts(&hud), 2);
    reconnect(&mut hud);
    hud.apply(saves(SyncState::Offline, None), NOW);
    assert_eq!(toasts(&hud), 3);
    reconnect(&mut hud);
    hud.apply(saves(SyncState::Offline, None), NOW);
    assert_eq!(toasts(&hud), 3);
}

#[test]
fn a_real_change_after_a_reconnect_still_toasts() {
    let mut hud = arrived([
        saves(SyncState::Syncing, None),
        saves(SyncState::Synced, None),
    ]);
    assert_eq!(toasts(&hud), 1);
    reconnect(&mut hud);
    hud.apply(saves(SyncState::Offline, None), NOW);
    assert_eq!(toasts(&hud), 2);
}
