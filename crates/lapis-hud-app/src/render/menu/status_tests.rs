//! The `Saves` row of the quick menu.

use lapis_hud_ipc::{Fetched, QuickMenu, SavesSync, SnapshotState, SyncState};

use super::*;

const SCREEN: (u32, u32) = (1280, 720);
/// The longest remote the HUD keeps (`MAX_SYNC_NAME` of lapis-ipc-types).
const LONGEST_REMOTE: usize = 128;

fn view(saves_sync: Option<SavesSync>) -> MenuView {
    MenuView {
        menu: QuickMenu {
            id: Some("game-1".into()),
            title: Some("Test Game".into()),
            game_icon_path: None,
            platform: None,
            session_playtime: Some(std::time::Duration::from_secs(60)),
            total_playtime: Fetched::Unavailable,
            progress: Fetched::Unavailable,
            recent: Vec::new(),
            in_progress: Fetched::Unavailable,
            snapshot: SnapshotState::Unavailable,
            saves_sync,
            private: None,
        },
        hotkey: None,
        focus: MenuItem::Snapshot,
        accent: theme::ACCENT,
    }
}

fn saves(state: SyncState, remote: Option<String>, code: Option<&str>) -> SavesSync {
    SavesSync {
        state,
        remote,
        code: code.map(str::to_owned),
    }
}

/// Whether the panel has a solid pixel near `wanted`.
fn has_colour(drawn: &Drawn, wanted: theme::Rgb) -> bool {
    let panel = drawn.panel;
    let near = |x: i32, y: i32| {
        let Some(pixel) = drawn.pixmap.pixel(x as u32, y as u32) else {
            return false;
        };
        let pixel = pixel.demultiply();
        pixel.alpha() == 255
            && pixel.red().abs_diff(wanted.0) <= 8
            && pixel.green().abs_diff(wanted.1) <= 8
            && pixel.blue().abs_diff(wanted.2) <= 8
    };
    let (x0, y0) = (panel.x, panel.y);
    let (x1, y1) = (x0 + panel.width as i32, y0 + panel.height as i32);
    (y0..y1).any(|y| (x0..x1).any(|x| near(x, y)))
}

#[test]
fn a_saves_row_is_drawn_only_when_known() {
    let fonts = Fonts::new().unwrap();
    let without = fit::measure(&fonts, &view(None)).unwrap();
    let synced = saves(SyncState::Synced, Some("My bucket".into()), None);
    let with = fit::measure(&fonts, &view(Some(synced))).unwrap();
    assert_eq!(with - without, theme::MENU_ROW_LINE);
}

#[test]
fn a_long_remote_stays_inside_the_panel() {
    let fonts = Fonts::new().unwrap();
    let plain = draw(&fonts, &view(None), 1.0, SCREEN).unwrap();
    let remote = "W".repeat(LONGEST_REMOTE);
    for state in [SyncState::Syncing, SyncState::Synced, SyncState::Offline] {
        let long = saves(state, Some(remote.clone()), None);
        let drawn = draw(&fonts, &view(Some(long)), 1.0, SCREEN).unwrap();
        assert_eq!(drawn.panel.width, plain.panel.width, "{state:?}");
        let row = theme::MENU_ROW_LINE as u32;
        assert_eq!(drawn.panel.height, plain.panel.height + row, "{state:?}");
    }
}

#[test]
fn an_error_is_in_the_error_colour() {
    let fonts = Fonts::new().unwrap();
    let failed = saves(SyncState::Error, None, Some("remote.auth-required"));
    let drawn = draw(&fonts, &view(Some(failed)), 2.0, SCREEN).unwrap();
    assert!(has_colour(&drawn, theme::ERROR));
    let synced = saves(SyncState::Synced, None, None);
    let drawn = draw(&fonts, &view(Some(synced)), 2.0, SCREEN).unwrap();
    assert!(!has_colour(&drawn, theme::ERROR));
}
