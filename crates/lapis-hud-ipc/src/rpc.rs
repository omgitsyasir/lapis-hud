//! Matching answers to queries on one connection, and the HUD's own limits.
//!
//! The HUD shares its run's request budget with the game, so it asks little: a burst of
//! [`HUD_BURST`] then one a second, one query of each kind at a time, and none at all for a
//! while after the engine says `ipc.rateLimited`. A `setRunAttribute` also keeps to the
//! engine's own cap for it ([`SET_GAP`] between sends) on top of all that.
//!
//! From IPC 1.3 the client itself asks one `sessionInfo` right after `hello`, the boundary
//! of the arrival notices (`arrival.rs`). It is a quiet query ([`Calls::admit_quiet`]): it
//! takes a token like any other, but its failures answer nobody, unless a menu query of its
//! kind joined it meanwhile.

use std::time::Duration;

use lapis_ipc_types::{
    AchievementSummaryResult, ErrorObject, ScheduledResult, SessionInfoResult,
    SetRunAttributeResult, ATTRIBUTE_REQUESTS_PER_SECOND, METHOD_NOT_FOUND, RATE_LIMITED, REFUSED,
};
use serde_json::Value;
use tokio::time::Instant;

use crate::attributes::RunAttributes;
use crate::query::{AchievementSummary, MenuAnswer, MenuRequestKind, QueryFailure, SessionInfo};

/// Queries that may be sent at once before the pace drops to one per [`REFILL`].
pub(crate) const HUD_BURST: u32 = 5;
pub(crate) const REFILL: Duration = Duration::from_secs(1);
/// Queries waiting for an answer at most.
pub(crate) const MAX_IN_FLIGHT: usize = 8;
/// The pause after an `ipc.rateLimited`, doubled for each one in a row up to the longest.
pub(crate) const COOLDOWN_FIRST: Duration = Duration::from_secs(2);
pub(crate) const COOLDOWN_LONGEST: Duration = Duration::from_secs(30);
/// The least time between two `setRunAttribute`s sent: 100 ms, so at most 10 a second, the
/// engine's own cap per connection, on top of the run budget.
pub(crate) const SET_GAP: Duration =
    Duration::from_millis(1000 / ATTRIBUTE_REQUESTS_PER_SECOND as u64);

/// What to do with a query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Admit {
    /// Send it with this id.
    Send(u64),
    /// Answer it at once without sending it.
    Answer(MenuAnswer),
    /// One of its kind waits already; that one's answer serves.
    Drop,
}

#[derive(Debug)]
struct Waiting {
    id: u64,
    kind: MenuRequestKind,
    deadline: Instant,
    /// Asked by the client itself: a failure answers nobody.
    quiet: bool,
}

/// The queries of one connection.
#[derive(Debug)]
pub(crate) struct Calls {
    timeout: Duration,
    next_id: u64,
    waiting: Vec<Waiting>,
    tokens: u32,
    refilled_at: Instant,
    cooldown_until: Option<Instant>,
    cooldown: Duration,
    /// When the last `setRunAttribute` was sent.
    last_set: Option<Instant>,
}

impl Calls {
    pub(crate) fn new(timeout: Duration, now: Instant) -> Self {
        Self {
            timeout,
            next_id: 1,
            waiting: Vec::new(),
            tokens: HUD_BURST,
            refilled_at: now,
            cooldown_until: None,
            cooldown: Duration::ZERO,
            last_set: None,
        }
    }

    pub(crate) fn admit(&mut self, kind: MenuRequestKind, now: Instant) -> Admit {
        self.admit_as(kind, now, false)
    }

    /// As [`admit`](Self::admit), for a query the client asks by itself: should it fail,
    /// nobody is answered, unless a query of its kind was admitted (merged) meanwhile.
    pub(crate) fn admit_quiet(&mut self, kind: MenuRequestKind, now: Instant) -> Admit {
        self.admit_as(kind, now, true)
    }

    fn admit_as(&mut self, kind: MenuRequestKind, now: Instant, quiet: bool) -> Admit {
        if let Some(waiting) = self.waiting.iter_mut().find(|waiting| waiting.kind == kind) {
            // Someone now waits on that one's answer.
            waiting.quiet &= quiet;
            return Admit::Drop;
        }
        self.refill(now);
        let cooling = self.cooldown_until.is_some_and(|until| now < until);
        let set = kind == MenuRequestKind::SetRunAttribute;
        let too_soon = set
            && self
                .last_set
                .is_some_and(|last| now.saturating_duration_since(last) < SET_GAP);
        if cooling || too_soon || self.tokens == 0 || self.waiting.len() >= MAX_IN_FLIGHT {
            let code = RATE_LIMITED.to_owned();
            return Admit::Answer(failed(kind, QueryFailure::Refused { code }));
        }
        self.tokens -= 1;
        if set {
            self.last_set = Some(now);
        }
        let id = self.next_id;
        self.next_id += 1;
        let deadline = now + self.timeout;
        self.waiting.push(Waiting {
            id,
            kind,
            deadline,
            quiet,
        });
        Admit::Send(id)
    }

    /// When a query may next be admitted: the cooldown's end, else the next token, else the
    /// first deadline when too many wait, else `now`. Called after [`expired`](Self::expired)
    /// at `now` (as the serve loop does), a first deadline it gives is later than `now`.
    pub(crate) fn free_at(&self, now: Instant) -> Instant {
        if let Some(until) = self.cooldown_until.filter(|until| now < *until) {
            return until;
        }
        if self.tokens == 0 {
            return (self.refilled_at + REFILL).max(now);
        }
        if self.waiting.len() >= MAX_IN_FLIGHT {
            return self.next_deadline().unwrap_or(now).max(now);
        }
        now
    }

    /// Whether query `id` waits for its answer.
    pub(crate) fn waits(&self, id: u64) -> bool {
        self.waiting.iter().any(|waiting| waiting.id == id)
    }

    fn refill(&mut self, now: Instant) {
        let gained =
            now.saturating_duration_since(self.refilled_at).as_millis() / REFILL.as_millis();
        let gained = u32::try_from(gained).unwrap_or(u32::MAX);
        if gained == 0 {
            return;
        }
        self.tokens = self.tokens.saturating_add(gained).min(HUD_BURST);
        self.refilled_at = match self.tokens {
            HUD_BURST => now,
            _ => self.refilled_at + REFILL * gained,
        };
    }

    /// Gives up a query that was admitted but could not be sent.
    pub(crate) fn cancel(&mut self, id: u64, failure: QueryFailure) -> Option<MenuAnswer> {
        let at = self.waiting.iter().position(|waiting| waiting.id == id)?;
        let waiting = self.waiting.remove(at);
        heard(waiting.quiet, failed(waiting.kind, failure))
    }

    /// The answer to query `id`, or `None` for an `id` nothing waits for and for a quiet
    /// query's failure.
    pub(crate) fn resolve(
        &mut self,
        id: u64,
        body: Result<Value, ErrorObject>,
        now: Instant,
    ) -> Option<MenuAnswer> {
        let at = self.waiting.iter().position(|waiting| waiting.id == id)?;
        let Waiting { kind, quiet, .. } = self.waiting.remove(at);
        let answer = match body {
            Ok(result) => {
                self.cooldown = Duration::ZERO;
                self.cooldown_until = None;
                answer(kind, result)
            }
            Err(error) => {
                let failure = failure(&error);
                if matches!(&failure, QueryFailure::Refused { code } if code == RATE_LIMITED) {
                    self.cooldown = match self.cooldown {
                        Duration::ZERO => COOLDOWN_FIRST,
                        last => (last * 2).min(COOLDOWN_LONGEST),
                    };
                    self.cooldown_until = Some(now + self.cooldown);
                }
                failed(kind, failure)
            }
        };
        heard(quiet, answer)
    }

    /// When the first waiting query times out.
    pub(crate) fn next_deadline(&self) -> Option<Instant> {
        self.waiting.iter().map(|waiting| waiting.deadline).min()
    }

    /// The queries out of time by `now`, answered.
    pub(crate) fn expired(&mut self, now: Instant) -> Vec<MenuAnswer> {
        let mut answers = Vec::new();
        self.waiting.retain(|waiting| {
            let over = waiting.deadline <= now;
            if over && !waiting.quiet {
                answers.push(failed(waiting.kind, QueryFailure::TimedOut));
            }
            !over
        });
        answers
    }

    /// Every waiting query, answered as lost.
    pub(crate) fn lost(&mut self) -> Vec<MenuAnswer> {
        let waiting = self.waiting.drain(..);
        waiting
            .filter(|waiting| !waiting.quiet)
            .map(|waiting| failed(waiting.kind, QueryFailure::Lost))
            .collect()
    }
}

/// `answer`, unless it is a quiet query's failure.
fn heard(quiet: bool, answer: MenuAnswer) -> Option<MenuAnswer> {
    let failure = matches!(answer, MenuAnswer::Failed { .. });
    (!(quiet && failure)).then_some(answer)
}

pub(crate) fn failed(kind: MenuRequestKind, failure: QueryFailure) -> MenuAnswer {
    MenuAnswer::Failed { kind, failure }
}

fn answer(kind: MenuRequestKind, result: Value) -> MenuAnswer {
    let unexpected = failed(kind, QueryFailure::Unexpected);
    match kind {
        MenuRequestKind::SessionInfo => serde_json::from_value::<SessionInfoResult>(result)
            .map_or(unexpected, |result| {
                MenuAnswer::SessionInfo(SessionInfo::from_wire(result))
            }),
        MenuRequestKind::AchievementSummary => {
            serde_json::from_value::<AchievementSummaryResult>(result)
                .map_or(unexpected, |result| {
                    MenuAnswer::AchievementSummary(AchievementSummary::from_wire(result))
                })
        }
        MenuRequestKind::TakeSnapshot => match serde_json::from_value::<ScheduledResult>(result) {
            Ok(ScheduledResult { scheduled: true }) => MenuAnswer::SnapshotScheduled,
            _ => unexpected,
        },
        MenuRequestKind::SetRunAttribute => serde_json::from_value::<SetRunAttributeResult>(result)
            .map_or(unexpected, |result| {
                MenuAnswer::RunAttributes(RunAttributes::from_map(result.attributes))
            }),
    }
}

fn failure(error: &ErrorObject) -> QueryFailure {
    match (error.code, &error.data) {
        (METHOD_NOT_FOUND, _) => QueryFailure::Unsupported,
        (REFUSED, Some(data)) => QueryFailure::Refused {
            code: data.code.clone(),
        },
        (code, _) => QueryFailure::Refused {
            code: code.to_string(),
        },
    }
}

#[cfg(test)]
#[path = "rpc_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "rpc_attribute_tests.rs"]
mod attribute_tests;
