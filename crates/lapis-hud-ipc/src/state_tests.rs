use super::*;
use crate::AchievementUnlock;

const fn secs(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn unlock(name: &str) -> ClientEvent {
    ClientEvent::AchievementUnlocked(AchievementUnlock {
        api_name: name.into(),
        ..Default::default()
    })
}

fn shown(state: &HudState) -> Vec<&str> {
    state
        .visible()
        .map(|toast| match toast.content() {
            ToastContent::Achievement(unlock) => unlock.api_name.as_str(),
            ToastContent::Sync(_) => "sync",
        })
        .collect()
}

fn small() -> HudState {
    HudState::new(HudOptions {
        max_visible: 2,
        max_pending: 2,
        toast_duration: secs(6),
        ..HudOptions::default()
    })
}

#[test]
fn toasts_are_shown_in_order_and_make_room_for_the_next() {
    let mut state = small();
    for (at, name) in ["a", "b", "c"].into_iter().enumerate() {
        state.apply(unlock(name), secs(at as u64));
    }
    assert_eq!(shown(&state), ["a", "b"]);
    assert_eq!(state.pending_len(), 1);
    assert_eq!(state.next_deadline(), Some(secs(6)));

    assert!(!state.tick(secs(5)));
    assert!(state.tick(secs(6)));
    assert_eq!(shown(&state), ["b", "c"]);
    // "c" has its whole time from when it was shown.
    assert_eq!(state.next_deadline(), Some(secs(7)));

    assert!(state.tick(secs(7)));
    assert_eq!(shown(&state), ["c"]);
    assert_eq!(state.next_deadline(), Some(secs(12)));
    assert!(state.tick(secs(12)));
    assert_eq!(shown(&state), [""; 0]);
    assert_eq!(state.next_deadline(), None);
}

#[test]
fn a_full_queue_drops_its_oldest_waiting_toast() {
    let mut state = small();
    for name in ["a", "b", "c", "d", "e"] {
        state.apply(unlock(name), secs(0));
        assert!(state.visible().len() <= 2 && state.pending_len() <= 2);
    }
    assert_eq!(shown(&state), ["a", "b"]);
    assert_eq!(state.dropped(), 1);

    state.tick(secs(6));
    assert_eq!(shown(&state), ["d", "e"]);
}

#[test]
fn ids_are_never_used_twice() {
    let mut state = small();
    state.apply(unlock("a"), secs(0));
    let first = state.visible().next().map(Toast::id);
    state.apply(unlock("a"), secs(10));
    assert_ne!(state.visible().next().map(Toast::id), first);
}

#[test]
fn time_stands_still_for_toasts_while_suspended() {
    let mut state = small();
    state.apply(unlock("a"), secs(0));
    state.apply(ClientEvent::Suspended, secs(2));
    assert!(state.is_suspended());
    assert_eq!(state.next_deadline(), None);

    state.apply(unlock("b"), secs(50));
    assert!(!state.tick(secs(100)));
    assert_eq!(shown(&state), ["a", "b"]);

    state.apply(ClientEvent::Resumed, secs(100));
    assert!(!state.is_suspended());
    assert_eq!(state.next_deadline(), Some(secs(104)));
    state.tick(secs(104));
    assert_eq!(shown(&state), ["b"]);
}

#[test]
fn a_toast_that_runs_out_as_an_event_arrives_is_reported() {
    // The second event changes nothing else, so only the expiry can make it true.
    for event in [ClientEvent::Suspended, ClientEvent::Resumed] {
        let mut state = small();
        state.apply(unlock("a"), secs(0));

        assert!(state.apply(event, secs(7)));

        assert_eq!(shown(&state), [""; 0]);
        assert!(!state.tick(secs(8)));
    }
}

#[test]
fn apply_says_whether_what_is_shown_changed() {
    let mut state = small();
    let connected = ClientEvent::Connected {
        game_id: "game".into(),
        platform: None,
        protocol_minor: None,
    };
    let steps = [
        (connected, true),
        (unlock("a"), true),
        (unlock("b"), true),
        // Waits for room.
        (unlock("c"), false),
        (ClientEvent::Suspended, true),
        (ClientEvent::Suspended, false),
        (ClientEvent::Resumed, true),
        (ClientEvent::Resumed, false),
        (ClientEvent::Disconnected, true),
        (ClientEvent::Disconnected, false),
        (ClientEvent::Stopped(StopReason::Rejected), true),
    ];
    for (step, (event, changed)) in steps.into_iter().enumerate() {
        assert_eq!(state.apply(event, secs(1)), changed, "step {step}");
    }
}

#[test]
fn a_time_in_the_past_passes_no_time() {
    let mut state = small();
    state.apply(unlock("a"), secs(10));
    assert!(!state.tick(secs(1)));
    assert_eq!(state.visible().next().map(Toast::remaining), Some(secs(6)));
    assert_eq!(state.next_deadline(), Some(secs(16)));
}

#[test]
fn the_connection_is_followed() {
    let mut state = HudState::default();
    assert_eq!(state.connection(), &Connection::Connecting);

    let game_id = "game".to_owned();
    let platform = Some("steam".to_owned());
    let connected = ClientEvent::Connected {
        game_id,
        platform,
        protocol_minor: None,
    };
    state.apply(connected, secs(0));
    assert!(matches!(
        state.connection(),
        Connection::Connected { game_id, platform }
            if game_id == "game" && platform.as_deref() == Some("steam")
    ));

    state.apply(unlock("a"), secs(0));
    state.apply(ClientEvent::Suspended, secs(1));
    state.apply(ClientEvent::Disconnected, secs(2));
    assert_eq!(state.connection(), &Connection::Disconnected);
    assert!(!state.is_suspended());
    assert_eq!(shown(&state), ["a"]);
}

#[test]
fn stopping_leaves_nothing_on_screen() {
    let mut state = small();
    for name in ["a", "b", "c"] {
        state.apply(unlock(name), secs(0));
    }
    state.apply(ClientEvent::Stopped(StopReason::Rejected), secs(1));

    assert_eq!(state.visible().len() + state.pending_len(), 0);
    assert_eq!(state.next_deadline(), None);
    let stopped = Connection::Stopped(StopReason::Rejected);
    assert_eq!(state.connection(), &stopped);
}

#[test]
fn a_limit_of_zero_counts_as_one() {
    let mut state = HudState::new(HudOptions {
        max_visible: 0,
        max_pending: 0,
        ..HudOptions::default()
    });
    for name in ["a", "b", "c"] {
        state.apply(unlock(name), secs(0));
    }
    assert_eq!(shown(&state), ["a"]);
    assert_eq!((state.pending_len(), state.dropped()), (1, 1));
}

#[test]
fn held_toasts_keep_their_time() {
    let mut state = small();
    state.apply(unlock("a"), secs(0));
    state.set_held(true);
    assert!(state.is_held());
    assert!(!state.tick(secs(60)));
    assert_eq!(shown(&state), ["a"]);
    assert_eq!(state.next_deadline(), None);

    state.set_held(false);
    assert_eq!(state.next_deadline(), Some(secs(66)));
    assert!(!state.tick(secs(65)));
    assert!(state.tick(secs(66)));
    assert_eq!(shown(&state), [""; 0]);
}

#[test]
fn the_session_log_is_fed_by_apply() {
    let mut state = small();
    assert_eq!(state.session().started_at(), None);
    let connected = ClientEvent::Connected {
        game_id: "game".into(),
        platform: None,
        protocol_minor: None,
    };
    state.apply(connected, secs(5));
    assert_eq!(state.session().started_at(), Some(secs(5)));
    state.apply(unlock("a"), secs(6));
    let recent: Vec<_> = state
        .session()
        .recent()
        .map(|a| a.api_name.clone())
        .collect();
    assert_eq!(recent, ["a"]);
}
