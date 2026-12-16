//! A [`Frame`] into premultiplied pixels, on the CPU and without a display.
//!
//! The picture is the window: the stack of cards with room for their shadows, flush with
//! the corner of the screen. While the quick menu is open it is the whole screen instead:
//! see [`Renderer::render_menu`].

mod card;
pub mod menu;
mod shadow;
pub mod text;
pub mod theme;

use std::collections::HashMap;

use tiny_skia::{FilterQuality, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Transform};

use crate::stage::{Frame, ToastView};
use text::Fonts;

/// Room left of and above the stack for shadows. Right and below there is
/// [`theme::EDGE`].
const SHADOW_LEFT: f32 = theme::SHADOW_BLUR;
const SHADOW_TOP: f32 = theme::SHADOW_BLUR - theme::SHADOW_OFFSET;

/// A card's place in the picture, without its shadow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

pub struct Rendered {
    pub pixmap: Pixmap,
    pub cards: Vec<Area>,
    /// The quick menu's panel, when the picture is the menu.
    pub panel: Option<Area>,
}

/// A card with its shadow, drawn once and then only placed.
struct Layer {
    pixmap: Pixmap,
    card_width: u32,
    card_height: u32,
}

pub struct Renderer {
    fonts: Fonts,
    /// By toast id, at `scale`.
    layers: HashMap<u64, Layer>,
    shadows: shadow::Shadows,
    scale: f32,
}

impl Renderer {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            fonts: Fonts::new()?,
            layers: HashMap::new(),
            shadows: shadow::Shadows::default(),
            scale: 1.0,
        })
    }

    /// `None` when there is nothing to draw, or when the frame is the quick menu, which
    /// [`render_menu`](Self::render_menu) draws.
    pub fn render(&mut self, frame: &Frame, scale: f32) -> Option<Rendered> {
        if frame.has_menu() {
            return None;
        }
        let scale = scale.clamp(0.5, 4.0);
        if scale != self.scale {
            self.layers.clear();
            self.scale = scale;
        }
        let shown = |id: &u64| frame.toasts.iter().any(|toast| toast.id == *id);
        self.layers.retain(|id, _| shown(id));
        for toast in &frame.toasts {
            if !self.layers.contains_key(&toast.id) {
                let layer = self.layer(toast, scale)?;
                self.layers.insert(toast.id, layer);
            }
        }
        if frame.is_empty() {
            return None;
        }

        let s = |length: f32| (length * scale).round() as i32;
        let (left, top) = (s(SHADOW_LEFT), s(SHADOW_TOP));
        let (edge, gap) = (s(theme::EDGE), s(theme::STACK_GAP));
        let heights: i32 = frame
            .toasts
            .iter()
            .filter_map(|toast| self.layers.get(&toast.id))
            .map(|layer| layer.card_height as i32 + gap)
            .sum();
        let width = left + s(theme::CARD_WIDTH) + edge;
        let height = top + heights - gap + edge;
        let mut pixmap = Pixmap::new(width as u32, height as u32)?;

        let mut cards = Vec::new();
        let mut y = top;
        let margin = s(theme::SHADOW_BLUR);
        for toast in &frame.toasts {
            let Some(layer) = self.layers.get(&toast.id) else {
                continue;
            };
            let x = left + s(toast.slide);
            let placed = PixmapPaint {
                opacity: toast.opacity.clamp(0.0, 1.0),
                quality: FilterQuality::Nearest,
                ..PixmapPaint::default()
            };
            pixmap.draw_pixmap(
                x - margin,
                y - margin,
                layer.pixmap.as_ref(),
                &placed,
                Transform::identity(),
                None,
            );
            cards.push(Area {
                x,
                y,
                width: layer.card_width,
                height: layer.card_height,
            });
            y += layer.card_height as i32 + gap;
        }
        Some(Rendered {
            pixmap,
            cards,
            panel: None,
        })
    }

    /// The quick menu over a screen of `screen` physical pixels. `None` if the frame has no
    /// menu or the screen no size.
    pub fn render_menu(
        &mut self,
        frame: &Frame,
        scale: f32,
        screen: (u32, u32),
    ) -> Option<Rendered> {
        let view = frame.menu.as_ref()?;
        if screen.0 == 0 || screen.1 == 0 {
            return None;
        }
        let drawn = menu::draw(&self.fonts, view, scale.clamp(0.5, 4.0), screen)?;
        Some(Rendered {
            pixmap: drawn.pixmap,
            cards: Vec::new(),
            panel: Some(drawn.panel),
        })
    }

    fn layer(&mut self, toast: &ToastView, scale: f32) -> Option<Layer> {
        let content = card::CardContent::of(&toast.content);
        let card = card::draw(&self.fonts, &content, scale)?;
        let (card_width, card_height) = (card.width(), card.height());
        let shadow = self.shadows.get(card_width, card_height, scale)?;
        let margin = (theme::SHADOW_BLUR * scale).round() as i32;
        let mut pixmap = shadow.clone();
        let plain = PixmapPaint::default();
        let identity = Transform::identity();
        pixmap.draw_pixmap(margin, margin, card.as_ref(), &plain, identity, None);
        Some(Layer {
            pixmap,
            card_width,
            card_height,
        })
    }
}

pub(crate) fn paint(colour: theme::Rgb, alpha: f32) -> Paint<'static> {
    let mut paint = Paint::default();
    let alpha = (alpha * 255.0).round() as u8;
    paint.set_color_rgba8(colour.0, colour.1, colour.2, alpha);
    paint.anti_alias = true;
    paint
}

/// A rectangle with round corners. `None` if it has no area.
pub(crate) fn rounded_rect(x: f32, y: f32, width: f32, height: f32, radius: f32) -> Option<Path> {
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    let r = radius.clamp(0.0, width.min(height) / 2.0);
    // How far the control points of a cubic quarter circle are from its corner.
    let c = r * (1.0 - 0.552_284_8);
    let (right, bottom) = (x + width, y + height);
    let mut path = PathBuilder::new();
    path.move_to(x + r, y);
    path.line_to(right - r, y);
    path.cubic_to(right - c, y, right, y + c, right, y + r);
    path.line_to(right, bottom - r);
    path.cubic_to(right, bottom - c, right - c, bottom, right - r, bottom);
    path.line_to(x + r, bottom);
    path.cubic_to(x + c, bottom, x, bottom - c, x, bottom - r);
    path.line_to(x, y + r);
    path.cubic_to(x, y + c, x + c, y, x + r, y);
    path.close();
    path.finish()
}

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;
