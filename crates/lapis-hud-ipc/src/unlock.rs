//! An unlocked achievement as the HUD shows it, from either of the two ways the engine tells
//! of one: the `achievementUnlocked` notification and the `recent` list of an
//! `achievementSummary`.

use std::path::PathBuf;

use lapis_ipc_types::{AchievementUnlockedNotice, RecentAchievement};

/// How few players have an achievement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rarity {
    Common,
    Uncommon,
    Rare,
    UltraRare,
}

impl Rarity {
    /// One of the four wire names, else `None`.
    pub fn from_wire(name: &str) -> Option<Self> {
        match name {
            "Common" => Some(Self::Common),
            "Uncommon" => Some(Self::Uncommon),
            "Rare" => Some(Self::Rare),
            "UltraRare" => Some(Self::UltraRare),
            _ => None,
        }
    }
}

/// An achievement the player has unlocked.
///
/// Beside `apiName` and `unlockedAt` the engine sends what it has stored about the
/// achievement as `name`, `description`, `rarity` and `iconPath`. Each is left out when it
/// isn't known; an empty one counts as absent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AchievementUnlock {
    pub api_name: String,
    /// RFC 3339, as the engine wrote it.
    pub unlocked_at: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub rarity: Option<Rarity>,
    /// Untrusted: a renderer must check where it leads before opening it.
    pub icon_path: Option<PathBuf>,
}

impl AchievementUnlock {
    /// The title, or the game's own name for the achievement without one.
    pub fn display_title(&self) -> &str {
        self.title.as_deref().unwrap_or(&self.api_name)
    }

    /// `None` for an empty `apiName`.
    pub(crate) fn from_notice(notice: AchievementUnlockedNotice) -> Option<Self> {
        let details = notice.details;
        Some(Self {
            api_name: filled(Some(notice.api_name))?,
            unlocked_at: filled(Some(notice.unlocked_at)),
            title: filled(details.name),
            description: filled(details.description),
            rarity: details.rarity.as_deref().and_then(Rarity::from_wire),
            icon_path: filled(details.icon_path).map(PathBuf::from),
        })
    }

    /// `None` for an empty `apiName`. A summary carries no description.
    pub(crate) fn from_recent(recent: RecentAchievement) -> Option<Self> {
        Some(Self {
            api_name: filled(Some(recent.api_name))?,
            unlocked_at: filled(Some(recent.unlocked_at)),
            title: filled(recent.name),
            description: None,
            rarity: recent.rarity.as_deref().and_then(Rarity::from_wire),
            icon_path: filled(recent.icon_path).map(PathBuf::from),
        })
    }
}

/// An empty text counts as absent.
pub(crate) fn filled(text: Option<String>) -> Option<String> {
    text.filter(|text| !text.is_empty())
}
