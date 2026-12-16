//! Over a real pipe or socket, with a stand-in for the engine.

use std::time::Duration;

use lapis_hud_ipc::{spawn, ClientEvent, ClientOptions, IpcConfig, StopReason};
use tokio::sync::mpsc::Receiver;
use tokio::time::timeout;

#[path = "support/engine.rs"]
mod engine;

use engine::{hang_up, welcome, welcome_minor, Engine, TOKEN};

const PATIENCE: Duration = Duration::from_secs(10);

async fn next(events: &mut Receiver<ClientEvent>) -> Option<ClientEvent> {
    timeout(PATIENCE, events.recv()).await.unwrap()
}

fn connected() -> Option<ClientEvent> {
    Some(ClientEvent::Connected {
        game_id: "g".into(),
        platform: None,
        protocol_minor: None,
    })
}

#[tokio::test]
async fn a_round_trip_survives_the_server_closing() {
    let mut engine = Engine::bind();
    let config = IpcConfig::new(engine.endpoint.clone(), TOKEN).unwrap();
    let (handle, mut events) = spawn(config, ClientOptions::default());

    for _ in 0..2 {
        let server = welcome(engine.accept().await).await;
        assert_eq!(next(&mut events).await, connected());
        assert_eq!(next(&mut events).await, Some(ClientEvent::Suspended));
        hang_up(server.into_inner());
        assert_eq!(next(&mut events).await, Some(ClientEvent::Disconnected));
    }

    let _server = welcome(engine.accept().await).await;
    assert_eq!(next(&mut events).await, connected());
    timeout(PATIENCE, handle.shutdown()).await.unwrap();
}

#[tokio::test]
async fn a_run_that_is_over_stops_the_client_soon() {
    let mut engine = Engine::bind();
    let config = IpcConfig::new(engine.endpoint.clone(), TOKEN).unwrap();
    let (_handle, mut events) = spawn(config, ClientOptions::default());

    let server = welcome(engine.accept().await).await;
    assert_eq!(next(&mut events).await, connected());
    assert_eq!(next(&mut events).await, Some(ClientEvent::Suspended));
    hang_up(server.into_inner());
    // Every later connection is closed without a word.
    let refusing = tokio::spawn(async move {
        loop {
            hang_up(engine.accept().await);
        }
    });

    let stopped = async {
        assert_eq!(events.recv().await, Some(ClientEvent::Disconnected));
        events.recv().await
    };
    let stopped = timeout(Duration::from_secs(2), stopped).await.unwrap();

    assert_eq!(stopped, Some(ClientEvent::Stopped(StopReason::RunOver)));
    refusing.abort();
}

#[tokio::test]
async fn the_minor_version_of_hello_arrives_with_connected() {
    let mut engine = Engine::bind();
    let config = IpcConfig::new(engine.endpoint.clone(), TOKEN).unwrap();
    let (handle, mut events) = spawn(config, ClientOptions::default());

    let _server = welcome_minor(engine.accept().await, 3).await;
    let connected = Some(ClientEvent::Connected {
        game_id: "g".into(),
        platform: None,
        protocol_minor: Some(3),
    });
    assert_eq!(next(&mut events).await, connected);
    timeout(PATIENCE, handle.shutdown()).await.unwrap();
}
