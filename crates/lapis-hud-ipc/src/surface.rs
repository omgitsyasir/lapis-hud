//! Every name the HUD puts on, or reads from, the wire and the environment.
//!
//! The code uses these constants, and `cargo run -p xtask -- docs-check` compares the tables
//! with `docs/reference/`. Add a new name here, not as a literal.

/// The only request the HUD sends: the handshake.
pub const METHOD_HELLO: &str = "hello";
/// The engine says an achievement was unlocked.
pub const NOTIFICATION_ACHIEVEMENT_UNLOCKED: &str = "achievementUnlocked";
/// The engine says the game was suspended.
pub const NOTIFICATION_SUSPENDED: &str = "suspended";
/// The engine says the game runs again.
pub const NOTIFICATION_RESUMED: &str = "resumed";
/// `hello` refused because the run has too many connections: worth another try.
pub const ERROR_TOO_MANY_CONNECTIONS: &str = "ipc.tooManyConnections";
/// `hello` refused because the run is over.
pub const ERROR_RUN_OVER: &str = "ipc.runOver";
/// `hello` refused because the engine is shutting down.
pub const ERROR_SHUTTING_DOWN: &str = "engine.shuttingDown";

/// The methods the HUD sends.
pub const METHODS_SENT: &[&str] = &[METHOD_HELLO];
/// The notifications the HUD acts on.
pub const NOTIFICATIONS_CONSUMED: &[&str] = &[
    NOTIFICATION_ACHIEVEMENT_UNLOCKED,
    NOTIFICATION_SUSPENDED,
    NOTIFICATION_RESUMED,
];
/// The `error.data.code`s of a `hello` answer the HUD tells apart.
pub const ERROR_CODES_HANDLED: &[&str] = &[
    ERROR_TOO_MANY_CONNECTIONS,
    ERROR_RUN_OVER,
    ERROR_SHUTTING_DOWN,
];
/// The environment variables this crate reads.
pub const ENV_VARS: &[&str] = &[
    crate::config::ENDPOINT_VARIABLE,
    crate::config::TOKEN_VARIABLE,
];
