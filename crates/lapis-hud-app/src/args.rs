//! The command line. A companion is run without any.

use std::ffi::OsString;
use std::path::PathBuf;

use crate::hotkey::{self, Setting};
use crate::surface::{FLAG_DEMO, FLAG_HEADLESS, FLAG_MENU_HOTKEY, FLAG_SNAPSHOT, FLAG_VERSION};

pub const USAGE: &str =
    "usage: lapis-hud [--demo | --snapshot <file.png> | --version] [--headless] \
     [--menu-hotkey <keys|off>]";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Show what the engine says.
    Companion,
    /// Show made-up unlocks, then exit.
    Demo,
    /// Draw the made-up unlocks into a PNG.
    Snapshot(PathBuf),
    Version,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    pub command: Command,
    /// Open no window.
    pub headless: bool,
    /// The quick-menu hotkey given for this run.
    pub menu_hotkey: Option<Setting>,
}

pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Args, &'static str> {
    let mut args = args.into_iter();
    let mut command = None;
    let mut headless = false;
    let mut menu_hotkey = None;
    while let Some(arg) = args.next() {
        let next = match arg.to_str() {
            Some(FLAG_HEADLESS) => {
                headless = true;
                continue;
            }
            Some(FLAG_MENU_HOTKEY) => {
                let value = args.next().ok_or(USAGE)?;
                let setting = value.to_str().and_then(hotkey::parse).ok_or(USAGE)?;
                if menu_hotkey.replace(setting).is_some() {
                    return Err(USAGE);
                }
                continue;
            }
            Some(FLAG_DEMO) => Command::Demo,
            Some(FLAG_SNAPSHOT) => Command::Snapshot(args.next().ok_or(USAGE)?.into()),
            Some(FLAG_VERSION) => Command::Version,
            _ => return Err(USAGE),
        };
        if command.replace(next).is_some() {
            return Err(USAGE);
        }
    }
    Ok(Args {
        command: command.unwrap_or(Command::Companion),
        headless,
        menu_hotkey,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Result<Args, &'static str> {
        parse(args.iter().map(OsString::from))
    }

    #[test]
    fn no_arguments_means_companion() {
        let args = parsed(&[]).unwrap();
        assert_eq!((args.command, args.headless), (Command::Companion, false));
    }

    #[test]
    fn the_modes_are_read() {
        let args = parsed(&["--headless", "--demo"]).unwrap();
        assert_eq!((args.command, args.headless), (Command::Demo, true));
        let snapshot = Command::Snapshot("a.png".into());
        assert_eq!(parsed(&["--snapshot", "a.png"]).unwrap().command, snapshot);
        assert_eq!(parsed(&["--version"]).unwrap().command, Command::Version);
    }

    #[test]
    fn the_menu_hotkey_is_read() {
        let args = parsed(&["--menu-hotkey", "ctrl+alt+m", "--demo", "--headless"]).unwrap();
        assert_eq!((args.command, args.headless), (Command::Demo, true));
        assert_eq!(args.menu_hotkey, hotkey::parse("Ctrl+Alt+M"));
        let off = parsed(&["--headless", "--menu-hotkey", "off"]).unwrap();
        assert_eq!(off.menu_hotkey, Some(Setting::Off));
        assert_eq!(parsed(&[]).unwrap().menu_hotkey, None);
    }

    #[test]
    fn a_bad_menu_hotkey_is_refused() {
        let cases = [
            &["--menu-hotkey"][..],
            &["--menu-hotkey", "L"],
            &["--menu-hotkey", "off", "--menu-hotkey", "off"],
        ];
        for args in cases {
            assert_eq!(parsed(args), Err(USAGE), "{args:?}");
        }
    }

    #[test]
    fn usage_names_every_flag_and_only_those() {
        use crate::surface::CLI_FLAGS;
        for flag in CLI_FLAGS {
            assert!(USAGE.contains(flag), "{flag} is not in the usage");
        }
        let tokens = USAGE.split(|c: char| c.is_whitespace() || "[|]".contains(c));
        for token in tokens.filter(|token| token.starts_with("--")) {
            assert!(CLI_FLAGS.contains(&token), "{token} is not a flag");
        }
    }

    #[test]
    fn anything_else_is_refused() {
        for args in [&["--snapshot"][..], &["--demo", "--version"], &["x"]] {
            assert_eq!(parsed(args), Err(USAGE), "{args:?}");
        }
    }
}
