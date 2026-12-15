//! Which monitor, at which scale, and whether a compositor blends.

use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};

use super::{said, Target, X11Presenter};
use crate::present::geometry::{scale_from_resources, Bounds};

impl X11Presenter {
    /// The primary monitor, or the whole screen if RandR can't name one.
    pub(super) fn target(&self) -> Result<Target, String> {
        let primary = self
            .connection
            .randr_get_monitors(self.root, true)
            .ok()
            .and_then(|request| request.reply().ok())
            .and_then(|reply| {
                let monitors = reply.monitors;
                let primary = monitors.iter().find(|monitor| monitor.primary);
                primary.or(monitors.first()).map(|monitor| Bounds {
                    x: monitor.x.into(),
                    y: monitor.y.into(),
                    width: monitor.width.into(),
                    height: monitor.height.into(),
                })
            });
        let area = match primary {
            Some(area) => area,
            None => {
                let geometry = self.connection.get_geometry(self.root).map_err(said)?;
                let geometry = geometry.reply().map_err(said)?;
                Bounds {
                    x: 0,
                    y: 0,
                    width: geometry.width.into(),
                    height: geometry.height.into(),
                }
            }
        };
        // Toasts already use the whole primary monitor.
        Ok(Target {
            area,
            monitor: area,
            scale: self.scale()?,
        })
    }

    fn scale(&self) -> Result<f32, String> {
        let resources = self
            .connection
            .get_property(
                false,
                self.root,
                AtomEnum::RESOURCE_MANAGER,
                AtomEnum::STRING,
                0,
                16 * 1024,
            )
            .map_err(said)?
            .reply()
            .map_err(said)?;
        Ok(scale_from_resources(&String::from_utf8_lossy(
            &resources.value,
        )))
    }

    pub(super) fn composited(&self) -> Result<bool, String> {
        let owner = self.connection.get_selection_owner(self.compositor);
        let owner = owner.map_err(said)?.reply().map_err(said)?;
        Ok(owner.owner != x11rb::NONE)
    }
}
