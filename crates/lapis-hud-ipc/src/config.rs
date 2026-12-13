//! Where the engine is and the secret of this run.

use std::env;
use std::ffi::OsString;
use std::fmt;

/// Names the pipe or socket the engine answers on.
pub const ENDPOINT_VARIABLE: &str = "LAPIS_IPC_ENDPOINT";
/// Holds this run's secret.
pub const TOKEN_VARIABLE: &str = "LAPIS_IPC_TOKEN";

/// A run's secret. Its `Debug` doesn't show it.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Token(String);

impl Token {
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token(..)")
    }
}

/// Why the variables can't be used. No variant holds a value of either.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ConfigError {
    #[error("{0} is not set")]
    Missing(&'static str),
    #[error("{0} is not valid Unicode")]
    NotUnicode(&'static str),
    #[error("LAPIS_IPC_ENDPOINT is not a local Lapis endpoint")]
    BadEndpoint,
}

/// What it takes to reach the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IpcConfig {
    pub(crate) endpoint: String,
    pub(crate) token: Token,
}

impl IpcConfig {
    /// `endpoint` must be a local Lapis pipe on Windows and an absolute path elsewhere.
    pub fn new(endpoint: impl Into<String>, token: impl Into<String>) -> Result<Self, ConfigError> {
        let (endpoint, token) = (endpoint.into(), token.into());
        if !is_local(&endpoint) {
            return Err(ConfigError::BadEndpoint);
        }
        if token.is_empty() {
            return Err(ConfigError::Missing(TOKEN_VARIABLE));
        }
        Ok(Self {
            endpoint,
            token: Token(token),
        })
    }

    /// From the environment. `None` when neither variable is set: run without Lapis.
    pub fn from_env() -> Result<Option<Self>, ConfigError> {
        Self::from_values(env::var_os(ENDPOINT_VARIABLE), env::var_os(TOKEN_VARIABLE))
    }

    fn from_values(
        endpoint: Option<OsString>,
        token: Option<OsString>,
    ) -> Result<Option<Self>, ConfigError> {
        let text = |value: Option<OsString>, name| {
            value
                .filter(|value| !value.is_empty())
                .map(|value| {
                    value
                        .into_string()
                        .map_err(|_| ConfigError::NotUnicode(name))
                })
                .transpose()
        };
        let endpoint = text(endpoint, ENDPOINT_VARIABLE)?;
        let token = text(token, TOKEN_VARIABLE)?;
        match (endpoint, token) {
            (None, None) => Ok(None),
            (Some(endpoint), Some(token)) => Self::new(endpoint, token).map(Some),
            (None, Some(_)) => Err(ConfigError::Missing(ENDPOINT_VARIABLE)),
            (Some(_), None) => Err(ConfigError::Missing(TOKEN_VARIABLE)),
        }
    }
}

/// A pipe on this machine: the token is never sent to another one.
#[cfg(windows)]
fn is_local(endpoint: &str) -> bool {
    let name = endpoint.strip_prefix(r"\\.\pipe\lapis-");
    name.is_some_and(|name| !name.is_empty() && !name.contains(['\\', '/']))
}

#[cfg(unix)]
fn is_local(endpoint: &str) -> bool {
    std::path::Path::new(endpoint).is_absolute()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    const ENDPOINT: &str = r"\\.\pipe\lapis-0a1b";
    #[cfg(unix)]
    const ENDPOINT: &str = "/run/user/1000/lapis/0a1b.sock";

    fn from(endpoint: Option<&str>, token: Option<&str>) -> Result<Option<IpcConfig>, ConfigError> {
        IpcConfig::from_values(endpoint.map(Into::into), token.map(Into::into))
    }

    #[test]
    fn neither_variable_means_no_lapis() {
        assert_eq!(from(None, None), Ok(None));
        assert_eq!(from(Some(""), Some("")), Ok(None));
    }

    #[test]
    fn one_variable_alone_is_an_error() {
        let missing_token = Err(ConfigError::Missing(TOKEN_VARIABLE));
        assert_eq!(from(Some(ENDPOINT), None), missing_token);
        assert_eq!(IpcConfig::new(ENDPOINT, "").map(Some), missing_token);
        let missing_endpoint = Err(ConfigError::Missing(ENDPOINT_VARIABLE));
        assert_eq!(from(None, Some("secret")), missing_endpoint);
    }

    #[test]
    fn only_local_endpoints_are_taken() {
        assert!(from(Some(ENDPOINT), Some("secret")).unwrap().is_some());
        let remote = [
            r"\\server\pipe\lapis-0a1b",
            r"\\.\pipe\other",
            r"\\.\pipe\lapis-",
            r"\\.\pipe\lapis-a\b",
            "relative/path.sock",
        ];
        for endpoint in remote {
            let refused = Err(ConfigError::BadEndpoint);
            assert_eq!(from(Some(endpoint), Some("secret")), refused, "{endpoint}");
        }
    }

    #[test]
    fn neither_debug_nor_errors_show_the_token() {
        let config = IpcConfig::new(ENDPOINT, "very-secret").unwrap();
        assert!(!format!("{config:?}").contains("very-secret"));

        let error = IpcConfig::new("very-secret", "very-secret").unwrap_err();
        assert!(!format!("{error} {error:?}").contains("very-secret"));
    }
}
