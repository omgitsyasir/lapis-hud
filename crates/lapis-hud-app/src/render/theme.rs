//! The toast's look, from `docs/design-tokens.md` sections 1, 2, 4 and 6. Lengths are
//! logical pixels.

use lapis_hud_ipc::Rarity;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

pub const BG_CANVAS: Rgb = Rgb(0x06, 0x0d, 0x1d);
pub const BG_ELEVATED: Rgb = Rgb(0x19, 0x21, 0x33);
pub const BG_ACTIVE: Rgb = Rgb(0x29, 0x33, 0x45);
pub const BORDER_SUBTLE: Rgb = Rgb(0x27, 0x30, 0x43);
pub const TEXT_PRIMARY: Rgb = Rgb(0xef, 0xf2, 0xf7);
pub const TEXT_MUTED: Rgb = Rgb(0xa5, 0xab, 0xb7);
pub const BG_SURFACE: Rgb = Rgb(0x11, 0x19, 0x2a);
pub const BG_HOVER: Rgb = Rgb(0x21, 0x2a, 0x3c);
pub const BORDER_STRONG: Rgb = Rgb(0x6e, 0x86, 0xb7);
pub const TEXT_SECONDARY: Rgb = Rgb(0xc3, 0xc7, 0xd1);
pub const ACCENT: Rgb = Rgb(0x74, 0x9b, 0xff);
pub const ACCENT_FG: Rgb = Rgb(0x09, 0x0d, 0x16);
pub const ERROR: Rgb = Rgb(0xef, 0x44, 0x44);
/// Sync toasts' status discs: `installed`, and `warn` for offline and conflicts.
pub const SUCCESS: Rgb = Rgb(0x22, 0xc5, 0x5e);
pub const WARN: Rgb = Rgb(0xf5, 0x9e, 0x0b);
/// The scrim is `bg-canvas` at 70%.
pub const SCRIM_ALPHA: f32 = 0.7;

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

/// The quick menu: scrim over the game, one modal-style panel (tokens sections 4 and 6).
/// Headings are Inter 600, as IBM Plex Sans isn't bundled.
pub const MENU_WIDTH: f32 = 480.0;
pub const MENU_PADDING: f32 = 20.0;
pub const MENU_HEADING_SIZE: f32 = 18.0;
pub const MENU_HEADING_LINE: f32 = 26.0;
pub const MENU_SECTION_GAP: f32 = 16.0;
pub const MENU_LABEL_SIZE: f32 = 12.0;
pub const MENU_LABEL_LINE: f32 = 17.0;
/// For 14 px body text.
pub const MENU_ROW_LINE: f32 = 20.0;
pub const MENU_ICON: f32 = 32.0;
pub const MENU_ROW_GAP: f32 = 8.0;
pub const PROGRESS_HEIGHT: f32 = 6.0;
pub const BUTTON_HEIGHT: f32 = 32.0;
pub const BUTTON_SIDE: f32 = 14.0;
pub const BUTTON_RADIUS: f32 = 6.0;
/// The quick menu's switch, as the launcher's `Toggle.svelte` (tokens section 4): a 40 x 22
/// track with a 1 px border and 2 px padding, so the 16 px thumb sits 3 px in and travels
/// 18 px. Disabled, everything is at half opacity.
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
            Rgb(0x26, 0x2e, 0x3f),
            Rgb(0xd6, 0xda, 0xe2),
        ),
        Rarity::Uncommon => (
            "Uncommon",
            Rgb(0x22, 0xc5, 0x5e),
            Rgb(0x16, 0x2f, 0x34),
            Rgb(0x93, 0xdb, 0xa5),
        ),
        Rarity::Rare => (
            "Rare",
            Rgb(0x74, 0x9b, 0xff),
            Rgb(0x1d, 0x29, 0x44),
            Rgb(0xaa, 0xc4, 0xff),
        ),
        Rarity::UltraRare => (
            "Ultra rare",
            Rgb(0xf5, 0x9e, 0x0b),
            Rgb(0x2c, 0x2b, 0x31),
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
