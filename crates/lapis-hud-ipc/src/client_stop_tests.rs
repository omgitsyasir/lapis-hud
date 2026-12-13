//! Giving up, shutting down and keeping the token to itself.

use serde_json::json;

use super::support::*;
use super::*;

/// The paused clock only moves when nothing else can, so this fails only on a real hang.
const PROMPT: Duration = Duration::from_secs(1);

async fn assert_last(events: &mut mpsc::Receiver<ClientEvent>, reason: StopReason) {
    assert_eq!(events.recv().await, Some(ClientEvent::Stopped(reason)));
    assert_eq!(events.recv().await, None);
}

#[tokio::test(start_paused = true)]
async fn three_refusals_in_a_row_stop_the_client() {
    let (mut engine, _handle, mut events) = start(UP, ClientOptions::default());

    for attempt in 0..3 {
        let mut server = engine.accept().await;
        server.read_hello().await;
        // Closed without a byte, or refused in words.
        if attempt == 2 {
            server.send(&hello_refused("ipc.unauthorized")).await;
        }
    }

    assert_last(&mut events, StopReason::Rejected).await;
}

#[tokio::test(start_paused = true)]
async fn a_success_forgives_earlier_refusals() {
    let (mut engine, _handle, mut events) = start(UP, ClientOptions::default());

    // One short of the limit each time: two before any connection, one after each loss.
    for refusals in [2, 1, 1] {
        for _ in 0..refusals {
            engine.accept().await;
        }
        drop(engine.welcome().await);
        assert_eq!(events.recv().await, Some(connected()));
        assert_eq!(events.recv().await, Some(ClientEvent::Disconnected));
    }
}

#[tokio::test(start_paused = true)]
async fn no_engine_for_too_long_stops_the_client() {
    let options = ClientOptions::default();
    let started = Instant::now();
    let (_engine, _handle, mut events) = start(DOWN, options);

    assert_last(&mut events, StopReason::Unreachable).await;
    assert!(started.elapsed() >= options.give_up_after);
}

#[tokio::test(start_paused = true)]
async fn only_a_refusal_counts_against_the_refusal_limit() {
    let options = ClientOptions {
        max_rejections: 0,
        ..ClientOptions::default()
    };
    let (_engine, _handle, mut events) = start(DOWN, options);

    assert_last(&mut events, StopReason::Unreachable).await;
}

#[tokio::test(start_paused = true)]
async fn another_protocol_version_stops_the_client() {
    let (mut engine, _handle, mut events) = start(UP, ClientOptions::default());
    let mut server = engine.accept().await;
    server.read_hello().await;
    server.send(&hello_ok(2)).await;

    assert_last(&mut events, StopReason::UnsupportedProtocol).await;
}

#[tokio::test(start_paused = true)]
async fn shutdown_is_prompt_while_connecting_or_backing_off() {
    for mode in [HANGING, DOWN] {
        let (_engine, handle, mut events) = start(mode, ClientOptions::default());
        tokio::time::sleep(Duration::from_millis(10)).await;

        timeout(PROMPT, handle.shutdown()).await.unwrap();

        assert_eq!(events.recv().await, None);
    }
}

#[tokio::test(start_paused = true)]
async fn shutdown_closes_a_connection_awaiting_hello_or_reading() {
    for welcomed in [false, true] {
        let (mut engine, handle, mut events) = start(UP, ClientOptions::default());
        let server = if welcomed {
            let server = engine.welcome().await;
            assert_eq!(events.recv().await, Some(connected()));
            server
        } else {
            let mut server = engine.accept().await;
            server.read_hello().await;
            server
        };

        timeout(PROMPT, handle.shutdown()).await.unwrap();

        timeout(PROMPT, server.closed()).await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn shutdown_is_prompt_with_nobody_taking_events() {
    let options = ClientOptions {
        event_capacity: 1,
        ..ClientOptions::default()
    };
    let (mut engine, handle, _events) = start(UP, options);
    let mut server = engine.welcome().await;
    for _ in 0..10 {
        server.send(&notification("suspended", json!({}))).await;
    }
    tokio::time::sleep(Duration::from_millis(10)).await;

    timeout(PROMPT, handle.shutdown()).await.unwrap();

    timeout(PROMPT, server.closed()).await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn dropping_the_handle_or_the_receiver_closes_the_connection() {
    for drop_handle in [true, false] {
        let (mut engine, handle, mut events) = start(UP, ClientOptions::default());
        let server = engine.welcome().await;
        assert_eq!(events.recv().await, Some(connected()));

        let _kept = if drop_handle {
            drop(handle);
            (None, Some(events))
        } else {
            drop(events);
            (Some(handle), None)
        };

        timeout(PROMPT, server.closed()).await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn the_token_is_in_no_debug_output() {
    let (mut engine, handle, mut events) = start(UP, ClientOptions::default());
    let mut server = engine.accept().await;
    server.read_hello().await;
    // An engine that echoes the token must not get it into an event.
    server.send(&hello_refused(SECRET)).await;
    for _ in 0..2 {
        engine.accept().await;
    }

    let shown = format!("{:?} {handle:?} {:?}", token(), events.recv().await);

    assert!(!shown.contains(SECRET), "{shown}");
}
