//! What the quick menu shows, with no knowledge of how it is drawn or how it is opened.
//!
//! The HUD knows some of it itself (how long it has been connected, the unlocks it was
//! told about). The rest only the engine can answer: a [`QuickMenuSource`] asks for it and
//! the answers come back later as [`MenuAnswer`]s. Until the engine can be asked,
//! [`NoQueries`] answers nothing and the menu says what is unavailable.
//!
//! As in the state module, nothing here reads a clock: every `now` is a time since the
//! caller's epoch.

use std::collections::VecDeque;
use std::time::Duration;

use crate::{AchievementUnlock, ClientEvent, Connection, HudState};

/// Unlocks kept for the menu (the contract's `recent[<=10]`).
pub const RECENT_LIMIT: usize = 10;
/// Unlocks the menu lists.
pub const RECENT_SHOWN: usize = 5;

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

/// The engine's account of the session.
///
/// Provisional: mirrors the drafted p2-core-apis contract; TODO (P2-hud-01, contract
/// p2-core-apis).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionInfo {
    /// RFC 3339, as the engine wrote it.
    pub started_at: Option<String>,
    pub playtime: Duration,
    pub total_playtime: Duration,
    pub game_name: Option<String>,
}

/// An achievement on its way to being unlocked.
///
/// Provisional: mirrors the drafted p2-core-apis contract; TODO (P2-hud-01, contract
/// p2-core-apis).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InProgress {
    pub api_name: String,
    pub title: Option<String>,
    pub current: u64,
    pub max: u64,
}

/// The engine's account of the game's achievements.
///
/// Provisional: mirrors the drafted p2-core-apis contract; TODO (P2-hud-01, contract
/// p2-core-apis).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AchievementSummary {
    pub unlocked: u32,
    pub total: u32,
    /// Newest first.
    pub recent: Vec<AchievementUnlock>,
    pub in_progress: Vec<InProgress>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuRequestKind {
    SessionInfo,
    AchievementSummary,
    TakeSnapshot,
}

/// Something the menu asks the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuRequest {
    SessionInfo,
    AchievementSummary,
    TakeSnapshot { label: Option<String> },
}

impl MenuRequest {
    pub fn kind(&self) -> MenuRequestKind {
        match self {
            Self::SessionInfo => MenuRequestKind::SessionInfo,
            Self::AchievementSummary => MenuRequestKind::AchievementSummary,
            Self::TakeSnapshot { .. } => MenuRequestKind::TakeSnapshot,
        }
    }
}

/// What the engine answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuAnswer {
    SessionInfo(SessionInfo),
    AchievementSummary(AchievementSummary),
    SnapshotScheduled,
    SnapshotFailed,
}

/// Where the menu's engine-fed values come from.
///
/// P2-hud-01 implements this over the IPC once lapis-ipc-types lands.
pub trait QuickMenuSource: std::fmt::Debug {
    fn supports(&self, kind: MenuRequestKind) -> bool;
    /// Never blocks; the answer arrives later as a [`MenuAnswer`].
    fn request(&mut self, request: MenuRequest);
}

/// A source that can answer nothing, so engine-fed values are unavailable.
#[derive(Debug, Default)]
pub struct NoQueries;

impl QuickMenuSource for NoQueries {
    fn supports(&self, _kind: MenuRequestKind) -> bool {
        false
    }

    fn request(&mut self, _request: MenuRequest) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotState {
    /// The engine can't be asked.
    Unavailable,
    Ready,
    Requested,
    Scheduled,
    Failed,
}

/// The engine's answers so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuAnswers {
    session: Option<SessionInfo>,
    summary: Option<AchievementSummary>,
    snapshot: SnapshotState,
}

impl MenuAnswers {
    pub fn new(snapshot_supported: bool) -> Self {
        Self {
            session: None,
            summary: None,
            snapshot: if snapshot_supported {
                SnapshotState::Ready
            } else {
                SnapshotState::Unavailable
            },
        }
    }

    pub fn apply(&mut self, answer: MenuAnswer) {
        match answer {
            MenuAnswer::SessionInfo(info) => self.session = Some(info),
            MenuAnswer::AchievementSummary(summary) => self.summary = Some(summary),
            MenuAnswer::SnapshotScheduled => self.snapshot = SnapshotState::Scheduled,
            MenuAnswer::SnapshotFailed => self.snapshot = SnapshotState::Failed,
        }
    }

    /// True when a snapshot may be asked for now, which marks it asked for.
    pub fn snapshot_requested(&mut self) -> bool {
        match self.snapshot {
            SnapshotState::Ready | SnapshotState::Scheduled | SnapshotState::Failed => {
                self.snapshot = SnapshotState::Requested;
                true
            }
            SnapshotState::Unavailable | SnapshotState::Requested => false,
        }
    }

    pub fn snapshot(&self) -> SnapshotState {
        self.snapshot
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub unlocked: u32,
    pub total: u32,
}

/// The menu's contents; `None` marks what is unavailable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickMenu {
    /// The game's name, else its id.
    pub title: Option<String>,
    /// None before the first connection.
    pub session_playtime: Option<Duration>,
    pub total_playtime: Option<Duration>,
    pub progress: Option<Progress>,
    /// Newest first, at most [`RECENT_SHOWN`].
    pub recent: Vec<AchievementUnlock>,
    pub in_progress: Option<Vec<InProgress>>,
    pub snapshot: SnapshotState,
}

impl QuickMenu {
    pub fn build(hud: &HudState, answers: &MenuAnswers, now: Duration) -> Self {
        let session = answers.session.as_ref();
        let summary = answers.summary.as_ref();
        let game_id = match hud.connection() {
            Connection::Connected { game_id } => Some(game_id.clone()),
            _ => None,
        };
        let recent = match summary {
            Some(summary) => summary.recent.iter().take(RECENT_SHOWN).cloned().collect(),
            None => hud.session().recent().take(RECENT_SHOWN).cloned().collect(),
        };
        Self {
            title: session.and_then(|info| info.game_name.clone()).or(game_id),
            session_playtime: match session {
                Some(info) => Some(info.playtime),
                None => hud
                    .session()
                    .started_at()
                    .map(|start| now.saturating_sub(start)),
            },
            total_playtime: session.map(|info| info.total_playtime),
            progress: summary.map(|summary| Progress {
                unlocked: summary.unlocked,
                total: summary.total,
            }),
            recent,
            in_progress: summary.map(|summary| summary.in_progress.clone()),
            snapshot: answers.snapshot,
        }
    }
}

#[cfg(test)]
#[path = "menu_tests.rs"]
mod tests;
