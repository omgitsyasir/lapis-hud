//! IPC 1.3 on the wire: `setRunAttribute`, `hello.protocolMinor` and `runAttributesChanged`,
//! in the shapes of `lapis-ipc-types`.

use serde_json::{json, Value};

use super::*;
use crate::attributes::RunAttributes;

fn line(value: &Value) -> Vec<u8> {
    value.to_string().into_bytes()
}

fn set(key: &str, value: Option<&str>) -> MenuRequest {
    MenuRequest::SetRunAttribute {
        key: key.into(),
        value: value.map(str::to_owned),
    }
}

fn map(pairs: &[(&str, &str)]) -> RunAttributes {
    pairs.iter().copied().collect()
}

fn hello_with(result: Value) -> Incoming {
    let message = json!({"jsonrpc": "2.0", "id": 0, "result": result});
    decode(&line(&message), true)
}

fn notice(params: Option<Value>) -> Incoming {
    let mut message = json!({"jsonrpc": "2.0", "method": "runAttributesChanged"});
    if let Some(params) = params {
        message["params"] = params;
    }
    decode(&line(&message), false)
}

#[test]
fn a_set_always_writes_its_value_and_null_removes() {
    let on = encode_query(7, &set("private", Some("true"))).unwrap();
    assert_eq!(on.last(), Some(&b'\n'));
    let wanted = json!({"jsonrpc": "2.0", "id": 7, "method": "setRunAttribute",
        "params": {"key": "private", "value": "true"}});
    assert_eq!(serde_json::from_slice::<Value>(&on).unwrap(), wanted);
    let off = encode_query(8, &set("private", None)).unwrap();
    assert_eq!(off.last(), Some(&b'\n'));
    let wanted = json!({"jsonrpc": "2.0", "id": 8, "method": "setRunAttribute",
        "params": {"key": "private", "value": null}});
    assert_eq!(serde_json::from_slice::<Value>(&off).unwrap(), wanted);
    let text = String::from_utf8(off).unwrap();
    assert!(text.contains(r#""value":null"#), "{text}");
}

#[test]
fn a_bad_key_or_long_value_is_never_encoded() {
    let longest_key = format!("a{}", "B".repeat(63));
    let over_key = format!("a{}", "b".repeat(64));
    for key in ["Private", "1a", "a-b", "", over_key.as_str()] {
        let refused = encode_query(1, &set(key, Some("true"))).unwrap_err();
        assert_eq!(refused.member, "key", "{key}");
    }
    for key in ["private", "game.mode2", longest_key.as_str()] {
        assert!(encode_query(1, &set(key, Some("true"))).is_ok(), "{key}");
    }
    let longest = "v".repeat(lapis_ipc_types::MAX_ATTRIBUTE_VALUE);
    assert!(encode_query(1, &set("private", Some(&longest))).is_ok());
    let over = "v".repeat(lapis_ipc_types::MAX_ATTRIBUTE_VALUE + 1);
    let refused = encode_query(1, &set("private", Some(&over))).unwrap_err();
    assert_eq!(refused.member, "value");
}

#[test]
fn hello_reports_its_minor_version() {
    let with = hello_with(json!({"protocolVersion": 1, "protocolMinor": 3, "gameId": "g"}));
    assert!(matches!(
        with,
        Incoming::HelloOk {
            protocol_minor: Some(3),
            ..
        }
    ));
    let absent = hello_with(json!({"protocolVersion": 1, "gameId": "g"}));
    let null = hello_with(json!({"protocolVersion": 1, "protocolMinor": null, "gameId": "g"}));
    for without in [absent, null] {
        assert!(
            matches!(
                without,
                Incoming::HelloOk {
                    protocol_minor: None,
                    ..
                }
            ),
            "{without:?}"
        );
    }
}

#[test]
fn a_malformed_minor_makes_the_hello_unreadable() {
    for minor in [json!("3"), json!(-1), json!(5_000_000_000_u64)] {
        let hello =
            hello_with(json!({"protocolVersion": 1, "protocolMinor": minor, "gameId": "g"}));
        assert_eq!(hello, Incoming::Ignored, "{minor}");
    }
}

#[test]
fn the_attributes_notice_decodes_and_a_malformed_one_is_dropped() {
    let told = notice(Some(json!({"attributes": {"private": "true"}})));
    let wanted = ServerNotification::RunAttributesChanged(map(&[("private", "true")]));
    assert_eq!(told, Incoming::Notification(wanted));
    let empty = ServerNotification::RunAttributesChanged(RunAttributes::default());
    assert_eq!(
        notice(Some(json!({"attributes": {}}))),
        Incoming::Notification(empty)
    );
    for params in [
        Some(json!({})),
        Some(json!({"attributes": {"private": 1}})),
        Some(json!({"attributes": null})),
        None,
    ] {
        assert_eq!(notice(params.clone()), Incoming::Ignored, "{params:?}");
    }
    // The engine caps the count on writes; the HUD reads whatever it is told.
    let many: serde_json::Map<String, Value> =
        (0..33).map(|n| (format!("k{n}"), json!("v"))).collect();
    match notice(Some(json!({ "attributes": many }))) {
        Incoming::Notification(ServerNotification::RunAttributesChanged(read)) => {
            assert_eq!(read.len(), 33);
        }
        other => panic!("not read: {other:?}"),
    }
    // Ahead of the hello's answer it is kept like any other early notice.
    let early = json!({"jsonrpc": "2.0", "method": "runAttributesChanged",
        "params": {"attributes": {}}});
    assert!(matches!(
        decode(&line(&early), true),
        Incoming::Notification(ServerNotification::RunAttributesChanged(_))
    ));
}
