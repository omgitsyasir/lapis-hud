//! The quick-menu hotkey: how it is written and which one is used. No system calls here.

use crate::surface::MENU_HOTKEY_VARIABLE;

/// Shift+Tab is Steam's and Shift+F1 a common in-game help key.
pub const DEFAULT: &str = "Ctrl+Shift+L";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub super_key: bool,
}

impl Modifiers {
    fn any(&self) -> bool {
        self.ctrl || self.shift || self.alt || self.super_key
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// `b'A'..=b'Z'`.
    Letter(u8),
    /// `0..=9`.
    Digit(u8),
    /// `1..=24`.
    F(u8),
    Tab,
    Space,
    Backquote,
    Insert,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    Pause,
}

const NAMED: &[(&str, Key)] = &[
    ("Tab", Key::Tab),
    ("Space", Key::Space),
    ("`", Key::Backquote),
    ("Backquote", Key::Backquote),
    ("Insert", Key::Insert),
    ("Delete", Key::Delete),
    ("Home", Key::Home),
    ("End", Key::End),
    ("PageUp", Key::PageUp),
    ("PageDown", Key::PageDown),
    ("Pause", Key::Pause),
];

impl Key {
    fn parse(token: &str) -> Option<Self> {
        let upper = token.to_ascii_uppercase();
        let bytes = upper.as_bytes();
        match bytes {
            [c @ b'A'..=b'Z'] => return Some(Self::Letter(*c)),
            [c @ b'0'..=b'9'] => return Some(Self::Digit(c - b'0')),
            [b'F', rest @ ..] if !rest.is_empty() && rest.iter().all(u8::is_ascii_digit) => {
                let n: u8 = upper[1..].parse().ok()?;
                return (1..=24).contains(&n).then_some(Self::F(n));
            }
            _ => {}
        }
        let named = NAMED
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(token));
        named.map(|(_, key)| *key)
    }

    fn label(&self) -> String {
        match self {
            Self::Letter(c) => char::from(*c).to_string(),
            Self::Digit(d) => d.to_string(),
            Self::F(n) => format!("F{n}"),
            Self::Backquote => "`".into(),
            key => {
                let named = NAMED.iter().find(|(_, k)| k == key);
                named.map_or_else(String::new, |(name, _)| (*name).into())
            }
        }
    }

    /// Keys that games don't type with, so they may stand alone.
    fn alone_is_fine(&self) -> bool {
        matches!(self, Self::F(_) | Self::Pause)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub modifiers: Modifiers,
    pub key: Key,
}

impl Hotkey {
    /// The canonical spelling, as `Ctrl+Shift+L`.
    pub fn label(&self) -> String {
        let m = self.modifiers;
        let names = [
            (m.ctrl, "Ctrl"),
            (m.shift, "Shift"),
            (m.alt, "Alt"),
            (m.super_key, "Super"),
        ];
        let mut parts: Vec<String> = names
            .iter()
            .filter(|(on, _)| *on)
            .map(|(_, name)| (*name).to_owned())
            .collect();
        parts.push(self.key.label());
        parts.join("+")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Off,
    On(Hotkey),
}

/// Reads `Ctrl+Shift+L`, `off` and the like, in any case. `None` if it isn't a hotkey.
pub fn parse(text: &str) -> Option<Setting> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("off") || text.eq_ignore_ascii_case("none") {
        return Some(Setting::Off);
    }
    let mut tokens: Vec<&str> = text.split('+').map(str::trim).collect();
    let key = Key::parse(tokens.pop()?)?;
    let mut modifiers = Modifiers {
        ctrl: false,
        shift: false,
        alt: false,
        super_key: false,
    };
    for token in tokens {
        let flag = match token.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => &mut modifiers.ctrl,
            "shift" => &mut modifiers.shift,
            "alt" => &mut modifiers.alt,
            "super" | "win" | "meta" => &mut modifiers.super_key,
            _ => return None,
        };
        if std::mem::replace(flag, true) {
            return None;
        }
    }
    if !modifiers.any() && !key.alone_is_fine() {
        return None;
    }
    Some(Setting::On(Hotkey { modifiers, key }))
}

/// Ctrl+Shift+L, as [`DEFAULT`] says.
pub const fn default_hotkey() -> Hotkey {
    Hotkey {
        modifiers: Modifiers {
            ctrl: true,
            shift: true,
            alt: false,
            super_key: false,
        },
        key: Key::Letter(b'L'),
    }
}

/// The flag wins, then the environment variable, then the default. The second value is a
/// line for the log when the variable was set but isn't a hotkey.
pub fn resolve(flag: Option<Setting>, env: Option<&str>) -> (Setting, Option<String>) {
    if let Some(setting) = flag {
        return (setting, None);
    }
    let default = Setting::On(default_hotkey());
    match env.map(parse) {
        Some(Some(setting)) => (setting, None),
        Some(None) => {
            let note = format!("ignoring {MENU_HOTKEY_VARIABLE}: not a hotkey");
            (default, Some(note))
        }
        None => (default, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(text: &str) -> Hotkey {
        match parse(text) {
            Some(Setting::On(hotkey)) => hotkey,
            other => panic!("{text}: {other:?}"),
        }
    }

    #[test]
    fn the_default_parses_to_the_default() {
        assert_eq!(on(DEFAULT), default_hotkey());
        assert_eq!(default_hotkey().label(), DEFAULT);
    }

    #[test]
    fn case_and_spaces_do_not_matter() {
        assert_eq!(on(" ctrl + SHIFT + l "), default_hotkey());
        assert_eq!(on("Control+Shift+L"), default_hotkey());
    }

    #[test]
    fn f_keys_and_pause_may_stand_alone_but_letters_may_not() {
        assert_eq!(on("f9").key, Key::F(9));
        assert_eq!(on("Pause").key, Key::Pause);
        for text in ["L", "Tab", "F0", "F25", ""] {
            assert_eq!(parse(text), None, "{text}");
        }
    }

    #[test]
    fn duplicates_and_unknown_tokens_are_refused() {
        for text in [
            "Ctrl+Ctrl+L",
            "Hyper+L",
            "Ctrl+",
            "Ctrl+L+Shift",
            "Ctrl+Foo",
            "+L",
        ] {
            assert_eq!(parse(text), None, "{text}");
        }
    }

    #[test]
    fn off_turns_the_menu_off() {
        assert_eq!(parse("off"), Some(Setting::Off));
        assert_eq!(parse("None"), Some(Setting::Off));
    }

    #[test]
    fn labels_round_trip() {
        for text in [
            "Ctrl+Alt+M",
            "Shift+Super+F12",
            "Alt+`",
            "Ctrl+PageDown",
            "Win+7",
        ] {
            let hotkey = on(text);
            assert_eq!(on(&hotkey.label()), hotkey, "{text}");
        }
        assert_eq!(on("alt+win+ctrl+7").label(), "Ctrl+Alt+Super+7");
    }

    #[test]
    fn the_flag_wins_then_the_variable_then_the_default() {
        let flag = parse("Ctrl+Alt+M");
        assert_eq!(resolve(flag, Some("off")), (flag.unwrap(), None));
        assert_eq!(resolve(None, Some("off")), (Setting::Off, None));
        let default = Setting::On(default_hotkey());
        assert_eq!(resolve(None, None), (default, None));
        let (setting, note) = resolve(None, Some("nonsense"));
        assert_eq!(setting, default);
        let note = note.unwrap();
        assert!(note.contains(MENU_HOTKEY_VARIABLE), "{note}");
    }
}
