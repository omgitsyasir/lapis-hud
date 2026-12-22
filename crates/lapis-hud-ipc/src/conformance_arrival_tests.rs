//! The arrival steps of core's fixtures (IPC 1.3, `"arrival": true` on an `expect`): sync
//! notices right after the `hello` answer, in dataset-name order, ended by the answer to the
//! next request.

use serde_json::Value;

use crate::fixtures::{all, arrivals, named, steps};
use crate::wire::{decode, Incoming, ServerNotification};
use crate::{SyncDataset, SyncState, SyncUpdate};

fn is_hello_answer(kind: &str, value: &Value) -> bool {
    kind == "expect" && value["id"] == 0
}

#[test]
fn arrival_steps_are_sync_notices_right_after_hello() {
    let mut seen = 0;
    for (name, fixture) in all() {
        let steps = steps(&fixture);
        let flags = arrivals(&fixture);
        assert_eq!(flags.len(), steps.len(), "{name}");
        let mut datasets: Vec<String> = Vec::new();
        for (at, ((kind, value), arrival)) in steps.iter().zip(&flags).enumerate() {
            if !arrival {
                continue;
            }
            seen += 1;
            assert_eq!(*kind, "expect", "{name}");
            assert!(value.get("id").is_none(), "{name}: {value}");
            assert_eq!(value["method"], "syncStateChanged", "{name}");
            let decoded = decode(value.to_string().as_bytes(), false);
            assert!(
                matches!(
                    decoded,
                    Incoming::Notification(ServerNotification::SyncStateChanged(_))
                ),
                "{name}: {value}"
            );
            let (before_kind, before) = &steps[at - 1];
            assert!(
                is_hello_answer(before_kind, before) || flags[at - 1],
                "{name}: an arrival step not right after hello"
            );
            let dataset = value["params"]["dataset"].as_str().unwrap().to_owned();
            if let Some(last) = datasets.last() {
                assert!(last.as_bytes() < dataset.as_bytes(), "{name}: out of order");
            }
            datasets.push(dataset);
        }
    }
    assert!(seen > 0, "no fixture has arrival steps");
}

#[test]
fn the_arrival_fixture_is_read_member_by_member() {
    let fixture = named("notify-sync-state-on-arrival");
    let steps = steps(&fixture);
    let flags = arrivals(&fixture);
    assert_eq!(flags, [false, false, true, true, false, false]);
    assert_eq!(steps[1].1.pointer("/result/protocolMinor"), Some(&4.into()));

    let told: Vec<SyncUpdate> = flags
        .iter()
        .zip(&steps)
        .filter(|(arrival, _)| **arrival)
        .map(
            |(_, (_, value))| match decode(value.to_string().as_bytes(), false) {
                Incoming::Notification(ServerNotification::SyncStateChanged(update)) => update,
                other => panic!("not a sync notice: {other:?}"),
            },
        )
        .collect();
    let playtime = SyncUpdate {
        state: SyncState::Offline,
        dataset: Some(SyncDataset::Playtime),
        remote: None,
        code: None,
    };
    let saves = SyncUpdate {
        state: SyncState::Error,
        dataset: Some(SyncDataset::Saves),
        remote: None,
        code: Some("remote.auth-required".into()),
    };
    assert_eq!(told, [playtime, saves]);

    let first_send = steps
        .iter()
        .enumerate()
        .skip(2)
        .find(|(_, (kind, _))| *kind == "send")
        .map(|(at, (_, value))| (at, value.clone()))
        .unwrap();
    assert_eq!(first_send.1["id"], 1);
    assert_eq!(first_send.1["method"], "sessionInfo");
    let answer = steps
        .iter()
        .position(|(kind, value)| *kind == "expect" && value["id"] == 1)
        .unwrap();
    assert!(first_send.0 < answer);
    for (at, arrival) in flags.iter().enumerate() {
        assert!(!arrival || at < answer, "an arrival step after its answer");
    }
}

#[test]
fn steps_without_arrival_are_not_flagged() {
    for name in ["hello-ok", "session-info-ok"] {
        let fixture = named(name);
        let flags = arrivals(&fixture);
        assert_eq!(flags.len(), steps(&fixture).len(), "{name}");
        assert!(flags.iter().all(|arrival| !arrival), "{name}");
    }
}
