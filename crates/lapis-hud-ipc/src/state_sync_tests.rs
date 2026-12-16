//! Sync notices in the HUD's state: which make toasts, the saves' status, and how long sync
//! toasts may outlive the run's connection.

use std::time::Duration;

use crate::{
    AchievementUnlock, ClientEvent, HudOptions, HudState, SavesSync, StopReason, SyncDataset,
    SyncState, SyncToast, SyncUpdate, ToastContent,
};

const fn secs(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn sync(state: SyncState, dataset: Option<SyncDataset>) -> ClientEvent {
    ClientEvent::SyncStateChanged(SyncUpdate {
        state,
        dataset,
        remote: None,
        code: None,
    })
}

fn saves(state: SyncState) -> ClientEvent {
    sync(state, Some(SyncDataset::Saves))
}

fn conflict() -> ClientEvent {
    ClientEvent::ConflictDetected {
        dataset: SyncDataset::Saves,
    }
}

fn unlock(name: &str) -> ClientEvent {
    ClientEvent::AchievementUnlocked(AchievementUnlock {
        api_name: name.into(),
        ..Default::default()
    })
}

fn connected() -> ClientEvent {
    ClientEvent::Connected {
        game_id: "game".into(),
        platform: None,
        protocol_minor: None,
    }
}

/// What is on screen and waiting: `"a:<name>"` for unlocks, `"s"` for sync toasts.
fn queued(state: &HudState) -> (Vec<String>, usize) {
    let shown = state.visible().map(|toast| match toast.content() {
        ToastContent::Achievement(unlock) => format!("a:{}", unlock.api_name),
        ToastContent::Sync(_) => "s".to_owned(),
    });
    (shown.collect(), state.pending_len())
}

fn small() -> HudState {
    HudState::new(HudOptions {
        max_visible: 1,
        ..HudOptions::default()
    })
}

#[test]
fn only_saves_toast() {
    let mut state = HudState::default();
    state.apply(connected(), secs(0));
    for dataset in [
        None,
        Some(SyncDataset::Playtime),
        Some(SyncDataset::Library),
    ] {
        state.apply(sync(SyncState::Synced, dataset), secs(1));
        state.apply(sync(SyncState::Error, dataset), secs(1));
    }
    assert_eq!(state.visible().len(), 0);
    assert_eq!(state.saves_sync(), None);

    state.apply(saves(SyncState::Synced), secs(2));
    assert_eq!(state.visible().len(), 1);
    assert!(state.visible().all(|toast| toast.is_sync()));
}

#[test]
fn every_conflict_toasts() {
    let mut state = HudState::default();
    state.apply(conflict(), secs(0));
    state.apply(conflict(), secs(0));
    let conflicts = state.visible().filter(|toast| {
        let dataset = SyncDataset::Saves;
        toast.content() == &ToastContent::Sync(SyncToast::Conflict { dataset })
    });
    assert_eq!(conflicts.count(), 2);
}

#[test]
fn the_status_follows_the_latest_saves_notice_including_syncing() {
    let mut state = HudState::default();
    state.apply(saves(SyncState::Syncing), secs(0));
    let syncing = SavesSync {
        state: SyncState::Syncing,
        remote: None,
        code: None,
    };
    assert_eq!(state.saves_sync(), Some(&syncing));
    assert_eq!(state.visible().len(), 0);

    state.apply(saves(SyncState::Synced), secs(1));
    assert_eq!(
        state.saves_sync().map(|saves| saves.state),
        Some(SyncState::Synced)
    );
    assert_eq!(state.visible().len(), 1);
    // The same again changes nothing on screen.
    state.apply(saves(SyncState::Synced), secs(2));
    assert_eq!(state.visible().len(), 1);
    // A lost connection keeps what was known.
    state.apply(ClientEvent::Disconnected, secs(3));
    assert_eq!(
        state.saves_sync().map(|saves| saves.state),
        Some(SyncState::Synced)
    );
}

#[test]
fn an_error_toast_carries_its_code_and_the_remote_stays_within_128_bytes() {
    let mut state = HudState::default();
    let remote = "r".repeat(lapis_ipc_types::MAX_SYNC_NAME);
    let failed = SavesSync {
        state: SyncState::Error,
        remote: Some(remote),
        code: Some("remote.auth-required".into()),
    };
    let event = ClientEvent::SyncStateChanged(SyncUpdate {
        state: failed.state,
        dataset: Some(SyncDataset::Saves),
        remote: failed.remote.clone(),
        code: failed.code.clone(),
    });
    state.apply(event, secs(0));
    let toast = state.visible().next().unwrap();
    assert_eq!(
        toast.content(),
        &ToastContent::Sync(SyncToast::Saves(failed))
    );
}

#[test]
fn stopped_after_a_lost_connection_keeps_only_sync_toasts() {
    for reason in [StopReason::RunOver, StopReason::Unreachable] {
        let mut state = small();
        state.apply(connected(), secs(0));
        state.apply(unlock("a"), secs(1));
        state.apply(saves(SyncState::Synced), secs(1));
        state.apply(unlock("b"), secs(1));
        assert_eq!(queued(&state), (vec!["a:a".to_owned()], 2));

        state.apply(ClientEvent::Disconnected, secs(2));
        state.apply(ClientEvent::Stopped(reason), secs(3));
        // The waiting sync toast takes the unlock's place.
        assert_eq!(queued(&state), (vec!["s".to_owned()], 0), "{reason:?}");
    }
}

#[test]
fn stopped_without_a_lost_connection_keeps_nothing() {
    let reasons = [
        StopReason::Rejected,
        StopReason::UnsupportedProtocol,
        StopReason::RunOver,
        StopReason::Unreachable,
    ];
    for reason in reasons {
        // Never connected: nothing was lost.
        let mut state = HudState::default();
        state.apply(saves(SyncState::Synced), secs(0));
        state.apply(ClientEvent::Stopped(reason), secs(1));
        assert_eq!(queued(&state), (Vec::new(), 0), "{reason:?}");
        assert_eq!(state.linger_until(), None);
    }
    for reason in [StopReason::Rejected, StopReason::UnsupportedProtocol] {
        let mut state = HudState::default();
        state.apply(connected(), secs(0));
        state.apply(saves(SyncState::Synced), secs(0));
        state.apply(ClientEvent::Disconnected, secs(1));
        state.apply(ClientEvent::Stopped(reason), secs(1));
        assert_eq!(queued(&state), (Vec::new(), 0), "{reason:?}");
    }
}

#[test]
fn linger_until_is_three_seconds_after_the_close() {
    let mut state = HudState::default();
    state.apply(connected(), secs(0));
    state.apply(saves(SyncState::Synced), secs(9));
    state.apply(ClientEvent::Disconnected, secs(10));
    // Not stopped yet: a reconnect may come.
    assert_eq!(state.linger_until(), None);
    state.apply(ClientEvent::Stopped(StopReason::RunOver), secs(11));
    assert_eq!(state.linger_until(), Some(secs(13)));
    // Once the toast's time is up there is nothing to stay for.
    state.tick(secs(15));
    assert_eq!(state.linger_until(), None);
}

#[test]
fn none_without_sync_toasts() {
    let mut state = HudState::default();
    state.apply(connected(), secs(0));
    state.apply(unlock("a"), secs(9));
    state.apply(saves(SyncState::Syncing), secs(9));
    state.apply(ClientEvent::Disconnected, secs(10));
    state.apply(ClientEvent::Stopped(StopReason::RunOver), secs(11));
    assert_eq!(state.linger_until(), None);
    assert_eq!(queued(&state), (Vec::new(), 0));
}

#[test]
fn a_reconnect_clears_the_close() {
    let mut state = HudState::default();
    state.apply(connected(), secs(0));
    state.apply(ClientEvent::Disconnected, secs(1));
    state.apply(connected(), secs(2));
    state.apply(saves(SyncState::Error), secs(3));
    state.apply(ClientEvent::Stopped(StopReason::RunOver), secs(4));
    assert_eq!(state.linger_until(), None);
    assert_eq!(queued(&state), (Vec::new(), 0));
}
