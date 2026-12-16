//! A value the quick menu asks the engine for.

/// A value only the engine knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetched<T> {
    /// Asked for, not answered yet.
    Loading,
    Known(T),
    /// Not to be had: no engine, an engine that predates it, or a failure with nothing
    /// known before.
    Unavailable,
}

impl<T> Fetched<T> {
    pub fn as_ref(&self) -> Fetched<&T> {
        match self {
            Self::Loading => Fetched::Loading,
            Self::Known(value) => Fetched::Known(value),
            Self::Unavailable => Fetched::Unavailable,
        }
    }

    pub fn map<U>(self, change: impl FnOnce(T) -> U) -> Fetched<U> {
        match self {
            Self::Loading => Fetched::Loading,
            Self::Known(value) => Fetched::Known(change(value)),
            Self::Unavailable => Fetched::Unavailable,
        }
    }

    pub fn known(self) -> Option<T> {
        match self {
            Self::Known(value) => Some(value),
            Self::Loading | Self::Unavailable => None,
        }
    }
}
