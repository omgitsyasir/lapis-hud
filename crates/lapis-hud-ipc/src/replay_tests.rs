//! Core's fixtures played by a fake engine against the real client: what the client writes
//! must be the fixture's `send`, and what the engine says the right [`ClientEvent`]s.

use std::path::PathBuf;
use std::time::Duration;

use tokio::sync::mpsc::Receiver;

use crate::arrival::ends_arrival;
use crate::client::support::{start_with_token, token_of, Engine, Server, UP};
use crate::fixtures::{named, steps};
use crate::{
    AchievementSummary, AchievementUnlock, ClientEvent, ClientOptions, InProgress, IpcQueries,
    MenuAnswer, MenuRequest, MenuRequestKind, QueryFailure, QuickMenuSource, Rarity, SessionInfo,
    StopReason,
};

#[path = "replay_support.rs"]
mod support;
use support::*;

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

impl Run {
    async fn next(&mut self) -> ClientEvent {
        self.events.recv().await.unwrap()
    }

    /// Takes events into `seen` until one matches `until`.
    async fn until(&mut self, seen: &mut Vec<ClientEvent>, until: fn(&ClientEvent) -> bool) {
        while !seen.iter().any(until) {
            seen.push(self.next().await);
        }
    }

    /// Plays fixture `name` on the next connection; the events seen meanwhile are returned,
    /// with the server unless the fixture closes it.
    ///
    /// At IPC 1.3 the client sends its own `sessionInfo` (id 1) right after hello. A fixture
    /// whose first send is that, answered with a result, plays it as the boundary; for any
    /// other, the replay answers the boundary itself (as `session-info-ok`) at the first
    /// send, and each id of 1 or more of the fixture is then one more on the wire.
    async fn play(&mut self, name: &str) -> (Vec<ClientEvent>, Option<Server>) {
        let mut server = self.engine.accept().await;
        let mut seen = Vec::new();
        let fixture = steps(&named(name));
        let mut boundary_due = ends_arrival(fixture_minor(name));
        let mut shift = 0;
        for (kind, value) in fixture.clone() {
            match kind {
                "send" if boundary_due && value["method"] != "hello" => {
                    boundary_due = false;
                    if is_boundary(&value, &fixture) {
                        assert_sent(name, &server.read_line().await, &value);
                        continue;
                    }
                    server.read_boundary().await;
                    server.answer(1, boundary_result()).await;
                    // Taken up before any query, which it would otherwise serve.
                    let info = |e: &ClientEvent| {
                        matches!(e, ClientEvent::MenuAnswer(MenuAnswer::SessionInfo(_)))
                    };
                    self.until(&mut seen, info).await;
                    shift = 1;
                    self.send(name, &mut server, &mut seen, &shifted(&value, shift))
                        .await;
                }
                "send" => {
                    self.send(name, &mut server, &mut seen, &shifted(&value, shift))
                        .await;
                }
                "expect" => server.send(&shifted(&value, shift).to_string()).await,
                _ => return (seen, None),
            }
        }
        (seen, Some(server))
    }

    /// Asks the query of fixture step `send`, if it is the menu's, and checks the line.
    async fn send(
        &mut self,
        name: &str,
        server: &mut Server,
        seen: &mut Vec<ClientEvent>,
        send: &serde_json::Value,
    ) {
        if let Some(request) = query(send) {
            // Asked once connected, as the menu does.
            let connected = |e: &ClientEvent| matches!(e, ClientEvent::Connected { .. });
            self.until(seen, connected).await;
            if matches!(request, MenuRequest::SetRunAttribute { .. }) {
                // Paused time moves only once the client is idle: past the gap.
                tokio::time::sleep(crate::rpc::SET_GAP).await;
            }
            assert!(self.queries.request(request), "{name}");
        }
        assert_sent(name, &server.read_line().await, send);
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

/// What the client says when the replay answers the boundary: arrival over, then
/// `session-info-ok`'s session.
fn boundary_events() -> [ClientEvent; 2] {
    let info = SessionInfo {
        started_at: "2026-01-02T03:04:05Z".into(),
        playtime: Duration::from_secs(754),
        total_playtime: Duration::from_secs(36_754),
        game_name: Some("Half-Life".into()),
        game_icon_path: None,
        attributes: Some(crate::RunAttributes::default()),
    };
    [
        ClientEvent::ArrivalEnded,
        answered(MenuAnswer::SessionInfo(info)),
    ]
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
    // Its sessionInfo is the client's own, sent right after hello: nothing was asked.
    let (events, _server) = run.events_of("session-info-ok", 3).await;
    let info = SessionInfo {
        started_at: "2026-01-02T03:04:05Z".into(),
        playtime: Duration::from_secs(754),
        total_playtime: Duration::from_secs(36_754),
        game_name: Some("Half-Life".into()),
        game_icon_path: None,
        attributes: Some(crate::RunAttributes::default()),
    };
    assert_eq!(events[1], ClientEvent::ArrivalEnded);
    assert_eq!(events[2], answered(MenuAnswer::SessionInfo(info)));
}

#[tokio::test(start_paused = true)]
async fn the_achievement_summary_is_answered_in_full() {
    let mut run = fresh();
    let (events, _server) = run.events_of("achievement-summary-ok", 4).await;
    assert_eq!(events[1..3], boundary_events());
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
    assert_eq!(events[3], answered(MenuAnswer::AchievementSummary(summary)));
}

#[tokio::test(start_paused = true)]
async fn a_snapshot_without_a_label_is_scheduled() {
    let mut run = fresh();
    let (events, _server) = run.events_of("take-snapshot-no-label", 4).await;
    assert_eq!(events[1..3], boundary_events());
    assert_eq!(events[3], answered(MenuAnswer::SnapshotScheduled));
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
        // The refusal is the menu's query's (id 2), after the boundary.
        let (events, server) = run.events_of(name, 5).await;
        assert!(server.is_none(), "{name}");
        let failure = QueryFailure::Refused {
            code: "ipc.runOver".into(),
        };
        assert_eq!(events[1..3], boundary_events(), "{name}");
        assert_eq!(events[3], answered(MenuAnswer::Failed { kind, failure }));
        assert_eq!(events[4], ClientEvent::Disconnected);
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
