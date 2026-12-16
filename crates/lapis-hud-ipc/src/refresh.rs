//! When the open quick menu asks the engine for its values again. Pure: every `now` is a
//! time since the caller's epoch.
//!
//! Opening asks for session info and the achievement summary, unless they were asked for in
//! the last [`REASK_AFTER`], so a hotkey pressed over and over asks once. While the menu
//! stays open each is asked again every [`REFRESH_EVERY`]. Nothing is asked while one of the
//! same kind waits for its answer, unless that has taken over [`STUCK_AFTER`].

use std::time::Duration;

use crate::query::{MenuAnswer, MenuRequest, MenuRequestKind, QueryFailure};

pub const REFRESH_EVERY: Duration = Duration::from_secs(10);
pub const REASK_AFTER: Duration = Duration::from_secs(2);
pub const STUCK_AFTER: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Default)]
struct Slot {
    supported: bool,
    unsupported: bool,
    last_sent: Option<Duration>,
    in_flight: bool,
}

impl Slot {
    /// Whether to ask now, when the last ask is at least `gap` old.
    fn ask(&mut self, now: Duration, gap: Duration) -> bool {
        if !self.supported || self.unsupported {
            return false;
        }
        let age = self.last_sent.map(|sent| now.saturating_sub(sent));
        let waiting = self.in_flight && age.is_some_and(|age| age < STUCK_AFTER);
        let due = age.is_none_or(|age| age >= gap);
        if waiting || !due {
            return false;
        }
        self.last_sent = Some(now);
        self.in_flight = true;
        true
    }
}

/// The schedule of the quick menu's data queries.
#[derive(Debug, Clone)]
pub struct MenuRefresh {
    session: Slot,
    summary: Slot,
}

impl MenuRefresh {
    /// `supports` says what the source can ask at all.
    pub fn new(supports: impl Fn(MenuRequestKind) -> bool) -> Self {
        let slot = |kind| Slot {
            supported: supports(kind),
            ..Slot::default()
        };
        Self {
            session: slot(MenuRequestKind::SessionInfo),
            summary: slot(MenuRequestKind::AchievementSummary),
        }
    }

    /// What to ask as the menu opens.
    pub fn opened(&mut self, now: Duration) -> Vec<MenuRequest> {
        self.asks(now, REASK_AFTER)
    }

    /// What to ask while the menu stays open.
    pub fn due(&mut self, now: Duration) -> Vec<MenuRequest> {
        self.asks(now, REFRESH_EVERY)
    }

    fn asks(&mut self, now: Duration, gap: Duration) -> Vec<MenuRequest> {
        let mut asks = Vec::new();
        if self.session.ask(now, gap) {
            asks.push(MenuRequest::SessionInfo);
        }
        if self.summary.ask(now, gap) {
            asks.push(MenuRequest::AchievementSummary);
        }
        asks
    }

    pub fn answered(&mut self, answer: &MenuAnswer) {
        let kind = match answer {
            MenuAnswer::SessionInfo(_) => MenuRequestKind::SessionInfo,
            MenuAnswer::AchievementSummary(_) => MenuRequestKind::AchievementSummary,
            MenuAnswer::SnapshotScheduled => MenuRequestKind::TakeSnapshot,
            MenuAnswer::RunAttributes(_) => MenuRequestKind::SetRunAttribute,
            MenuAnswer::Failed { kind, failure } => {
                // Only the IPC 1.1 queries came together; setRunAttribute is IPC 1.3's.
                if *failure == QueryFailure::Unsupported
                    && *kind != MenuRequestKind::SetRunAttribute
                {
                    self.session.unsupported = true;
                    self.summary.unsupported = true;
                }
                *kind
            }
        };
        match kind {
            MenuRequestKind::SessionInfo => self.session.in_flight = false,
            MenuRequestKind::AchievementSummary => self.summary.in_flight = false,
            MenuRequestKind::TakeSnapshot | MenuRequestKind::SetRunAttribute => {}
        }
    }

    /// A new connection: everything may be asked at once again.
    pub fn connected(&mut self) {
        for slot in [&mut self.session, &mut self.summary] {
            *slot = Slot {
                supported: slot.supported,
                ..Slot::default()
            };
        }
    }
}

#[cfg(test)]
#[path = "refresh_tests.rs"]
mod tests;
