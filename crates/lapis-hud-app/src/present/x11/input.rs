//! The quick menu's keys: a passive grab of the hotkey on the root window, and an active
//! keyboard grab only while the menu is open.
//!
//! Which key means what is in `keys.rs`. Key auto-repeat is filtered before `classify`, by pairing each press with the release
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

use super::keys::classify;
pub(super) use super::keys::Keys;
use super::said;
use crate::log;
use crate::menu::MenuInput;
use crate::present::repeat::{is_down, Repeats};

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
