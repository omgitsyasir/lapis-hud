//! The words of sync toasts and of the `Saves` row.

use super::*;

fn saves(state: SyncState, remote: Option<&str>, code: Option<&str>) -> SavesSync {
    SavesSync {
        state,
        remote: remote.map(str::to_owned),
        code: code.map(str::to_owned),
    }
}

fn toast(state: SyncState, remote: Option<&str>, code: Option<&str>) -> SyncLines {
    toast_lines(&SyncToast::Saves(saves(state, remote, code)))
}

#[test]
fn every_saves_state_has_its_words() {
    let cases = [
        (
            SyncState::Synced,
            "Saves synced",
            Some("to My bucket"),
            Tone::Success,
        ),
        (
            SyncState::Error,
            "Save sync failed",
            Some("My bucket"),
            Tone::Error,
        ),
        (
            SyncState::Offline,
            "Saves not synced",
            Some("My bucket is offline"),
            Tone::Warn,
        ),
        (
            SyncState::Syncing,
            "Syncing saves",
            Some("to My bucket"),
            Tone::Neutral,
        ),
    ];
    for (state, title, description, tone) in cases {
        let lines = toast(state, Some("My bucket"), None);
        assert_eq!(lines.title, title, "{state:?}");
        assert_eq!(lines.description.as_deref(), description, "{state:?}");
        assert_eq!(lines.tone, tone, "{state:?}");
    }
    assert_eq!(toast(SyncState::Synced, None, None).description, None);
    let offline = toast(SyncState::Offline, None, None).description;
    assert_eq!(offline.as_deref(), Some("Offline"));
}

#[test]
fn an_error_shows_its_code() {
    let code = Some("remote.auth-required");
    let both = toast(SyncState::Error, Some("My bucket"), code).description;
    assert_eq!(both.as_deref(), Some("My bucket: remote.auth-required"));
    let alone = toast(SyncState::Error, None, code).description;
    assert_eq!(alone.as_deref(), Some("remote.auth-required"));
    assert_eq!(toast(SyncState::Error, None, None).description, None);
}

#[test]
fn a_conflict_never_shows_its_id() {
    let saves = toast_lines(&SyncToast::Conflict {
        dataset: SyncDataset::Saves,
    });
    assert_eq!(saves.title, "Save conflict");
    assert_eq!(saves.tone, Tone::Warn);
    let description = saves.description.unwrap();
    assert!(description.contains("Resolve it in Lapis"), "{description}");
    assert!(!description.contains("sc_"), "{description}");

    let other = toast_lines(&SyncToast::Conflict {
        dataset: SyncDataset::Playtime,
    });
    assert_eq!(other.title, "Sync conflict");
}

#[test]
fn the_status_value_per_state() {
    let cases = [
        (
            saves(SyncState::Syncing, None, None),
            "Syncing\u{2026}",
            Tone::Neutral,
        ),
        (
            saves(SyncState::Syncing, Some("NAS"), None),
            "Syncing to NAS\u{2026}",
            Tone::Neutral,
        ),
        (
            saves(SyncState::Synced, None, None),
            "Synced",
            Tone::Success,
        ),
        (
            saves(SyncState::Synced, Some("NAS"), None),
            "Synced to NAS",
            Tone::Success,
        ),
        (
            saves(SyncState::Error, Some("NAS"), None),
            "Error",
            Tone::Error,
        ),
        (
            saves(SyncState::Error, None, Some("remote.locked")),
            "Error: remote.locked",
            Tone::Error,
        ),
        (saves(SyncState::Offline, None, None), "Offline", Tone::Warn),
        (
            saves(SyncState::Offline, Some("NAS"), None),
            "Offline (NAS)",
            Tone::Warn,
        ),
    ];
    for (saves, value, tone) in cases {
        assert_eq!(status_value(&saves), (value.to_owned(), tone), "{saves:?}");
    }
}
