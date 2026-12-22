//! What the quick menu shows, with no knowledge of how it is drawn or how it is opened.
//!
//! The HUD knows some of it itself (how long it has been connected, the unlocks it was
//! told about). The rest only the engine can answer: a [`QuickMenuSource`] asks for it and
//! the answers come back later as [`MenuAnswer`]s, which [`MenuAnswers`] keeps. A value once
//! known is kept through later failures: stale beats blank.
//!
//! [`QuickMenuSource`]: crate::QuickMenuSource

use std::path::PathBuf;
use std::time::Duration;

use crate::attributes::RunAttributes;
use crate::fetched::Fetched;
use crate::private_switch::{PrivateRun, PrivateSwitch};
use crate::query::{
    AchievementSummary, InProgress, MenuAnswer, MenuRequest, MenuRequestKind, QueryFailure,
    SessionInfo,
};
use crate::{AchievementUnlock, Connection, HudState, SavesSync};

/// Unlocks the menu lists.
pub const RECENT_SHOWN: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnapshotState {
    /// The engine can't be asked.
    Unavailable,
    Ready,
    Requested,
    Scheduled,
    /// The engine said no, with its `data.code`.
    Refused {
        code: String,
    },
    /// Not sent, timed out or lost with the connection.
    NoAnswer,
}

/// The engine's answers so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuAnswers {
    /// What the source can ask: session info, summary, snapshot.
    supported: [bool; 3],
    /// The engine predates the queries; reset on the next connection.
    unsupported: bool,
    session: Option<SessionInfo>,
    summary: Option<AchievementSummary>,
    session_failed: bool,
    summary_failed: bool,
    snapshot: SnapshotState,
    /// The `private` run attribute (IPC 1.3).
    private: PrivateRun,
}

impl MenuAnswers {
    pub fn new(supports: impl Fn(MenuRequestKind) -> bool) -> Self {
        let supported = [
            supports(MenuRequestKind::SessionInfo),
            supports(MenuRequestKind::AchievementSummary),
            supports(MenuRequestKind::TakeSnapshot),
        ];
        Self {
            supported,
            unsupported: false,
            session: None,
            summary: None,
            session_failed: false,
            summary_failed: false,
            snapshot: match supported[2] {
                true => SnapshotState::Ready,
                false => SnapshotState::Unavailable,
            },
            private: PrivateRun::new(supports(MenuRequestKind::SetRunAttribute)),
        }
    }

    pub fn apply(&mut self, answer: MenuAnswer) {
        if let MenuAnswer::Failed {
            kind: MenuRequestKind::SessionInfo,
            failure,
        } = &answer
        {
            if *failure != QueryFailure::Lost {
                self.private.info_failed();
            }
        }
        match answer {
            MenuAnswer::SessionInfo(info) => {
                self.private.session_info(info.attributes.as_ref());
                self.session = Some(info);
                self.session_failed = false;
            }
            MenuAnswer::AchievementSummary(summary) => {
                self.summary = Some(summary);
                self.summary_failed = false;
            }
            MenuAnswer::SnapshotScheduled => self.snapshot_answered(SnapshotState::Scheduled),
            MenuAnswer::RunAttributes(attributes) => self.private.answered(attributes),
            // IPC 1.3's setRunAttribute says nothing about the IPC 1.1 queries.
            MenuAnswer::Failed {
                kind,
                failure: QueryFailure::Unsupported,
            } if kind != MenuRequestKind::SetRunAttribute => {
                // The three came together in IPC 1.1: none of them is there.
                self.unsupported = true;
                let waiting = self.snapshot == SnapshotState::Requested;
                if kind == MenuRequestKind::TakeSnapshot || !waiting {
                    self.snapshot = SnapshotState::Unavailable;
                }
            }
            MenuAnswer::Failed { kind, failure } => match kind {
                MenuRequestKind::SetRunAttribute => self.private.failed(failure),
                MenuRequestKind::SessionInfo => self.session_failed = true,
                MenuRequestKind::AchievementSummary => self.summary_failed = true,
                MenuRequestKind::TakeSnapshot => self.snapshot_answered(match failure {
                    QueryFailure::Refused { code } => SnapshotState::Refused { code },
                    _ => SnapshotState::NoAnswer,
                }),
            },
        }
    }

    fn snapshot_answered(&mut self, state: SnapshotState) {
        if self.snapshot == SnapshotState::Requested {
            self.snapshot = state;
        }
    }

    /// A new connection, with the IPC minor version its `hello` said: a new engine may know
    /// what the last one didn't.
    pub fn connected(&mut self, protocol_minor: Option<u32>) {
        self.private.connected(protocol_minor);
        self.unsupported = false;
        self.session_failed = false;
        self.summary_failed = false;
        if self.supported[2] && self.snapshot == SnapshotState::Unavailable {
            self.snapshot = SnapshotState::Ready;
        }
    }

    /// True when a snapshot may be asked for now, which marks it asked for.
    pub fn snapshot_requested(&mut self) -> bool {
        match self.snapshot {
            SnapshotState::Ready
            | SnapshotState::Scheduled
            | SnapshotState::Refused { .. }
            | SnapshotState::NoAnswer => {
                self.snapshot = SnapshotState::Requested;
                true
            }
            SnapshotState::Unavailable | SnapshotState::Requested => false,
        }
    }

    /// The engine says what the run's attributes now are.
    pub fn attributes_changed(&mut self, attributes: RunAttributes) {
        self.private.attributes_changed(attributes);
    }

    /// The request that flips the `private` switch, when it may be flipped now; that marks
    /// it asked for.
    pub fn private_requested(&mut self) -> Option<MenuRequest> {
        self.private.request()
    }

    /// The flip asked for could not be sent.
    pub fn private_not_sent(&mut self) {
        self.private.not_sent();
    }

    /// The snapshot asked for could not be sent.
    pub fn snapshot_not_sent(&mut self) {
        self.snapshot_answered(SnapshotState::NoAnswer);
    }

    pub fn snapshot(&self) -> &SnapshotState {
        &self.snapshot
    }

    fn fetched<T: Clone>(
        &self,
        value: Option<&T>,
        index: usize,
        failed: bool,
        live: bool,
    ) -> Fetched<T> {
        match value {
            Some(value) => Fetched::Known(value.clone()),
            None if live && self.supported[index] && !self.unsupported && !failed => {
                Fetched::Loading
            }
            None => Fetched::Unavailable,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub unlocked: u32,
    pub total: u32,
}

/// The menu's contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickMenu {
    /// The connected run's game id, `None` before the first connection.
    pub id: Option<String>,
    /// The game's name as the engine knows it. `None` before the engine answers: the raw
    /// game id is never shown in its place.
    pub title: Option<String>,
    /// The game's cached icon image, when the engine sent one with `sessionInfo`.
    pub game_icon_path: Option<PathBuf>,
    /// The game's own platform, as the engine said in its `hello` answer.
    pub platform: Option<String>,
    /// None before the first connection.
    pub session_playtime: Option<Duration>,
    pub total_playtime: Fetched<Duration>,
    pub progress: Fetched<Progress>,
    /// Newest first, at most [`RECENT_SHOWN`].
    pub recent: Vec<AchievementUnlock>,
    pub in_progress: Fetched<Vec<InProgress>>,
    pub snapshot: SnapshotState,
    /// How the sync of the game's saves stands, as last told this run; `None` until a
    /// `syncStateChanged` about the saves arrives. Kept through reconnects; cleared again
    /// when a connection of IPC 1.3+ ends its arrival without telling it (settled).
    pub saves_sync: Option<SavesSync>,
    /// The switch for the run attribute `private`; `None` hides it (no engine of IPC 1.3 or
    /// later on the current connection).
    pub private: Option<PrivateSwitch>,
}

impl QuickMenu {
    /// What is still loading is only while connected; otherwise it is unavailable.
    pub fn build(hud: &HudState, answers: &MenuAnswers, now: Duration) -> Self {
        let session = answers.session.as_ref();
        let summary = answers.summary.as_ref();
        let (game_id, platform, live) = match hud.connection() {
            Connection::Connected { game_id, platform } => {
                (Some(game_id.clone()), platform.clone(), true)
            }
            _ => (None, None, false),
        };
        let recent = match summary {
            Some(summary) => summary.recent.iter().take(RECENT_SHOWN).cloned().collect(),
            None => hud.session().recent().take(RECENT_SHOWN).cloned().collect(),
        };
        let total = session.map(|info| info.total_playtime);
        let progress = summary.map(|summary| Progress {
            unlocked: summary.unlocked,
            total: summary.total,
        });
        let in_progress = summary.map(|summary| &summary.in_progress);
        let failed = (answers.session_failed, answers.summary_failed);
        Self {
            id: game_id,
            title: session
                .and_then(|info| info.game_name.clone())
                .filter(|name| !name.trim().is_empty()),
            game_icon_path: session.and_then(|info| info.game_icon_path.clone()),
            platform,
            session_playtime: match session {
                Some(info) => Some(info.playtime),
                None => hud
                    .session()
                    .started_at()
                    .map(|start| now.saturating_sub(start)),
            },
            total_playtime: answers.fetched(total.as_ref(), 0, failed.0, live),
            progress: answers.fetched(progress.as_ref(), 1, failed.1, live),
            recent,
            in_progress: answers.fetched(in_progress, 1, failed.1, live),
            snapshot: answers.snapshot.clone(),
            saves_sync: hud.saves_sync().cloned(),
            private: answers.private.view(live),
        }
    }
}

#[cfg(test)]
#[path = "menu_tests.rs"]
mod tests;
