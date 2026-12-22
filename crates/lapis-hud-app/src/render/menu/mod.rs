//! The quick menu: a pure-black scrim over the whole screen and one OLED panel in its
//! middle, in the game's accent: crystal gem and game title, stat tiles, unlocks, the
//! private switch, the snapshot action and a key-cap hint.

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
        accent: view.accent,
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
    let radius = s(theme::MENU_RADIUS);
    // A soft shadow under the panel so it lifts off the darkened game.
    let spread = s(10.0);
    let drop = s(6.0);
    for (grow, alpha) in [(spread, 0.22), (spread / 2.0, 0.28)] {
        let shade = paint(theme::BG_CANVAS, alpha);
        if let Some(path) = rounded_rect(
            x - grow,
            y - grow + drop,
            width + 2.0 * grow,
            height + 2.0 * grow,
            radius + grow,
        ) {
            pixmap.fill_path(&path, &shade, FillRule::Winding, identity, None);
        }
    }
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
    fill(inner, radius - border, theme::BG_PANEL);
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
    header(pen, view);
    let progress = stat_tiles(pen, view);
    pen.advance(theme::MENU_SECTION_GAP);

    if let Some(saves) = &menu.saves_sync {
        let (value, tone) = status_value(saves);
        let colour = match tone {
            Tone::Error => theme::ERROR,
            Tone::Success | Tone::Warn | Tone::Neutral => theme::TEXT_SECONDARY,
        };
        status::status_row(pen, "Saves", &clean(&value), colour);
    }
    pen.advance(theme::MENU_SECTION_GAP);
    sections::divider(pen);
    pen.advance(theme::MENU_SECTION_GAP);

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

    pen.advance(theme::MENU_SECTION_GAP);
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
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    pen.advance(theme::MENU_ROW_GAP);
                }
                sections::in_progress_row(pen, item);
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
    sections::key_hint(pen, view.hotkey.as_deref());
    (button, progress, toggle)
}

/// The header: the game's icon and the kicker over the game's name (never its raw id), all
/// left-aligned on a shared text edge, with the platform chip on the right.
fn header(pen: &mut Pen, view: &MenuView) {
    let menu = &view.menu;
    let top = pen.top;
    let icon_x = pen.left.round();
    let icon_y = pen
        .s(top + (theme::MENU_HEADER_HEIGHT - theme::MENU_HEADER_ICON) / 2.0)
        .round();
    sections::header_mark(pen, menu.game_icon_path.as_deref(), icon_x, icon_y);
    let text_x = icon_x + pen.s(theme::MENU_HEADER_ICON) + pen.s(12.0);
    let kicker_font = (Weight::SemiBold, theme::MENU_KICKER_SIZE);
    pen.text_at(
        "QUICK MENU",
        kicker_font,
        theme::TEXT_MUTED,
        text_x,
        top + 2.0,
        theme::MENU_KICKER_LINE,
    );
    let platform = menu
        .platform
        .as_deref()
        .map(clean)
        .filter(|name| !name.is_empty());
    let mut chip_width = 0.0;
    if let Some(platform) = platform.as_deref() {
        let label = platform.to_uppercase();
        let available = (pen.left + pen.width - text_x).max(0.0);
        let label_fit = pen.fit(&label, (Weight::Medium, theme::CHIP_SIZE), available);
        chip_width = pen.width_of(&label_fit, (Weight::Medium, theme::CHIP_SIZE))
            + 2.0 * pen.s(theme::CHIP_SIDE);
        let chip_x = (pen.left + pen.width - chip_width).round();
        sections::chip(
            pen,
            chip_x,
            &label_fit,
            theme::TEXT_SECONDARY,
            theme::MENU_HEADER_HEIGHT,
        );
    }
    let title = menu
        .title
        .as_deref()
        .map(clean)
        .filter(|name| !name.is_empty());
    let heading = title.as_deref().unwrap_or("In game");
    let title_font = (Weight::SemiBold, theme::MENU_HEADING_SIZE);
    let title_top = top + theme::MENU_KICKER_LINE + 6.0;
    let room = (pen.left + pen.width
        - text_x
        - if platform.is_some() {
            chip_width + pen.s(12.0)
        } else {
            0.0
        })
    .max(0.0);
    let heading = pen.fit(heading, title_font, room);
    let colour = if title.is_some() {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_SECONDARY
    };
    pen.text_at(
        &heading,
        title_font,
        colour,
        text_x,
        title_top,
        theme::MENU_HEADING_LINE,
    );
    pen.advance(theme::MENU_HEADER_HEIGHT);
}

/// The three stat tiles: this session, total playtime and achievements (with its bar).
fn stat_tiles(pen: &mut Pen, view: &MenuView) -> Option<Area> {
    let menu = &view.menu;
    let gap = pen.s(theme::TILE_GAP);
    let tile_width = (pen.width - 2.0 * gap) / 3.0;
    let xs = [
        pen.left.round(),
        (pen.left + tile_width + gap).round(),
        (pen.left + 2.0 * (tile_width + gap)).round(),
    ];
    let widths = [
        xs[1] - xs[0] - gap,
        xs[2] - xs[1] - gap,
        (pen.left + pen.width).round() - xs[2],
    ];

    let session = menu.session_playtime.map(playtime);
    let (session_text, session_colour) = match &session {
        Some(text) => (text.as_str(), theme::TEXT_PRIMARY),
        None => ("Not connected", theme::TEXT_MUTED),
    };
    sections::stat_tile(
        pen,
        xs[0],
        widths[0],
        "Session",
        session_text,
        session_colour,
        None,
    );

    let (total_text, total_colour) = match &menu.total_playtime {
        Fetched::Known(time) => (playtime(*time), theme::TEXT_PRIMARY),
        Fetched::Loading => (sections::LOADING.to_owned(), theme::TEXT_MUTED),
        Fetched::Unavailable => (sections::UNAVAILABLE.to_owned(), theme::TEXT_MUTED),
    };
    sections::stat_tile(
        pen,
        xs[1],
        widths[1],
        "Total playtime",
        &total_text,
        total_colour,
        None,
    );

    let (progress_text, progress_colour, bar) = match &menu.progress {
        Fetched::Known(progress) => {
            let fraction = match progress.total {
                0 => 0.0,
                total => progress.unlocked.min(total) as f32 / total as f32,
            };
            (
                format!("{} / {}", progress.unlocked, progress.total),
                theme::TEXT_PRIMARY,
                Some(fraction),
            )
        }
        Fetched::Loading => (sections::LOADING.to_owned(), theme::TEXT_MUTED, None),
        Fetched::Unavailable => (sections::UNAVAILABLE.to_owned(), theme::TEXT_MUTED, None),
    };
    let progress_area = sections::stat_tile(
        pen,
        xs[2],
        widths[2],
        "Achievements",
        &progress_text,
        progress_colour,
        bar,
    );
    pen.advance(theme::TILE_HEIGHT);
    progress_area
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

fn subsection(pen: &mut Pen, name: &str) {
    sections::small(pen, name, Weight::Medium, theme::TEXT_SECONDARY);
    pen.advance(6.0);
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
