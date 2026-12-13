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
pub fn run<P: Presenter + ?Sized>(app: &mut App, presenter: &mut P, inbox: &Receiver<Msg>) -> Exit {
    let epoch = Instant::now();
    let mut shown: Option<Frame> = None;
    let mut failure = String::new();
    let mut open = true;
    loop {
        for event in presenter.pump() {
            let msg = match event {
                PlatformEvent::Lost => return Exit::DisplayLost,
                PlatformEvent::SessionEnd => Msg::SessionEnd,
            };
            if let Flow::Exit(exit) = app.handle(msg, epoch.elapsed()) {
                presenter.hide();
                return exit;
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
