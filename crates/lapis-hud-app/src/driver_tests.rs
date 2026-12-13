//! The loop, with a presenter that records what it is asked to do.

use std::sync::mpsc::{channel, Sender};
use std::time::Duration;

use lapis_hud_ipc::{AchievementUnlock, ClientEvent, HudOptions, StopReason};

use super::*;
use crate::present::SurfaceInfo;

#[derive(Debug, PartialEq)]
enum Call {
    Present(usize),
    Hide,
}

#[derive(Default)]
struct Recorder {
    calls: Vec<Call>,
    /// Told when the first toasts are drawn.
    drawn: Option<Sender<Msg>>,
    session_ends: bool,
}

impl Presenter for Recorder {
    fn pump(&mut self) -> Vec<PlatformEvent> {
        match self.session_ends {
            true => vec![PlatformEvent::SessionEnd],
            false => Vec::new(),
        }
    }

    fn surface_info(&self) -> SurfaceInfo {
        SurfaceInfo {
            scale: 1.0,
            reduced_motion: true,
        }
    }

    fn present(&mut self, frame: &Frame) -> Result<(), String> {
        assert!(!frame.is_empty(), "asked to draw nothing");
        self.calls.push(Call::Present(frame.toasts.len()));
        if let Some(sender) = self.drawn.take() {
            sender.send(Msg::Signal).unwrap();
        }
        Ok(())
    }

    fn hide(&mut self) {
        self.calls.push(Call::Hide);
    }
}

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
