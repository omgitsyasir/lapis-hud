//! Making the menu fit the screen: fewer list rows first, then a smaller scale.

use lapis_hud_ipc::Fetched;
use tiny_skia::Pixmap;

use super::super::text::Fonts;
use super::super::theme;
use super::{contents, Pen};
use crate::menu::MenuView;

/// The panel's height in logical pixels, borders and padding included. It doesn't depend on
/// the scale: every row has a logical height.
pub(super) fn measure(fonts: &Fonts, view: &MenuView) -> Option<f32> {
    // Drawing outside a picture this small is skipped; only the pen's travel counts.
    let mut scratch = Pixmap::new(1, 1)?;
    let inset = theme::BORDER + theme::MENU_PADDING;
    let mut pen = Pen {
        fonts,
        pixmap: &mut scratch,
        scale: 1.0,
        left: inset,
        width: theme::MENU_WIDTH - 2.0 * inset,
        top: inset,
        accent: view.accent,
    };
    contents(&mut pen, view);
    Some(pen.top + inset)
}

/// `view` with as many list rows as fit `screen_height` at `scale`, and the scale to draw
/// it at. Each list keeps at least one row, so that a trimmed list never reads as empty; if
/// that is still too tall the scale goes down until the whole panel, with the close hint,
/// fits between the screen's edges.
pub(super) fn fit(
    fonts: &Fonts,
    view: &MenuView,
    scale: f32,
    screen_height: u32,
) -> Option<(MenuView, f32)> {
    let screen = screen_height.max(1) as f32;
    let room = |scale: f32| screen / scale - 2.0 * theme::EDGE;
    let mut fitted = view.clone();
    let mut height = measure(fonts, &fitted)?;
    while height > room(scale) {
        let menu = &mut fitted.menu;
        let recent = menu.recent.len();
        let in_progress = match &menu.in_progress {
            Fetched::Known(items) => items.len(),
            Fetched::Loading | Fetched::Unavailable => 0,
        };
        if recent <= 1 && in_progress <= 1 {
            break;
        }
        if in_progress >= recent {
            if let Fetched::Known(items) = &mut menu.in_progress {
                items.pop();
            }
        } else {
            menu.recent.pop();
        }
        height = measure(fonts, &fitted)?;
    }
    let scale = scale.min(screen / (height + 2.0 * theme::EDGE));
    Some((fitted, scale))
}
