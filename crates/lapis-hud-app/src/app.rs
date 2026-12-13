//! The HUD without a window: what it is told, what it shows and when it ends.

use std::time::Duration;

use lapis_hud_ipc::{ClientEvent, HudOptions, HudState, StopReason};

use crate::stage::{Frame, Stage};

/// How often to draw while something moves.
const ANIMATING: Duration = Duration::from_millis(16);
/// The longest wait otherwise, so that the window's messages are still read.
const IDLE: Duration = Duration::from_millis(100);

/// What reaches the HUD from outside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    Client(ClientEvent),
    /// The process was asked to end.
    Signal,
    /// The user's desktop session is ending.
    SessionEnd,
}

/// Why the HUD ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    Stopped(StopReason),
    Signal,
    SessionEnd,
    /// Nothing more can arrive and everything has been shown.
    Finished,
    /// The desktop went away.
    DisplayLost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    Continue,
    Exit(Exit),
}

/// The state of the HUD. Every `now` is a time since an epoch of the caller's choosing.
#[derive(Debug, Default)]
pub struct App {
    hud: HudState,
    stage: Stage,
}

impl App {
    pub fn new(options: HudOptions) -> Self {
        Self {
            hud: HudState::new(options),
            stage: Stage::default(),
        }
    }

    /// Ending is immediate: no toast is waited for, as the engine gives little time.
    pub fn handle(&mut self, msg: Msg, now: Duration) -> Flow {
        let event = match msg {
            Msg::Signal => return Flow::Exit(Exit::Signal),
            Msg::SessionEnd => return Flow::Exit(Exit::SessionEnd),
            Msg::Client(ClientEvent::Stopped(reason)) => return Flow::Exit(Exit::Stopped(reason)),
            Msg::Client(event) => event,
        };
        self.hud.apply(event, now);
        self.stage.sync(self.hud.visible(), now);
        Flow::Continue
    }

    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.stage.set_reduced_motion(reduced);
    }

    /// What to draw at `now`, and how long until it is worth asking again.
    pub fn frame(&mut self, now: Duration) -> (Frame, Duration) {
        self.hud.tick(now);
        self.stage.sync(self.hud.visible(), now);
        let frame = self.stage.frame(now);
        let wait = if self.stage.is_animating(now) {
            ANIMATING
        } else {
            let deadline = self.hud.next_deadline();
            deadline.map_or(IDLE, |at| at.saturating_sub(now).min(IDLE))
        };
        (frame, wait)
    }

    /// Whether there is nothing on screen and nothing waiting.
    pub fn is_idle(&self) -> bool {
        self.stage.is_empty() && self.hud.visible().len() == 0 && self.hud.pending_len() == 0
    }
}

#[cfg(test)]
#[path = "app_tests.rs"]
mod tests;
