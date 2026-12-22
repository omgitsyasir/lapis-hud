//! The run-attribute fixtures of IPC 1.3 played against the real client.

use super::*;
use crate::RunAttributes;

fn attributes(pairs: &[(&str, &str)]) -> RunAttributes {
    pairs.iter().copied().collect()
}

#[tokio::test(start_paused = true)]
async fn set_run_attribute_plays_against_the_real_client() {
    let mut run = fresh();
    let (events, _server) = run.events_of("set-run-attribute", 8).await;
    let private = attributes(&[("private", "true")]);
    let info = SessionInfo {
        started_at: "2026-01-02T03:04:05Z".into(),
        playtime: Duration::from_secs(754),
        total_playtime: Duration::from_secs(36_754),
        game_name: Some("Example Game".into()),
        game_icon_path: None,
        attributes: Some(private.clone()),
    };
    assert_eq!(
        events,
        [
            connected(Some("steam"), Some(4)),
            ClientEvent::ArrivalEnded,
            boundary_events()[1].clone(),
            answered(MenuAnswer::RunAttributes(private.clone())),
            ClientEvent::RunAttributesChanged(private),
            answered(MenuAnswer::SessionInfo(info)),
            answered(MenuAnswer::RunAttributes(RunAttributes::default())),
            ClientEvent::RunAttributesChanged(RunAttributes::default()),
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn the_attributes_notification_plays_against_the_real_client() {
    let mut run = fresh();
    let (events, _server) = run.events_of("notify-run-attributes-changed", 2).await;
    assert_eq!(
        events,
        [
            connected(Some("steam"), Some(4)),
            ClientEvent::RunAttributesChanged(attributes(&[("private", "true")])),
        ]
    );
}

/// The fixture's own send has key `Private`, which the HUD never writes: its error is
/// played against a set the HUD would send, and its send is refused before the wire.
#[tokio::test(start_paused = true)]
async fn the_engines_invalid_attribute_refusal_reaches_the_menu() {
    let fixture = named("set-run-attribute-invalid");
    let steps = steps(&fixture);
    let expect = |id: u64| {
        let found = steps
            .iter()
            .find(|(kind, value)| *kind == "expect" && value["id"] == id);
        // One later on the wire: the boundary took id 1.
        shifted(&found.unwrap().1, 1).to_string()
    };
    let (_, own) = steps
        .iter()
        .find(|(kind, value)| *kind == "send" && value["method"] == "setRunAttribute")
        .unwrap();

    let mut run = fresh();
    let mut server = run.engine.accept().await;
    server.read_hello().await;
    server.send(&expect(0)).await;
    assert_eq!(run.next().await, connected(Some("steam"), Some(4)));
    server.read_boundary().await;
    server.answer(1, boundary_result()).await;
    assert_eq!([run.next().await, run.next().await], boundary_events());

    let set = |key: &str, value: &str| MenuRequest::SetRunAttribute {
        key: key.into(),
        value: Some(value.into()),
    };
    assert!(run.queries.request(set("private", "true")));
    assert_eq!(server.read_line().await["id"], 2);
    server.send(&expect(1)).await;
    let refused = QueryFailure::Refused {
        code: "run.invalidAttribute".into(),
    };
    let kind = MenuRequestKind::SetRunAttribute;
    let failure = MenuAnswer::Failed {
        kind,
        failure: refused,
    };
    assert_eq!(run.next().await, answered(failure));

    tokio::time::sleep(crate::rpc::SET_GAP).await;
    let params = &own["params"];
    let key = params["key"].as_str().unwrap();
    assert_eq!(key, "Private");
    assert!(run
        .queries
        .request(set(key, params["value"].as_str().unwrap())));
    let failure = QueryFailure::Unexpected;
    assert_eq!(
        run.next().await,
        answered(MenuAnswer::Failed { kind, failure })
    );
    let nothing = tokio::time::timeout(Duration::from_secs(1), server.read_line()).await;
    assert!(nothing.is_err(), "a line was written: {nothing:?}");
}
