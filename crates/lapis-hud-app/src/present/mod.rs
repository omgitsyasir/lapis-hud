//! Putting frames on the desktop. A presenter only shows: it never takes focus or input.

pub mod geometry;
pub mod null;
#[cfg(windows)]
pub mod windows;
#[cfg(unix)]
pub mod x11;

use crate::stage::Frame;

/// Something the desktop says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformEvent {
    /// The user is logging off or shutting down.
    SessionEnd,
    /// The desktop can't be reached any more.
    Lost,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceInfo {
    /// Physical pixels to a logical one.
    pub scale: f32,
    /// The user has turned animations off.
    pub reduced_motion: bool,
}

pub trait Presenter {
    /// Deals with what the desktop has to say. Call often.
    fn pump(&mut self) -> Vec<PlatformEvent>;

    fn surface_info(&self) -> SurfaceInfo;

    /// Shows `frame`, which is not empty.
    fn present(&mut self, frame: &Frame) -> Result<(), String>;

    fn hide(&mut self);
}

/// The presenter of this system, with nothing shown yet.
#[cfg(windows)]
pub fn platform() -> Result<Box<dyn Presenter>, String> {
    Ok(Box::new(windows::WindowsPresenter::new()?))
}

/// The presenter of this system, with nothing shown yet.
#[cfg(unix)]
pub fn platform() -> Result<Box<dyn Presenter>, String> {
    Ok(Box::new(x11::X11Presenter::new()?))
}
