//! The sync fixtures of IPC 1.2, and the sync state on arrival of IPC 1.3, played against
//! the real client.

use super::*;
use crate::{HudState, SavesSync, SyncDataset, SyncState, SyncUpdate};

#[tokio::test(start_paused = true)]
async fn sync_notifications_become_events() {
    let update = |state, remote: Option<&str>, code: Option<&str>| {
        ClientEvent::SyncStateChanged(SyncUpdate {
            state,
            dataset: Some(SyncDataset::Saves),
            remote: remote.map(str::to_owned),
            code: code.map(str::to_owned),
        })
    };
    let cases = [
        (
            "notify-sync-state-changed",
            update(SyncState::Synced, Some("My bucket"), None),
        ),
        (
            "notify-sync-state-error",
            update(SyncState::Error, None, Some("remote.auth-required")),
        ),
        (
            "notify-conflict-detected",
            ClientEvent::ConflictDetected {
                dataset: SyncDataset::Saves,
            },
        ),
    ];
    for (name, told) in cases {
        let mut run = fresh();
        let (events, _server) = run.events_of(name, 2).await;
        assert_eq!(
            events[0],
            connected(Some("steam"), fixture_minor(name)),
            "{name}"
        );
        assert_eq!(events[1], told, "{name}");
    }
}

/// The 5 events of `notify-sync-state-on-arrival`: its sessionInfo (id 1) is the client's
/// own boundary, so nothing is asked.
async fn on_arrival() -> Vec<ClientEvent> {
    let mut run = fresh();
    let (events, _server) = run.events_of("notify-sync-state-on-arrival", 5).await;
    events
}

#[tokio::test(start_paused = true)]
async fn sync_state_on_arrival_plays_against_the_real_client() {
    let update = |state, dataset, code: Option<&str>| {
        ClientEvent::SyncStateChanged(SyncUpdate {
            state,
            dataset: Some(dataset),
            remote: None,
            code: code.map(str::to_owned),
        })
    };
    let info = SessionInfo {
        started_at: "2026-01-02T03:04:05Z".into(),
        playtime: Duration::from_secs(754),
        total_playtime: Duration::from_secs(36_754),
        game_name: Some("Example Game".into()),
        game_icon_path: None,
        attributes: Some(crate::RunAttributes::default()),
    };
    // The arrival notices come before the answer to the next request, which ends them.
    assert_eq!(
        on_arrival().await,
        [
            connected(Some("steam"), Some(4)),
            update(SyncState::Offline, SyncDataset::Playtime, None),
            update(
                SyncState::Error,
                SyncDataset::Saves,
                Some("remote.auth-required")
            ),
            ClientEvent::ArrivalEnded,
            answered(MenuAnswer::SessionInfo(info)),
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn the_arrival_fixture_settles_nothing_it_told() {
    let mut hud = HudState::default();
    for event in on_arrival().await {
        hud.apply(event, Duration::ZERO);
    }
    let error = SavesSync {
        state: SyncState::Error,
        remote: None,
        code: Some("remote.auth-required".into()),
    };
    assert_eq!(hud.saves_sync(), Some(&error));
    assert_eq!(hud.visible().len() + hud.pending_len(), 1);
}
