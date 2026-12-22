//! The window procedure, the quick menu's hotkey, and taking the input while the menu is
//! open.
//!
//! The HUD window is never activated: opening the menu must not take the foreground from the
//! game (a fullscreen game minimizes when it loses focus). While the menu is open it removes
//! `WS_EX_TRANSPARENT` so it receives and swallows clicks, answers `MA_NOACTIVATE` so clicks
//! still do not activate it, and registers Esc, Enter, Space, Up and Down as temporary
//! hotkeys (`RegisterHotKey` with `MOD_NOREPEAT`), so those keys come to the menu and never
//! reach the game. The hotkey toggles the menu; switching away (the foreground window changes)
//! dismisses it. Flags: more of one key before a pump mean the same as one.

use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT, VK_DOWN, VK_ESCAPE, VK_RETURN, VK_SPACE, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, GetForegroundWindow, GetWindowLongW, LoadCursorW, SetCursor, SetWindowLongW,
    SetWindowPos, GWL_EXSTYLE, HTCLIENT, HTTRANSPARENT, HWND_TOPMOST, IDC_ARROW, MA_NOACTIVATE,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WM_CLOSE,
    WM_ENDSESSION, WM_HOTKEY, WM_MOUSEACTIVATE, WM_NCHITTEST, WM_QUERYENDSESSION, WM_SETCURSOR,
};

use super::{failure, Window, WS_EX_TRANSPARENT};

/// The id of the one hotkey, in `WM_HOTKEY`'s `wparam`.
pub(in crate::present::windows) const HOTKEY_ID: i32 = 1;

/// What the window procedure saw, for the next pump. The session's end stays set.
static PENDING: AtomicU8 = AtomicU8::new(0);
const SESSION_END: u8 = 1;
const DISMISS: u8 = 2;
const ACTIVATE: u8 = 4;
const PREVIOUS: u8 = 8;
const NEXT: u8 = 16;
/// Kept by [`pending`] until the one who handles it.
const KEPT: u8 = SESSION_END;
/// Hotkey presses since the last pump, one toggle each.
static TOGGLES: AtomicU32 = AtomicU32::new(0);
/// Set only while the quick menu has the input.
static INTERACTIVE: AtomicBool = AtomicBool::new(false);

/// The keys the menu takes as temporary hotkeys while it is open: `(id, virtual key, flag)`.
const MENU_KEYS: [(i32, u16, u8); 5] = [
    (2, VK_ESCAPE, DISMISS),
    (3, VK_RETURN, ACTIVATE),
    (4, VK_SPACE, ACTIVATE),
    (5, VK_UP, PREVIOUS),
    (6, VK_DOWN, NEXT),
];

/// What the window was told since the last pump.
#[derive(Debug, Clone, Copy, Default)]
pub(in crate::present::windows) struct Pumped {
    pub(in crate::present::windows) session_ending: bool,
    /// Hotkey presses, one toggle each.
    pub(in crate::present::windows) toggles: u32,
    pub(in crate::present::windows) dismiss: bool,
    pub(in crate::present::windows) activate: bool,
    /// Up.
    pub(in crate::present::windows) previous: bool,
    /// Down.
    pub(in crate::present::windows) next: bool,
}

/// Takes what the procedure saw since the last call. The session's end stays set. While the
/// menu is open, a change of the foreground window (the user switched away) dismisses it.
pub(super) fn pending(previous: HWND) -> Pumped {
    let bits = PENDING.fetch_and(KEPT, Ordering::SeqCst);
    let mut pumped = Pumped {
        session_ending: bits & SESSION_END != 0,
        toggles: TOGGLES.swap(0, Ordering::SeqCst),
        dismiss: bits & DISMISS != 0,
        activate: bits & ACTIVATE != 0,
        previous: bits & PREVIOUS != 0,
        next: bits & NEXT != 0,
    };
    let interactive = INTERACTIVE.load(Ordering::SeqCst);
    // The full-screen menu is interactive: keep the plain arrow, even if the game left a busy
    // cursor behind and the non-active window never gets the cursor messages to change it.
    if interactive {
        // SAFETY: both calls take no borrowed state; they set a shared system cursor.
        unsafe {
            SetCursor(LoadCursorW(null_mut(), IDC_ARROW));
        }
    }
    // SAFETY: takes no arguments; compares window handles only.
    let switched =
        !previous.is_null() && interactive && unsafe { GetForegroundWindow() } != previous;
    pumped.dismiss |= switched;
    pumped
}

/// The flag a menu key sets, if it is one.
fn menu_hotkey(id: WPARAM) -> Option<u8> {
    let id = i32::try_from(id).ok()?;
    MENU_KEYS
        .iter()
        .find(|(key_id, ..)| *key_id == id)
        .map(|(_, _, bit)| *bit)
}

fn note(bit: u8) {
    PENDING.fetch_or(bit, Ordering::SeqCst);
}

/// Counts a hotkey press. Wraps rather than panics, which no one can press that often.
fn note_hotkey() {
    TOGGLES.fetch_add(1, Ordering::SeqCst);
}

pub(super) unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let interactive = INTERACTIVE.load(Ordering::SeqCst);
    match message {
        // Never activate on a click: the game keeps the foreground and never minimizes.
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        // Over the interactive menu always show the plain arrow, even when the game had set a
        // busy cursor before the menu opened. The window is not active, so set it explicitly.
        WM_SETCURSOR if interactive && (lparam & 0xFFFF) as u32 == HTCLIENT => {
            // SAFETY: both calls take no borrowed state and return or set a shared system cursor.
            unsafe {
                SetCursor(LoadCursorW(null_mut(), IDC_ARROW));
            }
            1
        }
        WM_NCHITTEST if interactive => HTCLIENT as LRESULT,
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_HOTKEY if wparam == HOTKEY_ID as WPARAM => {
            note_hotkey();
            0
        }
        WM_HOTKEY => {
            if interactive {
                if let Some(bit) = menu_hotkey(wparam) {
                    note(bit);
                }
            }
            0
        }
        // The HUD window is never closed by a window message: the run or a signal ends it.
        WM_CLOSE => 0,
        WM_QUERYENDSESSION => 1,
        WM_ENDSESSION => {
            if wparam != 0 {
                note(SESSION_END);
            }
            0
        }
        _ => {
            // SAFETY: these are the arguments Windows gave this procedure.
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
    }
}

/// The style that makes the window click-through. It also carries `WS_EX_NOACTIVATE` all the
/// time, so it is never activated.
const PASSIVE: u32 = WS_EX_TRANSPARENT;

impl Window {
    /// Registers the quick-menu hotkey for this window: `modifiers` are `MOD_*` flags and
    /// `key` a virtual-key code.
    pub(in crate::present::windows) fn register_hotkey(
        &mut self,
        modifiers: u32,
        key: u32,
    ) -> Result<(), String> {
        // SAFETY: the handle is this window's, alive until drop, and the hotkey is
        // registered on this thread, the window's own.
        let registered =
            unsafe { RegisterHotKey(self.handle, HOTKEY_ID, modifiers | MOD_NOREPEAT, key) };
        if registered == 0 {
            return Err(failure("can't register the quick-menu hotkey"));
        }
        self.hotkey = true;
        Ok(())
    }

    pub(super) fn unregister_hotkey(&mut self) {
        if !std::mem::take(&mut self.hotkey) {
            return;
        }
        // SAFETY: the hotkey was registered for this window on this thread.
        unsafe {
            UnregisterHotKey(self.handle, HOTKEY_ID);
        }
    }

    /// Registers the menu keys for this window while the quick menu is open, so they come to
    /// the menu and not to the game, without the window ever taking the focus.
    fn register_menu_keys(&mut self) -> Result<(), String> {
        for (index, (id, key, _)) in MENU_KEYS.iter().enumerate() {
            // SAFETY: the handle is this window's, alive until drop, and the hotkeys are
            // registered on this thread, the window's own.
            let registered =
                unsafe { RegisterHotKey(self.handle, *id, MOD_NOREPEAT, u32::from(*key)) };
            if registered == 0 {
                let error = failure("can't capture the quick-menu keys");
                for (done, ..) in &MENU_KEYS[..index] {
                    // SAFETY: these were registered just above for this window.
                    unsafe {
                        UnregisterHotKey(self.handle, *done);
                    }
                }
                return Err(error);
            }
        }
        Ok(())
    }

    fn unregister_menu_keys(&mut self) {
        for (id, ..) in MENU_KEYS {
            // SAFETY: the keys are unregistered for this window on this thread; one that was
            // not registered fails harmlessly.
            unsafe {
                UnregisterHotKey(self.handle, id);
            }
        }
    }

    /// Makes the window take clicks and the menu keys without activating it or moving the
    /// focus: the game stays in front and keeps running.
    pub(in crate::present::windows) fn capture(&mut self) -> Result<(), String> {
        // SAFETY: takes no arguments. Only kept to notice when the user switches away.
        self.previous = unsafe { GetForegroundWindow() };
        INTERACTIVE.store(true, Ordering::SeqCst);
        self.set_styles(false);
        if let Err(error) = self.register_menu_keys() {
            self.release();
            return Err(error);
        }
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        // SAFETY: the handle is this window's, alive until drop.
        unsafe {
            SetWindowPos(self.handle, HWND_TOPMOST, 0, 0, 0, 0, flags);
        }
        Ok(())
    }

    /// Makes the window click-through and stops taking the menu keys again. The foreground
    /// window was never changed. Does nothing twice.
    pub(in crate::present::windows) fn release(&mut self) {
        let was = INTERACTIVE.swap(false, Ordering::SeqCst);
        self.previous = null_mut();
        if !was {
            return;
        }
        self.unregister_menu_keys();
        self.set_styles(true);
    }

    /// Adds (`passive`) or removes the click-through style; `WS_EX_NOACTIVATE` stays on.
    fn set_styles(&mut self, passive: bool) {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED | SWP_NOACTIVATE;
        // SAFETY: the handle is this window's, alive until drop. GWL_EXSTYLE is 32 bits
        // wide on every Windows, so the 32-bit calls read and write all of it.
        unsafe {
            let styles = GetWindowLongW(self.handle, GWL_EXSTYLE) as u32;
            let styles = if passive {
                styles | PASSIVE
            } else {
                styles & !PASSIVE
            };
            SetWindowLongW(self.handle, GWL_EXSTYLE, styles as i32);
            let after: HWND = null_mut();
            SetWindowPos(self.handle, after, 0, 0, 0, 0, flags);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One test, as the counts are shared by the whole process.
    #[test]
    fn every_hotkey_press_is_a_toggle_and_the_session_end_stays() {
        note_hotkey();
        note_hotkey();
        note(SESSION_END);
        let first = pending(null_mut());
        assert_eq!(first.toggles, 2);
        assert!(first.session_ending);
        let second = pending(null_mut());
        assert_eq!(second.toggles, 0);
        assert!(second.session_ending);
        assert!(!second.dismiss && !second.activate);
        assert!(!second.previous && !second.next);
        note(DISMISS);
        note(ACTIVATE);
        let third = pending(null_mut());
        assert!(third.dismiss && third.activate);
        // The foreground is only watched while the menu is open.
        assert!(!pending(std::ptr::dangling_mut()).dismiss);
    }

    #[test]
    fn the_menu_keys_are_told_apart() {
        let key = |id: i32| menu_hotkey(WPARAM::try_from(id).unwrap());
        assert_eq!(key(MENU_KEYS[0].0), Some(DISMISS));
        assert_eq!(key(MENU_KEYS[1].0), Some(ACTIVATE));
        assert_eq!(key(MENU_KEYS[2].0), Some(ACTIVATE));
        assert_eq!(key(MENU_KEYS[3].0), Some(PREVIOUS));
        assert_eq!(key(MENU_KEYS[4].0), Some(NEXT));
        assert_eq!(key(HOTKEY_ID), None);
        assert_eq!(key(99), None);
    }
}
