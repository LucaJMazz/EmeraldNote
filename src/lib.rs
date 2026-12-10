//! Emerald Note - a simple note-taking app with an endless page.
//!
//! This is the library root. The binary in `main.rs` is a thin wrapper around
//! it, and the integration tests use the same public modules.

use std::io::Write;

/// Write Rust panics to a small log file that survives the app closing.
///
/// Crash reports from macOS only show the native abort. This file records the
/// Rust panic message, file and line, thread, and a backtrace so the next bug
/// can be found without rebuilding a special binary.
pub fn install_panic_logging() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(String::as_str))
            .unwrap_or("non-string panic payload");
        let location = info
            .location()
            .map(|location| format!("{}:{}", location.file(), location.line()))
            .unwrap_or_else(|| "unknown location".to_string());
        let thread = std::thread::current()
            .name()
            .unwrap_or("<unnamed thread>")
            .to_string();
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0);
        let backtrace = std::backtrace::Backtrace::force_capture();
        let line = format!(
            "[{seconds}] thread '{thread}' panicked at {location}: {message}\n{backtrace}\n"
        );

        if let Some(home) = dirs::home_dir() {
            let directory = home.join("Library/Logs/Emerald Note");
            if std::fs::create_dir_all(&directory).is_ok() {
                if let Ok(mut file) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(directory.join("panic.log"))
                {
                    let _ = file.write_all(line.as_bytes());
                }
            }
        }

        // Keep the usual terminal output as well.
        previous(info);
    }));
}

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
