//! An override-redirect X11 window with an empty input region. On Wayland it goes through
//! XWayland. It never asks for focus. The only grabs are the passive grab of the quick-menu
//! hotkey on the root window, and an active keyboard grab while the menu is open, when the
//! window also takes clicks.

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::shape::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{
    ClipOrdering, ConfigureWindowAux, ConnectionExt as _, ImageFormat, ImageOrder, Rectangle,
    StackMode, Window,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

mod input;
mod keys;
mod screen;
mod setup;

use super::geometry::{bgra, flatten, placement, screen_size, Bounds};
use super::repeat::Repeats;
use super::{PlatformEvent, Presenter, SurfaceInfo};
use crate::hotkey::Hotkey;
use crate::log;
use crate::render::{theme, Area, Renderer};
use crate::stage::Frame;

/// The bytes of a `PutImage` request that are not picture.
const REQUEST_HEADER: usize = 32;

#[derive(Debug, Clone, Copy)]
struct Target {
    /// Where toasts go.
    area: Bounds,
    /// What the quick menu covers.
    monitor: Bounds,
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
    keys: input::Keys,
    /// Tells key auto-repeat from new presses.
    repeats: Repeats,
    /// Whether the quick menu has the input.
    interactive: bool,
}

fn said(error: impl std::fmt::Display) -> String {
    format!("X11: {error}")
}

impl X11Presenter {
    /// `hotkey` opens the quick menu. One that can't be grabbed is logged, and the HUD goes
    /// on without a menu.
    pub fn new(hotkey: Option<Hotkey>) -> Result<Self, String> {
        let setup::Opened {
            connection,
            root,
            window,
            context,
            compositor,
        } = setup::open()?;
        // Toasts don't need the menu: without its keys the HUD runs on without one.
        let keys = match hotkey {
            None => input::Keys::none(),
            Some(hotkey) => {
                let keys = input::Keys::new(&connection, Some(hotkey));
                let grabbed = keys.and_then(|keys| {
                    input::grab_hotkey(&connection, root, &keys)?;
                    Ok(keys)
                });
                grabbed.unwrap_or_else(|error| {
                    let label = hotkey.label();
                    log::line(&format!(
                        "can't register the quick-menu hotkey {label}: {error}"
                    ));
                    input::Keys::none()
                })
            }
        };
        Ok(Self {
            root,
            window,
            context,
            compositor,
            renderer: Renderer::new()?,
            shown: None,
            picture: None,
            keys,
            repeats: Repeats::default(),
            interactive: false,
            connection,
        })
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
        let mut events = Vec::new();
        loop {
            match self.connection.poll_for_event() {
                Ok(Some(Event::Expose(expose))) if expose.count == 0 => {
                    if let Err(error) = self.paint() {
                        log::line(&error);
                    }
                }
                Ok(Some(Event::KeyPress(key))) => {
                    let pressed =
                        input::pressed(&self.keys, &mut self.repeats, &key, self.interactive);
                    events.extend(pressed.map(PlatformEvent::Menu));
                }
                Ok(Some(Event::KeyRelease(key))) => self.repeats.release(key.detail, key.time),
                Ok(Some(Event::Error(error))) => log::line(&format!("X11 error: {error:?}")),
                Ok(Some(_)) => {}
                Ok(None) => {
                    input::settle(&self.connection, &self.keys, &mut self.repeats);
                    return events;
                }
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
        let menu = frame.has_menu();
        let rendered = match menu {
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
        let (x, y) = match menu {
            true => (target.monitor.x, target.monitor.y),
            false => placement(target.area, width, height),
        };
        let mut pixels = rendered.pixmap.data().to_vec();
        if self.composited()? {
            self.cut_to(None)?;
        } else if menu {
            // Opaque over the whole monitor.
            flatten(&mut pixels, theme::BG_CANVAS);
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
        if let Err(error) = self.set_interactive(false) {
            log::line(&error);
        }
        let hidden = self.connection.unmap_window(self.window).map(drop);
        if let Err(error) = hidden.and_then(|()| self.connection.flush()) {
            log::line(&said(error));
        }
        self.shown = None;
        self.picture = None;
    }

    fn set_interactive(&mut self, interactive: bool) -> Result<(), String> {
        if interactive == self.interactive {
            return Ok(());
        }
        // Released even if giving the grab back fails: nothing more can be done.
        self.interactive = interactive;
        match interactive {
            true => {
                let captured = input::capture(&self.connection, self.window);
                self.interactive = captured.is_ok();
                captured
            }
            false => input::give_back(&self.connection, self.window, &self.keys, &mut self.repeats),
        }
    }
}
