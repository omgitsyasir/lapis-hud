//! Reading the sync notices, and which saves states make a toast.

use serde_json::json;

use super::*;

fn saves(state: SyncState, remote: Option<&str>, code: Option<&str>) -> SavesSync {
    SavesSync {
        state,
        remote: remote.map(str::to_owned),
        code: code.map(str::to_owned),
    }
}

#[test]
fn a_saves_notice_decodes_member_by_member() {
    let params = json!({"state": "error", "dataset": "saves", "remote": "My bucket",
        "code": "remote.auth-required"});
    let wanted = SyncUpdate {
        state: SyncState::Error,
        dataset: Some(SyncDataset::Saves),
        remote: Some("My bucket".into()),
        code: Some("remote.auth-required".into()),
    };
    assert_eq!(update_from_notice(params), Some(wanted));

    let bare = update_from_notice(json!({"state": "syncing"})).unwrap();
    assert_eq!((bare.state, bare.dataset), (SyncState::Syncing, None));
    assert_eq!((bare.remote, bare.code), (None, None));

    let datasets = [
        ("library", SyncDataset::Library),
        ("playtime", SyncDataset::Playtime),
        ("achievements", SyncDataset::Achievements),
        ("history", SyncDataset::History),
        ("configProfiles", SyncDataset::ConfigProfiles),
        ("saves", SyncDataset::Saves),
    ];
    for (name, dataset) in datasets {
        let update = update_from_notice(json!({"state": "offline", "dataset": name}));
        assert_eq!(update.unwrap().dataset, Some(dataset), "{name}");
    }
    let states = [
        ("syncing", SyncState::Syncing),
        ("synced", SyncState::Synced),
        ("error", SyncState::Error),
        ("offline", SyncState::Offline),
    ];
    for (name, state) in states {
        let update = update_from_notice(json!({"state": name, "dataset": "saves"}));
        assert_eq!(update.unwrap().state, state, "{name}");
    }
}

#[test]
fn unknown_state_or_dataset_drops_the_notice() {
    let cases = [
        json!({"state": "done", "dataset": "saves"}),
        json!({"state": "Synced", "dataset": "saves"}),
        json!({"state": "synced", "dataset": "screenshots"}),
        json!({"state": "synced", "dataset": ""}),
    ];
    for params in cases {
        assert_eq!(update_from_notice(params.clone()), None, "{params}");
    }
}

#[test]
fn a_wrong_type_drops_the_notice() {
    let cases = [
        json!({"state": 1}),
        json!({"state": "synced", "dataset": 5}),
        json!({"state": "synced", "remote": ["a"]}),
        json!({"dataset": "saves"}),
        json!(null),
        json!("synced"),
    ];
    for params in cases {
        assert_eq!(update_from_notice(params.clone()), None, "{params}");
    }
}

#[test]
fn a_remote_over_128_bytes_or_empty_is_dropped_but_the_notice_kept() {
    let remote = |name: &str| {
        let params = json!({"state": "synced", "dataset": "saves", "remote": name});
        update_from_notice(params).unwrap().remote
    };
    let longest = "r".repeat(MAX_SYNC_NAME);
    assert_eq!(remote(&longest), Some(longest.clone()));
    assert_eq!(remote(&"r".repeat(MAX_SYNC_NAME + 1)), None);
    // 43 three-byte letters: 129 bytes in 43 characters.
    let wide = "\u{20ac}".repeat(43);
    assert_eq!(wide.len(), 129);
    assert_eq!(remote(&wide), None);
    assert_eq!(remote(""), None);
}

#[test]
fn a_code_is_kept_only_with_error_and_only_when_stable() {
    let code = |state: &str, code: &str| {
        let params = json!({"state": state, "dataset": "saves", "code": code});
        update_from_notice(params).unwrap().code
    };
    assert_eq!(
        code("error", "remote.auth-required"),
        Some("remote.auth-required".into())
    );
    assert_eq!(code("error", "net_down-2"), Some("net_down-2".into()));
    for state in ["syncing", "synced", "offline"] {
        assert_eq!(code(state, "remote.auth-required"), None, "{state}");
    }
    let unstable = [
        "Remote.Auth",
        "has space",
        "",
        ".leading",
        "c\u{e9}",
        &"a".repeat(65),
    ];
    for bad in unstable {
        assert_eq!(code("error", bad), None, "{bad}");
    }
    assert_eq!(code("error", &"a".repeat(64)), Some("a".repeat(64)));
}

#[test]
fn a_conflict_needs_a_dataset_and_an_id_that_fits() {
    let conflict = |dataset: &str, id: &str| {
        conflict_from_notice(json!({"dataset": dataset, "conflictId": id}))
    };
    assert_eq!(conflict("saves", "sc_0f3a9c1d"), Some(SyncDataset::Saves));
    assert_eq!(conflict("playtime", "x"), Some(SyncDataset::Playtime));
    assert_eq!(
        conflict("saves", &"i".repeat(MAX_SYNC_NAME)),
        Some(SyncDataset::Saves)
    );
    assert_eq!(conflict("saves", ""), None);
    assert_eq!(conflict("saves", &"i".repeat(MAX_SYNC_NAME + 1)), None);
    assert_eq!(conflict("screenshots", "x"), None);
    assert_eq!(conflict_from_notice(json!({"dataset": "saves"})), None);
    assert_eq!(conflict_from_notice(json!({"conflictId": "x"})), None);
    assert_eq!(
        conflict_from_notice(json!({"dataset": 1, "conflictId": "x"})),
        None
    );
}

#[test]
fn syncing_never_toasts() {
    let syncing = saves(SyncState::Syncing, Some("My bucket"), None);
    assert!(!toasts_saves(None, &syncing));
    let synced = saves(SyncState::Synced, None, None);
    assert!(!toasts_saves(Some(&synced), &syncing));
}

#[test]
fn after_syncing_every_end_state_toasts_once() {
    let syncing = saves(SyncState::Syncing, None, None);
    for state in [SyncState::Synced, SyncState::Error, SyncState::Offline] {
        let next = saves(state, None, None);
        assert!(
            toasts_saves(Some(&syncing), &next),
            "{state:?} after syncing"
        );
        assert!(!toasts_saves(Some(&next), &next), "{state:?} again");
    }
    let synced = saves(SyncState::Synced, None, None);
    let elsewhere = saves(SyncState::Synced, Some("Other"), None);
    assert!(toasts_saves(Some(&synced), &elsewhere));
}

#[test]
fn with_nothing_known_only_an_error_or_a_finished_sync_toasts() {
    let first = |state| toasts_saves(None, &saves(state, Some("My bucket"), None));
    assert!(!first(SyncState::Offline));
    assert!(!first(SyncState::Syncing));
    assert!(first(SyncState::Error));
    assert!(first(SyncState::Synced));
}

#[test]
fn a_new_error_code_toasts_again() {
    let auth = saves(SyncState::Error, None, Some("remote.auth-required"));
    let locked = saves(SyncState::Error, None, Some("remote.locked"));
    assert!(toasts_saves(Some(&auth), &locked));
    assert!(!toasts_saves(Some(&locked), &locked.clone()));
}

#[test]
fn the_same_state_twice_toasts_once() {
    let synced = saves(SyncState::Synced, Some("My bucket"), None);
    let mut last = None;
    let mut toasts = 0;
    for _ in 0..2 {
        if toasts_saves(last.as_ref(), &synced) {
            toasts += 1;
        }
        last = Some(synced.clone());
    }
    assert_eq!(toasts, 1);
}
