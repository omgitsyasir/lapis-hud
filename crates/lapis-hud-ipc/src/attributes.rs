//! The run's attributes (IPC 1.3): string values by key, set by the host when the run starts
//! and by any connection of the run later. The HUD only acts on [`ATTRIBUTE_PRIVATE`].

use std::collections::BTreeMap;
use std::fmt;

/// The attribute that asks presence services to keep the run to themselves.
pub const ATTRIBUTE_PRIVATE: &str = "private";
/// The one value of [`ATTRIBUTE_PRIVATE`] that makes a run private; any other is not.
pub const PRIVATE_ON: &str = "true";
/// The first IPC minor version (in `hello`'s `protocolMinor`) with run attributes.
pub const MIN_MINOR_RUN_ATTRIBUTES: u32 = 3;

/// Every attribute of the run, as the engine last said. Values are never logged: the
/// `Debug` form shows the keys only.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct RunAttributes(BTreeMap<String, String>);

impl RunAttributes {
    pub(crate) fn from_map(map: BTreeMap<String, String>) -> Self {
        Self(map)
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(String::as_str)
    }

    /// By key, in order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// True only when [`ATTRIBUTE_PRIVATE`] is exactly [`PRIVATE_ON`].
    pub fn is_private(&self) -> bool {
        self.get(ATTRIBUTE_PRIVATE) == Some(PRIVATE_ON)
    }
}

impl fmt::Debug for RunAttributes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.0.keys()).finish()
    }
}

impl<K: Into<String>, V: Into<String>> FromIterator<(K, V)> for RunAttributes {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(pairs: I) -> Self {
        let pairs = pairs.into_iter();
        Self(
            pairs
                .map(|(key, value)| (key.into(), value.into()))
                .collect(),
        )
    }
}
