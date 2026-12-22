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

fn toggle(app: &mut App, now: Duration) {
    assert_eq!(
        app.handle(Msg::Menu(MenuInput::Toggle), now),
        Flow::Continue
    );
}

#[test]
fn an_open_menu_hides_toasts_and_holds_their_time() {
    let mut app = with_a_toast();
    assert_eq!(app.frame(Duration::ZERO).0.toasts.len(), 1);
    toggle(&mut app, Duration::from_secs(1));
    let (frame, wait) = app.frame(Duration::from_secs(1));
    assert!(frame.has_menu() && frame.toasts.is_empty());
    assert_eq!(wait, IDLE);

    // Long past the toast's time.
    let later = Duration::from_secs(60);
    assert!(app.frame(later).0.has_menu());
    toggle(&mut app, later);
    let (frame, _) = app.frame(later);
    assert!(!frame.has_menu());
    assert_eq!(frame.toasts.len(), 1);
}

#[test]
fn a_disconnect_closes_the_menu() {
    let mut app = App::default();
    toggle(&mut app, Duration::ZERO);
    assert!(app.menu_open());
    let lost = Msg::Client(ClientEvent::Disconnected);
    assert_eq!(app.handle(lost, Duration::ZERO), Flow::Continue);
    assert!(!app.menu_open());
    assert!(app.frame(Duration::ZERO).0.is_empty());
}

#[test]
fn an_open_menu_keeps_the_hud_from_being_idle() {
    let mut app = App::default();
    assert!(app.is_idle());
    toggle(&mut app, Duration::ZERO);
    assert!(!app.is_idle());
    app.close_menu();
    assert!(app.is_idle());
}

#[test]
fn every_end_is_immediate_with_the_menu_open() {
    let ends = [
        (Msg::Signal, Exit::Signal),
        (Msg::SessionEnd, Exit::SessionEnd),
        (
            Msg::Client(ClientEvent::Stopped(StopReason::RunOver)),
            Exit::Stopped(StopReason::RunOver),
        ),
    ];
    for (msg, exit) in ends {
        let mut app = App::default();
        toggle(&mut app, Duration::ZERO);
        assert!(app.frame(Duration::ZERO).0.has_menu());
        assert_eq!(app.handle(msg, Duration::ZERO), Flow::Exit(exit));
    }
}

/// Takes every request and never answers by itself.
#[derive(Debug)]
struct Accepting;

impl lapis_hud_ipc::QuickMenuSource for Accepting {
    fn supports(&self, _kind: lapis_hud_ipc::MenuRequestKind) -> bool {
        true
    }

    fn request(&mut self, _request: lapis_hud_ipc::MenuRequest) -> bool {
        true
    }
}

fn asking() -> App {
    let hotkey = crate::hotkey::Setting::On(crate::hotkey::default_hotkey());
    App::with_menu(
        HudOptions::default(),
        MenuController::new(hotkey, Box::new(Accepting)),
    )
}

fn answered(answer: lapis_hud_ipc::MenuAnswer) -> Msg {
    Msg::Client(ClientEvent::MenuAnswer(answer))
}

#[test]
fn an_answer_after_the_menu_closed_does_not_open_it() {
    let mut app = asking();
    toggle(&mut app, Duration::ZERO);
    toggle(&mut app, Duration::ZERO);
    let scheduled = answered(lapis_hud_ipc::MenuAnswer::SnapshotScheduled);
    assert_eq!(app.handle(scheduled, Duration::ZERO), Flow::Continue);
    assert!(!app.menu_open() && app.is_idle());
    assert!(app.frame(Duration::ZERO).0.is_empty());
}

#[test]
fn a_disconnect_closes_the_menu_with_a_snapshot_asked_for() {
    let mut app = asking();
    toggle(&mut app, Duration::ZERO);
    let activate = Msg::Menu(MenuInput::Activate);
    assert_eq!(app.handle(activate, Duration::ZERO), Flow::Continue);
    let snapshot = app.frame(Duration::ZERO).0.menu.unwrap().menu.snapshot;
    assert_eq!(snapshot, lapis_hud_ipc::SnapshotState::Requested);

    let lost = Msg::Client(ClientEvent::Disconnected);
    assert_eq!(app.handle(lost, Duration::ZERO), Flow::Continue);
    assert!(!app.menu_open());
}

#[test]
fn a_stopped_client_ends_the_hud_with_queries_waiting() {
    let mut app = asking();
    toggle(&mut app, Duration::ZERO);
    app.handle(Msg::Menu(MenuInput::Activate), Duration::ZERO);
    let stopped = Msg::Client(ClientEvent::Stopped(StopReason::RunOver));
    let exit = Flow::Exit(Exit::Stopped(StopReason::RunOver));
    assert_eq!(app.handle(stopped, Duration::ZERO), exit);
}

#[test]
fn an_attribute_change_neither_opens_the_menu_nor_draws() {
    let mut app = asking();
    let connected = ClientEvent::Connected {
        game_id: "game".into(),
        platform: None,
        protocol_minor: Some(3),
    };
    app.handle(Msg::Client(connected), Duration::ZERO);
    let private = [("private", "true")].into_iter().collect();
    let changed = Msg::Client(ClientEvent::RunAttributesChanged(private));
    assert_eq!(app.handle(changed, Duration::ZERO), Flow::Continue);
    assert!(!app.menu_open() && app.is_idle());
    assert!(app.frame(Duration::ZERO).0.is_empty());
    // Shown once the menu opens.
    toggle(&mut app, Duration::ZERO);
    let menu = app.frame(Duration::ZERO).0.menu.unwrap().menu;
    let private = menu.private.unwrap().private;
    assert_eq!(private, lapis_hud_ipc::Fetched::Known(true));
}

#[test]
fn the_boundary_answer_fills_the_menu_before_it_opens() {
    let mut app = asking();
    let connected = ClientEvent::Connected {
        game_id: "game".into(),
        platform: None,
        protocol_minor: Some(3),
    };
    app.handle(Msg::Client(connected), Duration::ZERO);
    app.handle(Msg::Client(ClientEvent::ArrivalEnded), Duration::ZERO);
    // The answer to the client's own sessionInfo after hello (IPC 1.3), the menu closed.
    let info = lapis_hud_ipc::SessionInfo {
        started_at: "2026-01-02T03:04:05Z".into(),
        playtime: Duration::from_secs(754),
        total_playtime: Duration::from_secs(36_754),
        game_name: Some("Example Game".into()),
        game_icon_path: None,
        attributes: Some([("private", "true")].into_iter().collect()),
    };
    let info = answered(lapis_hud_ipc::MenuAnswer::SessionInfo(info));
    assert_eq!(app.handle(info, Duration::ZERO), Flow::Continue);
    assert!(!app.menu_open() && app.is_idle());

    toggle(&mut app, Duration::ZERO);
    let menu = app.frame(Duration::ZERO).0.menu.unwrap().menu;
    assert_eq!(menu.title.as_deref(), Some("Example Game"));
    // 754 s and 36 754 s, shown to the whole minute.
    assert_eq!(menu.session_playtime, Some(Duration::from_secs(720)));
    let total = lapis_hud_ipc::Fetched::Known(Duration::from_secs(36_720));
    assert_eq!(menu.total_playtime, total);
    let private = menu.private.unwrap().private;
    assert_eq!(private, lapis_hud_ipc::Fetched::Known(true));
}
