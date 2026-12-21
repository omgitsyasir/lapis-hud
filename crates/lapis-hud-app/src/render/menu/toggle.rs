//! The quick menu's switch for the run attribute `private`, as the launcher's `Toggle`
//! (tokens section 4). The words are the app's: the IPC crate only knows the attribute.

use lapis_hud_ipc::{Fetched, PrivateSwitch, SwitchState};

use super::super::text::{clean, Weight};
use super::super::theme::{self, Rgb};
use super::super::Area;
use super::sections::{self, mix, Pen, LOADING, MAX_CODE, UNAVAILABLE};

/// The switch's label.
pub(super) const PRIVATE_LABEL: &str = "Play privately (this session)";
/// The line under it.
pub(super) const PRIVATE_HINT: &str =
    "Hides what you're playing from presence services like Discord.";

const BODY: (Weight, f32) = (Weight::Regular, theme::TITLE_SIZE);

/// The focus: the §4 focus outline in `colour` (2 px, 2 px out) around `place`, physical.
pub(super) fn focus_ring(
    pen: &mut Pen,
    (x, y, w, h): (f32, f32, f32, f32),
    radius: f32,
    colour: Rgb,
) {
    let (ring, offset) = (pen.s(2.0).round(), pen.s(2.0).round());
    let out = ring + offset;
    let around = (x - out, y - out, w + 2.0 * out, h + 2.0 * out);
    pen.outline(around, radius + out, ring, colour);
}

/// The label with the switch at its right, the hint under it, then what came of the last
/// flip, if anything did. Returns the switch, physical.
pub(super) fn private_row(pen: &mut Pen, switch: &PrivateSwitch, focused: bool) -> Area {
    let on = switch.private == Fetched::Known(true);
    let enabled =
        matches!(switch.private, Fetched::Known(_)) && switch.state != SwitchState::Requested;
    let line = theme::TOGGLE_HEIGHT.max(theme::MENU_ROW_LINE);

    let (width, height) = (
        pen.s(theme::TOGGLE_WIDTH).round(),
        pen.s(theme::TOGGLE_HEIGHT).round(),
    );
    let x = (pen.left + pen.width - width).round();
    let y = (pen.s(pen.top) + (pen.s(line) - height) / 2.0).round();
    let room = x - pen.left - pen.s(theme::ICON_GAP);
    let label = pen.fit(PRIVATE_LABEL, BODY, room);
    pen.text(&label, BODY, theme::TEXT_PRIMARY, pen.left, line);

    let accent = pen.accent;
    let tone = |colour: Rgb| match enabled {
        true => colour,
        false => mix(colour, theme::BG_PANEL, theme::DISABLED_ALPHA),
    };
    let (track, border, thumb) = match on {
        true => (accent, accent, theme::ACCENT_FG),
        false => (theme::BG_ACTIVE, theme::BORDER_STRONG, theme::TEXT_PRIMARY),
    };
    let place = (x, y, width, height);
    let radius = height / 2.0;
    if focused {
        // Dimmed with the rest when the switch can't be flipped.
        focus_ring(pen, place, radius, tone(accent));
    }
    pen.fill(place, radius, tone(track));
    let border_line = pen.s(theme::BORDER).round().max(1.0);
    pen.outline(place, radius, border_line, tone(border));
    let travel = if on { theme::TOGGLE_TRAVEL } else { 0.0 };
    let side = pen.s(theme::TOGGLE_THUMB).round();
    let thumb_x = (x + pen.s(theme::TOGGLE_INSET + travel)).round();
    let thumb_y = (y + (height - side) / 2.0).round();
    pen.fill((thumb_x, thumb_y, side, side), side / 2.0, tone(thumb));
    pen.advance(line);

    sections::small(pen, PRIVATE_HINT, Weight::Regular, theme::TEXT_MUTED);
    if let Some((text, colour)) = state_caption(switch) {
        sections::small(pen, &text, Weight::Regular, colour);
    }
    Area {
        x: x as i32,
        y: y as i32,
        width: width as u32,
        height: height as u32,
    }
}

/// What the switch is waiting for, or what came of the last flip; nothing when ready.
fn state_caption(switch: &PrivateSwitch) -> Option<(String, Rgb)> {
    match (&switch.state, &switch.private) {
        (SwitchState::Requested, _) => Some(("Updating\u{2026}".into(), theme::TEXT_MUTED)),
        (SwitchState::Refused { code }, _) => {
            let code: String = clean(code).chars().take(MAX_CODE).collect();
            Some((format!("Refused: {code}"), theme::ERROR))
        }
        (SwitchState::NoAnswer, _) => Some(("No answer from Lapis".into(), theme::ERROR)),
        (SwitchState::Ready, Fetched::Loading) => Some((LOADING.into(), theme::TEXT_MUTED)),
        (SwitchState::Ready, Fetched::Unavailable) => Some((UNAVAILABLE.into(), theme::TEXT_MUTED)),
        (SwitchState::Ready, Fetched::Known(_)) => None,
    }
}
