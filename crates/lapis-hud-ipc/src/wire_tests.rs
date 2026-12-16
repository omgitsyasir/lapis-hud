use serde_json::json;

use super::*;
use crate::client::support::token_of;
use crate::Rarity;

fn sent(line: &[u8]) -> Value {
    assert_eq!(line.last(), Some(&b'\n'));
    serde_json::from_slice(line).unwrap()
}

fn session(value: Value) -> Incoming {
    decode(value.to_string().as_bytes(), false)
}

fn unlocked(params: Value) -> Option<AchievementUnlock> {
    let line = json!({"jsonrpc": "2.0", "method": "achievementUnlocked", "params": params});
    match session(line) {
        Incoming::Notification(ServerNotification::AchievementUnlocked(unlock)) => Some(unlock),
        Incoming::Ignored => None,
        other => panic!("not an unlock: {other:?}"),
    }
}

#[test]
fn hello_is_id_0_with_the_token_and_version() {
    let line = encode_hello(&token_of("0123abcd"));
    assert_eq!(
        sent(&line),
        json!({"jsonrpc": "2.0", "id": 0, "method": "hello",
               "params": {"token": "0123abcd", "protocolVersion": 1}})
    );
}

#[test]
fn queries_always_carry_params() {
    let cases = [
        (MenuRequest::SessionInfo, "sessionInfo", json!({})),
        (
            MenuRequest::AchievementSummary,
            "achievementSummary",
            json!({}),
        ),
        (
            MenuRequest::TakeSnapshot { label: None },
            "takeSnapshot",
            json!({}),
        ),
        (
            MenuRequest::TakeSnapshot {
                label: Some("Boss".into()),
            },
            "takeSnapshot",
            json!({"label": "Boss"}),
        ),
    ];
    for (id, (request, method, params)) in (1..).zip(cases) {
        let line = encode_query(id, &request).unwrap();
        let expected = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        assert_eq!(sent(&line), expected);
        assert!(crate::surface::METHODS_SENT.contains(&method));
    }
}

#[test]
fn an_over_long_label_is_refused_before_encoding() {
    let label = "x".repeat(lapis_ipc_types::MAX_LABEL + 1);
    let request = MenuRequest::TakeSnapshot { label: Some(label) };
    assert!(encode_query(1, &request).is_err());
}

#[test]
fn hello_answers_are_read_only_during_the_handshake() {
    let ok = json!({"jsonrpc": "2.0", "id": 0, "result":
        {"protocolVersion": 1, "gameId": "g", "platform": "steam"}});
    let hello = |line: &Value| decode(line.to_string().as_bytes(), true);
    let expected = Incoming::HelloOk {
        protocol_version: 1,
        game_id: "g".into(),
        platform: Some("steam".into()),
        protocol_minor: None,
    };
    assert_eq!(hello(&ok), expected);

    let without =
        json!({"jsonrpc": "2.0", "id": 0, "result": {"protocolVersion": 1, "gameId": "g"}});
    assert!(matches!(
        hello(&without),
        Incoming::HelloOk { platform: None, .. }
    ));
    // Another id while greeting, or a result of the wrong shape, is nothing.
    let other = json!({"jsonrpc": "2.0", "id": 1, "result": {"protocolVersion": 1, "gameId": "g"}});
    assert_eq!(hello(&other), Incoming::Ignored);
    let odd = json!({"jsonrpc": "2.0", "id": 0, "result": {"protocolVersion": "1", "gameId": "g"}});
    assert_eq!(hello(&odd), Incoming::Ignored);
}

#[test]
fn a_refused_hello_keeps_the_code() {
    let error = json!({"code": -32000, "message": "ipc.tooManyConnections",
                       "data": {"code": "ipc.tooManyConnections"}});
    let line = json!({"jsonrpc": "2.0", "id": 0, "error": error}).to_string();
    let code = Some("ipc.tooManyConnections".into());
    assert_eq!(decode(line.as_bytes(), true), Incoming::HelloError { code });

    for error in [
        json!({"code": -32600, "message": "no"}),
        json!({"code": -32600}),
    ] {
        let line = json!({"jsonrpc": "2.0", "id": 0, "error": error}).to_string();
        assert_eq!(
            decode(line.as_bytes(), true),
            Incoming::HelloError { code: None }
        );
    }
}

#[test]
fn answers_to_queries_keep_their_id_and_body() {
    let result = json!({"jsonrpc": "2.0", "id": 3, "result": {"scheduled": true}});
    let body = Ok(json!({"scheduled": true}));
    assert_eq!(session(result), Incoming::Response { id: 3, body });

    let error = json!({"jsonrpc": "2.0", "id": 4, "error": {"code": -32601, "message": "x"}});
    let Incoming::Response {
        id: 4,
        body: Err(error),
    } = session(error)
    else {
        panic!("not an error");
    };
    assert_eq!(error.code, lapis_ipc_types::METHOD_NOT_FOUND);
    // Even an id of 0, once greeted: it is nobody's, and is dropped further on.
    let zero = json!({"jsonrpc": "2.0", "id": 0, "result": {}});
    assert!(matches!(session(zero), Incoming::Response { id: 0, .. }));
}

#[test]
fn every_consumed_notification_is_decoded() {
    // Params good for every one of them: unknown members are ignored.
    let params = json!({"apiName": "A", "unlockedAt": "2026-01-02T03:04:05Z",
        "state": "synced", "dataset": "saves", "conflictId": "c", "attributes": {}});
    for name in crate::surface::NOTIFICATIONS_CONSUMED {
        let line = json!({"jsonrpc": "2.0", "method": name, "params": params});
        assert!(matches!(session(line), Incoming::Notification(_)), "{name}");
    }
    // `suspended` and `resumed` need no params.
    let bare = json!({"jsonrpc": "2.0", "method": "resumed"});
    assert_eq!(
        session(bare),
        Incoming::Notification(ServerNotification::Resumed)
    );
}

#[test]
fn an_unlock_is_read_in_full_with_empty_members_absent() {
    let unlock = unlocked(json!({"apiName": "A", "unlockedAt": "2026-01-02T03:04:05Z",
        "name": "First", "description": "Do it", "rarity": "UltraRare",
        "iconPath": "C:\\media\\a.png", "new": 1}))
    .unwrap();
    assert_eq!(unlock.display_title(), "First");
    assert_eq!(unlock.unlocked_at.as_deref(), Some("2026-01-02T03:04:05Z"));
    assert_eq!(unlock.description.as_deref(), Some("Do it"));
    assert_eq!(unlock.rarity, Some(Rarity::UltraRare));
    assert_eq!(
        unlock.icon_path,
        Some(std::path::PathBuf::from(r"C:\media\a.png"))
    );

    let sparse = unlocked(json!({"apiName": "A", "unlockedAt": "t", "name": "",
        "description": null, "rarity": "Mythic", "iconPath": ""}))
    .unwrap();
    let bare = AchievementUnlock {
        api_name: "A".into(),
        unlocked_at: Some("t".into()),
        ..Default::default()
    };
    assert_eq!(sparse, bare);
}

#[test]
fn every_rarity_is_known_by_its_wire_name() {
    let names = [
        ("Common", Rarity::Common),
        ("Uncommon", Rarity::Uncommon),
        ("Rare", Rarity::Rare),
        ("UltraRare", Rarity::UltraRare),
    ];
    for (name, rarity) in names {
        let unlock = unlocked(json!({"apiName": "A", "unlockedAt": "t", "rarity": name}));
        assert_eq!(unlock.unwrap().rarity, Some(rarity), "{name}");
    }
}

#[test]
fn an_unlock_off_the_types_is_ignored() {
    let cases = [
        json!({"apiName": "A"}),
        json!({"apiName": "A", "unlockedAt": "t", "name": 7}),
        json!({"apiName": "A", "unlockedAt": []}),
        json!({"apiName": 5, "unlockedAt": "t"}),
        json!({"apiName": "", "unlockedAt": "t"}),
        json!(null),
    ];
    for params in cases {
        assert_eq!(unlocked(params.clone()), None, "{params}");
    }
}

#[test]
fn anything_else_is_ignored() {
    let lines: [&[u8]; 9] = [
        b"",
        b"not json",
        b"\xff\xfe",
        b"[1,2]",
        br#"{"method":"suspended","params":{}}"#,
        br#"{"jsonrpc":"1.0","method":"suspended","params":{}}"#,
        br#"{"jsonrpc":"2.0","method":"somethingNew","params":{}}"#,
        br#"{"jsonrpc":"2.0","id":"a","result":{}}"#,
        br#"{"jsonrpc":"2.0","id":9,"method":"suspended","params":{}}"#,
    ];
    for line in lines {
        let shown = String::from_utf8_lossy(line);
        assert_eq!(decode(line, false), Incoming::Ignored, "{shown}");
        assert_eq!(decode(line, true), Incoming::Ignored, "{shown}");
    }
}

#[test]
fn a_crlf_line_reads_as_its_lf_twin() {
    let line = b"{\"jsonrpc\":\"2.0\",\"method\":\"suspended\",\"params\":{}}\r";
    let told = Incoming::Notification(ServerNotification::Suspended);
    assert_eq!(decode(line, false), told);
}

#[test]
fn sync_notifications_decode_to_events() {
    let told = |method: &str, params: Value| {
        let line = json!({"jsonrpc": "2.0", "method": method, "params": params});
        match session(line) {
            Incoming::Notification(told) => Some(crate::ClientEvent::from(told)),
            _ => None,
        }
    };
    let synced = told(
        "syncStateChanged",
        json!({"state": "synced", "dataset": "saves", "remote": "My bucket"}),
    );
    let update = |state, remote: Option<&str>, code: Option<&str>| SyncUpdate {
        state,
        dataset: Some(SyncDataset::Saves),
        remote: remote.map(str::to_owned),
        code: code.map(str::to_owned),
    };
    let wanted = update(crate::SyncState::Synced, Some("My bucket"), None);
    assert_eq!(synced, Some(crate::ClientEvent::SyncStateChanged(wanted)));

    let failed = told(
        "syncStateChanged",
        json!({"state": "error", "dataset": "saves", "code": "remote.auth-required"}),
    );
    let wanted = update(crate::SyncState::Error, None, Some("remote.auth-required"));
    assert_eq!(failed, Some(crate::ClientEvent::SyncStateChanged(wanted)));

    let conflict = told(
        "conflictDetected",
        json!({"dataset": "saves", "conflictId": "sc_0f3a9c1d"}),
    );
    let dataset = SyncDataset::Saves;
    assert_eq!(
        conflict,
        Some(crate::ClientEvent::ConflictDetected { dataset })
    );

    assert_eq!(told("syncStateChanged", json!({"state": "lost"})), None);
    assert_eq!(told("conflictDetected", json!({"dataset": "saves"})), None);
    let bare = json!({"jsonrpc": "2.0", "method": "conflictDetected"});
    assert_eq!(session(bare), Incoming::Ignored);
}
