//! The quick menu's controls, without a window: whether it is open, what it asks the
//! engine and what it shows.

use std::time::Duration;

use lapis_hud_ipc::{
    HudState, MenuAnswer, MenuAnswers, MenuRefresh, MenuRequest, NoQueries, QueryFailure,
    QuickMenu, QuickMenuSource, RunAttributes,
};

use crate::hotkey::{default_hotkey, Setting};
use crate::render::theme;

/// What the user did to the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuInput {
    /// The hotkey.
    Toggle,
    /// Esc, or switching away.
    Dismiss,
    /// Up: focus the item above.
    Previous,
    /// Down: focus the item below.
    Next,
    /// Enter or Space: the focused item.
    Activate,
}

/// What can have the focus in the menu, top to bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItem {
    /// The switch for the run attribute `private`, when it is shown.
    Private,
    /// The snapshot button, focused each time the menu opens.
    Snapshot,
}

/// The menu as drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuView {
    /// Playtimes in whole minutes, so that the picture changes at most once a minute.
    pub menu: QuickMenu,
    /// The hotkey's label, if there is one.
    pub hotkey: Option<String>,
    /// The focused item: always [`MenuItem::Snapshot`] while the switch is hidden.
    pub focus: MenuItem,
    /// The game's accent, as the launcher colours its Play button.
    pub accent: theme::Rgb,
}

#[derive(Debug)]
pub struct MenuController {
    open: bool,
    enabled: bool,
    hotkey_label: Option<String>,
    source: Box<dyn QuickMenuSource>,
    answers: MenuAnswers,
    refresh: MenuRefresh,
    focus: MenuItem,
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
            focus: MenuItem::Snapshot,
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
        self.focus = MenuItem::Snapshot;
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
            // Clamped, no wrap: with two items a repeated key changes nothing more.
            MenuInput::Previous if self.open && self.switch_shown(hud, now) => {
                self.focus = MenuItem::Private;
            }
            MenuInput::Next if self.open => self.focus = MenuItem::Snapshot,
            MenuInput::Previous | MenuInput::Next => {}
            MenuInput::Activate if !self.open => {}
            MenuInput::Activate => match self.focused(hud, now) {
                MenuItem::Private => {
                    if let Some(flip) = self.answers.private_requested() {
                        if !self.source.request(flip) {
                            self.answers.private_not_sent();
                        }
                    }
                }
                MenuItem::Snapshot => {
                    if self.answers.snapshot_requested() {
                        let snapshot = MenuRequest::TakeSnapshot { label: None };
                        if !self.source.request(snapshot) {
                            self.answers.snapshot_not_sent();
                        }
                    }
                }
            },
        }
    }

    fn switch_shown(&self, hud: &HudState, now: Duration) -> bool {
        QuickMenu::build(hud, &self.answers, now).private.is_some()
    }

    /// The focus as it takes effect: the snapshot button while the switch is hidden.
    fn focused(&self, hud: &HudState, now: Duration) -> MenuItem {
        match self.focus {
            MenuItem::Private if self.switch_shown(hud, now) => MenuItem::Private,
            _ => MenuItem::Snapshot,
        }
    }

    /// Updates what is shown; never opens the menu or changes who has the input.
    pub fn answer(&mut self, answer: MenuAnswer) {
        self.refresh.answered(&answer);
        self.answers.apply(answer);
    }

    /// A new connection, with the IPC minor version its `hello` said: what the last engine
    /// could not answer may be asked again.
    pub fn connected(&mut self, protocol_minor: Option<u32>) {
        self.answers.connected(protocol_minor);
        self.refresh.connected();
    }

    /// The engine says what the run's attributes now are; like an answer, open or not.
    pub fn attributes_changed(&mut self, attributes: RunAttributes) {
        self.answers.attributes_changed(attributes);
    }

    /// What to draw; `None` while closed.
    pub fn view(&self, hud: &HudState, now: Duration) -> Option<MenuView> {
        if !self.open {
            return None;
        }
        let mut menu = QuickMenu::build(hud, &self.answers, now);
        let focus = match (self.focus, &menu.private) {
            (MenuItem::Private, Some(_)) => MenuItem::Private,
            _ => MenuItem::Snapshot,
        };
        menu.session_playtime = menu.session_playtime.map(whole_minutes);
        menu.total_playtime = menu.total_playtime.clone().map(whole_minutes);
        let accent = theme::accent_for(menu.id.as_deref(), menu.title.as_deref());
        Some(MenuView {
            menu,
            hotkey: self.hotkey_label.clone(),
            focus,
            accent,
        })
    }
}

fn whole_minutes(time: Duration) -> Duration {
    Duration::from_secs(time.as_secs() / 60 * 60)
}

#[cfg(test)]
#[path = "menu_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "menu_private_tests.rs"]
mod private_tests;
