//! The HUD's side of the Lapis local IPC, with no knowledge of how anything is drawn.
//!
//! [`spawn`] connects to the engine, says `hello` with the run's token and turns what the
//! engine says into [`ClientEvent`]s, reconnecting until there is no point. [`HudState`]
//! keeps what a renderer should show.
//! [`QuickMenu`] is what the quick menu shows; a [`QuickMenuSource`] asks the engine for what
//! the HUD can't know by itself. The wire format is `protocol/v1/lapis-ipc.md` in
//! `lapis-core`.

mod backoff;
mod client;
mod config;
mod frame;
mod menu;
mod protocol;
mod reconnect;
mod session;
mod state;
pub mod surface;
mod transport;

pub use client::{spawn, ClientEvent, ClientHandle, ClientOptions, StopReason};
pub use config::{ConfigError, IpcConfig, ENDPOINT_VARIABLE, TOKEN_VARIABLE};
pub use menu::{
    AchievementSummary, InProgress, MenuAnswer, MenuAnswers, MenuRequest, MenuRequestKind,
    NoQueries, Progress, QuickMenu, QuickMenuSource, SessionInfo, SessionLog, SnapshotState,
    RECENT_LIMIT, RECENT_SHOWN,
};
pub use protocol::{AchievementUnlock, Rarity, PROTOCOL_VERSION};
pub use state::{Connection, HudOptions, HudState, Toast};
