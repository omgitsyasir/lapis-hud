//! Every name the HUD reads from the environment and the command line, and the files it
//! writes.
//!
//! The code uses these constants, and `cargo run -p xtask -- docs-check` compares the tables
//! with `docs/reference/`. Add a new name here, not as a literal.

/// The folder the engine gives the HUD for its own files.
pub const DATA_DIR_VARIABLE: &str = "LAPIS_EXTENSION_DATA_DIR";
/// The quick-menu hotkey, or `off`.
pub const MENU_HOTKEY_VARIABLE: &str = "LAPIS_HUD_MENU_HOTKEY";
/// The log, in the data folder.
pub const LOG_FILE: &str = "hud.log";
/// Show made-up unlocks, then exit.
pub const FLAG_DEMO: &str = "--demo";
/// Draw the made-up unlocks into a PNG.
pub const FLAG_SNAPSHOT: &str = "--snapshot";
/// Print the version.
pub const FLAG_VERSION: &str = "--version";
/// Open no window.
pub const FLAG_HEADLESS: &str = "--headless";
/// The quick-menu hotkey for this run, or `off`.
pub const FLAG_MENU_HOTKEY: &str = "--menu-hotkey";

/// The environment variables this crate reads.
pub const ENV_VARS: &[&str] = &[DATA_DIR_VARIABLE, MENU_HOTKEY_VARIABLE];
/// Every command-line flag.
pub const CLI_FLAGS: &[&str] = &[
    FLAG_DEMO,
    FLAG_SNAPSHOT,
    FLAG_VERSION,
    FLAG_HEADLESS,
    FLAG_MENU_HOTKEY,
];
/// The files the HUD writes.
pub const FILES: &[&str] = &[LOG_FILE];
