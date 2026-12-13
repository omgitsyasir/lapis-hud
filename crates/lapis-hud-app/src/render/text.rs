//! Measuring, cutting and drawing text in Inter. There is no shaping and no fallback font.

use ab_glyph::{Font, FontRef, GlyphId, PxScale, ScaleFont, VariableFont};
use tiny_skia::{Pixmap, PremultipliedColorU8};

use super::theme::Rgb;

static INTER: &[u8] = include_bytes!("../../../../assets/fonts/InterVariable.ttf");

const ELLIPSIS: &str = "…";
/// Far more than two lines hold; what is past it is never measured.
const MAX_CHARS: usize = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Medium,
    SemiBold,
}

pub struct Fonts {
    regular: FontRef<'static>,
    medium: FontRef<'static>,
    semibold: FontRef<'static>,
}

/// One line of outside text: control characters and line breaks become spaces.
pub fn clean(text: &str) -> String {
    let spaced = |c: char| match c {
        c if c.is_control() => ' ',
        '\u{2028}' | '\u{2029}' => ' ',
        c => c,
    };
    let cleaned: String = text.chars().take(MAX_CHARS).map(spaced).collect();
    cleaned.trim().to_owned()
}

impl Fonts {
    pub fn new() -> Result<Self, String> {
        let weight = |value: f32| {
            let mut font = FontRef::try_from_slice(INTER)
                .map_err(|error| format!("can't read the font: {error}"))?;
            // A font without the axis is drawn in the one weight it has.
            font.set_variation(b"wght", value);
            Ok::<_, String>(font)
        };
        Ok(Self {
            regular: weight(400.0)?,
            medium: weight(500.0)?,
            semibold: weight(600.0)?,
        })
    }

    fn font(&self, weight: Weight) -> &FontRef<'static> {
        match weight {
            Weight::Regular => &self.regular,
            Weight::Medium => &self.medium,
            Weight::SemiBold => &self.semibold,
        }
    }

    /// `size` is the em size, as in CSS; `ab_glyph` scales by the line's height instead.
    fn scale(&self, weight: Weight, size: f32) -> PxScale {
        let font = self.font(weight);
        let units = font.units_per_em().unwrap_or(1000.0);
        PxScale::from(size * font.height_unscaled() / units)
    }

    pub fn width(&self, text: &str, weight: Weight, size: f32) -> f32 {
        let font = self.font(weight).as_scaled(self.scale(weight, size));
        let mut width = 0.0;
        let mut previous: Option<GlyphId> = None;
        for c in text.chars() {
            let glyph = font.glyph_id(c);
            if let Some(previous) = previous {
                width += font.kern(previous, glyph);
            }
            width += font.h_advance(glyph);
            previous = Some(glyph);
        }
        width
    }

    /// The bytes of the longest start of `text` that, followed by `end`, fits in `max`.
    fn fitting(&self, text: &str, end: &str, weight: Weight, size: f32, max: f32) -> usize {
        let mut fits = 0;
        for (at, c) in text.char_indices() {
            let cut = at + c.len_utf8();
            let candidate = format!("{}{end}", &text[..cut]);
            if self.width(&candidate, weight, size) > max {
                break;
            }
            fits = cut;
        }
        fits
    }

    /// `text` on one line of `max` pixels, ending in an ellipsis if it was cut.
    pub fn ellipsize(&self, text: &str, weight: Weight, size: f32, max: f32) -> String {
        if self.width(text, weight, size) <= max {
            return text.to_owned();
        }
        let cut = self.fitting(text, ELLIPSIS, weight, size, max);
        format!("{}{ELLIPSIS}", text[..cut].trim_end())
    }

    /// `text` on at most `lines` lines, broken between words where it can be.
    pub fn wrap(
        &self,
        text: &str,
        weight: Weight,
        size: f32,
        max: f32,
        lines: usize,
    ) -> Vec<String> {
        let mut wrapped = Vec::new();
        let mut rest = text.trim();
        while !rest.is_empty() && wrapped.len() < lines {
            if wrapped.len() + 1 == lines {
                wrapped.push(self.ellipsize(rest, weight, size, max));
                break;
            }
            let mut cut = self.fitting(rest, "", weight, size, max);
            if cut < rest.len() {
                if !rest[cut..].starts_with(' ') {
                    // Back to the last space, unless one word fills the line.
                    cut = rest[..cut].rfind(' ').filter(|&at| at > 0).unwrap_or(cut);
                }
                // Too narrow for even one character: take one, so that it ends.
                if cut == 0 {
                    cut = rest.chars().next().map_or(0, char::len_utf8);
                }
            }
            wrapped.push(rest[..cut].trim_end().to_owned());
            rest = rest[cut..].trim_start();
        }
        wrapped
    }

    /// Draws `text` from `x`, centred in the line that starts at `top` and is `height` tall.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        pixmap: &mut Pixmap,
        text: &str,
        weight: Weight,
        size: f32,
        colour: Rgb,
        (x, top): (f32, f32),
        height: f32,
    ) {
        let scale = self.scale(weight, size);
        let font = self.font(weight).as_scaled(scale);
        // `descent` is negative.
        let text_height = font.ascent() - font.descent();
        let baseline = (top + (height - text_height) / 2.0 + font.ascent()).round();
        let mut pen = x;
        let mut previous: Option<GlyphId> = None;
        for c in text.chars() {
            let id = font.glyph_id(c);
            if let Some(previous) = previous {
                pen += font.kern(previous, id);
            }
            let glyph = id.with_scale_and_position(scale, ab_glyph::point(pen, baseline));
            if let Some(outline) = self.font(weight).outline_glyph(glyph) {
                let bounds = outline.px_bounds();
                outline.draw(|column, row, coverage| {
                    let x = bounds.min.x as i32 + column as i32;
                    let y = bounds.min.y as i32 + row as i32;
                    blend(pixmap, x, y, colour, coverage);
                });
            }
            pen += font.h_advance(id);
            previous = Some(id);
        }
    }
}

/// Puts `colour` over one pixel, as far as the glyph covers it.
fn blend(pixmap: &mut Pixmap, x: i32, y: i32, colour: Rgb, coverage: f32) {
    let (width, height) = (pixmap.width() as i32, pixmap.height() as i32);
    if x < 0 || y < 0 || x >= width || y >= height {
        return;
    }
    let index = (y * width + x) as usize;
    let Some(pixel) = pixmap.pixels_mut().get_mut(index) else {
        return;
    };
    let alpha = coverage.clamp(0.0, 1.0);
    let mix = |over: u8, under: u8| {
        (f32::from(over) * alpha + f32::from(under) * (1.0 - alpha)).round() as u8
    };
    let opacity = mix(255, pixel.alpha());
    let mixed = PremultipliedColorU8::from_rgba(
        mix(colour.0, pixel.red()).min(opacity),
        mix(colour.1, pixel.green()).min(opacity),
        mix(colour.2, pixel.blue()).min(opacity),
        opacity,
    );
    if let Some(mixed) = mixed {
        *pixel = mixed;
    }
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;
