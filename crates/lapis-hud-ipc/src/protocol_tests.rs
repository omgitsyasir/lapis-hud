use super::*;
use crate::IpcConfig;

fn unlocked(params: &str) -> AchievementUnlock {
    let line = format!(r#"{{"jsonrpc":"2.0","method":"achievementUnlocked","params":{params}}}"#);
    match decode(line.as_bytes()) {
        Incoming::Notification(ServerNotification::AchievementUnlocked(unlock)) => unlock,
        other => panic!("not an unlock: {other:?}"),
    }
}

#[test]
fn hello_carries_the_token_and_version() {
    #[cfg(windows)]
    let endpoint = r"\\.\pipe\lapis-0a";
    #[cfg(unix)]
    let endpoint = "/tmp/lapis.sock";
    let config = IpcConfig::new(endpoint, "0123abcd").unwrap();

    let line = encode_hello(&config.token);

    assert_eq!(line.last(), Some(&b'\n'));
    let sent: Value = serde_json::from_slice(&line).unwrap();
    assert_eq!(
        sent,
        json!({"jsonrpc": "2.0", "id": 1, "method": "hello",
               "params": {"token": "0123abcd", "protocolVersion": 1}})
    );
}

#[test]
fn the_specs_own_lines_decode() {
    let lines = [
        r#"{"jsonrpc":"2.0","method":"achievementUnlocked","params":{"apiName":"ACH_FIRST_BLOOD","unlockedAt":"2026-01-02T03:04:05Z"}}"#,
        r#"{"jsonrpc":"2.0","method":"suspended","params":{}}"#,
        "{\"jsonrpc\":\"2.0\",\"method\":\"resumed\",\"params\":{}}\r",
    ];
    let expected = [
        ServerNotification::AchievementUnlocked(AchievementUnlock {
            api_name: "ACH_FIRST_BLOOD".into(),
            unlocked_at: Some("2026-01-02T03:04:05Z".into()),
            ..Default::default()
        }),
        ServerNotification::Suspended,
        ServerNotification::Resumed,
    ];
    for (line, expected) in lines.iter().zip(expected) {
        assert_eq!(decode(line.as_bytes()), Incoming::Notification(expected));
    }

    let response = br#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1,"gameId":"6f1c2f0e-8a57-4a1c-9b55-0d8f4a2b7c11"}}"#;
    assert_eq!(
        decode(response),
        Incoming::HelloOk {
            protocol_version: 1,
            game_id: "6f1c2f0e-8a57-4a1c-9b55-0d8f4a2b7c11".into(),
        }
    );
}

#[test]
fn presentation_members_are_read_when_sent() {
    let unlock = unlocked(
        r#"{"apiName":"A","name":"First","description":"Do it","rarity":"UltraRare","iconPath":"C:\\media\\a.png","new":1}"#,
    );

    assert_eq!(unlock.display_title(), "First");
    assert_eq!(unlock.description.as_deref(), Some("Do it"));
    assert_eq!(unlock.rarity, Some(Rarity::UltraRare));
    assert_eq!(unlock.icon_path, Some(PathBuf::from(r"C:\media\a.png")));
}

#[test]
fn absent_or_unusable_members_never_drop_the_unlock() {
    let bare = unlocked(r#"{"apiName":"A"}"#);
    assert_eq!(bare.display_title(), "A");
    assert_eq!(bare.unlocked_at, None);

    let odd = unlocked(
        r#"{"apiName":"A","name":7,"description":null,"rarity":"Mythic","iconPath":"","unlockedAt":[]}"#,
    );
    assert_eq!(odd, bare);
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
        let unlock = unlocked(&format!(r#"{{"apiName":"A","rarity":"{name}"}}"#));
        assert_eq!(unlock.rarity, Some(rarity), "{name}");
    }
}

#[test]
fn a_refused_hello_keeps_the_code() {
    let line = br#"{"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"ipc.tooManyConnections","data":{"code":"ipc.tooManyConnections"}}}"#;
    let code = Some("ipc.tooManyConnections".into());
    assert_eq!(decode(line), Incoming::HelloError { code });

    let line = br#"{"jsonrpc":"2.0","id":1,"error":{"code":-32600,"message":"no"}}"#;
    assert_eq!(decode(line), Incoming::HelloError { code: None });
}

#[test]
fn anything_else_is_ignored() {
    let lines: [&[u8]; 9] = [
        b"",
        b"not json",
        b"\xff\xfe",
        b"[1,2]",
        br#"{"method":"suspended","params":{}}"#,
        br#"{"jsonrpc":"2.0","method":"somethingNew","params":{}}"#,
        br#"{"jsonrpc":"2.0","method":"achievementUnlocked","params":{"apiName":5}}"#,
        br#"{"jsonrpc":"2.0","id":2,"result":{}}"#,
        br#"{"jsonrpc":"2.0","id":9,"method":"suspended","params":{}}"#,
    ];
    for line in lines {
        let shown = String::from_utf8_lossy(line);
        assert_eq!(decode(line), Incoming::Ignored, "{shown}");
    }
}

#[test]
fn every_consumed_notification_is_decoded() {
    for name in crate::surface::NOTIFICATIONS_CONSUMED {
        let line = format!(r#"{{"jsonrpc":"2.0","method":"{name}","params":{{"apiName":"A"}}}}"#);
        let decoded = decode(line.as_bytes());
        assert!(
            matches!(decoded, Incoming::Notification(_)),
            "{name}: {decoded:?}"
        );
    }
}

#[test]
fn hello_uses_the_sent_method() {
    #[cfg(windows)]
    let endpoint = r"\\.\pipe\lapis-0a";
    #[cfg(unix)]
    let endpoint = "/tmp/lapis.sock";
    let config = IpcConfig::new(endpoint, "0123abcd").unwrap();
    let line = encode_hello(&config.token);
    let sent: Value = serde_json::from_slice(line.trim_ascii_end()).unwrap();
    let method = sent["method"].as_str().unwrap();
    assert!(crate::surface::METHODS_SENT.contains(&method), "{method}");
}
