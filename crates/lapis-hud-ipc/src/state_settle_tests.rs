//! Where arrival ends (IPC 1.3): a saves state not told again by then is settled, and the
//! menu's Saves row hides. Settling never toasts.

use std::time::Duration;

use crate::{
    ClientEvent, HudOptions, HudState, MenuAnswers, QuickMenu, SyncDataset, SyncState, SyncUpdate,
};

const NOW: Duration = Duration::from_secs(1);

fn hud() -> HudState {
    HudState::new(HudOptions {
        max_visible: 64,
        toast_duration: Duration::from_secs(3600),
        ..HudOptions::default()
    })
}

fn connected(minor: Option<u32>) -> ClientEvent {
    ClientEvent::Connected {
        game_id: "game".into(),
        platform: None,
        protocol_minor: minor,
    }
}

fn told(dataset: SyncDataset, state: SyncState, code: Option<&str>) -> ClientEvent {
    ClientEvent::SyncStateChanged(SyncUpdate {
        state,
        dataset: Some(dataset),
        remote: None,
        code: code.map(str::to_owned),
    })
}

fn saves(state: SyncState) -> ClientEvent {
    let code = (state == SyncState::Error).then_some("remote.auth-required");
    told(SyncDataset::Saves, state, code)
}

fn toasts(hud: &HudState) -> usize {
    hud.visible().len() + hud.pending_len()
}

fn apply(hud: &mut HudState, events: impl IntoIterator<Item = ClientEvent>) {
    for event in events {
        hud.apply(event, NOW);
    }
}

/// A HUD that was told a saves error on a first connection of IPC 1.3, then lost it and
/// connected again at `minor`.
fn stale(minor: Option<u32>) -> HudState {
    let mut hud = hud();
    let first = [connected(Some(3)), saves(SyncState::Error)];
    apply(
        &mut hud,
        first.into_iter().chain([ClientEvent::ArrivalEnded]),
    );
    assert_eq!(toasts(&hud), 1);
    apply(&mut hud, [ClientEvent::Disconnected, connected(minor)]);
    hud
}

fn shown_state(hud: &HudState) -> Option<SyncState> {
    let menu = QuickMenu::build(hud, &MenuAnswers::new(|_| true), NOW);
    assert_eq!(menu.saves_sync.as_ref(), hud.saves_sync());
    menu.saves_sync.map(|saves| saves.state)
}

#[test]
fn a_stale_state_is_settled_when_arrival_ends_untold() {
    let mut hud = stale(Some(3));
    assert_eq!(shown_state(&hud), Some(SyncState::Error));
    hud.apply(ClientEvent::ArrivalEnded, NOW);
    assert_eq!(hud.saves_sync(), None);
    assert_eq!(shown_state(&hud), None);
    assert_eq!(toasts(&hud), 1);
}

#[test]
fn a_state_told_on_arrival_survives_the_end() {
    let mut hud = stale(Some(3));
    apply(
        &mut hud,
        [saves(SyncState::Error), ClientEvent::ArrivalEnded],
    );
    assert_eq!(shown_state(&hud), Some(SyncState::Error));
    assert_eq!(toasts(&hud), 1);
}

#[test]
fn another_datasets_notice_does_not_keep_the_saves_state() {
    let mut hud = stale(Some(3));
    let playtime = told(SyncDataset::Playtime, SyncState::Offline, None);
    apply(&mut hud, [playtime, ClientEvent::ArrivalEnded]);
    assert_eq!(shown_state(&hud), None);
}

#[test]
fn below_minor_3_the_stale_state_is_kept() {
    for minor in [None, Some(2)] {
        let mut hud = stale(minor);
        hud.apply(ClientEvent::ArrivalEnded, NOW);
        assert_eq!(shown_state(&hud), Some(SyncState::Error), "{minor:?}");
    }
}

#[test]
fn arrival_ends_once_per_connection() {
    let mut hud = stale(Some(3));
    hud.apply(ClientEvent::ArrivalEnded, NOW);
    hud.apply(saves(SyncState::Error), NOW);
    assert_eq!(toasts(&hud), 2);
    hud.apply(ClientEvent::ArrivalEnded, NOW);
    assert_eq!(shown_state(&hud), Some(SyncState::Error));

    apply(
        &mut hud,
        [ClientEvent::Disconnected, ClientEvent::ArrivalEnded],
    );
    assert_eq!(shown_state(&hud), Some(SyncState::Error));
}

#[test]
fn settling_never_toasts_and_a_live_synced_after_it_does() {
    let mut hud = stale(Some(3));
    hud.apply(ClientEvent::ArrivalEnded, NOW);
    assert_eq!(toasts(&hud), 1);
    hud.apply(saves(SyncState::Syncing), NOW);
    assert_eq!(toasts(&hud), 1);
    hud.apply(saves(SyncState::Synced), NOW);
    assert_eq!(toasts(&hud), 2);
    hud.apply(saves(SyncState::Error), NOW);
    assert_eq!(toasts(&hud), 3);
}

#[test]
fn a_live_offline_after_settling_stays_quiet() {
    let mut hud = stale(Some(3));
    apply(
        &mut hud,
        [ClientEvent::ArrivalEnded, saves(SyncState::Offline)],
    );
    assert_eq!(toasts(&hud), 1);
    assert_eq!(shown_state(&hud), Some(SyncState::Offline));
}

#[test]
fn a_disconnect_before_the_end_keeps_the_stale_state() {
    let mut hud = stale(Some(3));
    hud.apply(ClientEvent::Disconnected, NOW);
    assert_eq!(shown_state(&hud), Some(SyncState::Error));
    // The next connection settles on its own.
    apply(&mut hud, [connected(Some(3)), ClientEvent::ArrivalEnded]);
    assert_eq!(shown_state(&hud), None);
    assert_eq!(toasts(&hud), 1);
}
