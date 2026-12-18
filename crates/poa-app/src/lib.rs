//! Path of Assistant desktop UI built on Rune.

#![forbid(unsafe_code)]

pub mod app;
pub mod bridge;
pub mod icons;
pub mod state;
pub mod theme;
pub mod views;

pub use app::{app, spec};
