//! The run's attributes (IPC 1.3): string values by key, set by the host when the run starts
//! and by any connection of the run later. The HUD only acts on [`ATTRIBUTE_PRIVATE`]. The
//! wire shapes (`SetRunAttributeParams`, `SetRunAttributeResult`, `RunAttributesChangedNotice`,
//! `SessionInfoResult::attributes`) are `lapis-ipc-types'`; this is what the HUD keeps of them.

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

#[cfg(test)]
mod tests {
    use super::*;

    fn map(pairs: &[(&str, &str)]) -> RunAttributes {
        pairs.iter().copied().collect()
    }

    #[test]
    fn only_true_is_private() {
        assert!(map(&[("private", "true")]).is_private());
        for value in ["false", "yes", "TRUE", "1", ""] {
            assert!(!map(&[("private", value)]).is_private(), "{value}");
        }
        assert!(!map(&[("other", "true")]).is_private());
        assert!(!RunAttributes::default().is_private());
        // Values stay out of the debug form, which may reach a log.
        let shown = format!("{:?}", map(&[("private", "secret-value")]));
        assert!(!shown.contains("secret-value") && shown.contains("private"));
    }

    #[test]
    fn the_feature_minor_is_not_above_cores() {
        assert_eq!(MIN_MINOR_RUN_ATTRIBUTES, 3);
        const { assert!(MIN_MINOR_RUN_ATTRIBUTES <= lapis_ipc_types::PROTOCOL_MINOR) };
    }
}
