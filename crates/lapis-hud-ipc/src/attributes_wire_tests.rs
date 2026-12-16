use serde_json::{json, Value};

use super::*;
use crate::query::MenuRequest;
use crate::wire::{decode, encode_query, Incoming, ServerNotification};

fn line(value: &Value) -> Vec<u8> {
    value.to_string().into_bytes()
}

fn map(pairs: &[(&str, &str)]) -> RunAttributes {
    pairs.iter().copied().collect()
}

#[test]
fn keys_follow_the_contract_pattern() {
    let longest = format!("a{}", "B".repeat(63));
    for key in ["private", "a", "game.mode2", longest.as_str()] {
        assert!(valid_key(key), "{key}");
    }
    let over = format!("a{}", "b".repeat(64));
    for key in [over.as_str(), "Private", "1a", "a-b", "", ".a", "a b", "é"] {
        assert!(!valid_key(key), "{key}");
    }
}

#[test]
fn values_may_be_256_bytes_and_no_more() {
    let id = || Value::from(1);
    let longest = "v".repeat(MAX_ATTRIBUTE_VALUE);
    assert!(encode_set(id(), "private", Some(&longest)).is_ok());
    let over = "v".repeat(MAX_ATTRIBUTE_VALUE + 1);
    let refused = encode_set(id(), "private", Some(&over)).unwrap_err();
    assert_eq!(refused.member, "value");
    let refused = encode_set(id(), "Private", Some("true")).unwrap_err();
    assert_eq!(refused.member, "key");
}

#[test]
fn a_set_always_writes_its_value_and_null_removes() {
    let on = encode_set(Value::from(1), "private", Some("true")).unwrap();
    let wanted = json!({"jsonrpc": "2.0", "id": 1, "method": "setRunAttribute",
        "params": {"key": "private", "value": "true"}});
    assert_eq!(on, wanted);
    let off = encode_set(Value::from(1), "private", None).unwrap();
    let wanted = json!({"jsonrpc": "2.0", "id": 1, "method": "setRunAttribute",
        "params": {"key": "private", "value": null}});
    assert_eq!(off, wanted);
    assert!(off
        .to_string()
        .contains(r#""params":{"key":"private","value":null}"#));
    assert_eq!(
        off["params"].as_object().unwrap().get("value"),
        Some(&Value::Null)
    );
}

#[test]
fn the_query_line_is_the_set_and_a_bad_key_is_never_written() {
    let request = MenuRequest::SetRunAttribute {
        key: "private".into(),
        value: None,
    };
    let written = encode_query(7, &request).unwrap();
    assert_eq!(written.last(), Some(&b'\n'));
    let written: Value = serde_json::from_slice(&written).unwrap();
    assert_eq!(written["id"], 7);
    assert_eq!(written["params"], json!({"key": "private", "value": null}));
    let bad = MenuRequest::SetRunAttribute {
        key: "no-dashes".into(),
        value: Some("true".into()),
    };
    assert!(encode_query(1, &bad).is_err());
}

#[test]
fn the_minor_version_is_read_only_when_it_is_a_number() {
    let hello = |minor: Value| json!({"protocolVersion": 1, "gameId": "g", "protocolMinor": minor});
    assert_eq!(protocol_minor(&hello(json!(3))), Some(3));
    assert_eq!(protocol_minor(&hello(json!("3"))), None);
    assert_eq!(protocol_minor(&hello(json!(-1))), None);
    assert_eq!(protocol_minor(&hello(json!(5_000_000_000_u64))), None);
    assert_eq!(protocol_minor(&json!({"protocolVersion": 1})), None);
}

#[test]
fn attributes_are_an_object_of_at_most_32_strings() {
    let of = |attributes: Value| attributes_of(&json!({ "attributes": attributes }));
    assert_eq!(of(json!({})), Some(RunAttributes::default()));
    let private = of(json!({"private": "true"})).unwrap();
    assert_eq!(private, map(&[("private", "true")]));
    assert!(private.is_private());
    assert_eq!(of(json!({"private": true})), None);
    assert_eq!(of(json!({"private": null})), None);
    assert_eq!(of(json!(["private"])), None);
    let full: serde_json::Map<String, Value> = (0..MAX_ATTRIBUTES)
        .map(|n| (format!("k{n}"), json!("v")))
        .collect();
    assert_eq!(
        of(Value::Object(full.clone())).unwrap().len(),
        MAX_ATTRIBUTES
    );
    let mut over = full;
    over.insert("k99".into(), json!("v"));
    assert_eq!(of(Value::Object(over)), None);
    assert_eq!(attributes_of(&json!({"startedAt": "x"})), None);
}

#[test]
fn only_true_is_private() {
    for value in ["false", "yes", "TRUE", "1", ""] {
        assert!(!map(&[("private", value)]).is_private(), "{value}");
    }
    assert!(!map(&[("other", "true")]).is_private());
    // Values stay out of the debug form, which may reach a log.
    let shown = format!("{:?}", map(&[("private", "secret-value")]));
    assert!(!shown.contains("secret-value") && shown.contains("private"));
}

#[test]
fn the_notification_decodes_and_a_malformed_one_is_dropped() {
    let notice = |params: Value| {
        let message = json!({"jsonrpc": "2.0", "method": RUN_ATTRIBUTES_CHANGED, "params": params});
        decode(&line(&message), false)
    };
    let told = notice(json!({"attributes": {"private": "true"}}));
    let wanted = ServerNotification::RunAttributesChanged(map(&[("private", "true")]));
    assert_eq!(told, Incoming::Notification(wanted));
    let empty = ServerNotification::RunAttributesChanged(RunAttributes::default());
    assert_eq!(
        notice(json!({"attributes": {}})),
        Incoming::Notification(empty)
    );
    assert_eq!(notice(json!({})), Incoming::Ignored);
    assert_eq!(
        notice(json!({"attributes": {"private": 1}})),
        Incoming::Ignored
    );
    let bare = json!({"jsonrpc": "2.0", "method": RUN_ATTRIBUTES_CHANGED});
    assert_eq!(decode(&line(&bare), false), Incoming::Ignored);
    // Ahead of the hello's answer it is kept like any other early notice.
    let early = json!({"jsonrpc": "2.0", "method": RUN_ATTRIBUTES_CHANGED,
        "params": {"attributes": {}}});
    assert!(matches!(
        decode(&line(&early), true),
        Incoming::Notification(ServerNotification::RunAttributesChanged(_))
    ));
}

#[test]
fn hello_reports_its_minor_version() {
    let hello = |result: Value| {
        let message = json!({"jsonrpc": "2.0", "id": 0, "result": result});
        decode(&line(&message), true)
    };
    let with = hello(json!({"protocolVersion": 1, "protocolMinor": 3, "gameId": "g"}));
    assert!(matches!(
        with,
        Incoming::HelloOk {
            protocol_minor: Some(3),
            ..
        }
    ));
    let without = hello(json!({"protocolVersion": 1, "gameId": "g"}));
    assert!(matches!(
        without,
        Incoming::HelloOk {
            protocol_minor: None,
            ..
        }
    ));
}
