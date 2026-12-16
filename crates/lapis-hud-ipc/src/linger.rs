//! How long the HUD may stay up after the run's connection has closed, to finish showing the
//! sync toasts of the clean-up after the game.
//!
//! `lapis-companion.md` (Lifecycle) has lapis-core stop a companion 5 s after the run's
//! connections close, and never later than 15 s after the game's exit. The HUD sees neither
//! the close nor the exit itself, only the end of its own connection, a little after the
//! engine closed it; so it measures from there and keeps a margin:
//!
//! - the sync after an exit is capped at 10 s, and core flushes queued lines for up to 1 s
//!   before closing (`lapis-rpc`'s write linger), so the connections close by exit + 11 s;
//!   the 15 s cap then leaves as little as 4 s after the close, not 5 s;
//! - ending 1 s inside that still leaves time for the window to go away.
//!
//! Hence [`POST_EXIT_LINGER`]: [`COMPANION_GRACE`] less [`LINGER_MARGIN`], 3 s.

use std::time::Duration;

/// How long lapis-core lets a companion run after the run's connections close.
pub const COMPANION_GRACE: Duration = Duration::from_secs(5);
/// What the HUD keeps of that grace for itself: the 15 s-after-exit cap can take 1 s of it,
/// and ending takes time.
pub const LINGER_MARGIN: Duration = Duration::from_secs(2);
/// How long after its connection closed the HUD may stay up for sync toasts.
pub const POST_EXIT_LINGER: Duration = COMPANION_GRACE.saturating_sub(LINGER_MARGIN);

/// When the HUD must be gone, on the caller's clock: `linger` after `closed_at`.
pub fn linger_deadline(closed_at: Duration, linger: Duration) -> Duration {
    closed_at.saturating_add(linger)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_linger_ends_inside_the_companion_grace() {
        assert_eq!(POST_EXIT_LINGER + LINGER_MARGIN, COMPANION_GRACE);
        assert_eq!(POST_EXIT_LINGER, Duration::from_secs(3));
        // The 15 s cap can take 1 s of the grace; ending needs some of the rest.
        assert!(LINGER_MARGIN > Duration::from_secs(1));
    }

    #[test]
    fn linger_deadline_saturates() {
        let ten = Duration::from_secs(10);
        assert_eq!(
            linger_deadline(ten, POST_EXIT_LINGER),
            Duration::from_secs(13)
        );
        assert_eq!(linger_deadline(Duration::MAX, ten), Duration::MAX);
    }
}
