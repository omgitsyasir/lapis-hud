//! The quick menu: a scrim over the whole screen and one modal-style panel in its middle,
//! as `docs/design-tokens.md` sections 4 and 6 have it.

mod fit;
mod sections;
mod status;
mod toggle;

use std::time::Duration;

use tiny_skia::{FillRule, Pixmap, PixmapPaint, Rect, Transform};

use lapis_hud_ipc::Fetched;

use super::text::{clean, Fonts, Weight};
use super::{paint, rounded_rect, theme, Area};
use crate::menu::{MenuItem, MenuView};
use crate::sync_text::{status_value, Tone};
use sections::Pen;

/// The picture and where things are in it, in physical pixels.
pub(super) struct Drawn {
    pub(super) pixmap: Pixmap,
    pub(super) panel: Area,
    /// Only the pixel tests look for these.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) button: Area,
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) progress: Option<Area>,
    /// The `private` switch, when shown.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) toggle: Option<Area>,
}

/// The whole screen, `screen` physical pixels, with the menu at `scale`, or with fewer list
/// rows and then at a smaller scale if it would not fit (see [`fit::fit`]).
pub(super) fn draw(
    fonts: &Fonts,
    view: &MenuView,
    scale: f32,
    screen: (u32, u32),
) -> Option<Drawn> {
    let (fitted, scale) = fit::fit(fonts, view, scale, screen.1)?;
    let view = &fitted;
    let s = |length: f32| length * scale;
    let (screen_width, screen_height) = (screen.0 as f32, screen.1 as f32);
    let most = (screen_width - 2.0 * s(theme::EDGE)).max(1.0);
    let width = s(theme::MENU_WIDTH).min(most).round();
    let inset = s(theme::BORDER + theme::MENU_PADDING);

    // The content goes on its own picture first, as the panel's height depends on it.
    let mut content = Pixmap::new(width as u32, screen.1.max(1))?;
    let mut pen = Pen {
        fonts,
        pixmap: &mut content,
        scale,
        left: inset,
        width: width - 2.0 * inset,
        top: theme::BORDER + theme::MENU_PADDING,
    };
    let (button, progress, toggle) = contents(&mut pen, view);
    let height = (s(pen.top) + inset).round().min(screen_height);

    let mut pixmap = Pixmap::new(screen.0, screen.1)?;
    let identity = Transform::identity();
    let everything = Rect::from_xywh(0.0, 0.0, screen_width, screen_height)?;
    let scrim = paint(theme::BG_CANVAS, theme::SCRIM_ALPHA);
    pixmap.fill_rect(everything, &scrim, identity, None);

    let x = ((screen_width - width) / 2.0).round().max(0.0);
    let y = ((screen_height - height) / 2.0).round().max(0.0);
    let border = s(theme::BORDER).round().max(1.0);
    let radius = s(theme::RADIUS);
    let mut fill = |(x, y, w, h): (f32, f32, f32, f32), radius, colour| {
        if let Some(path) = rounded_rect(x, y, w, h, radius) {
            let tone = paint(colour, 1.0);
            pixmap.fill_path(&path, &tone, FillRule::Winding, identity, None);
        }
    };
    fill((x, y, width, height), radius, theme::BORDER_SUBTLE);
    let inner = (
        x + border,
        y + border,
        width - 2.0 * border,
        height - 2.0 * border,
    );
    fill(inner, radius - border, theme::BG_ELEVATED);
    let (left, top) = (x as i32, y as i32);
    let plain = PixmapPaint::default();
    pixmap.draw_pixmap(left, top, content.as_ref(), &plain, identity, None);

    let moved = |area: Area| Area {
        x: area.x + left,
        y: area.y + top,
        ..area
    };
    Some(Drawn {
        pixmap,
        panel: Area {
            x: left,
            y: top,
            width: width as u32,
            height: height as u32,
        },
        button: moved(button),
        progress: progress.map(moved),
        toggle: toggle.map(moved),
    })
}

/// Everything in the panel, top to bottom. Returns the button, the progress bar and the
/// switch.
fn contents(pen: &mut Pen, view: &MenuView) -> (Area, Option<Area>, Option<Area>) {
    let menu = &view.menu;
    sections::heading(pen, "Quick menu");
    if let Some(line) = title_line(menu.title.as_deref(), menu.platform.as_deref()) {
        sections::small(pen, &line, Weight::Regular, theme::TEXT_MUTED);
    }

    pen.advance(theme::MENU_SECTION_GAP);
    section(pen, "Session");
    let session = menu.session_playtime.map(playtime);
    let session = session.unwrap_or_else(|| "Not connected".into());
    sections::label_value_row(pen, "This session", Fetched::Known(&session));
    let total = menu.total_playtime.clone().map(playtime);
    let total = total.as_ref().map(String::as_str);
    sections::label_value_row(pen, "Total playtime", total);
    if let Some(saves) = &menu.saves_sync {
        let (value, tone) = status_value(saves);
        let colour = match tone {
            Tone::Error => theme::ERROR,
            Tone::Success | Tone::Warn | Tone::Neutral => theme::TEXT_SECONDARY,
        };
        status::status_row(pen, "Saves", &clean(&value), colour);
    }

    pen.advance(theme::MENU_SECTION_GAP);
    section(pen, "Achievements");
    let progress = match &menu.progress {
        Fetched::Known(progress) => {
            let count = format!("{} / {}", progress.unlocked, progress.total);
            sections::label_value_row(pen, "Progress", Fetched::Known(&count));
            pen.advance(theme::MENU_ROW_GAP / 2.0);
            let fraction = match progress.total {
                0 => 0.0,
                total => progress.unlocked.min(total) as f32 / total as f32,
            };
            Some(sections::progress_bar(pen, fraction))
        }
        Fetched::Loading => {
            sections::label_value_row(pen, "Progress", Fetched::Loading);
            None
        }
        Fetched::Unavailable => {
            sections::label_value_row(pen, "Progress", Fetched::Unavailable);
            None
        }
    };

    pen.advance(theme::MENU_ROW_GAP);
    subsection(pen, "Recent unlocks");
    if menu.recent.is_empty() {
        let none = "No unlocks yet this session";
        sections::small(pen, none, Weight::Regular, theme::TEXT_MUTED);
    }
    for (index, unlock) in menu.recent.iter().enumerate() {
        if index > 0 {
            pen.advance(theme::MENU_ROW_GAP);
        }
        sections::unlock_row(pen, unlock);
    }

    pen.advance(theme::MENU_ROW_GAP);
    subsection(pen, "In progress");
    match &menu.in_progress {
        Fetched::Loading => {
            sections::small(pen, sections::LOADING, Weight::Regular, theme::TEXT_MUTED)
        }
        Fetched::Unavailable => {
            let unavailable = sections::UNAVAILABLE;
            sections::small(pen, unavailable, Weight::Regular, theme::TEXT_MUTED);
        }
        Fetched::Known(items) if items.is_empty() => {
            sections::small(
                pen,
                "Nothing in progress",
                Weight::Regular,
                theme::TEXT_MUTED,
            );
        }
        Fetched::Known(items) => {
            for item in items {
                sections::in_progress_row(pen, item);
                pen.advance(theme::MENU_ROW_GAP);
            }
        }
    }

    let toggle = menu.private.as_ref().map(|switch| {
        pen.advance(theme::MENU_SECTION_GAP);
        toggle::private_row(pen, switch, view.focus == MenuItem::Private)
    });
    pen.advance(theme::MENU_SECTION_GAP);
    let focused = view.focus == MenuItem::Snapshot;
    let button = sections::snapshot_button(pen, &menu.snapshot, focused);
    pen.advance(theme::MENU_SECTION_GAP);
    let hint = match &view.hotkey {
        Some(hotkey) => format!("{hotkey} or Esc to close"),
        None => "Esc to close".into(),
    };
    sections::small(pen, &hint, Weight::Regular, theme::TEXT_MUTED);
    (button, progress, toggle)
}

/// `< 1 min`, `42 min` or `1 h 05 min`.
fn playtime(time: Duration) -> String {
    let minutes = time.as_secs() / 60;
    match minutes {
        0 => "< 1 min".into(),
        1..60 => format!("{minutes} min"),
        _ => format!("{} h {:02} min", minutes / 60, minutes % 60),
    }
}

/// `title · platform` when both are known, else whichever is.
fn title_line(title: Option<&str>, platform: Option<&str>) -> Option<String> {
    match (title.map(clean), platform.map(clean)) {
        (Some(title), Some(platform)) => Some(format!("{title} \u{b7} {platform}")),
        (title, platform) => title.or(platform),
    }
}

fn section(pen: &mut Pen, name: &str) {
    sections::small(pen, name, Weight::SemiBold, theme::TEXT_MUTED);
    pen.advance(theme::MENU_ROW_GAP / 2.0);
}

fn subsection(pen: &mut Pen, name: &str) {
    sections::small(pen, name, Weight::Medium, theme::TEXT_SECONDARY);
    pen.advance(theme::MENU_ROW_GAP / 2.0);
}

#[cfg(test)]
#[path = "menu_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "status_tests.rs"]
mod status_tests;

#[cfg(test)]
#[path = "toggle_tests.rs"]
mod toggle_tests;
