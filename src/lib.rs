//! Emerald Note - a simple note-taking app with an endless page.
//!
//! This is the library root. The binary in `main.rs` is a thin wrapper around
//! it, and the integration tests use the same public modules.

pub mod app;
pub mod calculator;
pub mod canvas;
pub mod document;
pub mod fonts;
pub mod icons;
pub mod image_item;
pub mod ink;
pub mod paper;
pub mod pdf;
pub mod pen;
pub mod select;
pub mod serde_helpers;
pub mod settings;
pub mod shape;
pub mod sidebar;
pub mod storage;
pub mod text;
pub mod theme;
pub mod transform;
pub mod updater;
