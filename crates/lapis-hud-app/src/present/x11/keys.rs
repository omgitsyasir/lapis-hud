//! The quick menu's keys on this server's keyboard, and what a press of one means.

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt as _, KeyPressEvent, Keycode, ModMask};
use x11rb::rust_connection::RustConnection;

use super::said;
use crate::hotkey::{Hotkey, Key, Modifiers};
use crate::menu::MenuInput;

const XK_ESCAPE: u32 = 0xff1b;
const XK_RETURN: u32 = 0xff0d;
const XK_KP_ENTER: u32 = 0xff8d;
const XK_SPACE: u32 = 0x20;
const XK_UP: u32 = 0xff52;
const XK_KP_UP: u32 = 0xff97;
const XK_DOWN: u32 = 0xff54;
const XK_KP_DOWN: u32 = 0xff99;

/// The keycodes that matter, on this server's keyboard.
pub(super) struct Keys {
    /// The hotkey, with its modifiers.
    pub(super) hotkey: Option<(Keycode, ModMask)>,
    pub(super) label: String,
    pub(super) escape: Vec<Keycode>,
    /// Enter, keypad Enter and Space.
    pub(super) enter: Vec<Keycode>,
    pub(super) up: Vec<Keycode>,
    pub(super) down: Vec<Keycode>,
}

fn keysym(key: Key) -> u32 {
    match key {
        // Letters as their small keysym, as the keyboard map lists them first.
        Key::Letter(letter) => u32::from(letter.to_ascii_lowercase()),
        Key::Digit(digit) => 0x30 + u32::from(digit.min(9)),
        Key::F(n) => 0xffbe + u32::from(n.clamp(1, 24) - 1),
        Key::Tab => 0xff09,
        Key::Space => 0x20,
        Key::Backquote => 0x60,
        Key::Insert => 0xff63,
        Key::Delete => 0xffff,
        Key::Home => 0xff50,
        Key::End => 0xff57,
        Key::PageUp => 0xff55,
        Key::PageDown => 0xff56,
        Key::Pause => 0xff13,
    }
}

fn mask(modifiers: Modifiers) -> ModMask {
    let flags = [
        (modifiers.ctrl, ModMask::CONTROL),
        (modifiers.shift, ModMask::SHIFT),
        (modifiers.alt, ModMask::M1),
        (modifiers.super_key, ModMask::M4),
    ];
    let on = flags.iter().filter(|(on, _)| *on);
    on.fold(ModMask::from(0u16), |all, (_, flag)| all | *flag)
}

/// The modifiers that count; Caps Lock and Num Lock don't.
fn counted() -> u16 {
    u16::from(ModMask::CONTROL | ModMask::SHIFT | ModMask::M1 | ModMask::M4)
}

impl Keys {
    /// No keys at all: the quick menu stays off.
    pub(super) fn none() -> Self {
        Self {
            hotkey: None,
            label: String::new(),
            escape: Vec::new(),
            enter: Vec::new(),
            up: Vec::new(),
            down: Vec::new(),
        }
    }

    /// Reads the server's keyboard map.
    pub(super) fn new(connection: &RustConnection, hotkey: Option<Hotkey>) -> Result<Self, String> {
        let setup = connection.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let count = last.saturating_sub(first).saturating_add(1);
        let map = connection.get_keyboard_mapping(first, count);
        let map = map.map_err(said).and_then(|map| map.reply().map_err(said));
        let map = map.map_err(|error| format!("can't read the keyboard map: {error}"))?;
        let per = usize::from(map.keysyms_per_keycode).max(1);
        let codes = |wanted: u32| -> Vec<Keycode> {
            let rows = map.keysyms.chunks(per).enumerate();
            // The first two columns are the key without and with Shift.
            let found = rows.filter(|(_, syms)| syms.iter().take(2).any(|sym| *sym == wanted));
            found.map(|(index, _)| first + index as u8).collect()
        };
        let hotkey_code = hotkey.and_then(|hotkey| {
            let code = codes(keysym(hotkey.key)).first().copied()?;
            Some((code, mask(hotkey.modifiers)))
        });
        Ok(Self {
            hotkey: hotkey_code,
            label: hotkey.map(|hotkey| hotkey.label()).unwrap_or_default(),
            escape: codes(XK_ESCAPE),
            enter: [codes(XK_RETURN), codes(XK_KP_ENTER), codes(XK_SPACE)].concat(),
            up: [codes(XK_UP), codes(XK_KP_UP)].concat(),
            down: [codes(XK_DOWN), codes(XK_KP_DOWN)].concat(),
        })
    }
}

/// What a new key press means to the menu. Every new hotkey press is one toggle, as on
/// Windows. Esc, Enter, Space, Up and Down count only while it has the input. Auto-repeat is filtered out
/// before this, by [`pressed`].
pub(super) fn classify(keys: &Keys, event: &KeyPressEvent, interactive: bool) -> Option<MenuInput> {
    let held = u16::from(event.state) & counted();
    if let Some((code, mods)) = keys.hotkey {
        if event.detail == code && held == u16::from(mods) {
            return Some(MenuInput::Toggle);
        }
    }
    if !interactive {
        return None;
    }
    let inputs = [
        (&keys.escape, MenuInput::Dismiss),
        (&keys.enter, MenuInput::Activate),
        (&keys.up, MenuInput::Previous),
        (&keys.down, MenuInput::Next),
    ];
    let mut inputs = inputs.into_iter();
    inputs.find_map(|(codes, input)| codes.contains(&event.detail).then_some(input))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hotkey::default_hotkey;

    #[test]
    fn keysyms_follow_the_keys() {
        assert_eq!(keysym(Key::Letter(b'L')), 0x6c);
        assert_eq!(keysym(Key::F(12)), 0xffc9);
        assert_eq!(keysym(Key::Digit(0)), 0x30);
    }

    fn menu_keys() -> Keys {
        Keys {
            enter: vec![36, 65],
            escape: vec![9],
            up: vec![111, 80],
            down: vec![116, 88],
            ..Keys::none()
        }
    }

    fn press(detail: Keycode) -> KeyPressEvent {
        KeyPressEvent {
            detail,
            ..KeyPressEvent::default()
        }
    }

    #[test]
    fn the_menu_keys_count_only_while_it_has_the_input() {
        let keys = menu_keys();
        let cases = [
            (9, MenuInput::Dismiss),
            (36, MenuInput::Activate),
            (65, MenuInput::Activate),
            (111, MenuInput::Previous),
            (80, MenuInput::Previous),
            (116, MenuInput::Next),
            (88, MenuInput::Next),
        ];
        for (code, input) in cases {
            assert_eq!(classify(&keys, &press(code), true), Some(input), "{code}");
            assert_eq!(classify(&keys, &press(code), false), None, "{code}");
        }
        assert_eq!(classify(&keys, &press(38), true), None);
    }

    #[test]
    fn the_default_is_control_and_shift() {
        let mods = mask(default_hotkey().modifiers);
        assert_eq!(
            u16::from(mods),
            u16::from(ModMask::CONTROL | ModMask::SHIFT)
        );
    }
}
