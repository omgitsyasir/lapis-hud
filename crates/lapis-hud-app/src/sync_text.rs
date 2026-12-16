//! The words for sync toasts and for the quick menu's `Saves` row. Pure: nothing is drawn
//! here, and the remote and code are passed through as they came; the drawing code cleans
//! every text (`render::text::clean`) before it is measured or drawn.

use lapis_hud_ipc::{SavesSync, SyncDataset, SyncState, SyncToast};

/// What colour a sync text is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Success,
    Error,
    Warn,
    Neutral,
}

/// A sync toast's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncLines {
    pub title: String,
    pub description: Option<String>,
    pub tone: Tone,
}

/// What a sync toast says. The conflict's id is never shown.
pub fn toast_lines(toast: &SyncToast) -> SyncLines {
    let lines = |title: &str, description: Option<String>, tone| SyncLines {
        title: title.to_owned(),
        description,
        tone,
    };
    match toast {
        SyncToast::Saves(saves) => {
            let remote = saves.remote.as_deref();
            match saves.state {
                SyncState::Synced => lines(
                    "Saves synced",
                    remote.map(|r| format!("to {r}")),
                    Tone::Success,
                ),
                SyncState::Error => {
                    let description = match (remote, saves.code.as_deref()) {
                        (Some(remote), Some(code)) => Some(format!("{remote}: {code}")),
                        (None, Some(code)) => Some(code.to_owned()),
                        (Some(remote), None) => Some(remote.to_owned()),
                        (None, None) => None,
                    };
                    lines("Save sync failed", description, Tone::Error)
                }
                SyncState::Offline => {
                    let description = remote.map_or_else(
                        || "Offline".to_owned(),
                        |remote| format!("{remote} is offline"),
                    );
                    lines("Saves not synced", Some(description), Tone::Warn)
                }
                // Never toasted, but every state has its words.
                SyncState::Syncing => lines(
                    "Syncing saves",
                    remote.map(|r| format!("to {r}")),
                    Tone::Neutral,
                ),
            }
        }
        SyncToast::Conflict {
            dataset: SyncDataset::Saves,
        } => lines(
            "Save conflict",
            Some("Your saves differ between devices. Resolve it in Lapis.".into()),
            Tone::Warn,
        ),
        SyncToast::Conflict { .. } => lines(
            "Sync conflict",
            Some("Your data differs between devices. Resolve it in Lapis.".into()),
            Tone::Warn,
        ),
    }
}

/// The value of the quick menu's `Saves` row, and its tone.
pub fn status_value(saves: &SavesSync) -> (String, Tone) {
    let remote = saves.remote.as_deref();
    match saves.state {
        SyncState::Syncing => match remote {
            Some(remote) => (format!("Syncing to {remote}\u{2026}"), Tone::Neutral),
            None => ("Syncing\u{2026}".into(), Tone::Neutral),
        },
        SyncState::Synced => match remote {
            Some(remote) => (format!("Synced to {remote}"), Tone::Success),
            None => ("Synced".into(), Tone::Success),
        },
        SyncState::Error => match saves.code.as_deref() {
            Some(code) => (format!("Error: {code}"), Tone::Error),
            None => ("Error".into(), Tone::Error),
        },
        SyncState::Offline => match remote {
            Some(remote) => (format!("Offline ({remote})"), Tone::Warn),
            None => ("Offline".into(), Tone::Warn),
        },
    }
}

#[cfg(test)]
#[path = "sync_text_tests.rs"]
mod tests;
