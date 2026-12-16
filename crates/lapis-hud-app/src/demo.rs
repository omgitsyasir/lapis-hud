//! Made-up unlocks and save-sync news, to see the toasts without a game: every kind of
//! unlock, then a finished sync, a failed one and a save conflict.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use lapis_hud_ipc::{
    AchievementUnlock, ClientEvent, Rarity, SavesSync, SyncDataset, SyncState, SyncToast,
    SyncUpdate, ToastContent,
};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Transform};

use crate::app::Msg;
use crate::render::Renderer;
use crate::stage::{Frame, ToastView};

/// A generated icon in the temp folder, removed when dropped.
pub struct Icon(PathBuf);

impl Icon {
    pub fn create() -> io::Result<Self> {
        let name = format!("lapis-hud-demo-{}.png", std::process::id());
        let path = std::env::temp_dir().join(name);
        picture()
            .ok_or_else(|| io::Error::other("can't draw the icon"))?
            .save_png(&path)
            .map_err(io::Error::other)?;
        Ok(Self(path))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        // A leftover in the temp folder does no harm.
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A gold disc on blue.
fn picture() -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(96, 96)?;
    pixmap.fill(Color::from_rgba8(0x4f, 0x7c, 0xff, 0xff));
    let mut paint = Paint::default();
    paint.set_color_rgba8(0xf5, 0xc6, 0x91, 0xff);
    paint.anti_alias = true;
    let disc = PathBuilder::from_circle(48.0, 48.0, 30.0)?;
    let identity = Transform::identity();
    pixmap.fill_path(&disc, &paint, FillRule::Winding, identity, None);
    Some(pixmap)
}

/// One of every kind of toast, then a few more to show how they queue.
pub fn unlocks(icon: &Path) -> Vec<AchievementUnlock> {
    let toast =
        |name: &str, description: &str, rarity, icon_path: Option<&Path>| AchievementUnlock {
            api_name: format!("ACH_{}", name.to_uppercase().replace(' ', "_")),
            title: Some(name.into()),
            description: Some(description.into()),
            rarity,
            icon_path: icon_path.map(Path::to_path_buf),
            ..Default::default()
        };
    let missing = icon.with_extension("missing");
    let (common, uncommon) = (Some(Rarity::Common), Some(Rarity::Uncommon));
    let (rare, ultra) = (Some(Rarity::Rare), Some(Rarity::UltraRare));
    vec![
        toast("First blood", "Win a fight", common, Some(icon)),
        toast("Cartographer", "Reveal the whole map", uncommon, Some(icon)),
        toast(
            "Untouched",
            "Finish a level without being hit",
            rare,
            Some(&missing),
        ),
        toast(
            "The one who walked every road and came back to tell of it",
            "Visit every place in the world, including those that are only open for one \
             night of the year and those that nobody has a reason to go to",
            ultra,
            Some(icon),
        ),
        toast("Homecoming", "Return to where it began", None, Some(icon)),
        AchievementUnlock {
            api_name: "ACH_ONLY_AN_API_NAME".into(),
            ..Default::default()
        },
        toast("Collector", "Own ten hats", common, None),
        toast("Night owl", "Play past midnight", rare, Some(icon)),
    ]
}

/// The saves' sync, as the engine would tell of it: synced, failed, then a conflict.
pub fn sync_events() -> Vec<ClientEvent> {
    let saves = |state, remote: Option<&str>, code: Option<&str>| {
        ClientEvent::SyncStateChanged(SyncUpdate {
            state,
            dataset: Some(SyncDataset::Saves),
            remote: remote.map(str::to_owned),
            code: code.map(str::to_owned),
        })
    };
    vec![
        saves(SyncState::Synced, Some("My bucket"), None),
        saves(SyncState::Error, None, Some("remote.auth-required")),
        ClientEvent::ConflictDetected {
            dataset: SyncDataset::Saves,
        },
    ]
}

/// The toasts [`sync_events`] make.
fn sync_toasts() -> Vec<SyncToast> {
    let toast = |event| match event {
        ClientEvent::SyncStateChanged(update) => Some(SyncToast::Saves(SavesSync {
            state: update.state,
            remote: update.remote,
            code: update.code,
        })),
        ClientEvent::ConflictDetected { dataset } => Some(SyncToast::Conflict { dataset }),
        _ => None,
    };
    sync_events().into_iter().filter_map(toast).collect()
}

/// Sends the unlocks and then the sync news from a thread of their own, then lets go of
/// `inbox`.
pub fn play(inbox: Sender<Msg>, icon: &Path) -> io::Result<()> {
    let unlocks = unlocks(icon);
    let first_sync = unlocks.len();
    let events: Vec<ClientEvent> = unlocks
        .into_iter()
        .map(ClientEvent::AchievementUnlocked)
        .chain(sync_events())
        .collect();
    thread::Builder::new()
        .name("lapis-hud-demo".into())
        .spawn(move || {
            for (place, event) in events.into_iter().enumerate() {
                // Three one by one, then the rest at once; then the sync a second apart.
                let pause = match place {
                    0..=2 => 1000,
                    3 => 2000,
                    _ if place >= first_sync => 1000,
                    _ => 0,
                };
                thread::sleep(Duration::from_millis(pause));
                if inbox.send(Msg::Client(event)).is_err() {
                    return;
                }
            }
        })?;
    Ok(())
}

/// Draws all the unlocks and sync toasts, settled, into a PNG at `file`.
pub fn snapshot(file: &Path) -> Result<(), String> {
    let icon = Icon::create().map_err(|error| format!("can't write the icon: {error}"))?;
    let unlocks = unlocks(icon.path())
        .into_iter()
        .map(ToastContent::Achievement);
    let syncs = sync_toasts().into_iter().map(ToastContent::Sync);
    let toasts = (1..)
        .zip(unlocks.chain(syncs))
        .map(|(id, content)| ToastView {
            id,
            content,
            opacity: 1.0,
            slide: 0.0,
        })
        .collect();
    let rendered = Renderer::new()?.render(&Frame { toasts, menu: None }, 1.0);
    let rendered = rendered.ok_or("nothing to draw")?;
    let saved = rendered.pixmap.save_png(file);
    saved.map_err(|error| format!("can't write the snapshot: {error}"))
}
