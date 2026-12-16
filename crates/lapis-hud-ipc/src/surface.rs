//! Every name the HUD puts on, or reads from, the wire and the environment.
//!
//! The wire names come from `lapis-ipc-types`. The code uses these constants, and
//! `cargo run -p xtask -- docs-check` compares the tables with `docs/reference/`. Add a new
//! name here, not as a literal.

use lapis_ipc_types::{Method, NotificationMethod};

/// The handshake: the first request on every connection.
pub const METHOD_HELLO: &str = Method::Hello.as_str();
/// The quick menu asks for the run's play session (IPC 1.1).
pub const METHOD_SESSION_INFO: &str = Method::SessionInfo.as_str();
/// The quick menu asks for the game's achievement counts and recent unlocks (IPC 1.1).
pub const METHOD_ACHIEVEMENT_SUMMARY: &str = Method::AchievementSummary.as_str();
/// The quick menu asks for a snapshot of the save (IPC 1.1).
pub const METHOD_TAKE_SNAPSHOT: &str = Method::TakeSnapshot.as_str();
/// The quick menu sets a run attribute (IPC 1.3).
pub const METHOD_SET_RUN_ATTRIBUTE: &str = crate::attributes_wire::SET_RUN_ATTRIBUTE;
/// The engine says an achievement was unlocked.
pub const NOTIFICATION_ACHIEVEMENT_UNLOCKED: &str =
    NotificationMethod::AchievementUnlocked.as_str();
/// The engine says the game was suspended.
pub const NOTIFICATION_SUSPENDED: &str = NotificationMethod::Suspended.as_str();
/// The engine says the game runs again.
pub const NOTIFICATION_RESUMED: &str = NotificationMethod::Resumed.as_str();
/// The engine says how the sync of one of the game's datasets stands (IPC 1.2).
pub const NOTIFICATION_SYNC_STATE_CHANGED: &str = NotificationMethod::SyncStateChanged.as_str();
/// The engine says the game's saves have diverged between devices (IPC 1.2).
pub const NOTIFICATION_CONFLICT_DETECTED: &str = NotificationMethod::ConflictDetected.as_str();
/// The engine says what the run's attributes now are, after any change (IPC 1.3).
pub const NOTIFICATION_RUN_ATTRIBUTES_CHANGED: &str =
    crate::attributes_wire::RUN_ATTRIBUTES_CHANGED;
/// `hello` refused because the run has too many connections: worth another try.
pub const ERROR_TOO_MANY_CONNECTIONS: &str = lapis_ipc_types::TOO_MANY_CONNECTIONS;
/// `hello` or a query refused because the run is over.
pub const ERROR_RUN_OVER: &str = lapis_ipc_types::RUN_OVER;
/// `hello` refused because the engine is shutting down (an engine code, not an `ipc.*` one).
pub const ERROR_SHUTTING_DOWN: &str = "engine.shuttingDown";
/// A query refused for going over the run's request budget, or held back by the HUD itself.
pub const ERROR_RATE_LIMITED: &str = lapis_ipc_types::RATE_LIMITED;
/// `setRunAttribute` refused for its key or value (IPC 1.3).
pub const ERROR_INVALID_ATTRIBUTE: &str = crate::attributes_wire::INVALID_ATTRIBUTE;
/// A query the engine doesn't know: it predates IPC 1.1 (1.3 for `setRunAttribute`). The
/// code uses `lapis_ipc_types::METHOD_NOT_FOUND`; this is its name in the docs.
pub const ERROR_METHOD_NOT_FOUND: &str = "-32601";

/// The methods the HUD sends.
pub const METHODS_SENT: &[&str] = &[
    METHOD_HELLO,
    METHOD_SESSION_INFO,
    METHOD_ACHIEVEMENT_SUMMARY,
    METHOD_TAKE_SNAPSHOT,
    METHOD_SET_RUN_ATTRIBUTE,
];
/// The notifications the HUD acts on.
pub const NOTIFICATIONS_CONSUMED: &[&str] = &[
    NOTIFICATION_ACHIEVEMENT_UNLOCKED,
    NOTIFICATION_SUSPENDED,
    NOTIFICATION_RESUMED,
    NOTIFICATION_SYNC_STATE_CHANGED,
    NOTIFICATION_CONFLICT_DETECTED,
    NOTIFICATION_RUN_ATTRIBUTES_CHANGED,
];
/// The error codes of `hello` and query answers the HUD tells apart: `error.data.code`s,
/// and the one JSON-RPC code it acts on.
pub const ERROR_CODES_HANDLED: &[&str] = &[
    ERROR_TOO_MANY_CONNECTIONS,
    ERROR_RUN_OVER,
    ERROR_SHUTTING_DOWN,
    ERROR_RATE_LIMITED,
    ERROR_INVALID_ATTRIBUTE,
    ERROR_METHOD_NOT_FOUND,
];
/// The environment variables this crate reads.
pub const ENV_VARS: &[&str] = &[
    crate::config::ENDPOINT_VARIABLE,
    crate::config::TOKEN_VARIABLE,
];
