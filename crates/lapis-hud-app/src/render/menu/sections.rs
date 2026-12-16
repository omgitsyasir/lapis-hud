//! The quick menu's rows. Each draws at the pen's line and moves the pen past itself.

use std::time::Duration;

use lapis_hud_ipc::{AchievementUnlock, Fetched, InProgress, SnapshotState};
use tiny_skia::{FillRule, Pixmap, PixmapPaint, Stroke, Transform};

use super::super::text::{clean, Fonts, Weight};
use super::super::theme::{self, Rgb};
use super::super::{paint, rounded_rect, Area};
use crate::icon;

/// Where the next row goes. Lengths given to its methods are logical unless named physical.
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
}

impl Pen<'_> {
    pub(super) fn s(&self, length: f32) -> f32 {
        length * self.scale
    }

    pub(super) fn advance(&mut self, by: f32) {
        self.top += by;
    }

    /// Fills a rectangle given in physical pixels.
    fn fill(&mut self, (x, y, w, h): (f32, f32, f32, f32), radius: f32, colour: Rgb) {
        if let Some(path) = rounded_rect(x, y, w, h, radius) {
            let tone = paint(colour, 1.0);
            let identity = Transform::identity();
            self.pixmap
                .fill_path(&path, &tone, FillRule::Winding, identity, None);
        }
    }

    /// Outlines a rectangle given in physical pixels, all of the line inside it.
    fn outline(&mut self, (x, y, w, h): (f32, f32, f32, f32), radius: f32, line: f32, colour: Rgb) {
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

    /// Draws `text` at physical `x` in the line of logical height `line` at the pen.
    pub(super) fn text(&mut self, text: &str, font: (Weight, f32), colour: Rgb, x: f32, line: f32) {
        let (size, top, line) = (self.s(font.1), self.s(self.top), self.s(line));
        self.fonts
            .draw(self.pixmap, text, font.0, size, colour, (x, top), line);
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
const BUTTON: (Weight, f32) = (Weight::Medium, theme::TITLE_SIZE);

/// What stands for a value still asked for, and for one not to be had.
pub(super) const LOADING: &str = "\u{2026}";
pub(super) const UNAVAILABLE: &str = "Unavailable";
/// The most characters of an engine's refusal code shown.
const MAX_CODE: usize = 48;

pub(super) fn heading(pen: &mut Pen, text: &str) {
    let font = (Weight::SemiBold, theme::MENU_HEADING_SIZE);
    pen.text(
        text,
        font,
        theme::TEXT_PRIMARY,
        pen.left,
        theme::MENU_HEADING_LINE,
    );
    pen.advance(theme::MENU_HEADING_LINE);
}

/// One line of small text: a section's name, a hint or a note.
pub(super) fn small(pen: &mut Pen, text: &str, weight: Weight, colour: Rgb) {
    let fitted = pen.fit(text, (weight, theme::MENU_LABEL_SIZE), pen.width);
    let font = (weight, theme::MENU_LABEL_SIZE);
    pen.text(&fitted, font, colour, pen.left, theme::MENU_LABEL_LINE);
    pen.advance(theme::MENU_LABEL_LINE);
}

/// A name on the left and its value on the right.
pub(super) fn label_value_row(pen: &mut Pen, label: &str, value: Fetched<&str>) {
    let (value, colour) = match value {
        Fetched::Known(value) => (value, theme::TEXT_SECONDARY),
        Fetched::Loading => (LOADING, theme::TEXT_MUTED),
        Fetched::Unavailable => (UNAVAILABLE, theme::TEXT_MUTED),
    };
    let right = pen.left + pen.width;
    let value_x = right - pen.width_of(value, BODY);
    pen.text(
        label,
        BODY,
        theme::TEXT_PRIMARY,
        pen.left,
        theme::MENU_ROW_LINE,
    );
    pen.text(value, BODY, colour, value_x, theme::MENU_ROW_LINE);
    pen.advance(theme::MENU_ROW_LINE);
}

/// A bar across the content, filled to `fraction`. Returns the track, physical.
pub(super) fn progress_bar(pen: &mut Pen, fraction: f32) -> Area {
    let (y, height) = (
        pen.s(pen.top).round(),
        pen.s(theme::PROGRESS_HEIGHT).round(),
    );
    let (x, width) = (pen.left.round(), pen.width.round());
    pen.fill((x, y, width, height), height / 2.0, theme::BG_ACTIVE);
    let filled = (width * fraction.clamp(0.0, 1.0)).round();
    if filled > 0.0 {
        pen.fill((x, y, filled, height), height / 2.0, theme::ACCENT);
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
    let radius = pen.s(theme::ICON_RADIUS);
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
        let faint = mix(pill.border, theme::BG_ELEVATED, theme::PILL_BORDER_ALPHA);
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
    pen.advance(theme::MENU_ROW_LINE);
    let fraction = match item.max {
        0 => 0.0,
        max => item.current.min(max) as f32 / max as f32,
    };
    progress_bar(pen, fraction);
}

/// The one thing Enter does, with what came of the last press beside it. Returns the
/// button, physical.
pub(super) fn snapshot_button(pen: &mut Pen, state: &SnapshotState) -> Area {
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
        // Focused, as the only thing that can be: a 2 px outline 2 px out.
        let (ring, offset) = (pen.s(2.0).round(), pen.s(2.0).round());
        let out = ring + offset;
        let around = (x - out, y - out, width + 2.0 * out, height + 2.0 * out);
        pen.outline(around, radius + out, ring, theme::ACCENT);
        pen.fill(place, radius, theme::ACCENT);
        theme::ACCENT_FG
    } else {
        pen.fill(place, radius, theme::BG_SURFACE);
        pen.outline(place, radius, line, theme::BORDER_SUBTLE);
        theme::TEXT_MUTED
    };
    pen.text(label, BUTTON, text, x + side, theme::BUTTON_HEIGHT);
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

/// `< 1 min`, `42 min` or `1 h 05 min`.
pub(super) fn playtime(time: Duration) -> String {
    let minutes = time.as_secs() / 60;
    match minutes {
        0 => "< 1 min".into(),
        1..60 => format!("{minutes} min"),
        _ => format!("{} h {:02} min", minutes / 60, minutes % 60),
    }
}

/// `top` at `alpha` over `under`, opaque.
fn mix(top: Rgb, under: Rgb, alpha: f32) -> Rgb {
    let blend = |a: u8, b: u8| (f32::from(a) * alpha + f32::from(b) * (1.0 - alpha)).round() as u8;
    Rgb(
        blend(top.0, under.0),
        blend(top.1, under.1),
        blend(top.2, under.2),
    )
}
