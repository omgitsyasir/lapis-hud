//! What the HUD should show, worked out from client events and the time the caller gives.
//!
//! Nothing here reads a clock: every `now` is a time since an epoch of the caller's
//! choosing, so a renderer can use its own frame clock and tests need not sleep.

use std::collections::VecDeque;
use std::time::Duration;

use crate::arrival::ArrivalWatch;
use crate::linger::{linger_deadline, POST_EXIT_LINGER};
use crate::session_log::SessionLog;
use crate::sync::{toasts_saves, SavesSync, SyncDataset, SyncToast};
use crate::toast::{Toast, ToastContent};
use crate::{ClientEvent, StopReason};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Connection {
    Connecting,
    Connected {
        game_id: String,
        platform: Option<String>,
    },
    Disconnected,
    Stopped(StopReason),
}

#[derive(Debug, Clone, Copy)]
pub struct HudOptions {
    /// Toasts on screen at once.
    pub max_visible: usize,
    /// Toasts that may wait for room.
    pub max_pending: usize,
    /// How long a toast stays on screen.
    pub toast_duration: Duration,
    /// How long after the connection closed sync toasts may keep the HUD up once the client
    /// has stopped (see [`HudState::linger_until`]).
    pub post_exit_linger: Duration,
}

impl Default for HudOptions {
    fn default() -> Self {
        Self {
            max_visible: 3,
            max_pending: 32,
            toast_duration: Duration::from_secs(6),
            post_exit_linger: POST_EXIT_LINGER,
        }
    }
}

/// The HUD's state: the connection, the suspend flag and a bounded queue of toasts.
#[derive(Debug)]
pub struct HudState {
    options: HudOptions,
    connection: Connection,
    suspended: bool,
    held: bool,
    session: SessionLog,
    /// The latest saves state of the run, kept through reconnects (stale beats blank) until
    /// a connection of IPC 1.3 or later ends its arrival without telling it: settled.
    saves: Option<SavesSync>,
    arrival: ArrivalWatch,
    /// When the last connection was lost, while no other has been made since.
    closed_at: Option<Duration>,
    visible: VecDeque<Toast>,
    pending: VecDeque<Toast>,
    dropped: u64,
    last_id: u64,
    clock: Duration,
}

impl Default for HudState {
    fn default() -> Self {
        Self::new(HudOptions::default())
    }
}

impl HudState {
    /// A limit of zero counts as one.
    pub fn new(mut options: HudOptions) -> Self {
        options.max_visible = options.max_visible.max(1);
        options.max_pending = options.max_pending.max(1);
        Self {
            options,
            connection: Connection::Connecting,
            suspended: false,
            held: false,
            session: SessionLog::default(),
            saves: None,
            arrival: ArrivalWatch::default(),
            closed_at: None,
            visible: VecDeque::new(),
            pending: VecDeque::new(),
            dropped: 0,
            last_id: 0,
            clock: Duration::ZERO,
        }
    }

    pub fn connection(&self) -> &Connection {
        &self.connection
    }

    pub fn is_suspended(&self) -> bool {
        self.suspended
    }

    /// What the HUD saw of this run, for the quick menu.
    pub fn session(&self) -> &SessionLog {
        &self.session
    }

    /// How the sync of the game's saves stands, as last told this run.
    pub fn saves_sync(&self) -> Option<&SavesSync> {
        self.saves.as_ref()
    }

    /// When the HUD must be gone, if it may stay up at all after the client stopped: only
    /// once it has, after a lost connection, and while a sync toast is on screen or waiting.
    /// The deadline is [`HudOptions::post_exit_linger`] after the connection was lost.
    pub fn linger_until(&self) -> Option<Duration> {
        let stopped = matches!(self.connection, Connection::Stopped(_));
        let closed_at = self.closed_at.filter(|_| stopped)?;
        let syncing = |toast: &Toast| toast.is_sync();
        let left = self.visible.iter().chain(&self.pending).any(syncing);
        left.then(|| linger_deadline(closed_at, self.options.post_exit_linger))
    }

    /// While held (the quick menu is open) toasts keep their time, as when suspended.
    pub fn set_held(&mut self, held: bool) {
        self.held = held;
    }

    pub fn is_held(&self) -> bool {
        self.held
    }

    /// The toasts on screen, oldest first.
    pub fn visible(&self) -> impl ExactSizeIterator<Item = &Toast> {
        self.visible.iter()
    }

    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    /// Toasts that were never shown because too many were waiting.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Takes in what the client said; true when the toasts on screen, the connection or the
    /// suspend flag changed. That covers toasts whose time ran out before the event, which
    /// a later [`tick`](Self::tick) no longer reports.
    pub fn apply(&mut self, event: ClientEvent, now: Duration) -> bool {
        // Time up to now passes under the state the event is about to change.
        let expired = self.tick(now);
        self.session.observe(&event, now);
        // An event only adds toasts to the screen or clears it, so their number will do.
        let before = (self.connection.clone(), self.suspended, self.visible.len());
        match event {
            ClientEvent::Connected {
                game_id,
                platform,
                protocol_minor,
            } => {
                self.arrival.connected(protocol_minor);
                self.connection = Connection::Connected { game_id, platform };
                self.suspended = false;
                self.closed_at = None;
            }
            ClientEvent::AchievementUnlocked(achievement) => {
                self.enqueue(ToastContent::Achievement(achievement));
            }
            ClientEvent::SyncStateChanged(update) => {
                if update.dataset == Some(SyncDataset::Saves) {
                    self.arrival.told_saves();
                    let next = SavesSync {
                        state: update.state,
                        remote: update.remote,
                        code: update.code,
                    };
                    if toasts_saves(self.saves.as_ref(), &next) {
                        self.enqueue(ToastContent::Sync(SyncToast::Saves(next.clone())));
                    }
                    self.saves = Some(next);
                }
            }
            ClientEvent::ConflictDetected { dataset } => {
                self.enqueue(ToastContent::Sync(SyncToast::Conflict { dataset }));
            }
            // Settled, never a toast: the menu's Saves row hides again.
            ClientEvent::ArrivalEnded => {
                if self.arrival.ended() {
                    self.saves = None;
                }
            }
            ClientEvent::Suspended => self.suspended = true,
            ClientEvent::Resumed => self.suspended = false,
            // The quick menu's business.
            ClientEvent::MenuAnswer(_) | ClientEvent::RunAttributesChanged(_) => {}
            ClientEvent::Disconnected => {
                self.arrival.disconnected();
                self.connection = Connection::Disconnected;
                // Whether the game still is can no longer be known.
                self.suspended = false;
                self.closed_at = Some(now);
            }
            ClientEvent::Stopped(reason) => {
                self.arrival.disconnected();
                self.connection = Connection::Stopped(reason);
                self.suspended = false;
                let run_ended = matches!(reason, StopReason::RunOver | StopReason::Unreachable);
                if self.closed_at.is_some() && run_ended {
                    // The sync after the game's exit may still be worth showing; nothing else.
                    self.visible.retain(Toast::is_sync);
                    self.pending.retain(Toast::is_sync);
                    self.promote();
                } else {
                    self.visible.clear();
                    self.pending.clear();
                }
            }
        }
        expired || before != (self.connection.clone(), self.suspended, self.visible.len())
    }

    /// Lets time pass; true when the toasts on screen changed. A suspended game's toasts,
    /// and held ones, keep their time.
    pub fn tick(&mut self, now: Duration) -> bool {
        let passed = now.saturating_sub(self.clock);
        self.clock = self.clock.max(now);
        if self.suspended || self.held {
            return false;
        }
        for toast in &mut self.visible {
            toast.remaining = toast.remaining.saturating_sub(passed);
        }
        let before = self.visible.len();
        self.visible.retain(|toast| !toast.remaining.is_zero());
        let expired = self.visible.len() != before;
        self.promote() || expired
    }

    /// When [`tick`](Self::tick) next has something to do, so a renderer need not poll.
    pub fn next_deadline(&self) -> Option<Duration> {
        if self.suspended || self.held {
            return None;
        }
        let soonest = self.visible.iter().map(|toast| toast.remaining).min();
        soonest.map(|remaining| self.clock.saturating_add(remaining))
    }

    fn enqueue(&mut self, content: ToastContent) {
        self.last_id += 1;
        let toast = Toast::new(self.last_id, content, self.options.toast_duration);
        self.pending.push_back(toast);
        self.promote();
        if self.pending.len() > self.options.max_pending {
            self.pending.pop_front();
            self.dropped += 1;
        }
    }

    /// Fills free places on screen; true when it did.
    fn promote(&mut self) -> bool {
        let mut promoted = false;
        while self.visible.len() < self.options.max_visible {
            let Some(toast) = self.pending.pop_front() else {
                break;
            };
            self.visible.push_back(toast);
            promoted = true;
        }
        promoted
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "state_sync_tests.rs"]
mod sync_tests;

#[cfg(test)]
#[path = "state_arrival_tests.rs"]
mod arrival_tests;

#[cfg(test)]
#[path = "state_settle_tests.rs"]
mod settle_tests;
