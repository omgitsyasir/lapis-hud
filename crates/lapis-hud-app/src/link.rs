//! The thread that talks to the engine and listens for signals.

use std::io;
use std::sync::mpsc::{channel, Sender};
use std::thread;

use lapis_hud_ipc::{
    ClientEvent, ClientOptions, IpcConfig, IpcQueries, MenuAnswer, MenuRequestKind, QueryFailure,
};

use crate::app::Msg;
use crate::log;
use crate::signals::Signals;

/// Starts the thread and returns once it listens for signals, with the way to ask the
/// engine for the quick menu. It is never joined: it ends with the process.
pub fn spawn(config: IpcConfig, inbox: Sender<Msg>) -> io::Result<IpcQueries> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let (ready, started) = channel();
    thread::Builder::new()
        .name("lapis-hud-link".into())
        .spawn(move || runtime.block_on(listen(config, inbox, ready)))?;
    let ended = |_| io::Error::other("the link thread ended at once");
    started.recv().map_err(ended)
}

async fn listen(config: IpcConfig, inbox: Sender<Msg>, ready: Sender<IpcQueries>) {
    // Before the engine hears of us, so that an end asked for from then on is a clean one.
    let mut signals = Signals::new()
        .map_err(|error| log::line(&format!("can't listen for signals: {error}")))
        .ok();
    let (client, mut events) = lapis_hud_ipc::spawn(config, ClientOptions::default());
    // The receiver waits in `spawn`.
    let _ = ready.send(client.queries());
    let mut notes = Notes::default();
    let mut open = true;
    loop {
        let asked_to_end = async {
            match signals.as_mut() {
                Some(signals) => signals.recv().await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            event = events.recv(), if open => match event {
                Some(event) => {
                    notes.note(&event);
                    if inbox.send(Msg::Client(event)).is_err() {
                        return;
                    }
                }
                None => open = false,
            },
            () = asked_to_end => {
                // Nobody left to tell means the HUD is ending already.
                let _ = inbox.send(Msg::Signal);
                return;
            }
        }
    }
}

/// What has been logged on this connection.
#[derive(Debug, Default)]
struct Notes {
    told_unsupported: bool,
    told_no_attributes: bool,
}

impl Notes {
    /// Logs what happens to the connection and to the quick menu's queries, but nothing the
    /// player did and no value the engine answered.
    fn note(&mut self, event: &ClientEvent) {
        match event {
            ClientEvent::Connected { platform, .. } => {
                self.told_unsupported = false;
                self.told_no_attributes = false;
                match platform {
                    Some(platform) => log::line(&format!("connected (platform {platform})")),
                    None => log::line("connected"),
                }
            }
            ClientEvent::Disconnected => log::line("disconnected"),
            ClientEvent::Stopped(reason) => log::line(&format!("stopped: {reason:?}")),
            ClientEvent::MenuAnswer(MenuAnswer::Failed { kind, failure }) => match failure {
                QueryFailure::Lost => {}
                QueryFailure::Unsupported if *kind == MenuRequestKind::SetRunAttribute => {
                    if !std::mem::replace(&mut self.told_no_attributes, true) {
                        log::line("the engine does not take run attributes");
                    }
                }
                QueryFailure::Unsupported => {
                    if !std::mem::replace(&mut self.told_unsupported, true) {
                        log::line("the engine predates IPC 1.1: quick-menu queries unavailable");
                    }
                }
                failure => log::line(&format!("query {kind:?} failed: {failure}")),
            },
            // Nothing of a sync notice is logged: the remote is a name the user chose. Nor
            // any attribute value.
            ClientEvent::MenuAnswer(_)
            | ClientEvent::RunAttributesChanged(_)
            | ClientEvent::AchievementUnlocked(_)
            | ClientEvent::SyncStateChanged(_)
            | ClientEvent::ConflictDetected { .. }
            | ClientEvent::ArrivalEnded
            | ClientEvent::Suspended
            | ClientEvent::Resumed => {}
        }
    }
}
