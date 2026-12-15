//! The messages: the `hello` the HUD sends and what the engine says back.

use std::path::PathBuf;

use serde_json::{json, Map, Value};

use crate::config::Token;
use crate::surface::{
    METHOD_HELLO, NOTIFICATION_ACHIEVEMENT_UNLOCKED, NOTIFICATION_RESUMED, NOTIFICATION_SUSPENDED,
};

/// The version of the wire format this crate speaks.
pub const PROTOCOL_VERSION: u64 = 1;
const HELLO_ID: u64 = 1;

/// How few players have an achievement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rarity {
    Common,
    Uncommon,
    Rare,
    UltraRare,
}

impl Rarity {
    fn from_wire(name: &str) -> Option<Self> {
        match name {
            "Common" => Some(Self::Common),
            "Uncommon" => Some(Self::Uncommon),
            "Rare" => Some(Self::Rare),
            "UltraRare" => Some(Self::UltraRare),
            _ => None,
        }
    }
}

/// An achievement the player has just unlocked.
///
/// Beside `apiName` and `unlockedAt` the engine sends what it has stored about the
/// achievement as `name`, `description`, `rarity` and `iconPath`. Each is left out when it
/// isn't known, and is never `null`.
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ServerNotification {
    AchievementUnlocked(AchievementUnlock),
    Suspended,
    Resumed,
}

/// One line from the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Incoming {
    HelloOk {
        protocol_version: u64,
        game_id: String,
    },
    HelloError {
        code: Option<String>,
    },
    Notification(ServerNotification),
    /// Nothing the HUD acts on.
    Ignored,
}

/// The first line to send, with its newline.
pub(crate) fn encode_hello(token: &Token) -> Vec<u8> {
    let hello = json!({
        "jsonrpc": "2.0",
        "id": HELLO_ID,
        "method": METHOD_HELLO,
        "params": {"token": token.expose(), "protocolVersion": PROTOCOL_VERSION},
    });
    let mut line = hello.to_string().into_bytes();
    line.push(b'\n');
    line
}

/// `line` is without its newline; a trailing `\r` is accepted.
pub(crate) fn decode(line: &[u8]) -> Incoming {
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    let Ok(Value::Object(message)) = serde_json::from_slice(line) else {
        return Incoming::Ignored;
    };
    if message.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Incoming::Ignored;
    }
    match message.get("id") {
        Some(id) if id.as_u64() == Some(HELLO_ID) => hello_response(&message),
        Some(_) => Incoming::Ignored,
        None => notification(&message),
    }
}

fn hello_response(message: &Map<String, Value>) -> Incoming {
    if let Some(error) = message.get("error") {
        let code = error.pointer("/data/code").and_then(Value::as_str);
        return Incoming::HelloError {
            code: code.map(str::to_owned),
        };
    }
    let result = message.get("result");
    let version = result.and_then(|r| r.get("protocolVersion")?.as_u64());
    let game_id = result.and_then(|r| r.get("gameId")?.as_str());
    match (version, game_id) {
        (Some(protocol_version), Some(game_id)) => Incoming::HelloOk {
            protocol_version,
            game_id: game_id.to_owned(),
        },
        _ => Incoming::Ignored,
    }
}

fn notification(message: &Map<String, Value>) -> Incoming {
    let told = match message.get("method").and_then(Value::as_str) {
        Some(NOTIFICATION_ACHIEVEMENT_UNLOCKED) => match message.get("params").and_then(unlock) {
            Some(unlock) => ServerNotification::AchievementUnlocked(unlock),
            None => return Incoming::Ignored,
        },
        Some(NOTIFICATION_SUSPENDED) => ServerNotification::Suspended,
        Some(NOTIFICATION_RESUMED) => ServerNotification::Resumed,
        _ => return Incoming::Ignored,
    };
    Incoming::Notification(told)
}

/// Only `apiName` is needed; a member of the wrong type counts as absent.
fn unlock(params: &Value) -> Option<AchievementUnlock> {
    let text = |name: &str| {
        let text = params.get(name).and_then(Value::as_str);
        text.filter(|text| !text.is_empty()).map(str::to_owned)
    };
    Some(AchievementUnlock {
        api_name: text("apiName")?,
        unlocked_at: text("unlockedAt"),
        title: text("name"),
        description: text("description"),
        rarity: text("rarity").and_then(|name| Rarity::from_wire(&name)),
        icon_path: text("iconPath").map(PathBuf::from),
    })
}

#[cfg(test)]
#[path = "protocol_tests.rs"]
mod tests;
