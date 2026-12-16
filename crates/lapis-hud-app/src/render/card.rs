//! One toast's card: an unlock, or news of the saves' sync, in the same frame.

use std::path::Path;

use lapis_hud_ipc::{AchievementUnlock, SyncToast, ToastContent};
use tiny_skia::{FillRule, PathBuilder, Pixmap, PixmapPaint, Stroke, Transform};

use super::text::{clean, Fonts, Weight};
use super::{paint, rounded_rect, theme};
use crate::icon;
use crate::sync_text::{toast_lines, Tone};

/// What goes in the icon's place.
pub(super) enum CardIcon<'a> {
    /// An achievement's picture, if it has one that can be read.
    Picture(Option<&'a Path>),
    /// A sync toast's status: a disc of this colour on the placeholder.
    Status(theme::Rgb),
}

/// What a card shows, whatever it is about. Texts are cleaned when drawn.
pub(super) struct CardContent<'a> {
    pub(super) title: String,
    pub(super) description: Option<String>,
    pub(super) pill: Option<theme::Pill>,
    pub(super) icon: CardIcon<'a>,
}

impl<'a> CardContent<'a> {
    pub(super) fn of(content: &'a ToastContent) -> Self {
        match content {
            ToastContent::Achievement(achievement) => Self::achievement(achievement),
            ToastContent::Sync(toast) => Self::sync(toast),
        }
    }

    fn achievement(achievement: &'a AchievementUnlock) -> Self {
        Self {
            title: achievement.display_title().to_owned(),
            description: achievement.description.clone(),
            pill: achievement.rarity.map(theme::pill),
            icon: CardIcon::Picture(achievement.icon_path.as_deref()),
        }
    }

    fn sync(toast: &SyncToast) -> Self {
        let lines = toast_lines(toast);
        let colour = match lines.tone {
            Tone::Success => theme::SUCCESS,
            Tone::Error => theme::ERROR,
            Tone::Warn => theme::WARN,
            Tone::Neutral => theme::TEXT_MUTED,
        };
        Self {
            title: lines.title,
            description: lines.description,
            pill: None,
            icon: CardIcon::Status(colour),
        }
    }
}

/// A card of `content` at `scale`, without its shadow.
pub(super) fn draw(fonts: &Fonts, content: &CardContent, scale: f32) -> Option<Pixmap> {
    let s = |length: f32| length * scale;
    let text_x = s(theme::BORDER + theme::PADDING + theme::ICON_SIZE + theme::ICON_GAP);
    let text_width = s(theme::CARD_WIDTH - theme::BORDER - theme::PADDING) - text_x;

    let title = clean(&content.title);
    let title = fonts.ellipsize(&title, Weight::SemiBold, s(theme::TITLE_SIZE), text_width);
    let description = content.description.as_deref().map(clean);
    let description = description.map_or_else(Vec::new, |text| {
        let size = s(theme::DESCRIPTION_SIZE);
        fonts.wrap(&text, Weight::Regular, size, text_width, 2)
    });
    let pill = content.pill;

    let mut text_height = theme::TITLE_LINE;
    if !description.is_empty() {
        let lines = description.len() as f32;
        text_height += theme::DESCRIPTION_GAP + lines * theme::DESCRIPTION_LINE;
    }
    if pill.is_some() {
        text_height += theme::PILL_GAP + theme::PILL_HEIGHT;
    }
    let inset = theme::BORDER + theme::PADDING;
    let height = 2.0 * inset + text_height.max(theme::ICON_SIZE);

    let width = s(theme::CARD_WIDTH).round();
    let height = s(height).round();
    let mut card = Pixmap::new(width as u32, height as u32)?;
    let identity = Transform::identity();
    let fill = |card: &mut Pixmap, (x, y, w, h): (f32, f32, f32, f32), radius, colour| {
        if let Some(path) = rounded_rect(x, y, w, h, radius) {
            card.fill_path(
                &path,
                &paint(colour, 1.0),
                FillRule::Winding,
                identity,
                None,
            );
        }
    };

    let border = s(theme::BORDER).round().max(1.0);
    let outer = (0.0, 0.0, width, height);
    fill(&mut card, outer, s(theme::RADIUS), theme::BORDER_SUBTLE);
    let inner = (border, border, width - 2.0 * border, height - 2.0 * border);
    fill(
        &mut card,
        inner,
        s(theme::RADIUS) - border,
        theme::BG_ELEVATED,
    );

    let corner = s(inset).round();
    let side = s(theme::ICON_SIZE).round();
    let radius = s(theme::ICON_RADIUS);
    let (picture, status) = match content.icon {
        CardIcon::Picture(path) => {
            let picture = path.and_then(|path| icon::load(path, side as u32, radius));
            (picture, None)
        }
        CardIcon::Status(colour) => (None, Some(colour)),
    };
    match picture {
        Some(picture) => {
            let at = corner as i32;
            let plain = PixmapPaint::default();
            card.draw_pixmap(at, at, picture.as_ref(), &plain, identity, None);
        }
        None => {
            let place = (corner, corner, side, side);
            fill(&mut card, place, radius, theme::BG_ACTIVE);
        }
    }
    if let Some(colour) = status {
        let middle = corner + side / 2.0;
        let disc = PathBuilder::from_circle(middle, middle, s(theme::STATUS_DOT) / 2.0);
        if let Some(disc) = disc {
            let tone = paint(colour, 1.0);
            card.fill_path(&disc, &tone, FillRule::Winding, identity, None);
        }
    }

    let mut top = inset;
    let at = |top: f32| (text_x, s(top));
    fonts.draw(
        &mut card,
        &title,
        Weight::SemiBold,
        s(theme::TITLE_SIZE),
        theme::TEXT_PRIMARY,
        at(top),
        s(theme::TITLE_LINE),
    );
    top += theme::TITLE_LINE;
    if !description.is_empty() {
        top += theme::DESCRIPTION_GAP;
    }
    for line in &description {
        fonts.draw(
            &mut card,
            line,
            Weight::Regular,
            s(theme::DESCRIPTION_SIZE),
            theme::TEXT_MUTED,
            at(top),
            s(theme::DESCRIPTION_LINE),
        );
        top += theme::DESCRIPTION_LINE;
    }
    if let Some(pill) = pill {
        top += theme::PILL_GAP;
        let size = s(theme::PILL_SIZE);
        let label_width = fonts.width(pill.label, Weight::Medium, size);
        let (x, y) = at(top);
        let pill_width = label_width + 2.0 * s(theme::PILL_SIDE);
        let pill_height = s(theme::PILL_HEIGHT);
        fill(
            &mut card,
            (x, y, pill_width, pill_height),
            pill_height / 2.0,
            pill.fill,
        );
        // The stroke's middle is half a border in, so that all of it is inside.
        let half = border / 2.0;
        let outline = rounded_rect(
            x + half,
            y + half,
            pill_width - border,
            pill_height - border,
            (pill_height - border) / 2.0,
        );
        if let Some(outline) = outline {
            let stroke = Stroke {
                width: border,
                ..Stroke::default()
            };
            let tone = paint(pill.border, theme::PILL_BORDER_ALPHA);
            card.stroke_path(&outline, &tone, &stroke, identity, None);
        }
        let text_at = (x + s(theme::PILL_SIDE), y);
        fonts.draw(
            &mut card,
            pill.label,
            Weight::Medium,
            size,
            pill.text,
            text_at,
            pill_height,
        );
    }
    Some(card)
}
