//! The quick menu's parts. Each draws at the pen's line and moves the pen past itself.
//! Lengths given to the pen's methods are logical unless named physical.

use lapis_hud_ipc::{AchievementUnlock, InProgress, SnapshotState};
use tiny_skia::{FillRule, PathBuilder, Pixmap, PixmapPaint, Stroke, Transform};

use super::super::text::{clean, Fonts, Weight};
use super::super::theme::{self, Rgb};
use super::super::{paint, rounded_rect, Area};
use crate::icon;

/// Where the next row goes, and the game's accent.
pub(super) struct Pen<'a> {
    pub(super) fonts: &'a Fonts,
    pub(super) pixmap: &'a mut Pixmap,
    pub(super) scale: f32,
    /// The content's left edge, physical.
    pub(super) left: f32,
    /// The content's width, physical.
    pub(super) width: f32,
    /// The next row's top, logical.
    pub(super) top: f32,
    /// The game's accent: progress, the focus ring and the primary action.
    pub(super) accent: Rgb,
}

impl Pen<'_> {
    pub(super) fn s(&self, length: f32) -> f32 {
        length * self.scale
    }

    pub(super) fn advance(&mut self, by: f32) {
        self.top += by;
    }

    /// Fills a rectangle given in physical pixels.
    pub(super) fn fill(&mut self, (x, y, w, h): (f32, f32, f32, f32), radius: f32, colour: Rgb) {
        if let Some(path) = rounded_rect(x, y, w, h, radius) {
            let tone = paint(colour, 1.0);
            let identity = Transform::identity();
            self.pixmap
                .fill_path(&path, &tone, FillRule::Winding, identity, None);
        }
    }

    /// Outlines a rectangle given in physical pixels, all of the line inside it.
    pub(super) fn outline(
        &mut self,
        (x, y, w, h): (f32, f32, f32, f32),
        radius: f32,
        line: f32,
        colour: Rgb,
    ) {
        let half = line / 2.0;
        let Some(path) = rounded_rect(x + half, y + half, w - line, h - line, radius - half) else {
            return;
        };
        let stroke = Stroke {
            width: line,
            ..Stroke::default()
        };
        let tone = paint(colour, 1.0);
        let identity = Transform::identity();
        self.pixmap
            .stroke_path(&path, &tone, &stroke, identity, None);
    }

    /// Draws `text` at physical `x` in the line of logical height `line` at logical `top`.
    pub(super) fn text_at(
        &mut self,
        text: &str,
        font: (Weight, f32),
        colour: Rgb,
        x: f32,
        top: f32,
        line: f32,
    ) {
        let (size, top, line) = (self.s(font.1), self.s(top), self.s(line));
        self.fonts
            .draw(self.pixmap, text, font.0, size, colour, (x, top), line);
    }

    /// Draws `text` at physical `x` in the line of logical height `line` at the pen.
    pub(super) fn text(&mut self, text: &str, font: (Weight, f32), colour: Rgb, x: f32, line: f32) {
        let top = self.top;
        self.text_at(text, font, colour, x, top, line);
    }

    pub(super) fn width_of(&self, text: &str, (weight, size): (Weight, f32)) -> f32 {
        self.fonts.width(text, weight, self.s(size))
    }

    pub(super) fn fit(&self, text: &str, (weight, size): (Weight, f32), room: f32) -> String {
        self.fonts
            .ellipsize(&clean(text), weight, self.s(size), room)
    }
}

const BODY: (Weight, f32) = (Weight::Regular, theme::TITLE_SIZE);
const NAME: (Weight, f32) = (Weight::SemiBold, theme::TITLE_SIZE);
const SMALL: (Weight, f32) = (Weight::Regular, theme::MENU_LABEL_SIZE);
const BUTTON: (Weight, f32) = (Weight::SemiBold, theme::TITLE_SIZE);
const CHIP: (Weight, f32) = (Weight::Medium, theme::CHIP_SIZE);

/// What stands for a value still asked for, and for one not to be had.
pub(super) const LOADING: &str = "\u{2026}";
pub(super) const UNAVAILABLE: &str = "Unavailable";
/// The most characters of an engine's refusal code shown.
pub(super) const MAX_CODE: usize = 48;

/// One line of small text: a section's name, a hint or a note.
pub(super) fn small(pen: &mut Pen, text: &str, weight: Weight, colour: Rgb) {
    let fitted = pen.fit(text, (weight, theme::MENU_LABEL_SIZE), pen.width);
    let font = (weight, theme::MENU_LABEL_SIZE);
    pen.text(&fitted, font, colour, pen.left, theme::MENU_LABEL_LINE);
    pen.advance(theme::MENU_LABEL_LINE);
}

/// A 1 px hairline across the content at the pen.
pub(super) fn divider(pen: &mut Pen) {
    let y = pen.s(pen.top).round();
    let line = pen.s(theme::BORDER).round().max(1.0);
    pen.fill((pen.left, y, pen.width, line), 0.0, theme::BORDER_SUBTLE);
    pen.advance(theme::BORDER);
}

fn polygon(pixmap: &mut Pixmap, points: &[(f32, f32)], colour: Rgb, alpha: f32) {
    let Some(&(x0, y0)) = points.first() else {
        return;
    };
    let mut builder = PathBuilder::new();
    builder.move_to(x0, y0);
    for &(x, y) in &points[1..] {
        builder.line_to(x, y);
    }
    builder.close();
    if let Some(path) = builder.finish() {
        pixmap.fill_path(
            &path,
            &paint(colour, alpha),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

/// The header mark at physical `(x, y)` in a `MENU_HEADER_ICON` square: the game's own icon
/// (rounded) when `path` loads, else the crystal gem centered in the same square.
pub(super) fn header_mark(pen: &mut Pen, path: Option<&std::path::Path>, x: f32, y: f32) {
    let side = pen.s(theme::MENU_HEADER_ICON).round().max(1.0);
    if let Some(picture) = path.and_then(|path| icon::load(path, side as u32, pen.s(8.0))) {
        let plain = PixmapPaint::default();
        let identity = Transform::identity();
        let at = (x as i32, y as i32);
        pen.pixmap
            .draw_pixmap(at.0, at.1, picture.as_ref(), &plain, identity, None);
        return;
    }
    let gem_size = pen.s(theme::GEM_SIZE);
    gem(
        pen,
        x + (side - gem_size) / 2.0,
        y + (side - gem_size) / 2.0,
    );
}

/// The crystal gem in the game's accent, with a faint glow: the HUD's mark.
fn gem(pen: &mut Pen, x: f32, y: f32) {
    let size = pen.s(theme::GEM_SIZE);
    let accent = pen.accent;
    let white = Rgb(255, 255, 255);
    let black = Rgb(0, 0, 0);
    if let Some(circle) = PathBuilder::from_circle(x + size / 2.0, y + size / 2.0, size * 0.9) {
        pen.pixmap.fill_path(
            &circle,
            &paint(accent, 0.16),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    let p = |u: f32, v: f32| (x + u * size, y + v * size);
    let (top, right, bottom, left, centre) = (
        p(0.5, 0.03),
        p(0.95, 0.36),
        p(0.5, 0.97),
        p(0.05, 0.36),
        p(0.5, 0.42),
    );
    polygon(
        pen.pixmap,
        &[top, centre, left],
        mix(white, accent, 0.5),
        1.0,
    );
    polygon(
        pen.pixmap,
        &[top, right, centre],
        mix(white, accent, 0.22),
        1.0,
    );
    polygon(
        pen.pixmap,
        &[left, centre, bottom],
        mix(black, accent, 0.45),
        1.0,
    );
    polygon(
        pen.pixmap,
        &[centre, right, bottom],
        mix(black, accent, 0.18),
        1.0,
    );
}

/// A small rounded chip with text, at physical `x` on the pen's line of height `height`.
/// Returns its width.
pub(super) fn chip(pen: &mut Pen, x: f32, text: &str, colour: Rgb, line: f32) -> f32 {
    let height = pen.s(theme::CHIP_HEIGHT).round();
    let top = pen.top;
    let width = (pen.width_of(text, CHIP) + 2.0 * pen.s(theme::CHIP_SIDE)).round();
    let y = pen.s(top + (line - theme::CHIP_HEIGHT) / 2.0).round();
    let place = (x, y, width, height);
    let radius = pen.s(6.0);
    pen.fill(place, radius, theme::BG_SURFACE);
    let line_w = pen.s(theme::BORDER).round().max(1.0);
    pen.outline(place, radius, line_w, theme::BORDER_SUBTLE);
    pen.text_at(
        text,
        CHIP,
        colour,
        x + pen.s(theme::CHIP_SIDE),
        top + (line - theme::CHIP_HEIGHT) / 2.0,
        theme::CHIP_HEIGHT,
    );
    width
}

/// A stat tile at physical `x` and the pen's line. When `bar` is given, a progress bar in
/// the game's accent sits at its bottom. Returns that bar's area, physical.
pub(super) fn stat_tile(
    pen: &mut Pen,
    x: f32,
    width: f32,
    label: &str,
    value: &str,
    value_colour: Rgb,
    bar: Option<f32>,
) -> Option<Area> {
    let top = pen.top;
    let scale = pen.scale;
    let y = (top * scale).round();
    let w = width.round();
    let h = (theme::TILE_HEIGHT * scale).round();
    let radius = theme::TILE_RADIUS * scale;
    pen.fill((x, y, w, h), radius, theme::BG_SURFACE);
    let line = (theme::BORDER * scale).round().max(1.0);
    pen.outline((x, y, w, h), radius, line, theme::BORDER_SUBTLE);
    let pad = theme::TILE_PADDING * scale;
    let label_font = (Weight::Medium, theme::TILE_LABEL_SIZE);
    let value_font = (Weight::SemiBold, theme::TILE_VALUE_SIZE);
    let room = w - 2.0 * pad;
    let label = pen.fit(label, label_font, room);
    pen.text_at(
        &label,
        label_font,
        theme::TEXT_MUTED,
        x + pad,
        top + 11.0,
        15.0,
    );
    let value = pen.fit(value, value_font, room);
    pen.text_at(&value, value_font, value_colour, x + pad, top + 28.0, 22.0);
    let fraction = bar?;
    let bx = (x + pad).round();
    let bw = room.round();
    let by = ((top + 57.0) * scale).round();
    let bh = (theme::PROGRESS_HEIGHT * scale).round().max(2.0);
    pen.fill((bx, by, bw, bh), bh / 2.0, theme::BG_ACTIVE);
    let filled = (bw * fraction.clamp(0.0, 1.0)).round();
    if filled > 0.0 {
        pen.fill((bx, by, filled, bh), bh / 2.0, pen.accent);
    }
    Some(Area {
        x: bx as i32,
        y: by as i32,
        width: bw as u32,
        height: bh as u32,
    })
}

/// A bar across the content, filled to `fraction` in the game's accent. Returns the track,
/// physical.
pub(super) fn progress_bar(pen: &mut Pen, fraction: f32) -> Area {
    let (y, height) = (
        pen.s(pen.top).round(),
        pen.s(theme::PROGRESS_HEIGHT).round().max(2.0),
    );
    let (x, width) = (pen.left.round(), pen.width.round());
    pen.fill((x, y, width, height), height / 2.0, theme::BG_ACTIVE);
    let filled = (width * fraction.clamp(0.0, 1.0)).round();
    if filled > 0.0 {
        pen.fill((x, y, filled, height), height / 2.0, pen.accent);
    }
    pen.advance(theme::PROGRESS_HEIGHT);
    Area {
        x: x as i32,
        y: y as i32,
        width: width as u32,
        height: height as u32,
    }
}

pub(super) fn unlock_row(pen: &mut Pen, unlock: &AchievementUnlock) {
    let side = pen.s(theme::MENU_ICON).round();
    let (x, y) = (pen.left.round(), pen.s(pen.top).round());
    let radius = pen.s(8.0);
    let picture = unlock.icon_path.as_deref();
    match picture.and_then(|path| icon::load(path, side as u32, radius)) {
        Some(picture) => {
            let plain = PixmapPaint::default();
            let identity = Transform::identity();
            let at = (x as i32, y as i32);
            pen.pixmap
                .draw_pixmap(at.0, at.1, picture.as_ref(), &plain, identity, None);
        }
        None => pen.fill((x, y, side, side), radius, theme::BG_ACTIVE),
    }
    let text_x = x + side + pen.s(theme::ICON_GAP);
    let right = pen.left + pen.width;
    let pill = unlock.rarity.map(theme::pill);
    let pill_width = pill.map_or(0.0, |pill| {
        let label = (Weight::Medium, theme::PILL_SIZE);
        pen.width_of(pill.label, label) + 2.0 * pen.s(theme::PILL_SIDE)
    });
    if let Some(pill) = pill {
        let height = pen.s(theme::PILL_HEIGHT);
        let pill_y = y + (side - height) / 2.0;
        let place = (right - pill_width, pill_y, pill_width, height);
        pen.fill(place, height / 2.0, pill.fill);
        let border = pen.s(theme::BORDER).round().max(1.0);
        let faint = mix(pill.border, theme::BG_PANEL, theme::PILL_BORDER_ALPHA);
        pen.outline(place, height / 2.0, border, faint);
        let label = (Weight::Medium, theme::PILL_SIZE);
        let text_x = right - pill_width + pen.s(theme::PILL_SIDE);
        pen.text(pill.label, label, pill.text, text_x, theme::MENU_ICON);
    }
    let gap = if pill.is_some() {
        pen.s(theme::ICON_GAP)
    } else {
        0.0
    };
    let room = right - pill_width - gap - text_x;
    let title = pen.fit(unlock.display_title(), NAME, room);
    pen.text(&title, NAME, theme::TEXT_PRIMARY, text_x, theme::MENU_ICON);
    pen.advance(theme::MENU_ICON);
}

pub(super) fn in_progress_row(pen: &mut Pen, item: &InProgress) {
    let count = format!("{} / {}", item.current, item.max);
    let count_width = pen.width_of(&count, SMALL);
    let right = pen.left + pen.width;
    let room = pen.width - count_width - pen.s(theme::ICON_GAP);
    let title = pen.fit(item.title.as_deref().unwrap_or(&item.api_name), BODY, room);
    pen.text(
        &title,
        BODY,
        theme::TEXT_PRIMARY,
        pen.left,
        theme::MENU_ROW_LINE,
    );
    let count_x = right - count_width;
    pen.text(
        &count,
        SMALL,
        theme::TEXT_MUTED,
        count_x,
        theme::MENU_ROW_LINE,
    );
    pen.advance(theme::MENU_ROW_LINE + 2.0);
    let fraction = match item.max {
        0 => 0.0,
        max => item.current.min(max) as f32 / max as f32,
    };
    progress_bar(pen, fraction);
}

/// What Enter does unless the switch has the focus, with what came of the last press beside
/// it. Returns the button, physical.
pub(super) fn snapshot_button(pen: &mut Pen, state: &SnapshotState, focused: bool) -> Area {
    const TAKE: &str = "Take snapshot";
    let (label, primary, caption) = match state {
        SnapshotState::Unavailable => (TAKE, false, Some((UNAVAILABLE.into(), theme::TEXT_MUTED))),
        SnapshotState::Ready => (TAKE, true, None),
        SnapshotState::Requested => ("Taking snapshot\u{2026}", false, None),
        SnapshotState::Scheduled => {
            let caption = ("Snapshot scheduled".into(), theme::TEXT_SECONDARY);
            (TAKE, true, Some(caption))
        }
        SnapshotState::Refused { code } => {
            let code: String = clean(code).chars().take(MAX_CODE).collect();
            (TAKE, true, Some((format!("Refused: {code}"), theme::ERROR)))
        }
        SnapshotState::NoAnswer => {
            let caption = ("No answer from Lapis".into(), theme::ERROR);
            (TAKE, true, Some(caption))
        }
    };
    let side = pen.s(theme::BUTTON_SIDE);
    let width = (pen.width_of(label, BUTTON) + 2.0 * side).round();
    let height = pen.s(theme::BUTTON_HEIGHT).round();
    let (x, y) = (pen.left.round(), pen.s(pen.top).round());
    let place = (x, y, width, height);
    let radius = pen.s(theme::BUTTON_RADIUS);
    let line = pen.s(theme::BORDER).round().max(1.0);
    let text = if primary {
        if focused {
            super::toggle::focus_ring(pen, place, radius, pen.accent);
        }
        pen.fill(place, radius, pen.accent);
        theme::ACCENT_FG
    } else {
        pen.fill(place, radius, theme::BG_SURFACE);
        pen.outline(place, radius, line, theme::BORDER_SUBTLE);
        theme::TEXT_MUTED
    };
    pen.text_at(label, BUTTON, text, x + side, pen.top, theme::BUTTON_HEIGHT);
    if let Some((caption, colour)) = caption {
        let at = x + width + pen.s(theme::ICON_GAP);
        let caption = pen.fit(&caption, SMALL, pen.left + pen.width - at);
        pen.text(&caption, SMALL, colour, at, theme::BUTTON_HEIGHT);
    }
    pen.advance(theme::BUTTON_HEIGHT);
    Area {
        x: x as i32,
        y: y as i32,
        width: width as u32,
        height: height as u32,
    }
}

/// The close hint: key caps for the hotkey (when there is one) and Esc.
pub(super) fn key_hint(pen: &mut Pen, hotkey: Option<&str>) {
    let top = pen.top;
    // Logical, like `text_at` expects: scaling here too drew the words far below the panel
    // at non-100% DPI scales.
    let y = top + (theme::CHIP_HEIGHT - theme::MENU_LABEL_SIZE) / 2.0 - 1.0;
    let mut x = pen.left.round();
    let gap = pen.s(6.0);
    let mut part = |pen: &mut Pen, text: &str, cap: bool| {
        let font = if cap { CHIP } else { SMALL };
        let width = if cap {
            chip(pen, x, text, theme::TEXT_SECONDARY, theme::CHIP_HEIGHT)
        } else {
            let width = pen.width_of(text, font);
            pen.text_at(text, font, theme::TEXT_MUTED, x, y, theme::MENU_LABEL_SIZE);
            width
        };
        x += width + gap;
    };
    if let Some(hotkey) = hotkey {
        part(pen, &clean(hotkey), true);
        part(pen, "or", false);
    }
    part(pen, "Esc", true);
    part(pen, "to close", false);
    pen.advance(theme::CHIP_HEIGHT);
}

/// `top` at `alpha` over `under`, opaque.
pub(super) fn mix(top: Rgb, under: Rgb, alpha: f32) -> Rgb {
    let blend = |a: u8, b: u8| (f32::from(a) * alpha + f32::from(b) * (1.0 - alpha)).round() as u8;
    Rgb(
        blend(top.0, under.0),
        blend(top.1, under.1),
        blend(top.2, under.2),
    )
}
