//! The `private` switch through [`MenuAnswers`] and [`QuickMenu`], as the menu sees it.

use std::time::Duration;

use super::*;
use crate::query::{MenuAnswer, MenuRequestKind, SessionInfo};
use crate::{
    ClientEvent, HudOptions, HudState, MenuAnswers, NoQueries, QuickMenu, QuickMenuSource,
    SnapshotState,
};

const SET: MenuRequestKind = MenuRequestKind::SetRunAttribute;

fn live() -> HudState {
    let mut hud = HudState::new(HudOptions::default());
    let connected = ClientEvent::Connected {
        game_id: "game-1".into(),
        platform: None,
        protocol_minor: Some(3),
    };
    hud.apply(connected, Duration::ZERO);
    hud
}

fn attributes(pairs: &[(&str, &str)]) -> RunAttributes {
    pairs.iter().copied().collect()
}

fn info(attributes: Option<RunAttributes>) -> MenuAnswer {
    MenuAnswer::SessionInfo(SessionInfo {
        started_at: String::new(),
        playtime: Duration::ZERO,
        total_playtime: Duration::ZERO,
        game_name: None,
        game_icon_path: None,
        attributes,
    })
}

fn failed(kind: MenuRequestKind, failure: QueryFailure) -> MenuAnswer {
    MenuAnswer::Failed { kind, failure }
}

/// Answers that can ask everything, on a connection of minor `minor`.
fn answers(minor: Option<u32>) -> MenuAnswers {
    let mut answers = MenuAnswers::new(|_| true);
    answers.connected(minor);
    answers
}

fn switch(answers: &MenuAnswers) -> Option<PrivateSwitch> {
    QuickMenu::build(&live(), answers, Duration::ZERO).private
}

fn shown(private: Fetched<bool>, state: SwitchState) -> Option<PrivateSwitch> {
    Some(PrivateSwitch { private, state })
}

fn set(value: Option<&str>) -> Option<MenuRequest> {
    Some(MenuRequest::SetRunAttribute {
        key: "private".into(),
        value: value.map(str::to_owned),
    })
}

#[test]
fn hidden_without_an_engine_of_ipc_1_3() {
    let mut none = MenuAnswers::new(|kind| NoQueries.supports(kind));
    none.connected(Some(3));
    assert_eq!(switch(&none), None);
    assert_eq!(switch(&MenuAnswers::new(|_| true)), None, "never connected");
    for minor in [None, Some(2)] {
        let mut answers = answers(minor);
        assert_eq!(switch(&answers), None, "{minor:?}");
        answers.apply(info(Some(attributes(&[]))));
        assert_eq!(answers.private_requested(), None, "{minor:?}");
    }
    let mut answers = answers(Some(3));
    answers.apply(info(Some(attributes(&[]))));
    let offline = HudState::new(HudOptions::default());
    let menu = QuickMenu::build(&offline, &answers, Duration::ZERO);
    assert_eq!(menu.private, None, "not connected");
}

#[test]
fn loading_then_known_from_session_info() {
    let mut answers = answers(Some(4));
    assert_eq!(
        switch(&answers),
        shown(Fetched::Loading, SwitchState::Ready)
    );
    assert_eq!(answers.private_requested(), None);
    answers.apply(info(Some(attributes(&[]))));
    assert_eq!(
        switch(&answers),
        shown(Fetched::Known(false), SwitchState::Ready)
    );
    answers.apply(info(Some(attributes(&[("private", "true")]))));
    assert_eq!(
        switch(&answers),
        shown(Fetched::Known(true), SwitchState::Ready)
    );
    for value in ["false", "yes", "TRUE"] {
        answers.apply(info(Some(attributes(&[("private", value)]))));
        let off = shown(Fetched::Known(false), SwitchState::Ready);
        assert_eq!(switch(&answers), off, "{value}");
    }
}

#[test]
fn unavailable_when_session_info_has_no_attributes_or_fails() {
    let mut answers = answers(Some(3));
    answers.apply(info(None));
    let unavailable = shown(Fetched::Unavailable, SwitchState::Ready);
    assert_eq!(switch(&answers), unavailable);
    assert_eq!(answers.private_requested(), None);

    let mut answers = self::answers(Some(3));
    answers.apply(failed(MenuRequestKind::SessionInfo, QueryFailure::TimedOut));
    assert_eq!(switch(&answers), unavailable);
    // A later map makes it known again.
    answers.attributes_changed(attributes(&[]));
    assert_eq!(
        switch(&answers),
        shown(Fetched::Known(false), SwitchState::Ready)
    );
}

#[test]
fn flipping_asks_once_and_the_answer_settles_it() {
    let mut answers = answers(Some(3));
    answers.apply(info(Some(attributes(&[]))));
    assert_eq!(answers.private_requested(), set(Some("true")));
    assert_eq!(answers.private_requested(), None, "one at a time");
    let requested = shown(Fetched::Known(false), SwitchState::Requested);
    assert_eq!(switch(&answers), requested);
    answers.apply(MenuAnswer::RunAttributes(attributes(&[(
        "private", "true",
    )])));
    assert_eq!(
        switch(&answers),
        shown(Fetched::Known(true), SwitchState::Ready)
    );
    assert_eq!(answers.private_requested(), set(None));
}

#[test]
fn refusals_and_silence_keep_the_engines_value() {
    let mut answers = answers(Some(3));
    answers.apply(info(Some(attributes(&[("private", "true")]))));
    answers.private_requested();
    answers.apply(failed(
        SET,
        QueryFailure::Refused {
            code: "run.invalidAttribute".into(),
        },
    ));
    let refused = SwitchState::Refused {
        code: "run.invalidAttribute".into(),
    };
    assert_eq!(switch(&answers), shown(Fetched::Known(true), refused));
    for failure in [QueryFailure::TimedOut, QueryFailure::Lost] {
        assert!(answers.private_requested().is_some());
        answers.apply(failed(SET, failure.clone()));
        let silent = shown(Fetched::Known(true), SwitchState::NoAnswer);
        assert_eq!(switch(&answers), silent, "{failure:?}");
    }
    assert!(answers.private_requested().is_some());
    answers.private_not_sent();
    assert_eq!(switch(&answers).unwrap().state, SwitchState::NoAnswer);
}

#[test]
fn a_change_while_asked_updates_the_value_and_keeps_waiting() {
    let mut answers = answers(Some(3));
    answers.apply(info(Some(attributes(&[]))));
    answers.private_requested();
    answers.attributes_changed(attributes(&[("private", "true")]));
    let waiting = shown(Fetched::Known(true), SwitchState::Requested);
    assert_eq!(switch(&answers), waiting);
}

#[test]
fn a_reconnect_forgets_the_value_and_a_waiting_flip() {
    let mut answers = answers(Some(3));
    answers.apply(info(Some(attributes(&[("private", "true")]))));
    answers.private_requested();
    answers.connected(Some(3));
    assert_eq!(
        switch(&answers),
        shown(Fetched::Loading, SwitchState::NoAnswer)
    );
    assert_eq!(answers.private_requested(), None);
}

#[test]
fn an_engine_without_the_method_hides_only_the_switch() {
    let mut answers = answers(Some(3));
    answers.apply(info(Some(attributes(&[]))));
    answers.private_requested();
    answers.apply(failed(SET, QueryFailure::Unsupported));
    assert_eq!(switch(&answers), None);
    assert_eq!(answers.private_requested(), None);
    let menu = QuickMenu::build(&live(), &answers, Duration::ZERO);
    assert_eq!(menu.total_playtime, Fetched::Known(Duration::ZERO));
    assert_eq!(menu.progress, Fetched::Loading);
    assert_eq!(menu.snapshot, SnapshotState::Ready);
    // Until the next connection.
    answers.connected(Some(3));
    assert_eq!(
        switch(&answers),
        shown(Fetched::Loading, SwitchState::Ready)
    );
}
