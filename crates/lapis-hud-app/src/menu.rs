//! The quick menu's controls, without a window: whether it is open, what it asks the
//! engine and what it shows.

use std::time::Duration;

use lapis_hud_ipc::{
    HudState, MenuAnswer, MenuAnswers, MenuRefresh, MenuRequest, NoQueries, QueryFailure,
    QuickMenu, QuickMenuSource,
};

use crate::hotkey::{default_hotkey, Setting};

/// What the user did to the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuInput {
    /// The hotkey.
    Toggle,
    /// Esc, or switching away.
    Dismiss,
    /// Enter: takes a snapshot.
    Activate,
}

/// The menu as drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuView {
    /// Playtimes in whole minutes, so that the picture changes at most once a minute.
    pub menu: QuickMenu,
    /// The hotkey's label, if there is one.
    pub hotkey: Option<String>,
}

#[derive(Debug)]
pub struct MenuController {
    open: bool,
    enabled: bool,
    hotkey_label: Option<String>,
    source: Box<dyn QuickMenuSource>,
    answers: MenuAnswers,
    refresh: MenuRefresh,
}

impl Default for MenuController {
    fn default() -> Self {
        Self::new(Setting::On(default_hotkey()), Box::new(NoQueries))
    }
}

impl MenuController {
    pub fn new(hotkey: Setting, source: Box<dyn QuickMenuSource>) -> Self {
        let answers = MenuAnswers::new(|kind| source.supports(kind));
        let refresh = MenuRefresh::new(|kind| source.supports(kind));
        let hotkey_label = match hotkey {
            Setting::On(hotkey) => Some(hotkey.label()),
            Setting::Off => None,
        };
        Self {
            open: false,
            enabled: hotkey_label.is_some(),
            hotkey_label,
            source,
            answers,
            refresh,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens the menu, holds the toasts and asks the engine what it can.
    pub fn open(&mut self, hud: &mut HudState, now: Duration) {
        if !self.enabled || self.open {
            return;
        }
        self.open = true;
        hud.set_held(true);
        let asks = self.refresh.opened(now);
        self.ask(asks);
    }

    /// Asks again what is due while the menu is open; nothing while it is closed.
    pub fn tick(&mut self, now: Duration) {
        if self.open {
            let asks = self.refresh.due(now);
            self.ask(asks);
        }
    }

    fn ask(&mut self, asks: Vec<MenuRequest>) {
        for request in asks {
            let kind = request.kind();
            if !self.source.request(request) {
                // Never sent, so never answered: it no longer waits.
                self.answer(MenuAnswer::Failed {
                    kind,
                    failure: QueryFailure::Lost,
                });
            }
        }
    }

    pub fn close(&mut self, hud: &mut HudState) {
        if !self.open {
            return;
        }
        self.open = false;
        hud.set_held(false);
    }

    pub fn input(&mut self, input: MenuInput, hud: &mut HudState, now: Duration) {
        match input {
            MenuInput::Toggle if self.open => self.close(hud),
            MenuInput::Toggle => self.open(hud, now),
            MenuInput::Dismiss => self.close(hud),
            MenuInput::Activate => {
                if self.open && self.answers.snapshot_requested() {
                    let snapshot = MenuRequest::TakeSnapshot { label: None };
                    if !self.source.request(snapshot) {
                        self.answers.snapshot_not_sent();
                    }
                }
            }
        }
    }

    /// Updates what is shown; never opens the menu or changes who has the input.
    pub fn answer(&mut self, answer: MenuAnswer) {
        self.refresh.answered(&answer);
        self.answers.apply(answer);
    }

    /// A new connection: what the last engine could not answer may be asked again.
    pub fn connected(&mut self) {
        self.answers.connected();
        self.refresh.connected();
    }

    /// What to draw; `None` while closed.
    pub fn view(&self, hud: &HudState, now: Duration) -> Option<MenuView> {
        if !self.open {
            return None;
        }
        let mut menu = QuickMenu::build(hud, &self.answers, now);
        menu.session_playtime = menu.session_playtime.map(whole_minutes);
        menu.total_playtime = menu.total_playtime.clone().map(whole_minutes);
        Some(MenuView {
            menu,
            hotkey: self.hotkey_label.clone(),
        })
    }
}

fn whole_minutes(time: Duration) -> Duration {
    Duration::from_secs(time.as_secs() / 60 * 60)
}

#[cfg(test)]
#[path = "menu_tests.rs"]
mod tests;
