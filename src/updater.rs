//! Sparkle auto-update bridge (macOS only).
//!
//! The updater itself is the official [Sparkle](https://sparkle-project.org)
//! framework, linked by a tiny Swift bridge that is shipped inside the app
//! bundle as `Contents/Frameworks/libEmeraldSparkle.dylib`. We load that
//! dylib dynamically so normal `cargo build` / `cargo test` runs do not need
//! Sparkle installed.
//!
//! When the dylib is absent (developer builds, tests, non-macOS) this is a
//! silent no-op. When it is present, Sparkle reads `SUFeedURL`,
//! `SUPublicEDKey`, `SUEnableAutomaticChecks` and the version fields from the
//! app's `Info.plist`, then checks the HTTPS appcast in the background.
//!
//! Update checks are intentionally non-intrusive: Sparkle runs them on its
//! own schedule and only shows UI when a newer, compatible version exists.
//! Network failures are handled by Sparkle and logged through its delegate;
//! they never block the editor.

/// Start the Sparkle updater if the bridge is bundled. Safe to call more than
/// once; only the first call does anything.
pub fn start() {
    #[cfg(target_os = "macos")]
    macos::start();

    #[cfg(not(target_os = "macos"))]
    {
        // Sparkle is macOS-only. Other platforms simply have no updater.
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::{c_char, c_int, c_void, CString};
    use std::os::unix::ffi::OsStrExt;
    use std::sync::Once;

    // dlopen(3) flags from <dlfcn.h>.
    const RTLD_NOW: c_int = 0x2;
    const RTLD_LOCAL: c_int = 0x4;

    unsafe extern "C" {
        fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }

    static START: Once = Once::new();

    pub fn start() {
        START.call_once(|| {
            let Some(library) = find_bridge() else {
                // Normal for `cargo run`: the bridge only exists in a packaged
                // .app. Stay quiet so development output is not noisy.
                return;
            };

            let Ok(library_c) = CString::new(library.as_os_str().as_bytes()) else {
                return;
            };

            // The bridge must stay loaded for the whole process lifetime, so
            // the handle is intentionally never closed.
            let handle = unsafe { dlopen(library_c.as_ptr(), RTLD_NOW | RTLD_LOCAL) };
            if handle.is_null() {
                eprintln!(
                    "EmeraldNote: could not load the Sparkle bridge at {}",
                    library.display()
                );
                return;
            }

            let symbol = CString::new("emerald_sparkle_start").expect("static symbol name");
            let function = unsafe { dlsym(handle, symbol.as_ptr()) };
            if function.is_null() {
                eprintln!("EmeraldNote: Sparkle bridge is missing emerald_sparkle_start");
                return;
            }

            // SAFETY: the bridge exports this exact C signature.
            let start: unsafe extern "C" fn() = unsafe { std::mem::transmute(function) };
            unsafe { start() };
        });
    }

    /// `Contents/Frameworks/libEmeraldSparkle.dylib`, next to the executable.
    fn find_bridge() -> Option<std::path::PathBuf> {
        let executable = std::env::current_exe().ok()?;
        let macos_dir = executable.parent()?;
        let candidates = [
            macos_dir.join("../Frameworks/libEmeraldSparkle.dylib"),
            macos_dir.join("libEmeraldSparkle.dylib"),
        ];

        candidates.into_iter().find(|path| path.is_file())
    }
}
