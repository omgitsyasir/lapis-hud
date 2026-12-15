//! The HUD's side of the Lapis local IPC, with no knowledge of how anything is drawn.
//!
//! [`spawn`] connects to the engine, says `hello` with the run's token and turns what the
//! engine says into [`ClientEvent`]s, reconnecting until there is no point. [`HudState`]
//! keeps what a renderer should show.
//! [`QuickMenu`] is what the quick menu shows; a [`QuickMenuSource`] (over the IPC,
//! [`IpcQueries`]) asks the engine for what the HUD can't know by itself, and
//! [`MenuRefresh`] says when. The wire format is `protocol/v1/lapis-ipc.md` in `lapis-core`;
//! its shapes come from `lapis-ipc-types`.

mod backoff;
mod client;
mod config;
mod frame;
mod menu;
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
mod transport;
mod unlock;
mod wire;

#[cfg(test)]
mod fixtures;

#[cfg(test)]
#[path = "conformance_tests.rs"]
mod conformance_tests;

#[cfg(test)]
#[path = "replay_tests.rs"]
mod replay_tests;

pub use client::{spawn, ClientEvent, ClientHandle, ClientOptions, StopReason};
pub use config::{ConfigError, IpcConfig, ENDPOINT_VARIABLE, TOKEN_VARIABLE};
/// The version of the wire format this crate speaks.
pub use lapis_ipc_types::PROTOCOL_VERSION;
pub use menu::{Fetched, MenuAnswers, Progress, QuickMenu, SnapshotState, RECENT_SHOWN};
pub use queries::IpcQueries;
pub use query::{
    AchievementSummary, InProgress, MenuAnswer, MenuRequest, MenuRequestKind, NoQueries,
    QueryFailure, QuickMenuSource, SessionInfo,
};
pub use refresh::{MenuRefresh, REASK_AFTER, REFRESH_EVERY, STUCK_AFTER};
pub use session_log::{SessionLog, RECENT_LIMIT};
pub use state::{Connection, HudOptions, HudState, Toast};
pub use unlock::{AchievementUnlock, Rarity};
