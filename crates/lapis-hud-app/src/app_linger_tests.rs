//! Sync toasts after the run's connection closed: how long they keep the HUD up.

use lapis_hud_ipc::{SyncDataset, SyncState, SyncUpdate};

use super::*;

fn ms(milliseconds: u64) -> Duration {
    Duration::from_millis(milliseconds)
}

fn client(app: &mut App, event: ClientEvent, now: Duration) -> Flow {
    app.handle(Msg::Client(event), now)
}

fn synced() -> ClientEvent {
    ClientEvent::SyncStateChanged(SyncUpdate {
        state: SyncState::Synced,
        dataset: Some(SyncDataset::Saves),
        remote: None,
        code: None,
    })
}

fn connected() -> ClientEvent {
    ClientEvent::Connected {
        game_id: "game".into(),
        platform: None,
        protocol_minor: None,
    }
}

/// Connected at 0, a sync toast at 9.5 s, the connection lost at 10 s.
fn lost_with_a_sync_toast(options: HudOptions) -> App {
    let mut app = App::new(options);
    for (event, at) in [
        (connected(), ms(0)),
        (synced(), ms(9_500)),
        (ClientEvent::Disconnected, ms(10_000)),
    ] {
        assert_eq!(client(&mut app, event, at), Flow::Continue);
    }
    app
}

const RUN_OVER: Exit = Exit::Stopped(StopReason::RunOver);

#[test]
fn a_sync_toast_keeps_the_hud_after_stopped_until_the_deadline() {
    let mut app = lost_with_a_sync_toast(HudOptions::default());
    let stopped = ClientEvent::Stopped(StopReason::RunOver);
    assert_eq!(client(&mut app, stopped, ms(11_000)), Flow::Continue);
    assert_eq!(app.poll(ms(11_000)), Flow::Continue);
    let (frame, wait) = app.frame(ms(12_000));
    assert_eq!(frame.toasts.len(), 1);
    assert!(wait <= ms(1_000));
    // Never asks to wait past the deadline.
    assert_eq!(app.frame(ms(12_950)).1, ms(50));

    assert_eq!(app.poll(ms(12_900)), Flow::Continue);
    assert_eq!(app.poll(ms(13_000)), Flow::Exit(RUN_OVER));
}

#[test]
fn it_exits_once_the_sync_toasts_are_gone() {
    let mut app = lost_with_a_sync_toast(HudOptions {
        toast_duration: ms(1_000),
        ..HudOptions::default()
    });
    let stopped = ClientEvent::Stopped(StopReason::Unreachable);
    assert_eq!(client(&mut app, stopped, ms(10_200)), Flow::Continue);
    assert_eq!(app.poll(ms(10_400)), Flow::Continue);
    // The toast's time is up at 10.5 s; its fade still shows.
    assert_eq!(app.poll(ms(10_500)), Flow::Continue);
    let gone = app.poll(ms(10_700));
    assert_eq!(gone, Flow::Exit(Exit::Stopped(StopReason::Unreachable)));
}

#[test]
fn stopped_long_after_the_close_exits_at_once() {
    let mut app = lost_with_a_sync_toast(HudOptions::default());
    let stopped = ClientEvent::Stopped(StopReason::RunOver);
    assert_eq!(client(&mut app, stopped, ms(13_000)), Flow::Exit(RUN_OVER));
}

#[test]
fn no_linger_without_a_lost_connection_or_for_rejected_and_unsupported() {
    // Never lost: the toast is there, but nothing was closed.
    let mut app = App::default();
    client(&mut app, connected(), ms(0));
    client(&mut app, synced(), ms(1));
    let stopped = ClientEvent::Stopped(StopReason::RunOver);
    assert_eq!(client(&mut app, stopped, ms(2)), Flow::Exit(RUN_OVER));

    for reason in [StopReason::Rejected, StopReason::UnsupportedProtocol] {
        let mut app = lost_with_a_sync_toast(HudOptions::default());
        let stopped = ClientEvent::Stopped(reason);
        let exit = Flow::Exit(Exit::Stopped(reason));
        assert_eq!(client(&mut app, stopped, ms(10_100)), exit, "{reason:?}");
    }

    // Lost, but with only an unlock on screen.
    let mut app = App::default();
    client(&mut app, connected(), ms(0));
    let unlock = lapis_hud_ipc::AchievementUnlock {
        api_name: "a".into(),
        ..Default::default()
    };
    client(&mut app, ClientEvent::AchievementUnlocked(unlock), ms(1));
    client(&mut app, ClientEvent::Disconnected, ms(2));
    let stopped = ClientEvent::Stopped(StopReason::RunOver);
    assert_eq!(client(&mut app, stopped, ms(3)), Flow::Exit(RUN_OVER));
}

#[test]
fn the_menu_stays_closed_while_lingering() {
    let mut app = lost_with_a_sync_toast(HudOptions::default());
    let stopped = ClientEvent::Stopped(StopReason::RunOver);
    assert_eq!(client(&mut app, stopped, ms(11_000)), Flow::Continue);

    let toggle = Msg::Menu(crate::menu::MenuInput::Toggle);
    assert_eq!(app.handle(toggle, ms(11_100)), Flow::Continue);
    assert!(!app.menu_open());
    let (frame, _) = app.frame(ms(11_100));
    assert!(!frame.has_menu());
    assert_eq!(frame.toasts.len(), 1);
}

#[test]
fn a_signal_ends_the_linger_at_once() {
    for (msg, exit) in [
        (Msg::Signal, Exit::Signal),
        (Msg::SessionEnd, Exit::SessionEnd),
    ] {
        let mut app = lost_with_a_sync_toast(HudOptions::default());
        let stopped = ClientEvent::Stopped(StopReason::RunOver);
        assert_eq!(client(&mut app, stopped, ms(11_000)), Flow::Continue);
        assert_eq!(app.handle(msg, ms(11_100)), Flow::Exit(exit));
    }
}
