//! Pixels at known places.

use lapis_hud_ipc::{
    AchievementUnlock, Rarity, SavesSync, SyncDataset, SyncState, SyncToast, ToastContent,
};

use super::*;

fn view(id: u64, rarity: Option<Rarity>) -> ToastView {
    ToastView {
        id,
        content: ToastContent::Achievement(AchievementUnlock {
            api_name: "ACH".into(),
            title: Some("First blood".into()),
            description: Some("Win a fight".into()),
            rarity,
            ..Default::default()
        }),
        opacity: 1.0,
        slide: 0.0,
    }
}

fn render(toasts: Vec<ToastView>, scale: f32) -> Rendered {
    let frame = Frame { toasts, menu: None };
    Renderer::new().unwrap().render(&frame, scale).unwrap()
}

fn colour(rendered: &Rendered, x: i32, y: i32) -> (u8, u8, u8, u8) {
    let pixel = rendered.pixmap.pixel(x as u32, y as u32).unwrap();
    let pixel = pixel.demultiply();
    (pixel.red(), pixel.green(), pixel.blue(), pixel.alpha())
}

fn solid(colour: theme::Rgb) -> (u8, u8, u8, u8) {
    (colour.0, colour.1, colour.2, 255)
}

#[test]
fn a_card_has_its_size_at_each_scale() {
    for scale in [1.0, 1.5] {
        let rendered = render(vec![view(1, None)], scale);

        let card = rendered.cards[0];
        let s = |length: f32| (length * scale).round() as u32;
        // Title and one line of description are lower than the icon.
        assert_eq!((card.width, card.height), (s(340.0), s(78.0)));
        assert_eq!(rendered.pixmap.width(), s(24.0 + 340.0 + 16.0));
        assert_eq!(rendered.pixmap.height(), s(16.0 + 78.0 + 16.0));
    }
}

#[test]
fn background_border_and_placeholder_have_their_colours() {
    for scale in [1.0, 1.5] {
        let rendered = render(vec![view(1, None)], scale);
        let card = rendered.cards[0];
        let at = |x: f32, y: f32| {
            let offset = |length: f32| (length * scale) as i32;
            colour(&rendered, card.x + offset(x), card.y + offset(y))
        };

        assert_eq!(at(170.0, 0.0), solid(theme::BORDER_SUBTLE));
        assert_eq!(at(335.0, 39.0), solid(theme::BG_ELEVATED));
        assert_eq!(at(39.0, 39.0), solid(theme::BG_ACTIVE));
    }
}

#[test]
fn outside_the_card_and_its_shadow_is_transparent() {
    let rendered = render(vec![view(1, None)], 1.0);
    let card = rendered.cards[0];

    assert_eq!(colour(&rendered, 0, 0).3, 0);
    // Just below the card there is only shadow.
    let below = colour(&rendered, card.x + 170, card.y + card.height as i32 + 4);
    assert!(below.3 > 0 && below.3 < 110, "{below:?}");
    // The round corner is not the card's colour.
    assert_ne!(
        colour(&rendered, card.x, card.y),
        solid(theme::BORDER_SUBTLE)
    );
}

#[test]
fn each_rarity_has_its_pill_and_no_rarity_has_none() {
    let rarities = [
        Rarity::Common,
        Rarity::Uncommon,
        Rarity::Rare,
        Rarity::UltraRare,
    ];
    let plain = render(vec![view(1, None)], 1.0);
    for rarity in rarities {
        let rendered = render(vec![view(1, Some(rarity))], 1.0);
        let card = rendered.cards[0];

        // 15 to the top, 20 of title, 2, 17 of description, 6, then the pill.
        assert_eq!(card.height, 96, "{rarity:?}");
        let inside = colour(&rendered, card.x + 75 + 4, card.y + 60 + 10);
        assert_eq!(inside, solid(theme::pill(rarity).fill), "{rarity:?}");
    }
    assert_eq!(plain.cards[0].height, 78);
}

#[test]
fn an_api_name_alone_still_makes_a_card() {
    let mut toast = view(1, None);
    toast.content = ToastContent::Achievement(AchievementUnlock {
        api_name: "ACH_X".into(),
        ..Default::default()
    });

    assert_eq!(render(vec![toast], 1.0).cards[0].height, 78);
}

#[test]
fn cards_are_stacked_with_the_newest_at_the_bottom() {
    let rendered = render(vec![view(1, None), view(2, Some(Rarity::Rare))], 1.0);

    let (first, second) = (rendered.cards[0], rendered.cards[1]);
    assert_eq!(second.y, first.y + first.height as i32 + 8);
    let bottom = second.y + second.height as i32;
    assert_eq!(rendered.pixmap.height() as i32 - bottom, 16);
    assert_eq!(rendered.pixmap.width() as i32 - second.x - 340, 16);
}

#[test]
fn opacity_and_slide_move_the_card() {
    let mut faint = view(1, None);
    (faint.opacity, faint.slide) = (0.5, 8.0);
    let rendered = render(vec![faint], 1.0);
    let card = rendered.cards[0];

    assert_eq!(card.x, 32);
    let alpha = colour(&rendered, card.x + 170, card.y + 39).3;
    assert!((126..=129).contains(&alpha), "{alpha}");

    let mut unseen = view(1, None);
    unseen.opacity = 0.0;
    let empty = render(vec![unseen], 1.0);
    assert!(empty.pixmap.pixels().iter().all(|pixel| pixel.alpha() == 0));
}

#[test]
fn a_renderer_forgets_toasts_that_are_gone() {
    let mut renderer = Renderer::new().unwrap();
    let both = Frame {
        toasts: vec![view(1, None), view(2, None)],
        menu: None,
    };
    renderer.render(&both, 1.0).unwrap();
    assert_eq!(renderer.layers.len(), 2);

    assert!(renderer.render(&Frame::default(), 1.0).is_none());
    assert!(renderer.layers.is_empty());
}

fn sync_view(id: u64, toast: SyncToast) -> ToastView {
    ToastView {
        id,
        content: ToastContent::Sync(toast),
        opacity: 1.0,
        slide: 0.0,
    }
}

fn saves(state: SyncState, remote: Option<String>, code: Option<&str>) -> SyncToast {
    SyncToast::Saves(SavesSync {
        state,
        remote,
        code: code.map(str::to_owned),
    })
}

#[test]
fn a_sync_toast_draws_a_card_of_the_same_width() {
    for scale in [1.0, 1.5] {
        let synced = saves(SyncState::Synced, Some("My bucket".into()), None);
        let conflict = SyncToast::Conflict {
            dataset: SyncDataset::Saves,
        };
        let rendered = render(vec![sync_view(1, synced), sync_view(2, conflict)], scale);
        for card in &rendered.cards {
            assert_eq!(card.width, (340.0 * scale).round() as u32);
        }
        // The status disc sits in the middle of the placeholder.
        let card = rendered.cards[0];
        let middle = ((15.0 + 24.0) * scale) as i32;
        let at = |x: f32| colour(&rendered, card.x + (x * scale) as i32, card.y + middle);
        assert_eq!(at(39.0), solid(theme::SUCCESS));
        assert_eq!(at(20.0), solid(theme::BG_ACTIVE));
        let conflict = rendered.cards[1];
        let disc = colour(&rendered, conflict.x + middle, conflict.y + middle);
        assert_eq!(disc, solid(theme::WARN));
    }
}

#[test]
fn an_error_toast_is_drawn_with_a_long_remote_and_code() {
    let remote = "W".repeat(128);
    let code = Some("remote.auth-required");
    let failed = saves(SyncState::Error, Some(remote), code);
    let rendered = render(vec![sync_view(1, failed)], 1.0);
    let card = rendered.cards[0];
    assert_eq!(card.width, 340);
    // At most two lines of description, and no pill: no taller than such an unlock.
    let mut tallest = view(2, None);
    if let ToastContent::Achievement(unlock) = &mut tallest.content {
        unlock.description = Some("word ".repeat(100));
    }
    let tallest = render(vec![tallest], 1.0).cards[0].height;
    assert!(card.height <= tallest, "{} > {tallest}", card.height);
    let middle = 15 + 24;
    let disc = colour(&rendered, card.x + middle, card.y + middle);
    assert_eq!(disc, solid(theme::ERROR));
}
