//! The timeline of toasts, with a hand-driven clock.

use lapis_hud_ipc::{
    AchievementUnlock, ClientEvent, SyncDataset, SyncState, SyncToast, SyncUpdate, ToastContent,
};

use super::*;
use crate::app::{App, Msg};

fn ms(milliseconds: u64) -> Duration {
    Duration::from_millis(milliseconds)
}

fn unlock(app: &mut App, name: &str, now: Duration) {
    let achievement = AchievementUnlock {
        api_name: name.into(),
        ..Default::default()
    };
    let event = ClientEvent::AchievementUnlocked(achievement);
    app.handle(Msg::Client(event), now);
}

fn names(frame: &Frame) -> Vec<&str> {
    let toasts = frame.toasts.iter();
    toasts
        .map(|t| match &t.content {
            ToastContent::Achievement(unlock) => unlock.api_name.as_str(),
            ToastContent::Sync(_) => "sync",
        })
        .collect()
}

#[test]
fn a_toast_slides_in_stays_and_fades_out() {
    let mut app = App::default();
    unlock(&mut app, "a", ms(0));

    let first = app.frame(ms(0)).0.toasts[0].clone();
    assert_eq!((first.opacity, first.slide), (0.0, SLIDE));
    let middle = app.frame(ms(150)).0.toasts[0].clone();
    assert!(middle.opacity > 0.5 && middle.opacity < 1.0, "{middle:?}");
    assert!(middle.slide > 0.0 && middle.slide < SLIDE / 2.0);
    let held = app.frame(ms(300)).0.toasts[0].clone();
    assert_eq!((held.opacity, held.slide), (1.0, 0.0));

    assert_eq!(app.frame(ms(5_999)).0.toasts[0].opacity, 1.0);
    assert_eq!(app.frame(ms(6_000)).0.toasts[0].opacity, 1.0);
    let fading = app.frame(ms(6_075)).0.toasts[0].opacity;
    assert!(fading > 0.0 && fading < 0.5, "{fading}");
    assert!(app.frame(ms(6_150)).0.is_empty());
    assert!(app.is_idle());
}

#[test]
fn a_fourth_toast_waits_and_comes_in_nearest_the_corner() {
    let mut app = App::default();
    for name in ["a", "b", "c", "d"] {
        unlock(&mut app, name, ms(0));
    }
    assert_eq!(names(&app.frame(ms(1_000)).0), ["a", "b", "c"]);

    // The first three leave together, and the fourth takes a place as they fade.
    let frame = app.frame(ms(6_000)).0;
    assert_eq!(names(&frame), ["a", "b", "c", "d"]);
    assert_eq!(frame.toasts[3].opacity, 0.0);
    assert_eq!(names(&app.frame(ms(6_200)).0), ["d"]);
}

#[test]
fn a_suspended_games_toasts_stay() {
    let mut app = App::default();
    unlock(&mut app, "a", ms(0));
    app.handle(Msg::Client(ClientEvent::Suspended), ms(1_000));

    assert_eq!(app.frame(ms(60_000)).0.toasts[0].opacity, 1.0);

    app.handle(Msg::Client(ClientEvent::Resumed), ms(60_000));
    assert_eq!(names(&app.frame(ms(64_999)).0), ["a"]);
    app.frame(ms(65_000));
    assert!(app.frame(ms(65_200)).0.is_empty());
}

#[test]
fn reduced_motion_has_no_transitions() {
    let mut app = App::default();
    app.set_reduced_motion(true);
    unlock(&mut app, "a", ms(0));

    let (frame, _) = app.frame(ms(0));

    assert_eq!((frame.toasts[0].opacity, frame.toasts[0].slide), (1.0, 0.0));
    assert!(app.frame(ms(6_000)).0.is_empty());
}

#[test]
fn a_sync_toast_enters_and_leaves_like_any_other() {
    let mut app = App::default();
    let update = SyncUpdate {
        state: SyncState::Error,
        dataset: Some(SyncDataset::Saves),
        remote: None,
        code: Some("remote.auth-required".into()),
    };
    app.handle(Msg::Client(ClientEvent::SyncStateChanged(update)), ms(0));
    unlock(&mut app, "a", ms(0));

    let frame = app.frame(ms(0)).0;
    assert_eq!(names(&frame), ["sync", "a"]);
    let ToastContent::Sync(SyncToast::Saves(saves)) = &frame.toasts[0].content else {
        panic!("not a saves toast: {:?}", frame.toasts[0]);
    };
    assert_eq!(saves.code.as_deref(), Some("remote.auth-required"));
    assert_eq!(
        (frame.toasts[0].opacity, frame.toasts[0].slide),
        (0.0, SLIDE)
    );
    assert_eq!(app.frame(ms(300)).0.toasts[0].opacity, 1.0);
    assert_eq!(app.frame(ms(6_000)).0.toasts[0].opacity, 1.0);
    assert!(app.frame(ms(6_075)).0.toasts[0].opacity < 0.5);
    assert!(app.frame(ms(6_150)).0.is_empty());
    assert!(app.is_idle());
}

#[test]
fn the_curve_is_css_ease() {
    assert_eq!((ease(0.0), ease(1.0)), (0.0, 1.0));
    assert!((ease(0.5) - 0.8024).abs() < 0.001, "{}", ease(0.5));
    assert!((ease(0.25) - 0.4085).abs() < 0.001, "{}", ease(0.25));
}
