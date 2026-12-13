//! Achievement icons. The path comes from outside and is not trusted: anything wrong with
//! it, or with what it leads to, means no icon.

use std::fs::{self, File};
use std::io::{Cursor, Read};
use std::path::Path;

use image::imageops::FilterType;
use image::{DynamicImage, ImageReader, Limits};
use tiny_skia::{FillRule, FilterQuality, Paint, Pattern, Pixmap, SpreadMode, Transform};

use crate::render::rounded_rect;

const MAX_FILE: u64 = 4 * 1024 * 1024;
const MAX_SIDE: u32 = 2048;
const MAX_ALLOC: u64 = 32 * 1024 * 1024;

/// The image at `path`, `side` pixels square with corners of `radius`.
pub fn load(path: &Path, side: u32, radius: f32) -> Option<Pixmap> {
    // A decoder that panics on a bad file must not take the HUD with it.
    let image = std::panic::catch_unwind(|| decode(path)).ok()??;
    let pixels = image.resize_to_fill(side, side, FilterType::Triangle);

    let mut square = Pixmap::new(side, side)?;
    let targets = square.pixels_mut().iter_mut();
    for (target, source) in targets.zip(pixels.to_rgba8().pixels()) {
        let [red, green, blue, alpha] = source.0;
        *target = tiny_skia::ColorU8::from_rgba(red, green, blue, alpha).premultiply();
    }

    let mut rounded = Pixmap::new(side, side)?;
    let paint = Paint {
        shader: Pattern::new(
            square.as_ref(),
            SpreadMode::Pad,
            FilterQuality::Nearest,
            1.0,
            Transform::identity(),
        ),
        anti_alias: true,
        ..Paint::default()
    };
    let size = side as f32;
    let outline = rounded_rect(0.0, 0.0, size, size, radius)?;
    let identity = Transform::identity();
    rounded.fill_path(&outline, &paint, FillRule::Winding, identity, None);
    Some(rounded)
}

fn decode(path: &Path) -> Option<DynamicImage> {
    if !is_local(path) {
        return None;
    }
    let file = fs::metadata(path).ok()?;
    if !file.is_file() || file.len() > MAX_FILE {
        return None;
    }
    let mut bytes = Vec::new();
    let file = File::open(path).ok()?;
    file.take(MAX_FILE + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_FILE {
        return None;
    }

    // The format is told from the content, not the name.
    let reader = || {
        ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()
            .ok()
    };
    let (width, height) = reader()?.into_dimensions().ok()?;
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return None;
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    let mut reader = reader()?;
    reader.limits(limits);
    reader.decode().ok()
}

/// A path on a drive of this machine. A UNC or device path is refused without being
/// touched, as looking at one can reach another machine.
#[cfg(windows)]
fn is_local(path: &Path) -> bool {
    use std::path::{Component, Prefix};

    let drive = matches!(
        path.components().next(),
        Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
    );
    drive && path.is_absolute()
}

#[cfg(not(windows))]
fn is_local(path: &Path) -> bool {
    path.is_absolute()
}

#[cfg(test)]
#[path = "icon_tests.rs"]
mod tests;
