//! What ends the HUD, and how often it wants to draw.

use lapis_hud_ipc::AchievementUnlock;

use super::*;

fn with_a_toast() -> App {
    let mut app = App::default();
    let achievement = AchievementUnlock {
        api_name: "a".into(),
        ..Default::default()
    };
    let event = ClientEvent::AchievementUnlocked(achievement);
    assert_eq!(
        app.handle(Msg::Client(event), Duration::ZERO),
        Flow::Continue
    );
    app
}

#[test]
fn every_end_is_immediate_with_a_toast_on_screen() {
    let stopped = |reason| {
        let msg = Msg::Client(ClientEvent::Stopped(reason));
        (msg, Exit::Stopped(reason))
    };
    let ends = [
        (Msg::Signal, Exit::Signal),
        (Msg::SessionEnd, Exit::SessionEnd),
        stopped(StopReason::RunOver),
        stopped(StopReason::Rejected),
        stopped(StopReason::Unreachable),
        stopped(StopReason::UnsupportedProtocol),
    ];
    for (msg, exit) in ends {
        let mut app = with_a_toast();
        assert!(!app.frame(Duration::ZERO).0.is_empty());

        assert_eq!(app.handle(msg, Duration::ZERO), Flow::Exit(exit));
    }
}

#[test]
fn a_lost_connection_alone_ends_nothing() {
    let mut app = with_a_toast();
    let lost = Msg::Client(ClientEvent::Disconnected);

    assert_eq!(app.handle(lost, Duration::ZERO), Flow::Continue);
    assert!(!app.frame(Duration::ZERO).0.is_empty());
}

#[test]
fn it_draws_often_only_while_something_moves() {
    assert_eq!(App::default().frame(Duration::ZERO).1, IDLE);

    let mut app = with_a_toast();
    assert_eq!(app.frame(Duration::ZERO).1, ANIMATING);
    assert_eq!(app.frame(Duration::from_secs(1)).1, IDLE);
    let near_the_end = Duration::from_millis(5_960);
    assert_eq!(app.frame(near_the_end).1, Duration::from_millis(40));
}
