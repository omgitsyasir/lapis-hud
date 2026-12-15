//! Wiring only.

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc::channel;

use lapis_hud_app::app::{App, Exit};
use lapis_hud_app::args::{self, Command};
use lapis_hud_app::hotkey::{self, Setting};
use lapis_hud_app::menu::MenuController;
use lapis_hud_app::present::{self, null::NullPresenter, Presenter};
use lapis_hud_app::{demo, driver, link, log, surface};
use lapis_hud_ipc::{HudOptions, IpcConfig, NoQueries, QuickMenuSource, StopReason};

fn main() -> ExitCode {
    log::install_panic_hook();
    let args = match args::parse(std::env::args_os().skip(1)) {
        Ok(args) => args,
        Err(usage) => {
            log::line(usage);
            return ExitCode::from(2);
        }
    };
    let folder = std::env::var_os(surface::DATA_DIR_VARIABLE).filter(|folder| !folder.is_empty());
    log::init(folder.map(PathBuf::from).as_deref());
    let env = std::env::var_os(surface::MENU_HOTKEY_VARIABLE);
    let (menu, note) = hotkey::resolve(
        args.menu_hotkey,
        env.as_deref().map(|v| v.to_str().unwrap_or("")),
    );
    if let Some(note) = note {
        log::line(&note);
    }
    let run = match args.command {
        Command::Version => {
            let version = env!("CARGO_PKG_VERSION");
            writeln!(std::io::stdout(), "lapis-hud {version}").map_err(|error| error.to_string())
        }
        Command::Snapshot(file) => demo::snapshot(&file),
        Command::Demo => show_demo(args.headless, menu),
        Command::Companion => accompany(args.headless, menu),
    };
    match run {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log::line(&error);
            ExitCode::FAILURE
        }
    }
}

fn presenter(headless: bool, menu: Setting) -> Result<Box<dyn Presenter>, String> {
    let hotkey = match menu {
        Setting::On(hotkey) => Some(hotkey),
        Setting::Off => None,
    };
    match headless {
        true => Ok(Box::new(NullPresenter::default())),
        false => present::platform(hotkey),
    }
}

fn app(menu: Setting, source: Box<dyn QuickMenuSource>) -> App {
    App::with_menu(HudOptions::default(), MenuController::new(menu, source))
}

fn accompany(headless: bool, menu: Setting) -> Result<(), String> {
    // The errors name a variable but never show its value.
    let Some(config) = IpcConfig::from_env().map_err(|error| error.to_string())? else {
        log::line("running without Lapis");
        return Ok(());
    };
    let mut presenter = presenter(headless, menu)?;
    let (sender, inbox) = channel();
    let queries = link::spawn(config, sender).map_err(|error| format!("can't start: {error}"))?;
    let mut app = app(menu, Box::new(queries));
    finish(driver::run(&mut app, presenter.as_mut(), &inbox))
}

fn show_demo(headless: bool, menu: Setting) -> Result<(), String> {
    let mut presenter = presenter(headless, menu)?;
    let icon = demo::Icon::create().map_err(|error| format!("can't write the icon: {error}"))?;
    let (sender, inbox) = channel();
    demo::play(sender, icon.path()).map_err(|error| format!("can't start: {error}"))?;
    // Without an engine the menu's engine-fed values say they are unavailable.
    let mut app = app(menu, Box::new(NoQueries));
    finish(driver::run(&mut app, presenter.as_mut(), &inbox))
}

/// A run that is over, a signal and an ending session are all ordinary ends.
fn finish(exit: Exit) -> Result<(), String> {
    match exit {
        Exit::DisplayLost => Err("the display is gone".into()),
        Exit::Stopped(StopReason::UnsupportedProtocol) => {
            Err("the engine speaks another protocol version".into())
        }
        exit => {
            log::line(&format!("exiting: {exit:?}"));
            Ok(())
        }
    }
}
