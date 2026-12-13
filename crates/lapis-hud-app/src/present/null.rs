//! No window at all, for `--headless`.

use super::{PlatformEvent, Presenter, SurfaceInfo};
use crate::stage::Frame;

#[derive(Debug, Default)]
pub struct NullPresenter;

impl Presenter for NullPresenter {
    fn pump(&mut self) -> Vec<PlatformEvent> {
        Vec::new()
    }

    fn surface_info(&self) -> SurfaceInfo {
        SurfaceInfo {
            scale: 1.0,
            reduced_motion: false,
        }
    }

    fn present(&mut self, _frame: &Frame) -> Result<(), String> {
        Ok(())
    }

    fn hide(&mut self) {}
}
