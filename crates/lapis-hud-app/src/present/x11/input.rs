//! The quick menu's keys: a passive grab of the hotkey on the root window, and an active
//! keyboard grab only while the menu is open.
//!
//! Key auto-repeat is filtered before [`classify`], by pairing each press with the release
//! before it, and by holding the hotkey if it is still down when the keyboard is given back
//! (see `present::repeat`).
//!
//! Nothing here sets the input focus. An active grab does not move it, so releasing the
//! grab gives the keys back to the window that had them, the game's.

use x11rb::connection::Connection;
use x11rb::errors::ReplyError;
use x11rb::protocol::shape::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{
    ClipOrdering, ConnectionExt as _, GrabMode, GrabStatus, KeyPressEvent, Keycode, ModMask, Window,
};
use x11rb::protocol::ErrorKind;
use x11rb::rust_connection::RustConnection;
use x11rb::CURRENT_TIME;

use super::said;
use crate::hotkey::{Hotkey, Key, Modifiers};
use crate::log;
use crate::menu::MenuInput;
use crate::present::repeat::{is_down, Repeats};

const XK_ESCAPE: u32 = 0xff1b;
const XK_RETURN: u32 = 0xff0d;
const XK_KP_ENTER: u32 = 0xff8d;

/// The keycodes that matter, on this server's keyboard.
pub(super) struct Keys {
    /// The hotkey, with its modifiers.
    hotkey: Option<(Keycode, ModMask)>,
    label: String,
    escape: Vec<Keycode>,
    enter: Vec<Keycode>,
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
            enter: [codes(XK_RETURN), codes(XK_KP_ENTER)].concat(),
        })
    }
}

/// Grabs the hotkey on the root window, with and without Caps Lock and Num Lock.
pub(super) fn grab_hotkey(
    connection: &RustConnection,
    root: Window,
    keys: &Keys,
) -> Result<(), String> {
    let Some((code, mods)) = keys.hotkey else {
        return Err(format!("no key on this keyboard makes {}", keys.label));
    };
    let locks = [
        ModMask::from(0u16),
        ModMask::LOCK,
        ModMask::M2,
        ModMask::LOCK | ModMask::M2,
    ];
    let grab = |lock: ModMask| {
        let (pointer, keyboard) = (GrabMode::ASYNC, GrabMode::ASYNC);
        let grabbed = connection.grab_key(false, root, mods | lock, code, pointer, keyboard);
        match grabbed.map_err(said)?.check() {
            Ok(()) => Ok(()),
            Err(ReplyError::X11Error(error)) if error.error_kind == ErrorKind::Access => {
                Err(format!("another program holds {}", keys.label))
            }
            Err(error) => Err(said(error)),
        }
    };
    let grabbed = locks.into_iter().try_for_each(grab);
    if grabbed.is_err() {
        // Half a hotkey would swallow the keys without opening anything.
        for lock in locks {
            let _ = connection.ungrab_key(code, root, mods | lock);
        }
    }
    grabbed
}

/// What a new key press means to the menu. Every new hotkey press is one toggle, as on
/// Windows. Esc and Enter count only while it has the input. Auto-repeat is filtered out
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
    if keys.escape.contains(&event.detail) {
        return Some(MenuInput::Dismiss);
    }
    keys.enter
        .contains(&event.detail)
        .then_some(MenuInput::Activate)
}

/// What a key press means to the menu, or nothing if it is auto-repeat. Every press goes
/// through `repeats`, even ones the menu ignores, so pairs stay in step.
pub(super) fn pressed(
    keys: &Keys,
    repeats: &mut Repeats,
    event: &KeyPressEvent,
    interactive: bool,
) -> Option<MenuInput> {
    repeats
        .press(event.detail, event.time)
        .then(|| classify(keys, event, interactive))
        .flatten()
}

/// The hotkey's keycode if it is down now: one `QueryKeymap`, none without a hotkey.
pub(super) fn hotkey_down(
    connection: &RustConnection,
    keys: &Keys,
) -> Result<Option<Keycode>, String> {
    let Some((code, _)) = keys.hotkey else {
        return Ok(None);
    };
    let reply = connection
        .query_keymap()
        .map_err(said)?
        .reply()
        .map_err(said)?;
    Ok(is_down(&reply.keys, code).then_some(code))
}

/// At the end of a pump, while the hotkey is held from closing the menu: lets go of it once
/// it is found up. Fails open: an error lets go too, as the worst is one reopen.
pub(super) fn settle(connection: &RustConnection, keys: &Keys, repeats: &mut Repeats) {
    if repeats.held().is_none() {
        return;
    }
    match hotkey_down(connection, keys) {
        Ok(Some(_)) => {}
        Ok(None) => repeats.let_go(),
        Err(error) => {
            log::line(&error);
            repeats.let_go();
        }
    }
}

/// Lets the window take clicks and grabs the keyboard for it.
pub(super) fn capture(connection: &RustConnection, window: Window) -> Result<(), String> {
    // No mask gives the input region the whole window.
    let whole = shape::SO::SET;
    connection
        .shape_mask(whole, shape::SK::INPUT, window, 0, 0, x11rb::NONE)
        .map_err(said)?
        .check()
        .map_err(said)?;
    let (pointer, keyboard) = (GrabMode::ASYNC, GrabMode::ASYNC);
    let grab = connection.grab_keyboard(false, window, CURRENT_TIME, pointer, keyboard);
    let status = grab
        .map_err(said)
        .and_then(|grab| grab.reply().map_err(said));
    match status {
        Ok(reply) if reply.status == GrabStatus::SUCCESS => Ok(()),
        _ => {
            release(connection, window)?;
            Err("the keyboard is held by another program".into())
        }
    }
}

/// Notes whether the hotkey is still down, so its next press is taken as a repeat, then
/// [`release`]s.
pub(super) fn give_back(
    connection: &RustConnection,
    window: Window,
    keys: &Keys,
    repeats: &mut Repeats,
) -> Result<(), String> {
    repeats.hold(hotkey_down(connection, keys).unwrap_or(None));
    release(connection, window)
}

/// Gives the keyboard back and empties the window's input region again, checked: a window
/// that takes clicks must not stay so.
pub(super) fn release(connection: &RustConnection, window: Window) -> Result<(), String> {
    connection.ungrab_keyboard(CURRENT_TIME).map_err(said)?;
    connection
        .shape_rectangles(
            shape::SO::SET,
            shape::SK::INPUT,
            ClipOrdering::UNSORTED,
            window,
            0,
            0,
            &[],
        )
        .map_err(said)?
        .check()
        .map_err(said)?;
    connection.flush().map_err(said)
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

    #[test]
    fn the_default_is_control_and_shift() {
        let mods = mask(default_hotkey().modifiers);
        assert_eq!(
            u16::from(mods),
            u16::from(ModMask::CONTROL | ModMask::SHIFT)
        );
    }
}
