//! No window at all, for `--headless` and for tests.

use super::{PlatformEvent, Presenter, SurfaceInfo};
use crate::stage::Frame;

#[derive(Debug, Default)]
pub struct NullPresenter {
    queued: Vec<PlatformEvent>,
    interactive: bool,
    menu_shown: bool,
}

impl NullPresenter {
    /// Has the next [`pump`](Presenter::pump) report `event`, as if the desktop said it.
    pub fn queue(&mut self, event: PlatformEvent) {
        self.queued.push(event);
    }

    pub fn is_interactive(&self) -> bool {
        self.interactive
    }

    /// Whether the last frame shown had the quick menu.
    pub fn menu_shown(&self) -> bool {
        self.menu_shown
    }
}

impl Presenter for NullPresenter {
    fn pump(&mut self) -> Vec<PlatformEvent> {
        std::mem::take(&mut self.queued)
    }

    fn surface_info(&self) -> SurfaceInfo {
        SurfaceInfo {
            scale: 1.0,
            reduced_motion: false,
        }
    }

    fn present(&mut self, frame: &Frame) -> Result<(), String> {
        self.menu_shown = frame.has_menu();
        Ok(())
    }

    fn hide(&mut self) {
        self.interactive = false;
        self.menu_shown = false;
    }

    fn set_interactive(&mut self, interactive: bool) -> Result<(), String> {
        self.interactive = interactive;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::MenuInput;

    #[test]
    fn queued_events_are_pumped_once() {
        let mut presenter = NullPresenter::default();
        presenter.queue(PlatformEvent::Menu(MenuInput::Toggle));
        presenter.queue(PlatformEvent::SessionEnd);
        let events = [
            PlatformEvent::Menu(MenuInput::Toggle),
            PlatformEvent::SessionEnd,
        ];
        assert_eq!(presenter.pump(), events);
        assert_eq!(presenter.pump(), []);
    }

    #[test]
    fn hiding_releases_interaction() {
        let mut presenter = NullPresenter::default();
        presenter.set_interactive(true).unwrap();
        assert!(presenter.is_interactive());
        presenter.hide();
        assert!(!presenter.is_interactive() && !presenter.menu_shown());
    }
}
