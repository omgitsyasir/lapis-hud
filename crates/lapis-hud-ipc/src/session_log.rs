//! What the HUD sees of a run by itself, for the quick menu.
//!
//! As in the state module, nothing here reads a clock: every `now` is a time since the
//! caller's epoch.

use std::collections::VecDeque;
use std::time::Duration;

use crate::{AchievementUnlock, ClientEvent};

/// Unlocks kept for the menu (the contract's `recent[<=10]`).
pub const RECENT_LIMIT: usize = 10;

/// What the HUD saw of this run by itself.
#[derive(Debug, Default, Clone)]
pub struct SessionLog {
    started_at: Option<Duration>,
    recent: VecDeque<AchievementUnlock>,
}

impl SessionLog {
    pub(crate) fn observe(&mut self, event: &ClientEvent, now: Duration) {
        match event {
            // A reconnect continues the same run.
            ClientEvent::Connected { .. } => {
                self.started_at.get_or_insert(now);
            }
            ClientEvent::AchievementUnlocked(unlock) => {
                self.recent.retain(|seen| seen.api_name != unlock.api_name);
                self.recent.push_front(unlock.clone());
                self.recent.truncate(RECENT_LIMIT);
            }
            _ => {}
        }
    }

    /// When the HUD first connected, on the caller's clock.
    pub fn started_at(&self) -> Option<Duration> {
        self.started_at
    }

    /// The unlocks seen this run, newest first, at most [`RECENT_LIMIT`].
    pub fn recent(&self) -> impl ExactSizeIterator<Item = &AchievementUnlock> {
        self.recent.iter()
    }
}
