//! The loop on the window's thread: messages in, frames out.

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::thread;
use std::time::Instant;

use crate::app::{App, Exit, Flow, Msg};
use crate::log;
use crate::present::{PlatformEvent, Presenter};
use crate::stage::Frame;

/// Messages taken before drawing again.
const BATCH: usize = 64;

/// Runs until the HUD should end. When every sender is gone it shows what is left and
/// returns [`Exit::Finished`].
///
/// The window takes input only once the quick menu is on screen, and gives it back before
/// anything else is drawn after the menu closes. Every end hides the window, which also
/// gives input back.
pub fn run<P: Presenter + ?Sized>(app: &mut App, presenter: &mut P, inbox: &Receiver<Msg>) -> Exit {
    let epoch = Instant::now();
    let mut shown: Option<Frame> = None;
    let mut failure = String::new();
    let mut open = true;
    let mut interactive = false;
    loop {
        for event in presenter.pump() {
            let msg = match event {
                PlatformEvent::Lost => return Exit::DisplayLost,
                PlatformEvent::SessionEnd => Msg::SessionEnd,
                PlatformEvent::Menu(input) => Msg::Menu(input),
            };
            if let Flow::Exit(exit) = app.handle(msg, epoch.elapsed()) {
                presenter.hide();
                return exit;
            }
        }
        if interactive && !app.menu_open() {
            interactive = false;
            if let Err(error) = presenter.set_interactive(false) {
                log::line(&format!("can't close the quick menu cleanly: {error}"));
            }
        }
        app.set_reduced_motion(presenter.surface_info().reduced_motion);
        let (frame, wait) = app.frame(epoch.elapsed());
        if frame.is_empty() {
            if shown.take().is_some() {
                presenter.hide();
            }
        } else if shown.as_ref() != Some(&frame) {
            match presenter.present(&frame) {
                Ok(()) => shown = Some(frame),
                // Said once, not once a frame.
                Err(error) if error != failure => {
                    log::line(&format!("can't draw: {error}"));
                    failure = error;
                }
                Err(_) => {}
            }
        }
        let menu_shown = shown.as_ref().is_some_and(Frame::has_menu);
        if !interactive && app.menu_open() && menu_shown {
            match presenter.set_interactive(true) {
                Ok(()) => interactive = true,
                Err(error) => {
                    // No scrim may stay over a game that still has the input.
                    log::line(&format!("can't open the quick menu: {error}"));
                    app.close_menu();
                }
            }
        }
        if !open {
            if app.is_idle() {
                return Exit::Finished;
            }
            thread::sleep(wait);
            continue;
        }
        match inbox.recv_timeout(wait) {
            Ok(first) => {
                let waiting = std::iter::from_fn(|| inbox.try_recv().ok());
                for msg in std::iter::once(first).chain(waiting).take(BATCH) {
                    if let Flow::Exit(exit) = app.handle(msg, epoch.elapsed()) {
                        presenter.hide();
                        return exit;
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => open = false,
        }
    }
}

#[cfg(test)]
#[path = "driver_tests.rs"]
mod tests;
