//! The sync notices of IPC 1.2 (`syncStateChanged`, `conflictDetected`) as the HUD reads
//! them, and which of them are worth a toast. No words for the player here: a renderer
//! chooses those.
//!
//! The HUD is lenient with what it only shows: a `remote` that is empty or over
//! [`MAX_SYNC_NAME`] bytes, and a `code` that is not a stable one or comes with another state
//! than `error`, are left out and the notice kept. An unknown `state` or `dataset`, or a
//! notice of the wrong shape, drops the notice. Nothing of a notice is ever logged: the
//! remote is a name the user chose.

use lapis_ipc_types::{
    is_stable_code, ConflictDetectedNotice, SyncStateChangedNotice, Validate, MAX_SYNC_NAME,
};
use serde_json::Value;

/// How the sync of a dataset stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncState {
    Syncing,
    Synced,
    /// Failed; an instance that needs signing in or is locked is an error too.
    Error,
    Offline,
}

impl SyncState {
    /// One of the four wire names, else `None`.
    pub(crate) fn from_wire(name: &str) -> Option<Self> {
        match name {
            "syncing" => Some(Self::Syncing),
            "synced" => Some(Self::Synced),
            "error" => Some(Self::Error),
            "offline" => Some(Self::Offline),
            _ => None,
        }
    }
}

/// What is synced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncDataset {
    Library,
    Playtime,
    Achievements,
    History,
    ConfigProfiles,
    Saves,
}

impl SyncDataset {
    /// One of the six wire names, else `None`.
    pub(crate) fn from_wire(name: &str) -> Option<Self> {
        match name {
            "library" => Some(Self::Library),
            "playtime" => Some(Self::Playtime),
            "achievements" => Some(Self::Achievements),
            "history" => Some(Self::History),
            "configProfiles" => Some(Self::ConfigProfiles),
            "saves" => Some(Self::Saves),
            _ => None,
        }
    }
}

/// One `syncStateChanged`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncUpdate {
    pub state: SyncState,
    /// Sent when known.
    pub dataset: Option<SyncDataset>,
    /// The instance's display name, 1 to 128 bytes. Untrusted text: clean it before drawing.
    pub remote: Option<String>,
    /// With [`SyncState::Error`] only: a stable code such as `remote.auth-required`.
    pub code: Option<String>,
}

/// How the sync of the game's saves stands: the saves part of a [`SyncUpdate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavesSync {
    pub state: SyncState,
    pub remote: Option<String>,
    pub code: Option<String>,
}

/// A toast about syncing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncToast {
    /// The saves' sync finished, failed or went offline.
    Saves(SavesSync),
    /// Saves have diverged between devices; the player resolves it in the host. The
    /// conflict's id is never kept.
    Conflict { dataset: SyncDataset },
}

/// `params` of a `syncStateChanged`, or `None` when it is to be ignored.
pub(crate) fn update_from_notice(params: Value) -> Option<SyncUpdate> {
    let mut notice = serde_json::from_value::<SyncStateChangedNotice>(params).ok()?;
    let fits = |remote: &String| (1..=MAX_SYNC_NAME).contains(&remote.len());
    notice.remote = notice.remote.filter(fits);
    let is_error = notice.state == "error";
    notice.code = notice.code.filter(|code| is_error && is_stable_code(code));
    notice.validate().ok()?;
    Some(SyncUpdate {
        state: SyncState::from_wire(&notice.state)?,
        dataset: match notice.dataset.as_deref() {
            Some(dataset) => Some(SyncDataset::from_wire(dataset)?),
            None => None,
        },
        remote: notice.remote,
        code: notice.code,
    })
}

/// `params` of a `conflictDetected`: its dataset, or `None` when it is to be ignored.
pub(crate) fn conflict_from_notice(params: Value) -> Option<SyncDataset> {
    let mut notice = serde_json::from_value::<ConflictDetectedNotice>(params).ok()?;
    notice.validate().ok()?;
    SyncDataset::from_wire(&notice.dataset)
}

/// From this `protocolMinor` on (IPC 1.3), the answer to a request after `hello` ends the
/// arrival notices, and a dataset not told by then is settled: not syncing, no error.
pub(crate) const MIN_MINOR_ARRIVAL_END: u32 = 3;

/// Whether the saves' state `next` is worth a toast after `previous`, the last one seen
/// this run. `syncing` never is (every sync starts with it), nor is a state just like the
/// last one; a finished sync, a failure (or a new failure code) and going offline are.
///
/// With nothing known yet this run, `next` is the engine's state on arrival (IPC 1.3: only
/// `syncing`, `error` or `offline`, told right after `hello`) or a pass whose start was
/// missed; only a failure or a finished sync is news then, so a launch offline stays quiet.
/// [`HudState`](crate::HudState) keeps the last state across reconnects, so a state told
/// again on arrival never toasts twice.
/// A connection that ends its arrival without telling the saves' state (IPC 1.3,
/// [`ClientEvent::ArrivalEnded`](crate::ClientEvent::ArrivalEnded)) settles it: nothing is
/// known again, as before the first notice.
pub fn toasts_saves(previous: Option<&SavesSync>, next: &SavesSync) -> bool {
    match previous {
        None => matches!(next.state, SyncState::Error | SyncState::Synced),
        Some(previous) => next.state != SyncState::Syncing && previous != next,
    }
}

#[cfg(test)]
#[path = "sync_tests.rs"]
mod tests;
