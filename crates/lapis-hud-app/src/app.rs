//! The HUD without a window: what it is told, what it shows and when it ends.

use std::time::Duration;

use lapis_hud_ipc::{ClientEvent, HudOptions, HudState, StopReason};

use crate::menu::{MenuController, MenuInput};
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
    /// The user did something to the quick menu.
    Menu(MenuInput),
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
    menu: MenuController,
    /// Set once the client stopped while sync toasts were left to show: why, and by when the
    /// HUD must be gone.
    stopping: Option<(StopReason, Duration)>,
}

impl App {
    pub fn new(options: HudOptions) -> Self {
        Self::with_menu(options, MenuController::default())
    }

    pub fn with_menu(options: HudOptions, menu: MenuController) -> Self {
        Self {
            hud: HudState::new(options),
            stage: Stage::default(),
            menu,
            stopping: None,
        }
    }

    /// A signal or the end of the desktop session ends the HUD at once. So does the client
    /// stopping, unless the connection was lost first and sync toasts are left to show: then
    /// the HUD stays, with the quick menu closed, until [`poll`](Self::poll) says to end, at
    /// the latest [`HudState::linger_until`]. Achievement toasts are never waited for.
    pub fn handle(&mut self, msg: Msg, now: Duration) -> Flow {
        let event = match msg {
            Msg::Signal => return Flow::Exit(Exit::Signal),
            Msg::SessionEnd => return Flow::Exit(Exit::SessionEnd),
            Msg::Client(ClientEvent::Stopped(reason)) => return self.stopped(reason, now),
            // The run is over: nothing to open the menu on.
            Msg::Menu(_) if self.stopping.is_some() => return Flow::Continue,
            Msg::Menu(input) => {
                self.menu.input(input, &mut self.hud, now);
                return Flow::Continue;
            }
            Msg::Client(ClientEvent::MenuAnswer(answer)) => {
                // Only what the menu shows changes, open or not.
                self.menu.answer(answer);
                return Flow::Continue;
            }
            Msg::Client(ClientEvent::RunAttributesChanged(attributes)) => {
                // As an answer: never opens the menu or takes the input.
                self.menu.attributes_changed(attributes);
                return Flow::Continue;
            }
            Msg::Client(event) => event,
        };
        match event {
            // The run may be over: the menu should not stay over the game meanwhile.
            ClientEvent::Disconnected => self.menu.close(&mut self.hud),
            ClientEvent::Connected { protocol_minor, .. } => self.menu.connected(protocol_minor),
            _ => {}
        }
        self.hud.apply(event, now);
        self.stage.sync(self.hud.visible(), now);
        Flow::Continue
    }

    fn stopped(&mut self, reason: StopReason, now: Duration) -> Flow {
        self.menu.close(&mut self.hud);
        self.hud.apply(ClientEvent::Stopped(reason), now);
        self.stage.sync(self.hud.visible(), now);
        match self.hud.linger_until() {
            Some(deadline) if now < deadline => {
                self.stopping = Some((reason, deadline));
                Flow::Continue
            }
            _ => Flow::Exit(Exit::Stopped(reason)),
        }
    }

    /// Whether the HUD should end by itself at `now`: once the client stopped, at the
    /// deadline or as soon as the last sync toast has left the screen.
    pub fn poll(&mut self, now: Duration) -> Flow {
        let Some((reason, deadline)) = self.stopping else {
            return Flow::Continue;
        };
        self.hud.tick(now);
        self.stage.sync(self.hud.visible(), now);
        let showing = self.hud.linger_until().is_some() || !self.stage.is_empty();
        match now < deadline && showing {
            true => Flow::Continue,
            false => Flow::Exit(Exit::Stopped(reason)),
        }
    }

    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    pub fn close_menu(&mut self) {
        self.menu.close(&mut self.hud);
    }

    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.stage.set_reduced_motion(reduced);
    }

    /// What to draw at `now`, and how long until it is worth asking again.
    pub fn frame(&mut self, now: Duration) -> (Frame, Duration) {
        self.hud.tick(now);
        self.menu.tick(now);
        if let Some(view) = self.menu.view(&self.hud, now) {
            // Toasts are held and not drawn; the stage catches up once the menu closes.
            let frame = Frame {
                toasts: Vec::new(),
                menu: Some(view),
            };
            return (frame, IDLE);
        }
        self.stage.sync(self.hud.visible(), now);
        let frame = self.stage.frame(now);
        let wait = if self.stage.is_animating(now) {
            ANIMATING
        } else {
            let deadline = self.hud.next_deadline();
            deadline.map_or(IDLE, |at| at.saturating_sub(now).min(IDLE))
        };
        let wait = match self.stopping {
            Some((_, deadline)) => wait.min(deadline.saturating_sub(now)),
            None => wait,
        };
        (frame, wait)
    }

    /// Whether there is nothing on screen and nothing waiting.
    pub fn is_idle(&self) -> bool {
        !self.menu_open()
            && self.stage.is_empty()
            && self.hud.visible().len() == 0
            && self.hud.pending_len() == 0
    }
}

#[cfg(test)]
#[path = "app_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "app_linger_tests.rs"]
mod linger_tests;
