//! When to try again, and when to stop.
//!
//! Until the engine has accepted a connection the client is patient. Once a connection is
//! lost the run is most likely over, and the HUD has only seconds to exit before the engine
//! kills it, so the client looks for a short time only.

use std::time::Duration;

use tokio::time::Instant;

use crate::backoff::Backoff;
use crate::session::Failure;
use crate::{ClientOptions, StopReason};

/// Delays between attempts after a connection is lost.
const LOST_FIRST: Duration = Duration::from_millis(100);
const LOST_LONGEST: Duration = Duration::from_millis(400);
/// Delays before the first attempt after connections that keep ending soon.
const FLAP_FIRST: Duration = Duration::from_millis(100);
const FLAP_LONGEST: Duration = Duration::from_secs(10);

#[derive(Debug)]
pub(crate) struct Retry {
    options: ClientOptions,
    backoff: Backoff,
    flap: Backoff,
    rejections: u32,
    started: Instant,
    /// Set once a connection has been lost: when to stop looking for the engine.
    deadline: Option<Instant>,
}

impl Retry {
    pub(crate) fn new(options: ClientOptions, now: Instant) -> Self {
        Self {
            options,
            backoff: Backoff::default(),
            flap: Backoff::new(FLAP_FIRST, FLAP_LONGEST),
            rejections: 0,
            started: now,
            deadline: None,
        }
    }

    /// Cuts off an attempt, once a connection has been lost.
    pub(crate) fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    /// A connection that lasted `lasted` has ended. Returns the wait before trying again.
    pub(crate) fn lost(&mut self, lasted: Duration, now: Instant) -> Duration {
        let wait = if lasted >= self.options.stable_after {
            self.flap.reset();
            Duration::ZERO
        } else {
            self.flap.next_delay()
        };
        let window = self.options.reconnect_window;
        // A wait as long as the window would use it all up, so the window starts after it.
        let from = if wait < window { now } else { now + wait };
        self.deadline = Some(from + window);
        self.backoff = Backoff::new(LOST_FIRST, LOST_LONGEST);
        self.rejections = 0;
        wait
    }

    /// An attempt failed. The wait before the next one, or why there is none.
    pub(crate) fn failed(
        &mut self,
        failure: Failure,
        now: Instant,
    ) -> Result<Duration, StopReason> {
        match failure {
            Failure::Over => return Err(StopReason::RunOver),
            Failure::Unsupported => return Err(StopReason::UnsupportedProtocol),
            Failure::Rejected => {
                self.rejections = self.rejections.saturating_add(1);
                let (limit, reason) = match self.deadline {
                    Some(_) => (self.options.rejections_after_loss, StopReason::RunOver),
                    None => (self.options.max_rejections, StopReason::Rejected),
                };
                if self.rejections >= limit {
                    return Err(reason);
                }
            }
            Failure::Transient => {}
        }
        if let Some(reason) = self.expired(now) {
            return Err(reason);
        }
        let delay = self.backoff.next_delay();
        Ok(match self.deadline {
            Some(deadline) => delay.min(deadline.saturating_duration_since(now)),
            None => delay,
        })
    }

    /// Why no further attempt may start, if the time for trying is up.
    pub(crate) fn expired(&self, now: Instant) -> Option<StopReason> {
        let expired = match self.deadline {
            Some(deadline) => now >= deadline,
            None => now.saturating_duration_since(self.started) >= self.options.give_up_after,
        };
        expired.then_some(StopReason::Unreachable)
    }
}
