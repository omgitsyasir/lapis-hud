//! How soon the client stops once the run or the engine is gone, on a paused clock.

use std::sync::atomic::Ordering;

use super::support::*;
use super::*;

/// The paused clock's timers have millisecond granularity.
const TIMER_SLACK: Duration = Duration::from_millis(5);

/// A client that has connected once.
async fn connected_client() -> (Engine, ClientHandle, mpsc::Receiver<ClientEvent>, Server) {
    let (mut engine, handle, mut events) = start(UP, ClientOptions::default());
    let server = engine.welcome().await;
    assert_eq!(events.recv().await, Some(connected()));
    (engine, handle, events, server)
}

/// The time from now until the client says it has stopped for `reason`.
async fn stops_after(events: &mut mpsc::Receiver<ClientEvent>, reason: StopReason) -> Duration {
    let from = Instant::now();
    assert_eq!(events.recv().await, Some(ClientEvent::Disconnected));
    assert_eq!(events.recv().await, Some(ClientEvent::Stopped(reason)));
    assert_eq!(events.recv().await, None);
    from.elapsed()
}

fn bound() -> Duration {
    ClientOptions::default().reconnect_window + Duration::from_millis(100) + TIMER_SLACK
}

#[tokio::test(start_paused = true)]
async fn a_run_that_is_over_stops_the_client_within_half_a_second() {
    let (mut engine, _handle, mut events, server) = connected_client().await;
    let from = Instant::now();
    drop(server);
    // Closed without a byte, as the engine does for a run it no longer knows.
    for _ in 0..2 {
        engine.accept().await.read_hello().await;
    }

    stops_after(&mut events, StopReason::RunOver).await;

    assert!(from.elapsed() <= Duration::from_millis(500));
}

#[tokio::test(start_paused = true)]
async fn an_engine_that_is_gone_stops_the_client_within_the_window() {
    for mode in [DOWN, HANGING] {
        let (engine, _handle, mut events, server) = connected_client().await;
        engine.mode.store(mode, Ordering::SeqCst);
        drop(server);

        let took = stops_after(&mut events, StopReason::Unreachable).await;

        assert!(took <= bound(), "{mode}: {took:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn an_engine_that_says_nothing_stops_the_client_within_the_window() {
    let (mut engine, _handle, mut events, server) = connected_client().await;
    let from = Instant::now();
    drop(server);
    let _silent = engine.accept().await;

    stops_after(&mut events, StopReason::Unreachable).await;

    assert!(from.elapsed() <= bound(), "{:?}", from.elapsed());
}

#[tokio::test(start_paused = true)]
async fn an_engine_that_says_it_is_over_is_believed_at_once() {
    for code in ["ipc.runOver", "engine.shuttingDown"] {
        for after_a_connection in [false, true] {
            let (mut engine, _handle, mut events) = start(UP, ClientOptions::default());
            if after_a_connection {
                drop(engine.welcome().await);
                assert_eq!(events.recv().await, Some(connected()));
                assert_eq!(events.recv().await, Some(ClientEvent::Disconnected));
            }
            let mut server = engine.accept().await;
            server.read_hello().await;
            let from = Instant::now();
            server.send(&hello_refused(code)).await;

            let stopped = Some(ClientEvent::Stopped(StopReason::RunOver));
            assert_eq!(events.recv().await, stopped, "{code}");
            assert_eq!(from.elapsed(), Duration::ZERO);
            assert!(engine.no_more().await, "{code}: tried again");
        }
    }
}

#[tokio::test(start_paused = true)]
async fn refusals_before_any_connection_stop_the_client_within_a_second() {
    let (mut engine, _handle, mut events) = start(UP, ClientOptions::default());
    let from = Instant::now();
    for _ in 0..3 {
        engine.accept().await.read_hello().await;
    }

    let stopped = Some(ClientEvent::Stopped(StopReason::Rejected));
    assert_eq!(events.recv().await, stopped);
    assert!(from.elapsed() <= Duration::from_secs(1));
}

#[tokio::test(start_paused = true)]
async fn an_engine_back_within_the_window_is_taken_up_again() {
    let (mut engine, _handle, mut events, server) = connected_client().await;
    engine.mode.store(DOWN, Ordering::SeqCst);
    drop(server);
    assert_eq!(events.recv().await, Some(ClientEvent::Disconnected));
    tokio::time::sleep(Duration::from_millis(500)).await;
    engine.mode.store(UP, Ordering::SeqCst);

    let _server = engine.welcome().await;

    assert_eq!(events.recv().await, Some(connected()));
}

#[tokio::test(start_paused = true)]
async fn a_lasting_connection_is_retried_at_once() {
    let (mut engine, _handle, mut events, server) = connected_client().await;
    tokio::time::sleep(ClientOptions::default().stable_after).await;
    let from = Instant::now();
    drop(server);
    let _server = engine.welcome().await;

    assert_eq!(events.recv().await, Some(ClientEvent::Disconnected));
    assert_eq!(events.recv().await, Some(connected()));
    assert_eq!(from.elapsed(), Duration::ZERO);
}

#[tokio::test(start_paused = true)]
async fn connections_that_keep_ending_are_spaced_out() {
    let (mut engine, _handle, mut events) = start(UP, ClientOptions::default());
    let from = Instant::now();
    let mut connections = 0;

    while from.elapsed() < Duration::from_secs(60) {
        drop(engine.welcome().await);
        assert_eq!(events.recv().await, Some(connected()));
        assert_eq!(events.recv().await, Some(ClientEvent::Disconnected));
        connections += 1;
    }

    // Delays of 0.1, 0.2, 0.4 … 6.4 s and then 10 s each.
    assert!((8..=13).contains(&connections), "{connections}");
}
