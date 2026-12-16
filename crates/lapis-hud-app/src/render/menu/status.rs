//! A row whose value may be long: the quick menu's `Saves` row.

use super::super::text::Weight;
use super::super::theme::{self, Rgb};
use super::Pen;

const BODY: (Weight, f32) = (Weight::Regular, theme::TITLE_SIZE);
/// Between the label and the value, logical.
const GAP: f32 = 12.0;

/// `label` on the left and `value` on the right in `colour`, the value shortened with an
/// ellipsis to the width the label leaves.
pub(super) fn status_row(pen: &mut Pen, label: &str, value: &str, colour: Rgb) {
    let right = pen.left + pen.width;
    let room = (pen.width - pen.width_of(label, BODY) - pen.s(GAP)).max(0.0);
    let value = pen.fit(value, BODY, room);
    let value_x = right - pen.width_of(&value, BODY);
    pen.text(
        label,
        BODY,
        theme::TEXT_PRIMARY,
        pen.left,
        theme::MENU_ROW_LINE,
    );
    pen.text(&value, BODY, colour, value_x, theme::MENU_ROW_LINE);
    pen.advance(theme::MENU_ROW_LINE);
}
