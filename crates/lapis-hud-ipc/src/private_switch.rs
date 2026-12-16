//! The quick menu's switch for the run attribute `private` (IPC 1.3): what the engine says
//! it is, and the one `setRunAttribute` that may be on its way.
//!
//! The value is only what the engine said on the current connection: the switch is an
//! action, so a value left over from an earlier connection must not decide which way it
//! flips. Until the value is known it can't be flipped at all.

use crate::attributes::{RunAttributes, ATTRIBUTE_PRIVATE, MIN_MINOR_RUN_ATTRIBUTES, PRIVATE_ON};
use crate::fetched::Fetched;
use crate::query::{MenuRequest, QueryFailure};

/// The switch as the menu shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivateSwitch {
    /// Whether the run is private, as the engine last said on this connection.
    pub private: Fetched<bool>,
    pub state: SwitchState,
}

/// What came of the last flip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwitchState {
    /// Nothing on its way.
    Ready,
    /// Asked; waiting for the engine's answer.
    Requested,
    /// The engine said no, with its `data.code`.
    Refused { code: String },
    /// Not sent, timed out or lost with the connection.
    NoAnswer,
}

/// The switch's state between answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PrivateRun {
    /// The source can send `setRunAttribute` at all.
    supported: bool,
    /// The current connection's engine speaks IPC 1.3 or later.
    capable: bool,
    /// The engine answered `-32601` on this connection.
    unsupported: bool,
    /// The latest map received on this connection.
    attributes: Option<RunAttributes>,
    /// `sessionInfo` failed on this connection.
    info_failed: bool,
    /// `sessionInfo` answered without attributes on this connection.
    missing: bool,
    state: SwitchState,
}

impl PrivateRun {
    pub(crate) fn new(supported: bool) -> Self {
        Self {
            supported,
            capable: false,
            unsupported: false,
            attributes: None,
            info_failed: false,
            missing: false,
            state: SwitchState::Ready,
        }
    }

    /// A new connection, with the minor version its `hello` said.
    pub(crate) fn connected(&mut self, protocol_minor: Option<u32>) {
        self.capable = protocol_minor.is_some_and(|minor| minor >= MIN_MINOR_RUN_ATTRIBUTES);
        self.unsupported = false;
        self.attributes = None;
        self.info_failed = false;
        self.missing = false;
        self.state = match self.state {
            SwitchState::Requested => SwitchState::NoAnswer,
            _ => SwitchState::Ready,
        };
    }

    /// A `sessionInfo` answer, with the attributes it carried.
    pub(crate) fn session_info(&mut self, attributes: Option<&RunAttributes>) {
        match attributes {
            Some(attributes) => {
                self.attributes = Some(attributes.clone());
                self.missing = false;
                self.info_failed = false;
            }
            None => self.missing = self.attributes.is_none(),
        }
    }

    /// A `sessionInfo` that failed, other than with the connection.
    pub(crate) fn info_failed(&mut self) {
        self.info_failed = true;
    }

    /// A `runAttributesChanged`: the value changes, a flip on its way still waits.
    pub(crate) fn attributes_changed(&mut self, attributes: RunAttributes) {
        self.attributes = Some(attributes);
        self.missing = false;
    }

    /// The answer to the flip.
    pub(crate) fn answered(&mut self, attributes: RunAttributes) {
        self.attributes_changed(attributes);
        self.settle(SwitchState::Ready);
    }

    /// The flip failed.
    pub(crate) fn failed(&mut self, failure: QueryFailure) {
        match failure {
            QueryFailure::Unsupported => {
                self.unsupported = true;
                self.settle(SwitchState::Ready);
            }
            QueryFailure::Refused { code } => self.settle(SwitchState::Refused { code }),
            QueryFailure::TimedOut | QueryFailure::Lost | QueryFailure::Unexpected => {
                self.settle(SwitchState::NoAnswer);
            }
        }
    }

    /// The flip asked for could not be sent.
    pub(crate) fn not_sent(&mut self) {
        self.settle(SwitchState::NoAnswer);
    }

    fn settle(&mut self, state: SwitchState) {
        if self.state == SwitchState::Requested {
            self.state = state;
        }
    }

    fn shown(&self) -> bool {
        self.supported && self.capable && !self.unsupported
    }

    /// The request that flips the switch, when it may be flipped now; that marks it asked.
    pub(crate) fn request(&mut self) -> Option<MenuRequest> {
        if !self.shown() || self.state == SwitchState::Requested {
            return None;
        }
        let private = self.attributes.as_ref()?.is_private();
        self.state = SwitchState::Requested;
        Some(MenuRequest::SetRunAttribute {
            key: ATTRIBUTE_PRIVATE.to_owned(),
            value: (!private).then(|| PRIVATE_ON.to_owned()),
        })
    }

    /// The switch to show; `None` hides it. Only while connected (`live`).
    pub(crate) fn view(&self, live: bool) -> Option<PrivateSwitch> {
        if !live || !self.shown() {
            return None;
        }
        let private = match &self.attributes {
            Some(attributes) => Fetched::Known(attributes.is_private()),
            None if self.info_failed || self.missing => Fetched::Unavailable,
            None => Fetched::Loading,
        };
        Some(PrivateSwitch {
            private,
            state: self.state.clone(),
        })
    }
}

#[cfg(test)]
#[path = "private_switch_tests.rs"]
mod tests;
