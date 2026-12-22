//! The HUD's look, from the launcher's pure-black OLED palette ("Lapis OLED"): black canvas,
//! near-black panels, neutral hairline borders, Inter and a per-game accent. Lengths are
//! logical pixels.

use lapis_hud_ipc::Rarity;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

/// The scrim over the game: pure black at 70%.
pub const BG_CANVAS: Rgb = Rgb(0x00, 0x00, 0x00);
/// The quick menu's panel, a step above the scrim so it separates from the game.
pub const BG_PANEL: Rgb = Rgb(0x0e, 0x0e, 0x12);
/// Toast cards and raised controls.
pub const BG_ELEVATED: Rgb = Rgb(0x18, 0x18, 0x1e);
/// Tiles and secondary buttons.
pub const BG_SURFACE: Rgb = Rgb(0x1a, 0x1a, 0x21);
/// Hover, progress tracks and icon placeholders.
pub const BG_HOVER: Rgb = Rgb(0x22, 0x22, 0x2a);
pub const BG_ACTIVE: Rgb = Rgb(0x28, 0x28, 0x32);
pub const BORDER_SUBTLE: Rgb = Rgb(0x25, 0x25, 0x2e);
pub const BORDER_STRONG: Rgb = Rgb(0x41, 0x41, 0x50);
pub const TEXT_PRIMARY: Rgb = Rgb(0xf4, 0xf4, 0xf6);
pub const TEXT_SECONDARY: Rgb = Rgb(0xcb, 0xcb, 0xd3);
pub const TEXT_MUTED: Rgb = Rgb(0x8e, 0x90, 0x99);
/// Lapis Blue, the default accent when no game colour is known yet.
pub const ACCENT: Rgb = Rgb(0x3b, 0x82, 0xf6);
pub const ACCENT_FG: Rgb = Rgb(0x05, 0x08, 0x11);
pub const ERROR: Rgb = Rgb(0xef, 0x44, 0x44);
/// Sync toasts' status discs: `installed`, and `warn` for offline and conflicts.
pub const SUCCESS: Rgb = Rgb(0x22, 0xc5, 0x5e);
pub const WARN: Rgb = Rgb(0xf5, 0x9e, 0x0b);
/// The scrim is `bg-canvas` at 70%.
pub const SCRIM_ALPHA: f32 = 0.7;

/// The launcher's per-game accent swatches (its first ten, in order).
pub const ACCENT_SWATCHES: [u32; 10] = [
    0x3b82f6, 0x06b6d4, 0x8b5cf6, 0xc084fc, 0xec4899, 0xef4444, 0xf97316, 0xf59e0b, 0x10b981,
    0x14b8a6,
];

/// The launcher's per-game accent: the same hash of the game's title and the low 64 bits of
/// its UUID (`game_accent_color` in the launcher), so the HUD matches the library's buttons.
pub fn game_accent(title: &str, seed: u64) -> Rgb {
    let mut hash = seed ^ 0x9e37_79b9_7f4a_7c15;
    for byte in title.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let hex = ACCENT_SWATCHES[(hash as usize) % ACCENT_SWATCHES.len()];
    Rgb(
        ((hex >> 16) & 0xff) as u8,
        ((hex >> 8) & 0xff) as u8,
        (hex & 0xff) as u8,
    )
}

/// The accent for a run: the low 64 bits of `id` (a UUID string) with the game's name, else
/// the default Lapis Blue until both are known.
pub fn accent_for(id: Option<&str>, title: Option<&str>) -> Rgb {
    let seed = id.and_then(|id| {
        let hex: String = id.chars().filter(char::is_ascii_hexdigit).collect();
        if hex.len() != 32 {
            return None;
        }
        u64::from_str_radix(hex.get(16..)?, 16).ok()
    });
    match (seed, title) {
        (Some(seed), Some(title)) => game_accent(title, seed),
        _ => ACCENT,
    }
}

pub const CARD_WIDTH: f32 = 340.0;
pub const RADIUS: f32 = 8.0;
pub const BORDER: f32 = 1.0;
pub const PADDING: f32 = 14.0;
pub const ICON_SIZE: f32 = 48.0;
pub const ICON_RADIUS: f32 = 6.0;
pub const ICON_GAP: f32 = 12.0;
/// The disc a sync toast shows in the icon's place.
pub const STATUS_DOT: f32 = 16.0;
pub const STACK_GAP: f32 = 8.0;
/// Between the stack and the edges of the screen.
pub const EDGE: f32 = 16.0;

/// The quick menu: one panel centred over the game with a header, stat tiles, lists, the
/// private switch and the snapshot action.
pub const MENU_WIDTH: f32 = 520.0;
pub const MENU_PADDING: f32 = 24.0;
pub const MENU_RADIUS: f32 = 16.0;
pub const MENU_HEADING_SIZE: f32 = 22.0;
pub const MENU_HEADING_LINE: f32 = 30.0;
pub const MENU_KICKER_SIZE: f32 = 11.0;
pub const MENU_KICKER_LINE: f32 = 16.0;
/// The game icon (or the crystal gem when there is none) at the left of the header, and the
/// full header block height the kicker and title share beside it.
pub const MENU_HEADER_ICON: f32 = 36.0;
pub const MENU_HEADER_HEIGHT: f32 = 52.0;
/// The crystal gem shown in the header when the game has no icon.
pub const GEM_SIZE: f32 = 20.0;
pub const MENU_SECTION_GAP: f32 = 16.0;
pub const MENU_LABEL_SIZE: f32 = 12.0;
pub const MENU_LABEL_LINE: f32 = 17.0;
/// For 14 px body text.
pub const MENU_ROW_LINE: f32 = 20.0;
pub const MENU_ICON: f32 = 32.0;
pub const MENU_ROW_GAP: f32 = 8.0;
/// A stat tile in the header row: Session, Total playtime, Achievements.
pub const TILE_HEIGHT: f32 = 76.0;
pub const TILE_GAP: f32 = 10.0;
pub const TILE_RADIUS: f32 = 12.0;
pub const TILE_PADDING: f32 = 12.0;
pub const TILE_LABEL_SIZE: f32 = 11.0;
pub const TILE_VALUE_SIZE: f32 = 16.0;
pub const PROGRESS_HEIGHT: f32 = 5.0;
/// Platform chip and key caps in the footer.
pub const CHIP_HEIGHT: f32 = 22.0;
pub const CHIP_SIDE: f32 = 9.0;
pub const CHIP_SIZE: f32 = 11.0;
pub const BUTTON_HEIGHT: f32 = 38.0;
pub const BUTTON_SIDE: f32 = 18.0;
pub const BUTTON_RADIUS: f32 = 10.0;
/// The quick menu's switch, as the launcher's `Toggle`: a 40 x 22 track with a 1 px border
/// and 2 px padding, so the 16 px thumb sits 3 px in and travels 18 px. Disabled, everything
/// is at half opacity.
pub const TOGGLE_WIDTH: f32 = 40.0;
pub const TOGGLE_HEIGHT: f32 = 22.0;
pub const TOGGLE_THUMB: f32 = 16.0;
pub const TOGGLE_INSET: f32 = 3.0;
pub const TOGGLE_TRAVEL: f32 = 18.0;
pub const DISABLED_ALPHA: f32 = 0.5;

/// The shadow is `0 8 24` of `bg-canvas` at 40%.
pub const SHADOW_OFFSET: f32 = 8.0;
pub const SHADOW_BLUR: f32 = 24.0;
pub const SHADOW_ALPHA: f32 = 0.4;

/// Line height is 1.45 times the size.
pub const TITLE_SIZE: f32 = 14.0;
pub const TITLE_LINE: f32 = 20.0;
pub const DESCRIPTION_SIZE: f32 = 12.0;
pub const DESCRIPTION_LINE: f32 = 17.0;
pub const DESCRIPTION_GAP: f32 = 2.0;
pub const PILL_SIZE: f32 = 12.0;
pub const PILL_HEIGHT: f32 = 21.0;
/// The border and the padding at each side.
pub const PILL_SIDE: f32 = 9.0;
pub const PILL_GAP: f32 = 6.0;
pub const PILL_BORDER_ALPHA: f32 = 0.4;

#[derive(Debug, Clone, Copy)]
pub struct Pill {
    pub label: &'static str,
    pub border: Rgb,
    pub fill: Rgb,
    pub text: Rgb,
}

pub fn pill(rarity: Rarity) -> Pill {
    let (label, border, fill, text) = match rarity {
        Rarity::Common => (
            "Common",
            Rgb(0xc3, 0xc7, 0xd1),
            Rgb(0x22, 0x22, 0x2a),
            Rgb(0xd6, 0xda, 0xe2),
        ),
        Rarity::Uncommon => (
            "Uncommon",
            Rgb(0x22, 0xc5, 0x5e),
            Rgb(0x11, 0x24, 0x1c),
            Rgb(0x93, 0xdb, 0xa5),
        ),
        Rarity::Rare => (
            "Rare",
            Rgb(0x60, 0xa5, 0xfa),
            Rgb(0x14, 0x20, 0x38),
            Rgb(0xaa, 0xc4, 0xff),
        ),
        Rarity::UltraRare => (
            "Ultra rare",
            Rgb(0xf5, 0x9e, 0x0b),
            Rgb(0x2c, 0x24, 0x14),
            Rgb(0xf5, 0xc6, 0x91),
        ),
    };
    Pill {
        label,
        border,
        fill,
        text,
    }
}

#[cfg(test)]
#[path = "theme_tests.rs"]
mod tests;
