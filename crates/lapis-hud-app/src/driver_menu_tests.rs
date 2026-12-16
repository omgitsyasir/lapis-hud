//! The loop and the quick menu.

use super::*;
use crate::present::null::NullPresenter;

#[test]
fn the_hotkey_opens_the_menu_then_takes_input() {
    let (sender, inbox) = channel::<Msg>();
    drop(sender);
    let mut presenter = scripted(&[&[TOGGLE], &[], &[DISMISS]]);

    let exit = run(&mut App::default(), &mut presenter, &inbox);

    assert_eq!(exit, Exit::Finished);
    let calls = [
        Call::PresentMenu,
        Call::Interactive(true),
        Call::Interactive(false),
        Call::Hide,
    ];
    assert_eq!(presenter.calls, calls);
}

#[test]
fn esc_gives_input_back_before_redrawing() {
    let (sender, inbox) = channel();
    sender.send(unlock()).unwrap();
    drop(sender);
    let mut presenter = scripted(&[&[], &[TOGGLE], &[DISMISS]]);
    let mut app = App::new(HudOptions {
        toast_duration: Duration::from_millis(300),
        ..HudOptions::default()
    });

    let exit = run(&mut app, &mut presenter, &inbox);

    assert_eq!(exit, Exit::Finished);
    let opened = [
        Call::PresentMenu,
        Call::Interactive(true),
        Call::Interactive(false),
    ];
    assert_eq!(presenter.calls[..3], opened);
    // The held toast comes back once input is given back, then leaves.
    assert_eq!(presenter.calls[3..], [Call::Present(1), Call::Hide]);
}

#[test]
fn a_refused_capture_closes_the_menu() {
    let (sender, inbox) = channel::<Msg>();
    drop(sender);
    let mut presenter = Recorder {
        refuses: true,
        ..scripted(&[&[TOGGLE]])
    };
    let mut app = App::default();

    let exit = run(&mut app, &mut presenter, &inbox);

    assert_eq!(exit, Exit::Finished);
    assert!(!app.menu_open());
    let calls = [Call::PresentMenu, Call::Refused, Call::Hide];
    assert_eq!(presenter.calls, calls);
}

#[test]
fn an_end_with_the_menu_open_hides_and_releases() {
    let (sender, inbox) = channel();
    let mut presenter = Recorder {
        drawn: Some(sender.clone()),
        ..scripted(&[&[TOGGLE]])
    };

    let exit = run(&mut App::default(), &mut presenter, &inbox);

    assert_eq!(exit, Exit::Signal);
    let calls = [Call::PresentMenu, Call::Interactive(true), Call::Hide];
    assert_eq!(presenter.calls, calls);
}

#[test]
fn the_headless_presenter_opens_the_menu_too() {
    let (sender, inbox) = channel();
    sender.send(Msg::Signal).unwrap();
    let mut presenter = NullPresenter::default();
    presenter.queue(TOGGLE);
    let mut app = App::default();

    let exit = run(&mut app, &mut presenter, &inbox);

    assert_eq!(exit, Exit::Signal);
    assert!(app.menu_open());
    // Hiding gave input back.
    assert!(!presenter.is_interactive() && !presenter.menu_shown());
}

#[test]
fn a_menu_that_cannot_be_drawn_is_closed() {
    let (sender, inbox) = channel::<Msg>();
    drop(sender);
    let mut presenter = Recorder {
        menu_fails: true,
        ..scripted(&[&[TOGGLE]])
    };
    let mut app = App::default();

    let exit = run(&mut app, &mut presenter, &inbox);

    assert_eq!(exit, Exit::Finished);
    assert!(!app.menu_open());
    let tries = usize::try_from(MENU_DRAW_TRIES).unwrap();
    assert_eq!(presenter.calls.len(), tries);
    assert!(presenter.calls.iter().all(|call| *call == Call::MenuFailed));
}

#[test]
fn toasts_come_back_after_the_menu_fails_to_draw() {
    let (sender, inbox) = channel();
    sender.send(unlock()).unwrap();
    drop(sender);
    let mut presenter = Recorder {
        menu_fails: true,
        ..scripted(&[&[TOGGLE]])
    };
    let mut app = App::new(HudOptions {
        toast_duration: Duration::from_millis(300),
        ..HudOptions::default()
    });

    let exit = run(&mut app, &mut presenter, &inbox);

    assert_eq!(exit, Exit::Finished);
    let tries = usize::try_from(MENU_DRAW_TRIES).unwrap();
    assert!(presenter.calls[..tries]
        .iter()
        .all(|call| *call == Call::MenuFailed));
    assert_eq!(presenter.calls[tries..], [Call::Present(1), Call::Hide]);
}

#[test]
fn an_answer_to_a_closed_menu_takes_no_input() {
    let (sender, inbox) = channel();
    sender.send(unlock()).unwrap();
    let answer = lapis_hud_ipc::MenuAnswer::SnapshotScheduled;
    sender
        .send(Msg::Client(ClientEvent::MenuAnswer(answer)))
        .unwrap();
    drop(sender);
    let mut presenter = Recorder::default();

    assert_eq!(run(&mut brief(), &mut presenter, &inbox), Exit::Finished);
    assert_eq!(presenter.calls, [Call::Present(1), Call::Hide]);
}

#[test]
fn up_and_enter_without_the_switch_change_nothing_else() {
    let (sender, inbox) = channel::<Msg>();
    drop(sender);
    let previous = PlatformEvent::Menu(MenuInput::Previous);
    let activate = PlatformEvent::Menu(MenuInput::Activate);
    let mut presenter = scripted(&[&[TOGGLE], &[previous, activate], &[DISMISS]]);
    let mut app = App::default();

    let exit = run(&mut app, &mut presenter, &inbox);

    assert_eq!(exit, Exit::Finished);
    let calls = [
        Call::PresentMenu,
        Call::Interactive(true),
        Call::Interactive(false),
        Call::Hide,
    ];
    assert_eq!(presenter.calls, calls);
}
