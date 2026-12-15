//! Telling a key's auto-repeat from a new press on X11.
//!
//! With the server's usual auto-repeat, a held key sends a `KeyRelease` and a `KeyPress` of
//! the same key with the same timestamp, over and over. A press paired so with the release
//! before it is a repeat. Pairing keeps no state per key, so it never goes stale.
//!
//! One case it can't see: the hotkey closes the menu and is still held. Its fake release then
//! goes to the game, and the next repeat reaches the passive grab unpaired. So the key still
//! down when the keyboard is given back is held here, and its next press is a repeat, until
//! its release is seen or it is found up.

/// What tells a repeat from a new press. Keycodes and server times as X11 gives them.
#[derive(Debug, Default)]
pub(super) struct Repeats {
    /// The last release seen, which a press of the same key at the same time repeats.
    last_release: Option<(u8, u32)>,
    /// The key held down when the keyboard was given back.
    held: Option<u8>,
}

impl Repeats {
    /// True if this press is a new one, false if it is auto-repeat.
    pub(super) fn press(&mut self, code: u8, time: u32) -> bool {
        let paired = self.last_release.take() == Some((code, time));
        if paired {
            return false;
        }
        if self.held == Some(code) {
            self.held = None;
            return false;
        }
        true
    }

    pub(super) fn release(&mut self, code: u8, time: u32) {
        self.last_release = Some((code, time));
        if self.held == Some(code) {
            self.held = None;
        }
    }

    /// The key still down when the keyboard was given back, if any.
    pub(super) fn hold(&mut self, code: Option<u8>) {
        self.held = code;
    }

    pub(super) fn held(&self) -> Option<u8> {
        self.held
    }

    /// The held key was found up.
    pub(super) fn let_go(&mut self) {
        self.held = None;
    }
}

/// Whether `code` is down in a `QueryKeymap` reply.
pub(super) fn is_down(keymap: &[u8; 32], code: u8) -> bool {
    keymap[usize::from(code / 8)] & (1 << (code % 8)) != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lone_press_is_new() {
        assert!(Repeats::default().press(36, 100));
    }

    #[test]
    fn a_release_and_press_at_once_are_a_repeat_however_long_it_is_held() {
        let mut repeats = Repeats::default();
        assert!(repeats.press(36, 100));
        for time in (600..2000).step_by(33) {
            repeats.release(36, time);
            assert!(!repeats.press(36, time));
        }
    }

    #[test]
    fn a_later_press_is_new() {
        let mut repeats = Repeats::default();
        repeats.release(36, 100);
        assert!(repeats.press(36, 140));
    }

    #[test]
    fn another_key_at_the_same_time_is_new() {
        let mut repeats = Repeats::default();
        repeats.release(36, 100);
        assert!(repeats.press(9, 100));
    }

    #[test]
    fn a_pair_is_used_once() {
        let mut repeats = Repeats::default();
        assert!(repeats.press(36, 100));
        repeats.release(36, 200);
        assert!(!repeats.press(36, 200));
        assert!(repeats.press(36, 200));
    }

    #[test]
    fn a_held_key_swallows_one_press_of_its_own() {
        let mut repeats = Repeats::default();
        repeats.hold(Some(46));
        assert!(repeats.press(9, 100));
        assert_eq!(repeats.held(), Some(46));
        assert!(!repeats.press(46, 110));
        assert_eq!(repeats.held(), None);
        repeats.release(46, 150);
        assert!(!repeats.press(46, 150));
        assert!(repeats.press(46, 400));
    }

    #[test]
    fn a_release_or_letting_go_ends_the_hold() {
        let mut repeats = Repeats::default();
        repeats.hold(Some(46));
        repeats.release(46, 100);
        assert_eq!(repeats.held(), None);
        assert!(repeats.press(46, 300));
        repeats.hold(Some(46));
        repeats.release(9, 400);
        assert_eq!(repeats.held(), Some(46));
        repeats.let_go();
        assert!(repeats.press(46, 500));
    }

    #[test]
    fn keys_are_found_in_the_keymap() {
        let mut keymap = [0u8; 32];
        for code in [0u8, 9, 37, 255] {
            assert!(!is_down(&keymap, code));
            keymap[usize::from(code / 8)] |= 1 << (code % 8);
            assert!(is_down(&keymap, code));
        }
        assert!(!is_down(&keymap, 10));
    }
}
