//! Emerald Note - a simple note-taking app with an endless page.
//!
//! This file is the "front door". It opens the window, then hands control to
//! `app.rs`.

use emerald_note::app::EmeraldNote;
use emerald_note::fonts::load_fonts;

fn main() -> eframe::Result {
    // Start Sparkle before the event loop; it schedules its own checks and
    // does nothing when the app was not packaged with the bridge.
    emerald_note::updater::start();

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("EmeraldNote")
            .with_inner_size([1400.0, 800.0])
            .with_min_inner_size([640.0, 480.0]),
        ..Default::default()
    };

    eframe::run_native(
        "EmeraldNote",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_fonts(load_fonts());
            Ok(Box::new(EmeraldNote::new(cc)))
        }),
    )
}
