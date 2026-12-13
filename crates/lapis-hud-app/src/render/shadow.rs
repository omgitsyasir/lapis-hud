//! A soft shadow, computed once for each size of card.

use std::collections::hash_map::{Entry, HashMap};

use tiny_skia::{FillRule, Pixmap, PremultipliedColorU8, Transform};

use super::{paint, rounded_rect, theme};

/// Each is a picture with the blur's width of room on every side of the card.
#[derive(Default)]
pub(super) struct Shadows {
    /// By the card's size and the scale's bits.
    cached: HashMap<(u32, u32, u32), Pixmap>,
}

impl Shadows {
    pub(super) fn get(&mut self, width: u32, height: u32, scale: f32) -> Option<&Pixmap> {
        let key = (width, height, scale.to_bits());
        Some(match self.cached.entry(key) {
            Entry::Occupied(found) => found.into_mut(),
            Entry::Vacant(room) => room.insert(draw(width, height, scale)?),
        })
    }
}

fn draw(width: u32, height: u32, scale: f32) -> Option<Pixmap> {
    let margin = (theme::SHADOW_BLUR * scale).round();
    let offset = (theme::SHADOW_OFFSET * scale).round();
    let full_width = width + 2 * margin as u32;
    let full_height = height + 2 * margin as u32 + offset as u32;
    let mut pixmap = Pixmap::new(full_width, full_height)?;
    let shape = rounded_rect(
        margin,
        margin + offset,
        width as f32,
        height as f32,
        theme::RADIUS * scale,
    )?;
    let white = paint(theme::Rgb(255, 255, 255), 1.0);
    let identity = Transform::identity();
    pixmap.fill_path(&shape, &white, FillRule::Winding, identity, None);

    let mut alpha: Vec<u8> = pixmap.pixels().iter().map(|pixel| pixel.alpha()).collect();
    // Three box blurs come close to the Gaussian CSS uses, whose sigma is half the blur.
    let sigma = theme::SHADOW_BLUR * scale / 2.0;
    let diameter = (sigma * 3.0 * std::f32::consts::TAU.sqrt() / 4.0 + 0.5).floor();
    let radius = (diameter / 2.0) as usize;
    let (columns, rows) = (full_width as usize, full_height as usize);
    for _ in 0..3 {
        for row in 0..rows {
            blur(&mut alpha, row * columns, 1, columns, radius);
        }
        for column in 0..columns {
            blur(&mut alpha, column, columns, rows, radius);
        }
    }

    let colour = theme::BG_CANVAS;
    for (pixel, coverage) in pixmap.pixels_mut().iter_mut().zip(alpha) {
        let opacity = (f32::from(coverage) * theme::SHADOW_ALPHA).round() as u8;
        let part = |value: u8| (u16::from(value) * u16::from(opacity) / 255) as u8;
        let shade = PremultipliedColorU8::from_rgba(
            part(colour.0),
            part(colour.1),
            part(colour.2),
            opacity,
        );
        *pixel = shade?;
    }
    Some(pixmap)
}

/// Averages each of `length` values, `step` apart from `start`, with `radius` on each side.
/// What is past an end counts as nothing.
fn blur(values: &mut [u8], start: usize, step: usize, length: usize, radius: usize) {
    let line: Vec<u32> = (0..length)
        .map(|i| u32::from(values[start + i * step]))
        .collect();
    let window = 2 * radius as u32 + 1;
    let mut sum: u32 = line.iter().take(radius).sum();
    for i in 0..length {
        sum += line.get(i + radius).copied().unwrap_or(0);
        values[start + i * step] = ((sum + window / 2) / window) as u8;
        if i >= radius {
            sum -= line[i - radius];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blur_spreads_a_point_evenly() {
        let mut values = [0, 0, 0, 90, 0, 0, 0];
        blur(&mut values, 0, 1, 7, 1);
        assert_eq!(values, [0, 0, 30, 30, 30, 0, 0]);
    }

    #[test]
    fn the_shadow_is_darkest_below_the_card_and_fades_out() {
        let shadow = draw(340, 80, 1.0).unwrap();
        assert_eq!((shadow.width(), shadow.height()), (388, 136));

        let alpha = |x, y| shadow.pixel(x, y).unwrap().alpha();
        // 40% of the middle, much less at the card's edge, nothing at the corner.
        assert_eq!(alpha(194, 72), 102);
        assert!(alpha(194, 112) > 30 && alpha(194, 112) < 70);
        assert!(alpha(194, 112) > alpha(194, 24));
        assert_eq!(alpha(0, 0), 0);
    }
}
