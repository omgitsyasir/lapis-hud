//! The sync fixtures of IPC 1.2 played against the real client.

use super::*;
use crate::{SyncDataset, SyncState, SyncUpdate};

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
