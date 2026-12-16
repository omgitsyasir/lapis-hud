//! The loop, with a presenter that records what it is asked to do.

use std::collections::VecDeque;
use std::sync::mpsc::{channel, Sender};
use std::time::Duration;

use lapis_hud_ipc::{AchievementUnlock, ClientEvent, HudOptions, StopReason};

use super::*;
use crate::menu::MenuInput;
use crate::present::SurfaceInfo;

#[derive(Debug, PartialEq)]
enum Call {
    Present(usize),
    PresentMenu,
    Hide,
    Interactive(bool),
    Refused,
    MenuFailed,
}

#[derive(Default)]
struct Recorder {
    calls: Vec<Call>,
    /// Told when the first frame is drawn.
    drawn: Option<Sender<Msg>>,
    session_ends: bool,
    /// What each pump reports, in turn.
    events: VecDeque<Vec<PlatformEvent>>,
    /// Refuses to take input.
    refuses: bool,
    /// Can't draw the quick menu.
    menu_fails: bool,
}

impl Presenter for Recorder {
    fn pump(&mut self) -> Vec<PlatformEvent> {
        if self.session_ends {
            return vec![PlatformEvent::SessionEnd];
        }
        self.events.pop_front().unwrap_or_default()
    }

    fn surface_info(&self) -> SurfaceInfo {
        SurfaceInfo {
            scale: 1.0,
            reduced_motion: true,
        }
    }

    fn present(&mut self, frame: &Frame) -> Result<(), String> {
        assert!(!frame.is_empty(), "asked to draw nothing");
        if frame.has_menu() && self.menu_fails {
            self.calls.push(Call::MenuFailed);
            return Err("broken".into());
        }
        self.calls.push(match frame.has_menu() {
            true => Call::PresentMenu,
            false => Call::Present(frame.toasts.len()),
        });
        if let Some(sender) = self.drawn.take() {
            sender.send(Msg::Signal).unwrap();
        }
        Ok(())
    }

    fn hide(&mut self) {
        self.calls.push(Call::Hide);
    }

    fn set_interactive(&mut self, interactive: bool) -> Result<(), String> {
        if interactive && self.refuses {
            self.calls.push(Call::Refused);
            return Err("refused".into());
        }
        self.calls.push(Call::Interactive(interactive));
        Ok(())
    }
}

fn scripted(batches: &[&[PlatformEvent]]) -> Recorder {
    Recorder {
        events: batches.iter().map(|batch| batch.to_vec()).collect(),
        ..Recorder::default()
    }
}

const TOGGLE: PlatformEvent = PlatformEvent::Menu(MenuInput::Toggle);
const DISMISS: PlatformEvent = PlatformEvent::Menu(MenuInput::Dismiss);

fn unlock() -> Msg {
    let achievement = AchievementUnlock {
        api_name: "a".into(),
        ..Default::default()
    };
    Msg::Client(ClientEvent::AchievementUnlocked(achievement))
}

fn brief() -> App {
    App::new(HudOptions {
        toast_duration: Duration::from_millis(50),
        ..HudOptions::default()
    })
}

#[test]
fn it_hides_when_the_last_toast_has_left_and_never_draws_nothing() {
    let (sender, inbox) = channel();
    sender.send(unlock()).unwrap();
    drop(sender);
    let mut presenter = Recorder::default();

    let exit = run(&mut brief(), &mut presenter, &inbox);

    assert_eq!(exit, Exit::Finished);
    assert_eq!(presenter.calls, [Call::Present(1), Call::Hide]);
}

#[test]
fn an_end_is_taken_at_once() {
    let (sender, inbox) = channel();
    sender.send(unlock()).unwrap();
    let mut presenter = Recorder {
        drawn: Some(sender.clone()),
        ..Recorder::default()
    };
    let started = Instant::now();

    let exit = run(&mut App::default(), &mut presenter, &inbox);

    assert_eq!(exit, Exit::Signal);
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(presenter.calls, [Call::Present(1), Call::Hide]);
}

#[test]
fn a_stopped_client_and_an_ending_session_end_the_loop() {
    let (sender, inbox) = channel();
    let stopped = ClientEvent::Stopped(StopReason::RunOver);
    sender.send(Msg::Client(stopped)).unwrap();
    let exit = run(&mut App::default(), &mut Recorder::default(), &inbox);
    assert_eq!(exit, Exit::Stopped(StopReason::RunOver));

    let mut ending = Recorder {
        session_ends: true,
        ..Recorder::default()
    };
    let exit = run(&mut App::default(), &mut ending, &inbox);
    assert_eq!(exit, Exit::SessionEnd);
}

#[test]
fn a_lingering_hud_exits_by_itself() {
    let (sender, inbox) = channel();
    let synced = lapis_hud_ipc::SyncUpdate {
        state: lapis_hud_ipc::SyncState::Synced,
        dataset: Some(lapis_hud_ipc::SyncDataset::Saves),
        remote: None,
        code: None,
    };
    let connected = ClientEvent::Connected {
        game_id: "game".into(),
        platform: None,
        protocol_minor: None,
    };
    for event in [
        connected,
        ClientEvent::SyncStateChanged(synced),
        ClientEvent::Disconnected,
        ClientEvent::Stopped(StopReason::RunOver),
    ] {
        sender.send(Msg::Client(event)).unwrap();
    }
    let mut app = App::new(HudOptions {
        post_exit_linger: Duration::from_secs(1),
        ..HudOptions::default()
    });
    let mut presenter = Recorder::default();
    let started = Instant::now();

    // `sender` stays: nothing more arrives, and the loop must end by itself.
    let exit = run(&mut app, &mut presenter, &inbox);

    assert_eq!(exit, Exit::Stopped(StopReason::RunOver));
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(presenter.calls, [Call::Present(1), Call::Hide]);
    drop(sender);
}

#[path = "driver_menu_tests.rs"]
mod menu;
