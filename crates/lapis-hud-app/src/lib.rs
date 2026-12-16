//! The Lapis HUD: achievement and save-sync toasts in a window that takes focus and input only while the
//! user has the quick menu open.
//!
//! [`app`], [`stage`] and [`menu`] work out what is on screen and know nothing of windows;
//! [`render`] turns that into pixels; [`present`] puts the pixels on the desktop.

pub mod app;
pub mod args;
pub mod demo;
pub mod driver;
pub mod hotkey;
pub mod icon;
pub mod link;
pub mod log;
pub mod menu;
pub mod present;
pub mod render;
pub mod signals;
pub mod stage;
pub mod surface;
pub mod sync_text;
