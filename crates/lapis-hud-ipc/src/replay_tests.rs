//! Core's fixtures played by a fake engine against the real client: what the client writes
//! must be the fixture's `send`, and what the engine says the right [`ClientEvent`]s.

use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::mpsc::Receiver;

use crate::client::support::{start_with_token, token_of, Engine, Server, UP};
use crate::fixtures::{named, steps};
use crate::{
    AchievementSummary, AchievementUnlock, ClientEvent, ClientOptions, InProgress, IpcQueries,
    MenuAnswer, MenuRequest, MenuRequestKind, QueryFailure, QuickMenuSource, Rarity, SessionInfo,
    StopReason,
};

const GAME: &str = "00000000-0000-4000-8000-000000000001";

struct Run {
    engine: Engine,
    queries: IpcQueries,
    events: Receiver<ClientEvent>,
    _handle: crate::ClientHandle,
}

fn fresh() -> Run {
    let token = token_of("fixture-token");
    let (engine, handle, events) = start_with_token(UP, ClientOptions::default(), token);
    let queries = handle.queries();
    Run {
        engine,
        queries,
        events,
        _handle: handle,
    }
}

/// A send's request, when it is one the menu asks.
fn query(send: &Value) -> Option<MenuRequest> {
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
fn assert_sent(name: &str, wrote: &Value, send: &Value) {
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

impl Run {
    async fn next(&mut self) -> ClientEvent {
        self.events.recv().await.unwrap()
    }

    /// Plays fixture `name` on the next connection; the events seen meanwhile are returned,
    /// with the server unless the fixture closes it.
    async fn play(&mut self, name: &str) -> (Vec<ClientEvent>, Option<Server>) {
        let mut server = self.engine.accept().await;
        let mut seen = Vec::new();
        for (kind, value) in steps(&named(name)) {
            match kind {
                "send" => {
                    if let Some(request) = query(&value) {
                        // Asked once connected, as the menu does.
                        while !seen
                            .iter()
                            .any(|e| matches!(e, ClientEvent::Connected { .. }))
                        {
                            seen.push(self.next().await);
                        }
                        if matches!(request, MenuRequest::SetRunAttribute { .. }) {
                            // Paused time moves only once the client is idle: past the gap.
                            tokio::time::sleep(crate::rpc::SET_GAP).await;
                        }
                        assert!(self.queries.request(request), "{name}");
                    }
                    assert_sent(name, &server.read_line().await, &value);
                }
                "expect" => server.send(&value.to_string()).await,
                _ => return (seen, None),
            }
        }
        (seen, Some(server))
    }

    /// Plays `name` and takes `count` events in all.
    async fn events_of(&mut self, name: &str, count: usize) -> (Vec<ClientEvent>, Option<Server>) {
        let (mut seen, server) = self.play(name).await;
        while seen.len() < count {
            seen.push(self.next().await);
        }
        assert_eq!(seen.len(), count, "{name}: {seen:?}");
        (seen, server)
    }
}

fn connected(platform: Option<&str>, protocol_minor: Option<u32>) -> ClientEvent {
    ClientEvent::Connected {
        game_id: GAME.into(),
        platform: platform.map(str::to_owned),
        protocol_minor,
    }
}

/// `protocolMinor` of the fixture's hello answer (IPC 1.3), if it says one.
fn fixture_minor(name: &str) -> Option<u32> {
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

fn answered(answer: MenuAnswer) -> ClientEvent {
    ClientEvent::MenuAnswer(answer)
}

#[tokio::test(start_paused = true)]
async fn hello_with_and_without_a_platform() {
    for (name, platform) in [
        ("hello-ok", Some("steam")),
        ("hello-ok-without-platform", None),
    ] {
        let mut run = fresh();
        let (events, _server) = run.events_of(name, 1).await;
        let minor = Some(lapis_ipc_types::PROTOCOL_MINOR);
        assert_eq!(fixture_minor(name), minor, "{name}");
        assert_eq!(events, [connected(platform, minor)], "{name}");
    }
}

#[tokio::test(start_paused = true)]
async fn notifications_become_events() {
    let mut run = fresh();
    let (events, _server) = run.events_of("notify-achievement-unlocked", 2).await;
    let icon = format!("/home/ada/.lapis/media/{GAME}/achievements/icon.png");
    let unlock = AchievementUnlock {
        api_name: "ACH_FIRST_BLOOD".into(),
        unlocked_at: Some("2026-01-02T03:04:05Z".into()),
        title: Some("First blood".into()),
        description: Some("Win a fight".into()),
        rarity: Some(Rarity::Rare),
        icon_path: Some(PathBuf::from(icon)),
    };
    assert_eq!(
        events,
        [
            connected(Some("steam"), fixture_minor("notify-achievement-unlocked")),
            ClientEvent::AchievementUnlocked(unlock)
        ]
    );

    for (name, told) in [
        ("notify-suspended", ClientEvent::Suspended),
        ("notify-resumed", ClientEvent::Resumed),
    ] {
        let mut run = fresh();
        let (events, _server) = run.events_of(name, 2).await;
        assert_eq!(events[1], told, "{name}");
    }
}

#[tokio::test(start_paused = true)]
async fn session_info_is_answered_in_full() {
    let mut run = fresh();
    let (events, _server) = run.events_of("session-info-ok", 2).await;
    let info = SessionInfo {
        started_at: "2026-01-02T03:04:05Z".into(),
        playtime: Duration::from_secs(754),
        total_playtime: Duration::from_secs(36_754),
        game_name: Some("Half-Life".into()),
        attributes: Some(crate::RunAttributes::default()),
    };
    assert_eq!(events[1], answered(MenuAnswer::SessionInfo(info)));
}

#[tokio::test(start_paused = true)]
async fn the_achievement_summary_is_answered_in_full() {
    let mut run = fresh();
    let (events, _server) = run.events_of("achievement-summary-ok", 2).await;
    let win = AchievementUnlock {
        api_name: "ACH_WIN".into(),
        unlocked_at: Some("2026-01-03T00:00:00Z".into()),
        title: Some("Winner".into()),
        description: None,
        rarity: Some(Rarity::Rare),
        icon_path: Some(format!("/home/ada/.lapis/media/{GAME}/achievements/win.png").into()),
    };
    let first = AchievementUnlock {
        api_name: "ACH_FIRST_BLOOD".into(),
        unlocked_at: Some("2026-01-02T03:04:05Z".into()),
        ..AchievementUnlock::default()
    };
    let collector = InProgress {
        api_name: "ACH_COLLECTOR".into(),
        title: Some("Collector".into()),
        current: 3,
        max: 10,
    };
    let summary = AchievementSummary {
        unlocked: 2,
        total: 3,
        recent: vec![win, first],
        in_progress: vec![collector],
    };
    assert_eq!(events[1], answered(MenuAnswer::AchievementSummary(summary)));
}

#[tokio::test(start_paused = true)]
async fn a_snapshot_without_a_label_is_scheduled() {
    let mut run = fresh();
    let (events, _server) = run.events_of("take-snapshot-no-label", 2).await;
    assert_eq!(events[1], answered(MenuAnswer::SnapshotScheduled));
}

#[tokio::test(start_paused = true)]
async fn a_query_after_the_run_is_refused_and_the_run_ends() {
    let cases = [
        ("session-info-run-over", MenuRequestKind::SessionInfo),
        (
            "achievement-summary-run-over",
            MenuRequestKind::AchievementSummary,
        ),
    ];
    for (name, kind) in cases {
        let mut run = fresh();
        let (events, server) = run.events_of(name, 3).await;
        assert!(server.is_none(), "{name}");
        let failure = QueryFailure::Refused {
            code: "ipc.runOver".into(),
        };
        assert_eq!(events[1], answered(MenuAnswer::Failed { kind, failure }));
        assert_eq!(events[2], ClientEvent::Disconnected);
        // The engine no longer knows the token.
        for _ in 0..2 {
            run.engine.accept().await.read_hello().await;
        }
        assert_eq!(run.next().await, ClientEvent::Stopped(StopReason::RunOver));
    }
}

#[tokio::test(start_paused = true)]
async fn too_many_connections_is_tried_again() {
    let mut run = fresh();
    let (events, server) = run.play("hello-too-many-connections").await;
    assert!(events.is_empty() && server.is_none());
    let (events, _server) = run.events_of("hello-ok", 1).await;
    assert_eq!(
        events,
        [connected(Some("steam"), fixture_minor("hello-ok"))]
    );
}

#[tokio::test(start_paused = true)]
async fn an_unknown_token_is_a_refusal() {
    let mut run = fresh();
    for _ in 0..3 {
        let (events, server) = run.play("hello-unknown-token").await;
        assert!(events.is_empty() && server.is_none());
    }
    assert_eq!(run.next().await, ClientEvent::Stopped(StopReason::Rejected));
}

#[path = "replay_sync_tests.rs"]
mod sync;

#[path = "replay_attribute_tests.rs"]
mod attributes;
