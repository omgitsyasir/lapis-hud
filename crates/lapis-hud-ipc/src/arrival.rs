//! Where the arrival notices end (IPC 1.3, `lapis-ipc.md`, "Where arrival ends").
//!
//! An engine of `protocolMinor` 3 or later tells a connection, right after the `hello`
//! answer, the state of every dataset of the run that is not settled. When the answer to the
//! connection's next request arrives, those notices are over, and a dataset not told by then
//! is settled. The client makes sure there is such a request: it asks `sessionInfo` itself
//! right after `hello` ([`Boundary`]), and says [`ClientEvent::ArrivalEnded`] at the first
//! answer with a result. [`ArrivalWatch`] is the HUD state's side: whether the saves were
//! told by then.
//!
//! [`ClientEvent::ArrivalEnded`]: crate::ClientEvent::ArrivalEnded

use tokio::time::Instant;

use crate::query::MenuRequestKind;
use crate::rpc::{Admit, Calls};
use crate::sync::MIN_MINOR_ARRIVAL_END;

/// Whether the engine marks where its arrival notices end, at `protocol_minor`.
pub(crate) fn ends_arrival(protocol_minor: Option<u32>) -> bool {
    protocol_minor.is_some_and(|minor| minor >= MIN_MINOR_ARRIVAL_END)
}

/// The client's `sessionInfo` right after `hello`, once per connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Boundary {
    /// To be sent as soon as the HUD's own limits allow.
    Due,
    /// Sent, or not needed on this connection.
    Done,
}

impl Boundary {
    pub(crate) fn new(protocol_minor: Option<u32>) -> Self {
        if ends_arrival(protocol_minor) {
            Self::Due
        } else {
            Self::Done
        }
    }

    /// The id to write it with, when it is due and admitted now. Held back, it stays due
    /// and is answered to nobody; one of its kind waiting already serves instead.
    pub(crate) fn send(&mut self, calls: &mut Calls, now: Instant) -> Option<u64> {
        if *self == Self::Done {
            return None;
        }
        match calls.admit_quiet(MenuRequestKind::SessionInfo, now) {
            Admit::Send(id) => {
                *self = Self::Done;
                Some(id)
            }
            Admit::Drop => {
                *self = Self::Done;
                None
            }
            Admit::Answer(_) => None,
        }
    }

    /// When to try again, while it is due.
    pub(crate) fn retry_at(&self, calls: &Calls, now: Instant) -> Option<Instant> {
        (*self == Self::Due).then(|| calls.free_at(now))
    }
}

/// Whether the saves' state was told since `hello`, on a connection whose arrival may end.
#[derive(Debug, Default)]
pub(crate) struct ArrivalWatch {
    armed: bool,
    saves_told: bool,
}

impl ArrivalWatch {
    pub(crate) fn connected(&mut self, protocol_minor: Option<u32>) {
        self.armed = ends_arrival(protocol_minor);
        self.saves_told = false;
    }

    pub(crate) fn told_saves(&mut self) {
        self.saves_told = true;
    }

    pub(crate) fn disconnected(&mut self) {
        self.armed = false;
    }

    /// The arrival is over: true when the saves' state is to be settled. Once per
    /// connection.
    pub(crate) fn ended(&mut self) -> bool {
        let settle = self.armed && !self.saves_told;
        self.armed = false;
        settle
    }
}

#[cfg(test)]
#[path = "arrival_tests.rs"]
mod tests;
