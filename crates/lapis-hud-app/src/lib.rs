//! The Lapis HUD: achievement toasts in a window that never takes focus or input.
//!
//! [`app`] and [`stage`] work out what is on screen and know nothing of windows;
//! [`render`] turns that into pixels; [`present`] puts the pixels on the desktop.

pub mod app;
pub mod args;
pub mod demo;
pub mod driver;
pub mod icon;
pub mod link;
pub mod log;
pub mod present;
pub mod render;
pub mod signals;
pub mod stage;
pub mod surface;
