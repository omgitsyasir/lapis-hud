//! Putting frames on the desktop. A presenter only shows, never taking focus or input,
//! except while the user has the quick menu open.

pub mod geometry;
pub mod null;
#[cfg(any(unix, test))]
mod repeat;
#[cfg(windows)]
pub mod windows;
#[cfg(unix)]
pub mod x11;

use crate::hotkey::Hotkey;
use crate::menu::MenuInput;
use crate::stage::Frame;

/// Something the desktop says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformEvent {
    /// The user is logging off or shutting down.
    SessionEnd,
    /// The desktop can't be reached any more.
    Lost,
    /// A new press of the quick-menu hotkey, Esc or Enter (never key auto-repeat), or
    /// switching away from the open menu.
    Menu(MenuInput),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceInfo {
    /// Physical pixels to a logical one.
    pub scale: f32,
    /// The user has turned animations off.
    pub reduced_motion: bool,
}

pub trait Presenter {
    /// Deals with what the desktop has to say. Call often. Each new press of the quick-menu
    /// hotkey is one `Menu(Toggle)`; key auto-repeat is ignored, so holding a key gives one
    /// event.
    fn pump(&mut self) -> Vec<PlatformEvent>;

    fn surface_info(&self) -> SurfaceInfo;

    /// Shows `frame`, which is not empty.
    fn present(&mut self, frame: &Frame) -> Result<(), String>;

    /// Hides the window. Also leaves it non-interactive, as `set_interactive(false)` does.
    fn hide(&mut self);

    /// Captures input (true) only while the quick menu is up. False makes the window
    /// click-through and non-activating again. On Windows it also gives the front back to
    /// the window that was in front when the menu opened, only if ours is still in front and
    /// that window still exists; on X11 the input focus is never moved.
    fn set_interactive(&mut self, interactive: bool) -> Result<(), String>;
}

/// The presenter of this system, with nothing shown yet. `hotkey` opens the quick menu;
/// `None` leaves it off.
#[cfg(windows)]
pub fn platform(hotkey: Option<Hotkey>) -> Result<Box<dyn Presenter>, String> {
    Ok(Box::new(windows::WindowsPresenter::new(hotkey)?))
}

/// The presenter of this system, with nothing shown yet. `hotkey` opens the quick menu;
/// `None` leaves it off.
#[cfg(unix)]
pub fn platform(hotkey: Option<Hotkey>) -> Result<Box<dyn Presenter>, String> {
    Ok(Box::new(x11::X11Presenter::new(hotkey)?))
}
