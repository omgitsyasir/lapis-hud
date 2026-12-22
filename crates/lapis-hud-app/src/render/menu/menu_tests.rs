//! The menu's pixels at known places, on a 1280 x 720 screen.

use lapis_hud_ipc::{AchievementUnlock, Fetched, Progress, QuickMenu, SnapshotState};

use super::*;
use crate::render::Renderer;
use crate::stage::Frame;

const SCREEN: (u32, u32) = (1280, 720);

fn view(snapshot: SnapshotState) -> MenuView {
    MenuView {
        menu: QuickMenu {
            id: Some("game-1".into()),
            title: Some("Test Game".into()),
            game_icon_path: None,
            platform: None,
            session_playtime: Some(std::time::Duration::from_secs(3_900)),
            total_playtime: Fetched::Unavailable,
            progress: Fetched::Unavailable,
            recent: Vec::new(),
            in_progress: Fetched::Unavailable,
            snapshot,
            saves_sync: None,
            private: None,
        },
        hotkey: Some("Ctrl+Shift+L".into()),
        focus: MenuItem::Snapshot,
        accent: theme::ACCENT,
    }
}

fn drawn(view: &MenuView, scale: f32) -> Drawn {
    let fonts = Fonts::new().unwrap();
    draw(&fonts, view, scale, SCREEN).unwrap()
}

fn colour(pixmap: &Pixmap, x: i32, y: i32) -> (u8, u8, u8, u8) {
    let pixel = pixmap.pixel(x as u32, y as u32).unwrap().demultiply();
    (pixel.red(), pixel.green(), pixel.blue(), pixel.alpha())
}

fn solid(colour: theme::Rgb) -> (u8, u8, u8, u8) {
    (colour.0, colour.1, colour.2, 255)
}

#[test]
fn the_scrim_covers_the_screen() {
    let frame = Frame {
        toasts: Vec::new(),
        menu: Some(view(SnapshotState::Unavailable)),
    };
    let rendered = Renderer::new()
        .unwrap()
        .render_menu(&frame, 1.0, SCREEN)
        .unwrap();
    assert_eq!((rendered.pixmap.width(), rendered.pixmap.height()), SCREEN);
    let canvas = theme::BG_CANVAS;
    for (x, y) in [(0, 0), (1279, 719), (5, 700)] {
        let (r, g, b, a) = colour(&rendered.pixmap, x, y);
        // Demultiplying a 70% alpha can be one off.
        assert!(
            r.abs_diff(canvas.0) <= 1 && g.abs_diff(canvas.1) <= 1,
            "{x},{y}"
        );
        assert!(
            b.abs_diff(canvas.2) <= 1 && (178..=179).contains(&a),
            "{x},{y}: {a}"
        );
    }
    assert!(rendered.panel.is_some() && rendered.cards.is_empty());
}

#[test]
fn the_panel_is_centred_with_its_tokens() {
    for scale in [1.0, 1.5] {
        let drawn = drawn(&view(SnapshotState::Unavailable), scale);
        let panel = drawn.panel;
        assert_eq!(panel.width, (theme::MENU_WIDTH * scale).round() as u32);
        let left = panel.x;
        let right = SCREEN.0 as i32 - (panel.x + panel.width as i32);
        assert!(left.abs_diff(right) <= 1, "{left} {right}");
        let top = panel.y;
        let bottom = SCREEN.1 as i32 - (panel.y + panel.height as i32);
        assert!(top.abs_diff(bottom) <= 1, "{top} {bottom}");

        let middle = panel.y + panel.height as i32 / 2;
        let border = colour(&drawn.pixmap, panel.x, middle);
        assert_eq!(border, solid(theme::BORDER_SUBTLE), "scale {scale}");
        let inside = colour(&drawn.pixmap, panel.x + (5.0 * scale) as i32, middle);
        assert_eq!(inside, solid(theme::BG_PANEL), "scale {scale}");
    }
}

fn inside_button(drawn: &Drawn) -> (u8, u8, u8, u8) {
    let button = drawn.button;
    colour(&drawn.pixmap, button.x + 7, button.y + 4)
}

#[test]
fn without_engine_answers_the_button_is_disabled() {
    let drawn = drawn(&view(SnapshotState::Unavailable), 1.0);
    assert_eq!(inside_button(&drawn), solid(theme::BG_SURFACE));
}

#[test]
fn a_ready_snapshot_button_is_accent() {
    let drawn = drawn(&view(SnapshotState::Ready), 1.0);
    assert_eq!(inside_button(&drawn), solid(theme::ACCENT));
}

#[test]
fn the_progress_bar_fills_in_proportion() {
    let mut view = view(SnapshotState::Unavailable);
    assert!(drawn(&view, 1.0).progress.is_none());
    view.menu.progress = Fetched::Known(Progress {
        unlocked: 1,
        total: 4,
    });
    let drawn = drawn(&view, 1.0);
    let bar = drawn.progress.unwrap();
    let y = bar.y + bar.height as i32 / 2;
    let at = |fraction: f32| bar.x + (bar.width as f32 * fraction) as i32;
    assert_eq!(colour(&drawn.pixmap, at(0.1), y), solid(theme::ACCENT));
    assert_eq!(colour(&drawn.pixmap, at(0.9), y), solid(theme::BG_ACTIVE));
}

#[test]
fn more_unlocks_make_a_taller_panel() {
    let mut view = view(SnapshotState::Unavailable);
    let none = drawn(&view, 1.0).panel.height;
    view.menu.recent = (0..5)
        .map(|n| AchievementUnlock {
            api_name: format!("A{n}"),
            rarity: Some(lapis_hud_ipc::Rarity::Rare),
            ..Default::default()
        })
        .collect();
    let five = drawn(&view, 1.0).panel.height;
    assert!(five > none + 4 * 32, "{none} {five}");
}

#[test]
fn a_frame_with_a_menu_is_not_drawn_as_toasts() {
    let frame = Frame {
        toasts: Vec::new(),
        menu: Some(view(SnapshotState::Ready)),
    };
    let mut renderer = Renderer::new().unwrap();
    assert!(renderer.render(&frame, 1.0).is_none());
    assert!(renderer
        .render_menu(&Frame::default(), 1.0, SCREEN)
        .is_none());
}

#[test]
fn a_game_icon_replaces_the_gem_in_the_header() {
    let icon = crate::demo::Icon::create().unwrap();
    let fonts = Fonts::new().unwrap();
    let plain = draw(&fonts, &view(SnapshotState::Unavailable), 1.0, SCREEN).unwrap();
    let mut with_icon = view(SnapshotState::Unavailable);
    with_icon.menu.game_icon_path = Some(icon.path().to_path_buf());
    let icon_drawn = draw(&fonts, &with_icon, 1.0, SCREEN).unwrap();
    let inset = (theme::BORDER + theme::MENU_PADDING) as i32;
    let at = |drawn: &Drawn| {
        colour(
            &drawn.pixmap,
            drawn.panel.x + inset + (theme::MENU_HEADER_ICON / 2.0) as i32,
            drawn.panel.y + inset + (theme::MENU_HEADER_HEIGHT / 2.0) as i32,
        )
    };
    let (gem, picture) = (at(&plain), at(&icon_drawn));
    assert_ne!(gem, picture);
    assert_eq!(picture.3, 255, "{picture:?}");
    // A path that does not load falls back to the gem.
    let mut missing = view(SnapshotState::Unavailable);
    missing.menu.game_icon_path = Some(std::path::PathBuf::from("/no/such/icon.png"));
    let fallback = draw(&fonts, &missing, 1.0, SCREEN).unwrap();
    assert_eq!(at(&fallback), gem);
}

#[test]
fn playtime_reads_naturally() {
    use std::time::Duration;
    let read = |seconds| playtime(Duration::from_secs(seconds));
    assert_eq!(read(59), "< 1 min");
    assert_eq!(read(42 * 60), "42 min");
    assert_eq!(read(65 * 60), "1 h 05 min");
}

fn crowded() -> MenuView {
    let mut view = view(SnapshotState::Ready);
    view.menu.recent = (0..5)
        .map(|n| AchievementUnlock {
            api_name: format!("A{n}"),
            ..Default::default()
        })
        .collect();
    let item = |n| lapis_hud_ipc::InProgress {
        api_name: format!("P{n}"),
        title: None,
        current: 1,
        max: 2,
    };
    view.menu.in_progress = Fetched::Known((0..4).map(item).collect());
    view.menu.progress = Fetched::Known(Progress {
        unlocked: 1,
        total: 2,
    });
    view
}

#[test]
fn the_panel_fits_small_screens_whole() {
    let fonts = Fonts::new().unwrap();
    for (screen, scale) in [((1280, 720), 1.5), ((800, 600), 2.0), ((640, 360), 1.0)] {
        let drawn = draw(&fonts, &crowded(), scale, screen).unwrap();
        let panel = drawn.panel;
        assert!(panel.y >= 0, "{screen:?} @ {scale}");
        let bottom = panel.y + panel.height as i32;
        assert!(bottom <= screen.1 as i32, "{screen:?} @ {scale}: {bottom}");
        assert!(panel.x >= 0 && panel.x + panel.width as i32 <= screen.0 as i32);
        // The button, above the close hint, is inside the panel.
        assert!(drawn.button.y + (drawn.button.height as i32) < bottom);
    }
}

#[test]
fn rows_go_before_the_scale_does_and_each_list_keeps_one() {
    let fonts = Fonts::new().unwrap();
    let full = crowded();
    let (fitted, scale) = fit::fit(&fonts, &full, 1.0, 1080).unwrap();
    assert_eq!((fitted.clone(), scale), (full.clone(), 1.0));

    let (fitted, scale) = fit::fit(&fonts, &full, 1.5, 720).unwrap();
    let in_progress = fitted.menu.in_progress.clone().known().unwrap();
    assert!(fitted.menu.recent.len() < 5 || in_progress.len() < 4);
    assert!(!fitted.menu.recent.is_empty());
    assert!(!in_progress.is_empty());
    assert!(scale <= 1.5);

    let (fitted, scale) = fit::fit(&fonts, &full, 2.0, 600).unwrap();
    assert_eq!(fitted.menu.recent.len(), 1);
    assert!(scale < 2.0);
    let height = fit::measure(&fonts, &fitted).unwrap();
    assert!((height + 2.0 * theme::EDGE) * scale <= 600.0 + 0.01);
}

#[test]
fn every_answered_snapshot_button_is_accent_again() {
    let refused = SnapshotState::Refused {
        code: "ipc.runOver".into(),
    };
    for state in [SnapshotState::Scheduled, refused, SnapshotState::NoAnswer] {
        let drawn = drawn(&view(state.clone()), 1.0);
        assert_eq!(inside_button(&drawn), solid(theme::ACCENT), "{state:?}");
    }
    let requested = drawn(&view(SnapshotState::Requested), 1.0);
    assert_eq!(inside_button(&requested), solid(theme::BG_SURFACE));
}

/// Whether `pixmap` has a pixel of `colour` in `area`.
fn has_colour(pixmap: &Pixmap, area: (i32, i32, i32, i32), colour: theme::Rgb) -> bool {
    let (x0, y0, x1, y1) = area;
    (y0..y1).any(|y| (x0..x1).any(|x| colour_near(pixmap, x, y, colour)))
}

fn colour_near(pixmap: &Pixmap, x: i32, y: i32, wanted: theme::Rgb) -> bool {
    let (r, g, b, a) = colour(pixmap, x, y);
    a == 255 && r.abs_diff(wanted.0) <= 8 && g.abs_diff(wanted.1) <= 8 && b.abs_diff(wanted.2) <= 8
}

#[test]
fn a_refusal_is_captioned_in_the_error_colour_cleaned_and_cut() {
    let code = format!("ipc.\u{7}{}", "x".repeat(200));
    let drawn = drawn(&view(SnapshotState::Refused { code }), 1.0);
    let button = drawn.button;
    let right = drawn.panel.x + drawn.panel.width as i32;
    let caption = (
        button.x + button.width as i32,
        button.y,
        right,
        button.y + button.height as i32,
    );
    assert!(has_colour(&drawn.pixmap, caption, theme::ERROR));
    let ready = drawn_ready_caption();
    assert!(!has_colour(&ready.0, ready.1, theme::ERROR));
}

fn drawn_ready_caption() -> (Pixmap, (i32, i32, i32, i32)) {
    let drawn = drawn(&view(SnapshotState::Ready), 1.0);
    let button = drawn.button;
    let right = drawn.panel.x + drawn.panel.width as i32;
    let area = (
        button.x + button.width as i32,
        button.y,
        right,
        button.y + button.height as i32,
    );
    (drawn.pixmap, area)
}

#[test]
fn loading_values_and_a_platform_still_fit() {
    let mut view = crowded();
    view.menu.platform = Some("steam".into());
    view.menu.total_playtime = Fetched::Loading;
    view.menu.progress = Fetched::Loading;
    view.menu.in_progress = Fetched::Loading;
    let fonts = Fonts::new().unwrap();
    for (screen, scale) in [((1280, 720), 1.0), ((640, 360), 1.0)] {
        let drawn = draw(&fonts, &view, scale, screen).unwrap();
        let bottom = drawn.panel.y + drawn.panel.height as i32;
        assert!(
            drawn.panel.y >= 0 && bottom <= screen.1 as i32,
            "{screen:?}"
        );
    }
    assert!(drawn(&view, 1.0).progress.is_none());
}

#[test]
fn a_game_accent_paints_the_progress_bar_and_a_missing_title_still_draws() {
    let mut view = view(SnapshotState::Ready);
    view.accent = theme::Rgb(0x10, 0xb9, 0x81);
    view.menu.title = None;
    view.menu.platform = Some("steam".into());
    view.menu.progress = Fetched::Known(Progress {
        unlocked: 1,
        total: 4,
    });
    let drawn = drawn(&view, 1.0);
    let bar = drawn.progress.unwrap();
    let y = bar.y + bar.height as i32 / 2;
    assert_eq!(
        colour(&drawn.pixmap, bar.x + 4, y),
        solid(theme::Rgb(0x10, 0xb9, 0x81))
    );
    assert_eq!(inside_button(&drawn), solid(theme::Rgb(0x10, 0xb9, 0x81)));
}
