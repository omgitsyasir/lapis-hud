//! What the quick menu asks the engine (IPC 1.1 `sessionInfo`, `achievementSummary` and
//! `takeSnapshot`, IPC 1.3 `setRunAttribute`) and what comes back, in the HUD's own types.

use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use lapis_ipc_types::{
    AchievementSummaryResult, InProgressAchievement, SessionInfoResult, MAX_IN_PROGRESS, MAX_RECENT,
};

use crate::attributes::RunAttributes;
use crate::unlock::{filled, AchievementUnlock};

/// The engine's account of the run's play session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionInfo {
    /// RFC 3339, as the engine wrote it.
    pub started_at: String,
    /// Played in this session, time suspended not counted.
    pub playtime: Duration,
    /// Every device's total, this session included.
    pub total_playtime: Duration,
    pub game_name: Option<String>,
    /// The game's cached icon image on this machine, when the engine sent one.
    pub game_icon_path: Option<PathBuf>,
    /// The run's attributes (IPC 1.3); `None` when the member is absent or `null` (an engine
    /// below 1.3). A malformed one makes the whole answer unexpected.
    pub attributes: Option<RunAttributes>,
}

/// An achievement on its way to being unlocked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InProgress {
    pub api_name: String,
    pub title: Option<String>,
    pub current: u32,
    pub max: u32,
}

/// The engine's account of the game's achievements.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AchievementSummary {
    pub unlocked: u32,
    pub total: u32,
    /// Newest first, at most `MAX_RECENT` (10).
    pub recent: Vec<AchievementUnlock>,
    /// By `apiName`, at most `MAX_IN_PROGRESS` (100).
    pub in_progress: Vec<InProgress>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuRequestKind {
    SessionInfo,
    AchievementSummary,
    TakeSnapshot,
    SetRunAttribute,
}

/// Something the menu asks the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuRequest {
    SessionInfo,
    AchievementSummary,
    TakeSnapshot {
        label: Option<String>,
    },
    /// Sets run attribute `key` (IPC 1.3); `None` removes it, sent as `null`.
    SetRunAttribute {
        key: String,
        value: Option<String>,
    },
}

impl MenuRequest {
    pub fn kind(&self) -> MenuRequestKind {
        match self {
            Self::SessionInfo => MenuRequestKind::SessionInfo,
            Self::AchievementSummary => MenuRequestKind::AchievementSummary,
            Self::TakeSnapshot { .. } => MenuRequestKind::TakeSnapshot,
            Self::SetRunAttribute { .. } => MenuRequestKind::SetRunAttribute,
        }
    }
}

/// What came of a query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuAnswer {
    SessionInfo(SessionInfo),
    AchievementSummary(AchievementSummary),
    SnapshotScheduled,
    /// Every attribute of the run after a `setRunAttribute`.
    RunAttributes(RunAttributes),
    Failed {
        kind: MenuRequestKind,
        failure: QueryFailure,
    },
}

/// Why a query got no answer to use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryFailure {
    /// The engine predates the method (`-32601`): IPC 1.1 for the menu's queries, 1.3 for
    /// `setRunAttribute`.
    Unsupported,
    /// The engine said no; `code` is its `data.code`, or the numeric code without one.
    /// `ipc.rateLimited` also comes from the HUD's own limits, without anything sent.
    Refused {
        code: String,
    },
    TimedOut,
    /// The connection ended first, or there was none.
    Lost,
    /// An answer of the wrong shape, or a snapshot not scheduled.
    Unexpected,
}

impl fmt::Display for QueryFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported => f.write_str("unsupported by the engine"),
            Self::Refused { code } => write!(f, "refused ({code})"),
            Self::TimedOut => f.write_str("no answer in time"),
            Self::Lost => f.write_str("the connection ended first"),
            Self::Unexpected => f.write_str("an unexpected answer"),
        }
    }
}

impl SessionInfo {
    pub(crate) fn from_wire(result: SessionInfoResult) -> Self {
        Self {
            started_at: result.started_at,
            playtime: Duration::from_secs(result.playtime_seconds),
            total_playtime: Duration::from_secs(result.total_playtime_seconds),
            game_name: filled(result.game_name),
            game_icon_path: filled(result.game_icon_path).map(PathBuf::from),
            attributes: result.attributes.map(RunAttributes::from_map),
        }
    }
}

impl AchievementSummary {
    /// Over-long lists are cut and entries without an `apiName` left out.
    pub(crate) fn from_wire(result: AchievementSummaryResult) -> Self {
        let recent = result.recent.into_iter().take(MAX_RECENT);
        let in_progress = result.in_progress.into_iter().take(MAX_IN_PROGRESS);
        Self {
            unlocked: result.unlocked,
            total: result.total,
            recent: recent.filter_map(AchievementUnlock::from_recent).collect(),
            in_progress: in_progress.filter_map(InProgress::from_wire).collect(),
        }
    }
}

impl InProgress {
    fn from_wire(item: InProgressAchievement) -> Option<Self> {
        Some(Self {
            api_name: filled(Some(item.api_name))?,
            title: filled(item.name),
            current: item.current,
            max: item.max,
        })
    }
}

/// Where the menu's engine-fed values come from.
pub trait QuickMenuSource: fmt::Debug {
    fn supports(&self, kind: MenuRequestKind) -> bool;
    /// Never blocks; the answer arrives later as a [`MenuAnswer`]. False when the request
    /// could not even be queued, and no answer will come.
    fn request(&mut self, request: MenuRequest) -> bool;
}

/// A source that can answer nothing, so engine-fed values are unavailable.
#[derive(Debug, Default)]
pub struct NoQueries;

impl QuickMenuSource for NoQueries {
    fn supports(&self, _kind: MenuRequestKind) -> bool {
        false
    }

    fn request(&mut self, _request: MenuRequest) -> bool {
        false
    }
}
