//! A layered window that clicks and keys pass by.

#[allow(unsafe_code)]
mod ffi;

use super::geometry::{bgra, placement, toast_area, Bounds};
use super::{PlatformEvent, Presenter, SurfaceInfo};
use crate::render::Renderer;
use crate::stage::Frame;

/// Where the toasts that are up are shown.
#[derive(Debug, Clone, Copy)]
struct Target {
    area: Bounds,
    scale: f32,
}

pub struct WindowsPresenter {
    window: ffi::Window,
    renderer: Renderer,
    /// Set while the window is shown. It stays where it first appeared until hidden.
    shown: Option<Target>,
}

impl WindowsPresenter {
    pub fn new() -> Result<Self, String> {
        // Before any window, so that sizes are in real pixels.
        ffi::set_dpi_aware();
        Ok(Self {
            window: ffi::Window::create()?,
            renderer: Renderer::new()?,
            shown: None,
        })
    }
}

/// The corner of the monitor with the window the user is using.
fn target() -> Result<Target, String> {
    let around = ffi::surroundings().ok_or("can't tell which monitor to use")?;
    Ok(Target {
        area: toast_area(around.monitor, around.work, around.in_front),
        scale: around.dpi as f32 / 96.0,
    })
}

impl Presenter for WindowsPresenter {
    fn pump(&mut self) -> Vec<PlatformEvent> {
        match self.window.pump() {
            true => vec![PlatformEvent::SessionEnd],
            false => Vec::new(),
        }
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
        let Some(rendered) = self.renderer.render(frame, target.scale) else {
            return Ok(());
        };
        let (width, height) = (rendered.pixmap.width(), rendered.pixmap.height());
        let at = placement(target.area, width, height);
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
        self.window.hide();
        self.shown = None;
    }
}
