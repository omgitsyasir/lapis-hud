//! The `private` switch's pixels, on a 1280 x 720 screen.

use lapis_hud_ipc::{
    AchievementUnlock, Fetched, PrivateSwitch, QuickMenu, SnapshotState, SwitchState,
};

use super::*;
use sections::mix;

const SCREEN: (u32, u32) = (1280, 720);

fn view(private: Option<PrivateSwitch>, focus: MenuItem) -> MenuView {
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
            snapshot: SnapshotState::Ready,
            saves_sync: None,
            private,
        },
        hotkey: None,
        focus,
        accent: theme::ACCENT,
    }
}

fn switch(private: Fetched<bool>, state: SwitchState) -> Option<PrivateSwitch> {
    Some(PrivateSwitch { private, state })
}

fn drawn(view: &MenuView, scale: f32) -> Drawn {
    let fonts = Fonts::new().unwrap();
    draw(&fonts, view, scale, SCREEN).unwrap()
}

fn near(pixmap: &Pixmap, x: i32, y: i32, wanted: theme::Rgb) -> bool {
    let pixel = pixmap.pixel(x as u32, y as u32).unwrap().demultiply();
    let close = |a: u8, b: u8| a.abs_diff(b) <= 8;
    pixel.alpha() == 255
        && close(pixel.red(), wanted.0)
        && close(pixel.green(), wanted.1)
        && close(pixel.blue(), wanted.2)
}

fn any_near(pixmap: &Pixmap, (x0, y0, x1, y1): (i32, i32, i32, i32), wanted: theme::Rgb) -> bool {
    (y0..y1).any(|y| (x0..x1).any(|x| near(pixmap, x, y, wanted)))
}

/// The track's middle, and the middles of the thumb off and on.
fn spots(drawn: &Drawn, scale: f32) -> ((i32, i32), i32, i32) {
    let area = drawn.toggle.unwrap();
    let middle = (
        area.x + area.width as i32 / 2,
        area.y + area.height as i32 / 2,
    );
    let thumb = |at: f32| area.x + (at * scale).round() as i32;
    (middle, thumb(11.0), thumb(29.0))
}

fn dim(colour: theme::Rgb) -> theme::Rgb {
    mix(colour, theme::BG_PANEL, theme::DISABLED_ALPHA)
}

#[test]
fn off_and_on_look_like_the_launchers_toggle() {
    for scale in [1.0, 1.5] {
        let off = view(
            switch(Fetched::Known(false), SwitchState::Ready),
            MenuItem::Snapshot,
        );
        let drawn_off = drawn(&off, scale);
        let ((x, y), left, right) = spots(&drawn_off, scale);
        let pixmap = &drawn_off.pixmap;
        assert!(near(pixmap, x, y, theme::BG_ACTIVE), "scale {scale}");
        assert!(near(pixmap, left, y, theme::TEXT_PRIMARY), "scale {scale}");
        assert!(near(pixmap, right, y, theme::BG_ACTIVE), "scale {scale}");

        let on = view(
            switch(Fetched::Known(true), SwitchState::Ready),
            MenuItem::Snapshot,
        );
        let drawn_on = drawn(&on, scale);
        let ((x, y), left, right) = spots(&drawn_on, scale);
        let pixmap = &drawn_on.pixmap;
        assert!(near(pixmap, x, y, theme::ACCENT), "scale {scale}");
        assert!(near(pixmap, right, y, theme::ACCENT_FG), "scale {scale}");
        assert!(near(pixmap, left, y, theme::ACCENT), "scale {scale}");
    }
}

#[test]
fn the_focus_ring_moves_from_the_button_to_the_switch() {
    for scale in [1.0, 1.5] {
        let known = switch(Fetched::Known(false), SwitchState::Ready);
        let drawn = drawn(&view(known, MenuItem::Private), scale);
        let area = drawn.toggle.unwrap();
        let y = area.y + area.height as i32 / 2;
        let ring = (area.x - (6.0 * scale) as i32, y - 1, area.x - 1, y + 1);
        assert!(
            any_near(&drawn.pixmap, ring, theme::ACCENT),
            "scale {scale}"
        );
        let button = drawn.button;
        let middle = button.y + button.height as i32 / 2;
        let beside = (
            button.x - (6.0 * scale) as i32,
            middle - 1,
            button.x - 1,
            middle + 1,
        );
        assert!(
            !any_near(&drawn.pixmap, beside, theme::ACCENT),
            "scale {scale}"
        );
    }
    let known = switch(Fetched::Known(false), SwitchState::Ready);
    let drawn = drawn(&view(known, MenuItem::Snapshot), 1.0);
    let area = drawn.toggle.unwrap();
    let y = area.y + area.height as i32 / 2;
    let ring = (area.x - 6, y - 1, area.x - 1, y + 1);
    assert!(!any_near(&drawn.pixmap, ring, theme::ACCENT));
    let button = drawn.button;
    let middle = button.y + button.height as i32 / 2;
    let beside = (button.x - 6, middle - 1, button.x - 1, middle + 1);
    assert!(any_near(&drawn.pixmap, beside, theme::ACCENT));
}

#[test]
fn a_switch_that_cannot_be_flipped_is_dimmed() {
    let cases = [
        switch(Fetched::Loading, SwitchState::Ready),
        switch(Fetched::Unavailable, SwitchState::Ready),
        switch(Fetched::Known(false), SwitchState::Requested),
    ];
    for case in cases {
        let drawn = drawn(&view(case.clone(), MenuItem::Private), 1.0);
        let ((x, y), left, _) = spots(&drawn, 1.0);
        assert!(near(&drawn.pixmap, x, y, dim(theme::BG_ACTIVE)), "{case:?}");
        let thumb = dim(theme::TEXT_PRIMARY);
        assert!(near(&drawn.pixmap, left, y, thumb), "{case:?}");
        let area = drawn.toggle.unwrap();
        let ring = (area.x - 6, y - 1, area.x - 1, y + 1);
        assert!(!any_near(&drawn.pixmap, ring, theme::ACCENT), "{case:?}");
    }
}

#[test]
fn a_focused_switch_that_cannot_be_flipped_has_a_dimmed_ring() {
    let cases = [
        switch(Fetched::Loading, SwitchState::Ready),
        switch(Fetched::Unavailable, SwitchState::Ready),
        switch(Fetched::Known(false), SwitchState::Requested),
    ];
    for scale in [1.0, 1.5] {
        for case in &cases {
            let ring_of = |focus| {
                let drawn = drawn(&view(case.clone(), focus), scale);
                let area = drawn.toggle.unwrap();
                let y = area.y + area.height as i32 / 2;
                let ring = (area.x - (6.0 * scale) as i32, y - 1, area.x - 1, y + 1);
                let has = |colour| any_near(&drawn.pixmap, ring, colour);
                (has(dim(theme::ACCENT)), has(theme::ACCENT))
            };
            let what = format!("{case:?} at {scale}");
            assert_eq!(ring_of(MenuItem::Private), (true, false), "{what}");
            assert_eq!(ring_of(MenuItem::Snapshot), (false, false), "{what}");
        }
    }
}

/// The lines under the switch's row, down to the button.
fn captions(drawn: &Drawn) -> (i32, i32, i32, i32) {
    let area = drawn.toggle.unwrap();
    let panel = drawn.panel;
    let bottom = area.y + area.height as i32;
    (
        panel.x,
        bottom,
        panel.x + panel.width as i32,
        drawn.button.y,
    )
}

#[test]
fn a_refusal_or_silence_is_captioned_in_the_error_colour() {
    let refused = SwitchState::Refused {
        code: format!("run.invalidAttribute{}", "x".repeat(200)),
    };
    for state in [refused, SwitchState::NoAnswer] {
        let failed = switch(Fetched::Known(true), state.clone());
        let drawn = drawn(&view(failed, MenuItem::Private), 1.0);
        assert!(
            any_near(&drawn.pixmap, captions(&drawn), theme::ERROR),
            "{state:?}"
        );
    }
    let ready = switch(Fetched::Known(true), SwitchState::Ready);
    let drawn = drawn(&view(ready, MenuItem::Private), 1.0);
    assert!(!any_near(&drawn.pixmap, captions(&drawn), theme::ERROR));
}

#[test]
fn a_hidden_switch_takes_no_room() {
    let hidden = drawn(&view(None, MenuItem::Snapshot), 1.0);
    assert!(hidden.toggle.is_none());
    let shown = switch(Fetched::Loading, SwitchState::Ready);
    let shown = drawn(&view(shown, MenuItem::Snapshot), 1.0);
    let row = theme::MENU_SECTION_GAP + theme::TOGGLE_HEIGHT + 2.0 * theme::MENU_LABEL_LINE;
    let grown = shown.panel.height - hidden.panel.height;
    assert!(grown.abs_diff(row as u32) <= 1, "{grown}");
}

#[test]
fn the_panel_still_fits_with_the_switch_and_full_lists() {
    let mut view = view(
        switch(Fetched::Known(true), SwitchState::NoAnswer),
        MenuItem::Private,
    );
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
    let fonts = Fonts::new().unwrap();
    for scale in [1.0, 1.5] {
        let drawn = draw(&fonts, &view, scale, SCREEN).unwrap();
        let bottom = drawn.panel.y + drawn.panel.height as i32;
        assert!(drawn.panel.y >= 0 && bottom <= SCREEN.1 as i32, "{scale}");
        let toggle = drawn.toggle.unwrap();
        assert!(
            toggle.y > drawn.panel.y && toggle.y < drawn.button.y,
            "{scale}"
        );
    }
}
