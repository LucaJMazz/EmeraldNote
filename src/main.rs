//! Emerald Note - a simple note-taking app with an endless page.
//!
//! This file is the "front door". It opens the window, then hands control to
//! `app.rs`.

// `mod ...;` tells Rust: "there is another file in src/ that belongs to this
// program". Without these lines the compiler would never look at those files.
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

use app::EmeraldNote;
use fonts::load_fonts;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Emerald Note")
            .with_inner_size([1400.0, 800.0])
            .with_min_inner_size([640.0, 480.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Emerald Note",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_fonts(load_fonts());
            Ok(Box::new(EmeraldNote::new(cc)))
        }),
    )
}
