//! A layered window that clicks and keys pass by, except while the quick menu is open.

#[allow(unsafe_code)]
mod ffi;
mod keys;

use std::time::{Duration, Instant};

use super::geometry::{bgra, placement, screen_size, toast_area, Bounds};
use super::{PlatformEvent, Presenter, SurfaceInfo};
use crate::hotkey::Hotkey;
use crate::log;
use crate::menu::MenuInput;
use crate::render::Renderer;
use crate::stage::Frame;

/// How long to wait before trying a hotkey another program holds again.
const HOTKEY_RETRY: Duration = Duration::from_millis(2_000);

/// Where what is up is shown.
#[derive(Debug, Clone, Copy)]
struct Target {
    /// Where toasts go.
    area: Bounds,
    /// What the quick menu covers.
    monitor: Bounds,
    scale: f32,
}

pub struct WindowsPresenter {
    window: ffi::Window,
    renderer: Renderer,
    /// Set while the window is shown. It stays where it first appeared until hidden.
    shown: Option<Target>,
    /// The quick-menu hotkey to register; retried while another program holds it.
    hotkey: Option<Hotkey>,
    retry_at: Option<Instant>,
}

impl WindowsPresenter {
    /// `hotkey` opens the quick menu. One that can't be registered is logged, and tried
    /// again while the HUD runs, so a key another program held can come back.
    pub fn new(hotkey: Option<Hotkey>) -> Result<Self, String> {
        // Before any window, so that sizes are in real pixels.
        ffi::set_dpi_aware();
        let window = ffi::Window::create()?;
        let mut presenter = Self {
            window,
            renderer: Renderer::new()?,
            shown: None,
            hotkey,
            retry_at: None,
        };
        presenter.register_hotkey(true);
        Ok(presenter)
    }

    fn register_hotkey(&mut self, first: bool) {
        let Some(hotkey) = self.hotkey else {
            return;
        };
        if self.window.hotkey_registered() {
            return;
        }
        let (flags, key) = (
            keys::modifiers(hotkey.modifiers),
            keys::virtual_key(hotkey.key),
        );
        match self.window.register_hotkey(flags, key) {
            Ok(()) => {
                self.retry_at = None;
                if !first {
                    log::line(&format!(
                        "registered the quick-menu hotkey {}",
                        hotkey.label()
                    ));
                }
            }
            Err(error) => {
                if first {
                    let label = hotkey.label();
                    log::line(&format!(
                        "can't register the quick-menu hotkey {label}: {error}"
                    ));
                }
                self.retry_at = Some(Instant::now() + HOTKEY_RETRY);
            }
        }
    }
}

/// The monitor with the window the user is using.
fn target() -> Result<Target, String> {
    let around = ffi::surroundings().ok_or("can't tell which monitor to use")?;
    Ok(Target {
        area: toast_area(around.monitor, around.work, around.in_front),
        monitor: around.monitor,
        scale: around.dpi as f32 / 96.0,
    })
}

/// What the window was told, in order: the session's end, one toggle per hotkey press, Esc
/// (or switching away), Up, Down, then Enter or Space.
fn events(pumped: ffi::Pumped) -> Vec<PlatformEvent> {
    let toggle = PlatformEvent::Menu(MenuInput::Toggle);
    let toggles = std::iter::repeat_n(toggle, pumped.toggles as usize);
    let flagged = [
        (pumped.dismiss, PlatformEvent::Menu(MenuInput::Dismiss)),
        (pumped.previous, PlatformEvent::Menu(MenuInput::Previous)),
        (pumped.next, PlatformEvent::Menu(MenuInput::Next)),
        (pumped.activate, PlatformEvent::Menu(MenuInput::Activate)),
    ];
    let flagged = flagged.into_iter().filter(|(happened, _)| *happened);
    let session_end = pumped.session_ending.then_some(PlatformEvent::SessionEnd);
    session_end
        .into_iter()
        .chain(toggles)
        .chain(flagged.map(|(_, event)| event))
        .collect()
}

impl Presenter for WindowsPresenter {
    fn pump(&mut self) -> Vec<PlatformEvent> {
        if self.retry_at.is_some_and(|at| Instant::now() >= at) {
            self.register_hotkey(false);
        }
        events(self.window.pump())
    }

    fn surface_info(&self) -> SurfaceInfo {
        SurfaceInfo {
            scale: self.shown.map_or(1.0, |target| target.scale),
            reduced_motion: !ffi::animations_enabled(),
        }
    }

    fn present(&mut self, frame: &Frame) -> Result<(), String> {
        let target = match self.shown {
            Some(target) => target,
            None => target()?,
        };
        let rendered = match frame.has_menu() {
            true => {
                let screen = screen_size(target.monitor);
                self.renderer.render_menu(frame, target.scale, screen)
            }
            false => self.renderer.render(frame, target.scale),
        };
        let Some(rendered) = rendered else {
            return Ok(());
        };
        let (width, height) = (rendered.pixmap.width(), rendered.pixmap.height());
        // UpdateLayeredWindow takes the place every time, so the toasts go back to the
        // corner after the menu.
        let at = match frame.has_menu() {
            true => (target.monitor.x, target.monitor.y),
            false => placement(target.area, width, height),
        };
        let pixels = bgra(rendered.pixmap.data());
        // The picture is in place before the window shows.
        self.window.update(&pixels, (width, height), at)?;
        if self.shown.is_none() {
            self.window.show();
            self.shown = Some(target);
        }
        Ok(())
    }

    fn hide(&mut self) {
        self.window.release();
        self.window.hide();
        self.shown = None;
    }

    fn set_interactive(&mut self, interactive: bool) -> Result<(), String> {
        match interactive {
            true => self.window.capture(),
            false => {
                self.window.release();
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_toggle_is_reported() {
        let toggle = PlatformEvent::Menu(MenuInput::Toggle);
        let two = ffi::Pumped {
            toggles: 2,
            dismiss: true,
            ..ffi::Pumped::default()
        };
        let dismiss = PlatformEvent::Menu(MenuInput::Dismiss);
        assert_eq!(events(two), [toggle, toggle, dismiss]);
        assert!(events(ffi::Pumped::default()).is_empty());
        let ending = ffi::Pumped {
            session_ending: true,
            toggles: 1,
            ..ffi::Pumped::default()
        };
        assert_eq!(events(ending), [PlatformEvent::SessionEnd, toggle]);
    }

    #[test]
    fn the_focus_keys_come_between_dismiss_and_activate() {
        let every = ffi::Pumped {
            dismiss: true,
            previous: true,
            next: true,
            activate: true,
            ..ffi::Pumped::default()
        };
        let menu = PlatformEvent::Menu;
        let wanted = [
            menu(MenuInput::Dismiss),
            menu(MenuInput::Previous),
            menu(MenuInput::Next),
            menu(MenuInput::Activate),
        ];
        assert_eq!(events(every), wanted);
    }
}
