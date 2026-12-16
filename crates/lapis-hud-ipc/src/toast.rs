//! One toast in the HUD's queue: an unlock, or news of the saves' sync.

use std::time::Duration;

use crate::sync::SyncToast;
use crate::AchievementUnlock;

/// What a toast is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToastContent {
    Achievement(AchievementUnlock),
    Sync(SyncToast),
}

/// One toast to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    id: u64,
    content: ToastContent,
    pub(crate) remaining: Duration,
}

impl Toast {
    pub(crate) fn new(id: u64, content: ToastContent, remaining: Duration) -> Self {
        Self {
            id,
            content,
            remaining,
        }
    }

    /// Stays with the toast and is never used again, so a renderer can animate by it.
    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn content(&self) -> &ToastContent {
        &self.content
    }

    /// Whether it is about syncing: such toasts may outlive the run's connection.
    pub fn is_sync(&self) -> bool {
        matches!(self.content, ToastContent::Sync(_))
    }

    /// Screen time left, as of the last time given.
    pub fn remaining(&self) -> Duration {
        self.remaining
    }
}
