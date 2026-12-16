//! The HUD's side of the Lapis local IPC, with no knowledge of how anything is drawn.
//!
//! [`spawn`] connects to the engine, says `hello` with the run's token and turns what the
//! engine says into [`ClientEvent`]s, reconnecting until there is no point. [`HudState`]
//! keeps what a renderer should show: achievement toasts, and the sync notices of IPC 1.2
//! (`syncStateChanged`, `conflictDetected`) as toasts about the game's saves and their
//! latest state. After the run's connection closes, sync toasts may keep the HUD up a little
//! ([`POST_EXIT_LINGER`]).
//! [`QuickMenu`] is what the quick menu shows; a [`QuickMenuSource`] (over the IPC,
//! [`IpcQueries`]) asks the engine for what the HUD can't know by itself, and
//! [`MenuRefresh`] says when. From IPC 1.3 on (`protocolMinor` 3 in `hello`) the run has
//! attributes ([`RunAttributes`]); the menu reads and flips one of them, `private`
//! ([`PrivateSwitch`]). The wire format is `protocol/v1/lapis-ipc.md` in `lapis-core`;
//! all of its shapes, IPC 1.3's included, come from `lapis-ipc-types`. From IPC 1.3 the first
//! answer after `hello` ends the engine's sync notices on arrival
//! ([`ClientEvent::ArrivalEnded`]); [`HudState`] then clears a saves state not told again.

mod arrival;
mod attributes;
mod backoff;
mod client;
mod config;
mod fetched;
mod frame;
mod linger;
mod menu;
mod private_switch;
mod queries;
mod query;
mod reconnect;
mod refresh;
mod rpc;
mod serve;
mod session;
mod session_log;
mod state;
pub mod surface;
mod sync;
mod toast;
mod transport;
mod unlock;
mod wire;

#[cfg(test)]
mod fixtures;

#[cfg(test)]
#[path = "conformance_tests.rs"]
mod conformance_tests;

#[cfg(test)]
#[path = "conformance_arrival_tests.rs"]
mod conformance_arrival_tests;

#[cfg(test)]
#[path = "replay_tests.rs"]
mod replay_tests;

pub use attributes::{RunAttributes, ATTRIBUTE_PRIVATE, MIN_MINOR_RUN_ATTRIBUTES, PRIVATE_ON};
pub use client::{spawn, ClientEvent, ClientHandle, ClientOptions, StopReason};
pub use config::{ConfigError, IpcConfig, ENDPOINT_VARIABLE, TOKEN_VARIABLE};
pub use fetched::Fetched;
/// The version of the wire format this crate speaks.
pub use lapis_ipc_types::PROTOCOL_VERSION;
pub use linger::{linger_deadline, COMPANION_GRACE, LINGER_MARGIN, POST_EXIT_LINGER};
pub use menu::{MenuAnswers, Progress, QuickMenu, SnapshotState, RECENT_SHOWN};
pub use private_switch::{PrivateSwitch, SwitchState};
pub use queries::IpcQueries;
pub use query::{
    AchievementSummary, InProgress, MenuAnswer, MenuRequest, MenuRequestKind, NoQueries,
    QueryFailure, QuickMenuSource, SessionInfo,
};
pub use refresh::{MenuRefresh, REASK_AFTER, REFRESH_EVERY, STUCK_AFTER};
pub use session_log::{SessionLog, RECENT_LIMIT};
pub use state::{Connection, HudOptions, HudState};
pub use sync::{toasts_saves, SavesSync, SyncDataset, SyncState, SyncToast, SyncUpdate};
pub use toast::{Toast, ToastContent};
pub use unlock::{AchievementUnlock, Rarity};
