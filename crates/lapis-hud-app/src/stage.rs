//! How toasts come and go: [`HudState`](lapis_hud_ipc::HudState) says which are on screen,
//! and the stage turns that into positions and opacities over time.

use std::time::Duration;

use lapis_hud_ipc::{Toast, ToastContent};

/// How long a toast takes to come in.
pub const ENTER: Duration = Duration::from_millis(300);
/// How long a toast takes to fade out.
pub const EXIT: Duration = Duration::from_millis(150);
/// How far a toast slides as it comes in, in logical pixels.
pub const SLIDE: f32 = 16.0;

/// One toast as it looks at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct ToastView {
    pub id: u64,
    /// An unlock, or news of the saves' sync.
    pub content: ToastContent,
    /// From 0 to 1.
    pub opacity: f32,
    /// How far right of its place it is, in logical pixels.
    pub slide: f32,
}

/// Everything to draw, top to bottom: the newest toast is last, nearest the corner. While
/// the quick menu is open it is drawn instead of the toasts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Frame {
    pub toasts: Vec<ToastView>,
    pub menu: Option<crate::menu::MenuView>,
}

impl Frame {
    pub fn is_empty(&self) -> bool {
        self.toasts.is_empty() && self.menu.is_none()
    }

    pub fn has_menu(&self) -> bool {
        self.menu.is_some()
    }
}

#[derive(Debug)]
struct Card {
    id: u64,
    content: ToastContent,
    entered: Duration,
    left: Option<Leaving>,
}

/// Where a toast was when it left the screen.
#[derive(Debug, Clone, Copy)]
struct Leaving {
    at: Duration,
    opacity: f32,
    slide: f32,
}

/// The toasts on screen and those still fading.
#[derive(Debug, Default)]
pub struct Stage {
    /// Oldest first.
    cards: Vec<Card>,
    reduced_motion: bool,
}

impl Stage {
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    /// Takes in the toasts that are on screen at `now`, oldest first.
    pub fn sync<'a>(&mut self, visible: impl Iterator<Item = &'a Toast>, now: Duration) {
        let mut shown = Vec::new();
        for toast in visible {
            shown.push(toast.id());
            if !self.cards.iter().any(|card| card.id == toast.id()) {
                self.cards.push(Card {
                    id: toast.id(),
                    content: toast.content().clone(),
                    entered: now,
                    left: None,
                });
            }
        }
        let reduced = self.reduced_motion;
        for card in &mut self.cards {
            if card.left.is_none() && !shown.contains(&card.id) {
                let (opacity, slide) = entering(card.entered, now, reduced);
                card.left = Some(Leaving {
                    at: now,
                    opacity,
                    slide,
                });
            }
        }
        self.drop_faded(now);
    }

    /// What to draw at `now`.
    pub fn frame(&mut self, now: Duration) -> Frame {
        self.drop_faded(now);
        let reduced = self.reduced_motion;
        let toasts = self
            .cards
            .iter()
            .map(|card| {
                let (opacity, slide) = match card.left {
                    Some(left) => {
                        let gone = ease(progress(left.at, now, EXIT));
                        (left.opacity * (1.0 - gone), left.slide)
                    }
                    None => entering(card.entered, now, reduced),
                };
                ToastView {
                    id: card.id,
                    content: card.content.clone(),
                    opacity,
                    slide,
                }
            })
            .collect();
        Frame { toasts, menu: None }
    }

    /// Whether the next frame will differ from this one without anything happening.
    pub fn is_animating(&self, now: Duration) -> bool {
        !self.reduced_motion
            && self
                .cards
                .iter()
                .any(|card| card.left.is_some() || now.saturating_sub(card.entered) < ENTER)
    }

    fn drop_faded(&mut self, now: Duration) {
        let reduced = self.reduced_motion;
        self.cards.retain(|card| {
            card.left
                .is_none_or(|left| !reduced && now.saturating_sub(left.at) < EXIT)
        });
    }
}

/// Opacity and slide of a toast that came in at `entered`.
fn entering(entered: Duration, now: Duration, reduced_motion: bool) -> (f32, f32) {
    if reduced_motion {
        return (1.0, 0.0);
    }
    let shown = ease(progress(entered, now, ENTER));
    (shown, SLIDE * (1.0 - shown))
}

fn progress(since: Duration, now: Duration, length: Duration) -> f32 {
    let passed = now.saturating_sub(since).as_secs_f32();
    (passed / length.as_secs_f32()).min(1.0)
}

/// The CSS `ease` curve, `cubic-bezier(0.25, 0.1, 0.25, 1)`.
fn ease(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let curve = |t: f32, a: f32, b: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    // The curve's x only rises, so halving finds the t for this x.
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..24 {
        let middle = (low + high) / 2.0;
        if curve(middle, 0.25, 0.25) < x {
            low = middle;
        } else {
            high = middle;
        }
    }
    curve((low + high) / 2.0, 0.1, 1.0)
}

#[cfg(test)]
#[path = "stage_tests.rs"]
mod tests;
