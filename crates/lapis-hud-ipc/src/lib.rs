//! The HUD's side of the Lapis local IPC, with no knowledge of how anything is drawn.
//!
//! [`spawn`] connects to the engine, says `hello` with the run's token and turns what the
//! engine says into [`ClientEvent`]s, reconnecting until there is no point. [`HudState`]
//! keeps what a renderer should show. The wire format is `protocol/v1/lapis-ipc.md` in
//! `lapis-core`.

mod backoff;
mod client;
mod config;
mod frame;
mod protocol;
mod reconnect;
mod session;
mod state;
pub mod surface;
mod transport;

pub use client::{spawn, ClientEvent, ClientHandle, ClientOptions, StopReason};
pub use config::{ConfigError, IpcConfig, ENDPOINT_VARIABLE, TOKEN_VARIABLE};
pub use protocol::{AchievementUnlock, Rarity, PROTOCOL_VERSION};
pub use state::{Connection, HudOptions, HudState, Toast};
