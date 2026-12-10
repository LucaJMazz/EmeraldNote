//! Emerald Note - a simple note-taking app with an endless page.
//!
//! This file is the "front door". It opens the window, then hands control to
//! `app.rs`.

use emerald_note::app::EmeraldNote;
use emerald_note::fonts::load_fonts;
use emerald_note::icons;

fn main() -> eframe::Result {
    // Record Rust panics with file, line and backtrace. macOS's own crash
    // reports only show the final native abort.
    emerald_note::install_panic_logging();

    // Start Sparkle before the event loop; it schedules its own checks and
    // does nothing when the app was not packaged with the bridge.
    emerald_note::updater::start();

    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title("Emerald Note")
        .with_inner_size([1400.0, 800.0])
        .with_min_inner_size([640.0, 480.0]);

    // eframe can set the native macOS application icon at runtime. This is the
    // only way to get the right Dock icon when running the bare binary with
    // `cargo run`; when bundled, it matches the icon in Info.plist.
    if let Some(icon) = icons::logo_icon_data() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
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
