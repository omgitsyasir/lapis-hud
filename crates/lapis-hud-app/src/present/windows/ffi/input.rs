//! The window procedure, the quick menu's hotkey, and taking the input while the menu is
//! open.
//!
//! Windows lets a program bring its window to the front only in a few cases. One is that it
//! received the last input event, which a hotkey registered with `RegisterHotKey` is: the
//! menu opens in answer to it. When the menu closes, the front is given back to the window
//! that had it only while ours is still the foreground one: if the user has switched
//! elsewhere, the front stays where they put it.
//!
//! Every `WM_HOTKEY` is counted, so two presses between pumps are two toggles; the hotkey is
//! registered with `MOD_NOREPEAT`, so holding it is one press. Esc, Enter, Space, Up and
//! Down count only while the menu has the input and only on a new press (`lParam` bit 30
//! clear): key auto-repeat is ignored, so a key already held when the menu opens does nothing
//! until it is pressed again. They and switching away are flags: more of one before a pump
//! mean the same as one.

use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT, VK_DOWN, VK_ESCAPE, VK_RETURN, VK_SPACE, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, GetForegroundWindow, GetWindowLongW, IsWindow, PostMessageW,
    SetForegroundWindow, SetWindowLongW, SetWindowPos, GWL_EXSTYLE, HTCLIENT, HTTRANSPARENT,
    MA_ACTIVATE, MA_NOACTIVATE, SC_CLOSE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, WA_INACTIVE, WM_ACTIVATE, WM_CLOSE, WM_ENDSESSION, WM_HOTKEY, WM_KEYDOWN,
    WM_MOUSEACTIVATE, WM_NCHITTEST, WM_QUERYENDSESSION, WM_SYSCOMMAND,
};

use super::{failure, Window, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT};
use crate::present::windows::keys::repeated;

/// The id of the one hotkey, in `WM_HOTKEY`'s `wparam`.
pub(in crate::present::windows) const HOTKEY_ID: i32 = 1;

/// What the window procedure saw, for the next pump. The session's end stays set.
static PENDING: AtomicU8 = AtomicU8::new(0);
const SESSION_END: u8 = 1;
/// Set with [`DISMISS`] when Alt+F4 (or any close) reaches the HUD while its quick menu is
/// open: the close belongs to the game under it and is sent there when the menu lets go.
const FORWARD_CLOSE: u8 = 2;
const DISMISS: u8 = 4;
const ACTIVATE: u8 = 8;
const PREVIOUS: u8 = 16;
const NEXT: u8 = 32;
/// Kept by [`pending`] for the one who handles them (`Window::release` for the close).
const KEPT: u8 = SESSION_END | FORWARD_CLOSE;
/// Hotkey presses since the last pump, one toggle each.
static TOGGLES: AtomicU32 = AtomicU32::new(0);
/// Set only while the quick menu has the input.
static INTERACTIVE: AtomicBool = AtomicBool::new(false);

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

/// Takes what the procedure saw since the last call. The session's end stays set.
pub(super) fn pending() -> Pumped {
    let bits = PENDING.fetch_and(KEPT, Ordering::SeqCst);
    Pumped {
        session_ending: bits & SESSION_END != 0,
        toggles: TOGGLES.swap(0, Ordering::SeqCst),
        dismiss: bits & DISMISS != 0,
        activate: bits & ACTIVATE != 0,
        previous: bits & PREVIOUS != 0,
        next: bits & NEXT != 0,
    }
}

/// The flag a menu key sets, if it is one.
fn menu_key(wparam: WPARAM) -> Option<u8> {
    let key = u16::try_from(wparam).ok()?;
    match key {
        VK_ESCAPE => Some(DISMISS),
        VK_RETURN | VK_SPACE => Some(ACTIVATE),
        VK_UP => Some(PREVIOUS),
        VK_DOWN => Some(NEXT),
        _ => None,
    }
}

fn note(bit: u8) {
    PENDING.fetch_or(bit, Ordering::SeqCst);
}

/// Whether the close command was sent (Alt+F4 is `SC_CLOSE`, with the low four bits free).
fn is_close(wparam: WPARAM) -> bool {
    (wparam & 0xFFF0) == SC_CLOSE as WPARAM
}

/// Takes the pending forward-the-close request, if any.
fn take_forward_close() -> bool {
    PENDING.fetch_and(!FORWARD_CLOSE, Ordering::SeqCst) & FORWARD_CLOSE != 0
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
        WM_MOUSEACTIVATE if interactive => MA_ACTIVATE as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_NCHITTEST if interactive => HTCLIENT as LRESULT,
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_HOTKEY if wparam == HOTKEY_ID as WPARAM => {
            note_hotkey();
            0
        }
        WM_KEYDOWN if interactive && !repeated(lparam) && menu_key(wparam).is_some() => {
            if let Some(bit) = menu_key(wparam) {
                note(bit);
            }
            0
        }
        // Alt+F4 while the menu holds the input: the HUD window must never be destroyed or
        // swallow the close. The menu dismisses and the game gets the same close command
        // when the input goes back to it (`Window::release`).
        WM_SYSCOMMAND if is_close(wparam) => {
            if interactive {
                note(DISMISS);
                note(FORWARD_CLOSE);
            }
            0
        }
        WM_CLOSE => {
            if interactive {
                note(DISMISS);
                note(FORWARD_CLOSE);
            }
            0
        }
        WM_QUERYENDSESSION => 1,
        WM_ENDSESSION => {
            if wparam != 0 {
                note(SESSION_END);
            }
            0
        }
        _ => {
            // The user switched to another window while the menu was open.
            if message == WM_ACTIVATE && interactive && (wparam & 0xffff) as u32 == WA_INACTIVE {
                note(DISMISS);
            }
            // SAFETY: these are the arguments Windows gave this procedure.
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
    }
}

/// The styles that make the window click-through and never active.
const PASSIVE: u32 = WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;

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

    /// Makes the window take clicks and keys, and brings it to the front.
    pub(in crate::present::windows) fn capture(&mut self) -> Result<(), String> {
        // SAFETY: takes no arguments. The window it names is only kept, to be checked
        // with IsWindow before it is used.
        self.previous = unsafe { GetForegroundWindow() };
        INTERACTIVE.store(true, Ordering::SeqCst);
        self.set_styles(false);
        // SAFETY: the handle is this window's, alive until drop. The call may be refused,
        // which is handled below.
        let brought = unsafe { SetForegroundWindow(self.handle) };
        if brought == 0 {
            self.release();
            return Err("Windows refused to bring the quick menu forward".into());
        }
        Ok(())
    }

    /// Makes the window click-through and non-activating again and, if it is still in
    /// front, gives the front back to the window that had it. An Alt+F4 the menu took is
    /// handed to that window as the same close command. Does nothing twice.
    pub(in crate::present::windows) fn release(&mut self) {
        let was = INTERACTIVE.swap(false, Ordering::SeqCst);
        let previous = std::mem::replace(&mut self.previous, null_mut());
        let forward = take_forward_close();
        if !was {
            return;
        }
        self.set_styles(true);
        // SAFETY: `previous` may have been closed meanwhile, so it is checked with
        // IsWindow first, and the calls fail harmlessly if it is refused or the window goes
        // in between. Nothing is given back if the user has moved on to another window.
        unsafe {
            let alive = !previous.is_null() && IsWindow(previous) != 0;
            if alive && forward {
                PostMessageW(previous, WM_SYSCOMMAND, SC_CLOSE as WPARAM, 0);
            }
            if alive && (forward || GetForegroundWindow() == self.handle) {
                SetForegroundWindow(previous);
            }
        }
    }

    /// Adds (`passive`) or removes the click-through, non-activating styles.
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
        let first = pending();
        assert_eq!(first.toggles, 2);
        assert!(first.session_ending);
        let second = pending();
        assert_eq!(second.toggles, 0);
        assert!(second.session_ending);
        assert!(!second.dismiss && !second.activate);
        assert!(!second.previous && !second.next);
        // A close the quick menu took stays pending until the input goes back.
        note(FORWARD_CLOSE);
        note(DISMISS);
        let third = pending();
        assert!(third.dismiss && !third.activate);
        assert!(take_forward_close());
        assert!(!take_forward_close());
    }

    #[test]
    fn the_menu_keys_are_told_apart() {
        let key = |vk: u16| menu_key(WPARAM::from(vk));
        assert_eq!(key(VK_ESCAPE), Some(DISMISS));
        assert_eq!(
            (key(VK_RETURN), key(VK_SPACE)),
            (Some(ACTIVATE), Some(ACTIVATE))
        );
        assert_eq!((key(VK_UP), key(VK_DOWN)), (Some(PREVIOUS), Some(NEXT)));
        assert_eq!(key(0x41), None);
    }

    #[test]
    fn the_close_command_is_recognised() {
        let close = SC_CLOSE as WPARAM;
        assert!(is_close(close));
        assert!(is_close(close | 0x0f));
        assert!(!is_close(0xF020));
        assert!(!is_close(0));
    }
}
