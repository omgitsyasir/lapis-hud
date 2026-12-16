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

/// Failed draws of the quick menu in a row before it is closed.
const MENU_DRAW_TRIES: u32 = 3;

/// Runs until the HUD should end. When every sender is gone it shows what is left and
/// returns [`Exit::Finished`]. After the client stopped with sync toasts left to show, the
/// app ends by itself ([`App::poll`]), at the latest at its deadline, without another
/// message.
///
/// The window takes input only once the quick menu is on screen, and gives it back before
/// anything else is drawn after the menu closes. Every end hides the window, which also
/// gives input back. A quick menu that can't be drawn `MENU_DRAW_TRIES` times in a row is
/// closed, so that it gives input back and toasts come back.
pub fn run<P: Presenter + ?Sized>(app: &mut App, presenter: &mut P, inbox: &Receiver<Msg>) -> Exit {
    let epoch = Instant::now();
    let mut shown: Option<Frame> = None;
    let mut failure = String::new();
    let mut open = true;
    let mut interactive = false;
    let mut menu_failures: u32 = 0;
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
        if let Flow::Exit(exit) = app.poll(epoch.elapsed()) {
            presenter.hide();
            return exit;
        }
        if !app.menu_open() {
            menu_failures = 0;
            if interactive {
                interactive = false;
                release(presenter);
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
                Ok(()) => {
                    menu_failures = 0;
                    shown = Some(frame);
                }
                Err(error) => {
                    if frame.has_menu() {
                        menu_failures += 1;
                    }
                    if menu_failures >= MENU_DRAW_TRIES {
                        menu_failures = 0;
                        log::line(&format!("can't draw the quick menu, closing it: {error}"));
                        app.close_menu();
                        if std::mem::take(&mut interactive) {
                            release(presenter);
                        }
                    } else if error != failure {
                        // Said once, not once a frame.
                        log::line(&format!("can't draw: {error}"));
                    }
                    failure = error;
                }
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

/// Gives input back after the quick menu has closed.
fn release<P: Presenter + ?Sized>(presenter: &mut P) {
    if let Err(error) = presenter.set_interactive(false) {
        log::line(&format!("can't close the quick menu cleanly: {error}"));
    }
}

#[cfg(test)]
#[path = "driver_tests.rs"]
mod tests;
