//! What the replays share: reading a fixture's sends as the menu's queries, and the boundary
//! `sessionInfo` of IPC 1.3 that the client sends by itself right after `hello`.

use serde_json::{json, Value};

use crate::fixtures::{named, steps};
use crate::{ClientEvent, MenuAnswer, MenuRequest};

pub(super) const GAME: &str = "00000000-0000-4000-8000-000000000001";

/// A send's request, when it is one the menu asks.
pub(super) fn query(send: &Value) -> Option<MenuRequest> {
    let label = send.pointer("/params/label").and_then(Value::as_str);
    match send["method"].as_str()? {
        "sessionInfo" => Some(MenuRequest::SessionInfo),
        "achievementSummary" => Some(MenuRequest::AchievementSummary),
        "takeSnapshot" => Some(MenuRequest::TakeSnapshot {
            label: label.map(str::to_owned),
        }),
        "setRunAttribute" => Some(MenuRequest::SetRunAttribute {
            key: send.pointer("/params/key")?.as_str()?.to_owned(),
            value: send
                .pointer("/params/value")
                .and_then(Value::as_str)
                .map(str::to_owned),
        }),
        _ => None,
    }
}

/// What the client wrote against what the fixture says it sends.
pub(super) fn assert_sent(name: &str, wrote: &Value, send: &Value) {
    if send["method"] == "hello" {
        // The token is the run's: a fixture with another stands for a run nobody knows.
        assert_eq!(wrote["id"], send["id"], "{name}");
        assert_eq!(wrote["params"]["protocolVersion"], 1, "{name}");
        return;
    }
    let mut send = send.clone();
    if send.get("params").is_none() {
        send["params"] = json!({});
    }
    assert_eq!(wrote, &send, "{name}");
}

pub(super) fn connected(platform: Option<&str>, protocol_minor: Option<u32>) -> ClientEvent {
    ClientEvent::Connected {
        game_id: GAME.into(),
        platform: platform.map(str::to_owned),
        protocol_minor,
    }
}

/// `protocolMinor` of the fixture's hello answer (IPC 1.3), if it says one.
pub(super) fn fixture_minor(name: &str) -> Option<u32> {
    let minor = steps(&named(name)).into_iter().find_map(|(kind, value)| {
        let hello = kind == "expect" && value["id"] == 0;
        hello.then(|| {
            value
                .pointer("/result/protocolMinor")
                .and_then(Value::as_u64)
        })
    });
    minor.flatten().and_then(|minor| u32::try_from(minor).ok())
}

pub(super) fn answered(answer: MenuAnswer) -> ClientEvent {
    ClientEvent::MenuAnswer(answer)
}

/// Whether fixture step `send` (after the hello) is the client's own boundary: `sessionInfo`
/// id 1 answered with a result in `steps`. Any other first send, a refused `sessionInfo`
/// included, is the menu's, played after a boundary the replay answers itself.
pub(super) fn is_boundary(send: &Value, steps: &[(&str, Value)]) -> bool {
    let answer = steps
        .iter()
        .find(|(kind, value)| *kind == "expect" && value["id"] == 1);
    send["method"] == "sessionInfo"
        && send["id"] == 1
        && answer.is_some_and(|(_, value)| value.get("result").is_some())
}

/// The result the replay answers the boundary with: that of fixture `session-info-ok`.
pub(super) fn boundary_result() -> Value {
    let found = steps(&named("session-info-ok"))
        .into_iter()
        .find(|(kind, value)| *kind == "expect" && value["id"] == 1);
    found.expect("session-info-ok's answer").1["result"].clone()
}

/// `value` with its integer `id` of 1 or more moved up by `by`: once the boundary took id 1,
/// every query of the fixture comes one later.
pub(super) fn shifted(value: &Value, by: u64) -> Value {
    let mut value = value.clone();
    if let Some(id) = value
        .get("id")
        .and_then(Value::as_u64)
        .filter(|id| *id >= 1)
    {
        value["id"] = json!(id + by);
    }
    value
}
