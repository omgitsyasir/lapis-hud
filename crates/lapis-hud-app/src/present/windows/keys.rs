//! A [`Hotkey`] as Windows names it: `MOD_*` flags and a virtual-key code.

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, VK_DELETE, VK_END, VK_F1, VK_HOME, VK_INSERT,
    VK_NEXT, VK_OEM_3, VK_PAUSE, VK_PRIOR, VK_SPACE, VK_TAB,
};

use crate::hotkey::{Key, Modifiers};

pub(super) fn virtual_key(key: Key) -> u32 {
    let code = match key {
        // The codes of letters and digits are their ASCII capitals.
        Key::Letter(letter) => u16::from(letter.to_ascii_uppercase()),
        Key::Digit(digit) => u16::from(b'0' + digit.min(9)),
        Key::F(n) => VK_F1 + u16::from(n.clamp(1, 24) - 1),
        Key::Tab => VK_TAB,
        Key::Space => VK_SPACE,
        Key::Backquote => VK_OEM_3,
        Key::Insert => VK_INSERT,
        Key::Delete => VK_DELETE,
        Key::Home => VK_HOME,
        Key::End => VK_END,
        Key::PageUp => VK_PRIOR,
        Key::PageDown => VK_NEXT,
        Key::Pause => VK_PAUSE,
    };
    u32::from(code)
}

pub(super) fn modifiers(modifiers: Modifiers) -> u32 {
    let flags = [
        (modifiers.ctrl, MOD_CONTROL),
        (modifiers.shift, MOD_SHIFT),
        (modifiers.alt, MOD_ALT),
        (modifiers.super_key, MOD_WIN),
    ];
    flags
        .iter()
        .filter(|(on, _)| *on)
        .fold(0, |all, (_, flag)| all | flag)
}

/// `WM_KEYDOWN`'s previous key state, bit 30 of `lParam`: the key was already down, so this
/// is auto-repeat.
pub(super) fn repeated(lparam: isize) -> bool {
    lparam & (1 << 30) != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hotkey::default_hotkey;

    #[test]
    fn keys_have_their_codes() {
        assert_eq!(virtual_key(Key::Letter(b'L')), 0x4c);
        assert_eq!(virtual_key(Key::Digit(7)), 0x37);
        assert_eq!(virtual_key(Key::F(1)), 0x70);
        assert_eq!(virtual_key(Key::F(24)), 0x87);
        assert_eq!(virtual_key(Key::Backquote), 0xc0);
        assert_eq!(virtual_key(Key::PageDown), 0x22);
    }

    #[test]
    fn the_default_is_ctrl_and_shift() {
        let flags = modifiers(default_hotkey().modifiers);
        assert_eq!(flags, MOD_CONTROL | MOD_SHIFT);
    }

    #[test]
    fn auto_repeat_is_told_from_a_new_press() {
        assert!(!repeated(0x001C_0001));
        assert!(repeated(0x401C_0001));
        assert!(!repeated(0));
        assert!(repeated((0xC01C_0001_u32 as i32) as isize));
    }
}
