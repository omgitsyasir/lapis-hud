//! An override-redirect X11 window with an empty input region. On Wayland it goes through
//! XWayland. It never asks for focus or grabs anything.

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::shape::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{
    AtomEnum, ClipOrdering, ConfigureWindowAux, ConnectionExt as _, ImageFormat, ImageOrder,
    Rectangle, StackMode, Window,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

mod setup;

use super::geometry::{bgra, flatten, placement, scale_from_resources, Bounds};
use super::{PlatformEvent, Presenter, SurfaceInfo};
use crate::log;
use crate::render::{theme, Area, Renderer};
use crate::stage::Frame;

/// The bytes of a `PutImage` request that are not picture.
const REQUEST_HEADER: usize = 32;

#[derive(Debug, Clone, Copy)]
struct Target {
    area: Bounds,
    scale: f32,
}

/// The picture as sent, kept to repaint with.
struct Picture {
    bytes: Vec<u8>,
    width: u16,
}

pub struct X11Presenter {
    connection: RustConnection,
    root: Window,
    window: Window,
    context: u32,
    /// Owned by the compositing manager, when one runs.
    compositor: u32,
    renderer: Renderer,
    shown: Option<Target>,
    picture: Option<Picture>,
}

fn said(error: impl std::fmt::Display) -> String {
    format!("X11: {error}")
}

impl X11Presenter {
    pub fn new() -> Result<Self, String> {
        let setup::Opened {
            connection,
            root,
            window,
            context,
            compositor,
        } = setup::open()?;
        Ok(Self {
            root,
            window,
            context,
            compositor,
            renderer: Renderer::new()?,
            shown: None,
            picture: None,
            connection,
        })
    }

    /// The primary monitor, or the whole screen if RandR can't name one.
    fn target(&self) -> Result<Target, String> {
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
        Ok(Target {
            area,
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

    fn composited(&self) -> Result<bool, String> {
        let owner = self.connection.get_selection_owner(self.compositor);
        let owner = owner.map_err(said)?.reply().map_err(said)?;
        Ok(owner.owner != x11rb::NONE)
    }

    /// Without a compositor nothing blends, so the window is cut to the cards.
    fn cut_to(&self, cards: Option<&[Area]>) -> Result<(), String> {
        let done = match cards {
            Some(cards) => {
                let rectangles: Vec<Rectangle> = cards
                    .iter()
                    .map(|card| Rectangle {
                        x: card.x as i16,
                        y: card.y as i16,
                        width: card.width as u16,
                        height: card.height as u16,
                    })
                    .collect();
                self.connection.shape_rectangles(
                    shape::SO::SET,
                    shape::SK::BOUNDING,
                    ClipOrdering::UNSORTED,
                    self.window,
                    0,
                    0,
                    &rectangles,
                )
            }
            // No mask gives the window its whole rectangle back.
            None => self.connection.shape_mask(
                shape::SO::SET,
                shape::SK::BOUNDING,
                self.window,
                0,
                0,
                x11rb::NONE,
            ),
        };
        done.map_err(said)?;
        Ok(())
    }

    /// Sends the kept picture, in as many requests as the server's limit needs.
    fn paint(&self) -> Result<(), String> {
        let Some(picture) = &self.picture else {
            return Ok(());
        };
        let row = usize::from(picture.width) * 4;
        let room = self.connection.maximum_request_bytes();
        let rows = (room.saturating_sub(REQUEST_HEADER) / row).max(1);
        for (part, bytes) in picture.bytes.chunks(rows * row).enumerate() {
            self.connection
                .put_image(
                    ImageFormat::Z_PIXMAP,
                    self.window,
                    self.context,
                    picture.width,
                    (bytes.len() / row) as u16,
                    0,
                    (part * rows) as i16,
                    0,
                    32,
                    bytes,
                )
                .map_err(said)?;
        }
        self.connection.flush().map_err(said)
    }
}

impl Presenter for X11Presenter {
    fn pump(&mut self) -> Vec<PlatformEvent> {
        loop {
            match self.connection.poll_for_event() {
                Ok(Some(Event::Expose(expose))) if expose.count == 0 => {
                    if let Err(error) = self.paint() {
                        log::line(&error);
                    }
                }
                Ok(Some(Event::Error(error))) => log::line(&format!("X11 error: {error:?}")),
                Ok(Some(_)) => {}
                Ok(None) => return Vec::new(),
                Err(_) => return vec![PlatformEvent::Lost],
            }
        }
    }

    fn surface_info(&self) -> SurfaceInfo {
        SurfaceInfo {
            scale: self.shown.map_or(1.0, |target| target.scale),
            // X has no setting for it.
            reduced_motion: false,
        }
    }

    fn present(&mut self, frame: &Frame) -> Result<(), String> {
        let target = match self.shown {
            Some(target) => target,
            None => self.target()?,
        };
        let Some(rendered) = self.renderer.render(frame, target.scale) else {
            return Ok(());
        };
        let (width, height) = (rendered.pixmap.width(), rendered.pixmap.height());
        let (x, y) = placement(target.area, width, height);
        let mut pixels = rendered.pixmap.data().to_vec();
        if self.composited()? {
            self.cut_to(None)?;
        } else {
            flatten(&mut pixels, theme::BG_ELEVATED);
            self.cut_to(Some(&rendered.cards))?;
        }
        let mut bytes = bgra(&pixels);
        if self.connection.setup().image_byte_order == ImageOrder::MSB_FIRST {
            bytes
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .for_each(|p| p.reverse());
        }
        self.picture = Some(Picture {
            bytes,
            width: width as u16,
        });

        let place = ConfigureWindowAux::new()
            .x(x)
            .y(y)
            .width(width)
            .height(height)
            .stack_mode(StackMode::ABOVE);
        self.connection
            .configure_window(self.window, &place)
            .map_err(said)?;
        if self.shown.is_none() {
            self.connection.map_window(self.window).map_err(said)?;
            self.shown = Some(target);
        }
        self.paint()
    }

    fn hide(&mut self) {
        let hidden = self.connection.unmap_window(self.window).map(drop);
        if let Err(error) = hidden.and_then(|()| self.connection.flush()) {
            log::line(&said(error));
        }
        self.shown = None;
        self.picture = None;
    }
}
