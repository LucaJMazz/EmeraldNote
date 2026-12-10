//! Sparkle auto-update bridge (macOS only).
//!
//! The updater itself is the official [Sparkle](https://sparkle-project.org)
//! framework, linked by a tiny Swift bridge that is shipped inside the app
//! bundle as `Contents/Frameworks/libEmeraldSparkle.dylib`. We load that
//! dylib dynamically so normal `cargo build` / `cargo test` runs do not need
//! Sparkle installed.
//!
//! When the dylib is absent (developer builds, tests, non-macOS) this is a
//! silent no-op for startup. The Settings button reports that updates are only
//! available in the packaged app instead of failing silently.
//!
//! When it is present, Sparkle reads `SUFeedURL`, `SUPublicEDKey`,
//! `SUEnableAutomaticChecks` and the version fields from the app's
//! `Info.plist`, then checks the HTTPS appcast. Sparkle verifies the EdDSA
//! signature of the downloaded archive and never downloads or installs an
//! update without the user's consent.
//!
//! Automatic checks are non-intrusive: Sparkle runs them on its own schedule
//! and only shows UI when a newer, compatible version exists. Network failures
//! are logged by the bridge and shown as one short line in Settings; they never
//! block the editor.

use std::sync::Mutex;

/// Result of the most recent update check, shown in the Settings panel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum UpdateStatus {
    /// Nothing has been checked yet in this run.
    #[default]
    Idle,
    /// Sparkle is talking to its feed.
    Checking,
    /// The installed version is the latest one Sparkle found.
    UpToDate { version: String },
    /// A newer version exists. Sparkle's standard window offers to download it.
    UpdateAvailable { version: String },
    /// The feed could not be read, or the bridge is not packaged.
    Failed { message: String },
}

static STATUS: Mutex<UpdateStatus> = Mutex::new(UpdateStatus::Idle);

/// The current app version, as published in `Cargo.toml` and the bundle.
pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Strip surrounding whitespace and a leading `v` from a version string.
///
/// Sparkle accepts versions such as `v1.2.3` in some places; showing the `v`
/// in the Settings panel would be inconsistent with the version in `Cargo.toml`.
pub fn display_version(version: &str) -> &str {
    let trimmed = version.trim();
    trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed)
}

/// True when `candidate` is a newer version than `current`.
///
/// Versions are compared as dot-separated numbers, not as strings, so
/// `1.10.0` is correctly newer than `1.9.0`. Missing components count as zero,
/// which makes `1.2` and `1.2.0` equal.
pub fn version_is_newer(candidate: &str, current: &str) -> bool {
    let candidate = numeric_components(display_version(candidate));
    let current = numeric_components(display_version(current));
    let length = candidate.len().max(current.len());

    for index in 0..length {
        let candidate_part = candidate.get(index).copied().unwrap_or(0);
        let current_part = current.get(index).copied().unwrap_or(0);
        if candidate_part != current_part {
            return candidate_part > current_part;
        }
    }

    false
}

fn numeric_components(version: &str) -> Vec<u64> {
    version
        .split('.')
        .map(|part| {
            let digits: String = part
                .chars()
                .take_while(|character| character.is_ascii_digit())
                .collect();
            digits.parse().unwrap_or(0)
        })
        .collect()
}

fn set_status(status: UpdateStatus) {
    if let Ok(mut current) = STATUS.lock() {
        *current = status;
    }
}

/// The result of the last check, for the Settings panel.
pub fn status() -> UpdateStatus {
    match STATUS.lock() {
        Ok(current) => current.clone(),
        Err(_) => UpdateStatus::Failed {
            message: "Couldn't read the update status. Please try again.".to_string(),
        },
    }
}

/// Ask Sparkle to run its own user-initiated check.
///
/// This only starts the check; Sparkle downloads and installs asynchronously
/// and always asks first. It is safe to call from the UI thread because the
/// bridge dispatches its work to the main queue.
pub fn check() {
    set_status(UpdateStatus::Checking);

    #[cfg(target_os = "macos")]
    macos::check();

    #[cfg(not(target_os = "macos"))]
    {
        set_status(UpdateStatus::Failed {
            message: "Updates are only available in the macOS app.".to_string(),
        });
    }
}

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

/// Turn one status line from the Swift bridge into an [`UpdateStatus`].
///
/// The bridge sends plain, version-independent text:
/// `checking`, `current`, `incompatible`, `update|<version>`, or `error`.
fn parse_status(text: &str) -> UpdateStatus {
    parse_status_for(text, current_version())
}

fn parse_status_for(text: &str, current: &str) -> UpdateStatus {
    let text = text.trim();

    if text == "checking" {
        return UpdateStatus::Checking;
    }
    if text == "current" {
        return UpdateStatus::UpToDate {
            version: current.to_string(),
        };
    }
    if text == "incompatible" {
        return UpdateStatus::Failed {
            message: "No compatible update is available for this Mac.".to_string(),
        };
    }
    if let Some(version) = text.strip_prefix("update|") {
        let version = display_version(version);
        if version_is_newer(version, current) {
            return UpdateStatus::UpdateAvailable {
                version: version.to_string(),
            };
        }
        return UpdateStatus::UpToDate {
            version: current.to_string(),
        };
    }
    if text == "error" || text.starts_with("error|") {
        return UpdateStatus::Failed {
            message: "Couldn't check for updates. Please check your connection and try again."
                .to_string(),
        };
    }

    UpdateStatus::Idle
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::{c_char, c_int, c_void, CStr, CString};
    use std::os::unix::ffi::OsStrExt;
    use std::sync::{Once, OnceLock};

    use super::{parse_status, set_status, UpdateStatus};

    // dlopen(3) flags from <dlfcn.h>.
    const RTLD_NOW: c_int = 0x2;
    const RTLD_LOCAL: c_int = 0x4;

    type StatusCallback = unsafe extern "C" fn(*const c_char);
    type SetStatusCallback = unsafe extern "C" fn(StatusCallback);
    type CheckFunction = unsafe extern "C" fn();
    type StartFunction = unsafe extern "C" fn();

    unsafe extern "C" {
        fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }

    static START: Once = Once::new();
    static CHECK: OnceLock<CheckFunction> = OnceLock::new();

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

            // The callback has to be registered before Sparkle starts so its
            // delegate can report the first automatic check too.
            if let Some(set_callback) = load_set_callback(handle) {
                unsafe { set_callback(status_callback) };
            } else {
                eprintln!("EmeraldNote: Sparkle bridge is missing the status callback setter");
            }

            let Some(start) = load_start(handle) else {
                eprintln!("EmeraldNote: Sparkle bridge is missing emerald_sparkle_start");
                return;
            };

            if let Some(check) = load_check(handle) {
                // A second call keeps the first successful function.
                let _ = CHECK.set(check);
            } else {
                eprintln!("EmeraldNote: Sparkle bridge is missing emerald_sparkle_check");
            }

            unsafe { start() };
        });
    }

    pub fn check() {
        start();

        match CHECK.get() {
            Some(check) => unsafe { check() },
            None => set_status(UpdateStatus::Failed {
                message: "Updates are only available in the packaged app.".to_string(),
            }),
        }
    }

    /// Receive a status line from Swift and store it for the next UI frame.
    unsafe extern "C" fn status_callback(message: *const c_char) {
        if message.is_null() {
            return;
        }

        // SAFETY: the bridge passes a valid, null-terminated string that lives
        // for the duration of this call.
        let Ok(text) = unsafe { CStr::from_ptr(message) }.to_str() else {
            return;
        };

        set_status(parse_status(text));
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

    fn load_symbol(handle: *mut c_void, name: &str) -> Option<*mut c_void> {
        let name_c = CString::new(name).ok()?;
        let pointer = unsafe { dlsym(handle, name_c.as_ptr()) };
        if pointer.is_null() { None } else { Some(pointer) }
    }

    fn load_start(handle: *mut c_void) -> Option<StartFunction> {
        let pointer = load_symbol(handle, "emerald_sparkle_start")?;
        // SAFETY: the bridge exports this exact C signature.
        Some(unsafe { std::mem::transmute::<*mut c_void, StartFunction>(pointer) })
    }

    fn load_check(handle: *mut c_void) -> Option<CheckFunction> {
        let pointer = load_symbol(handle, "emerald_sparkle_check")?;
        // SAFETY: the bridge exports this exact C signature.
        Some(unsafe { std::mem::transmute::<*mut c_void, CheckFunction>(pointer) })
    }

    fn load_set_callback(handle: *mut c_void) -> Option<SetStatusCallback> {
        let pointer = load_symbol(handle, "emerald_sparkle_set_status_callback")?;
        // SAFETY: the bridge exports this exact C signature.
        Some(unsafe { std::mem::transmute::<*mut c_void, SetStatusCallback>(pointer) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_comparison_is_numeric() {
        assert!(version_is_newer("1.10.0", "1.9.0"));
        assert!(!version_is_newer("1.9.0", "1.10.0"));
        assert!(!version_is_newer("1.9.0", "1.9.0"));
        assert!(version_is_newer("1.9.1", "1.9.0"));
        assert!(version_is_newer("2.0", "1.99.99"));
        assert!(!version_is_newer("1.2.0", "1.2"));
    }

    #[test]
    fn version_comparison_ignores_leading_v() {
        assert_eq!(display_version(" v1.10.0 "), "1.10.0");
        assert!(version_is_newer("v1.10.0", "1.9.0"));
        assert!(!version_is_newer("v1.9.0", "1.10.0"));
        assert!(!version_is_newer("v1.2.3", "1.2.3"));
    }

    #[test]
    fn status_parsing_reports_update_and_current() {
        match parse_status_for("update|1.10.0", "1.9.0") {
            UpdateStatus::UpdateAvailable { version } => assert_eq!(version, "1.10.0"),
            other => panic!("unexpected status: {other:?}"),
        }

        match parse_status_for("current", "1.9.0") {
            UpdateStatus::UpToDate { version } => assert_eq!(version, "1.9.0"),
            other => panic!("unexpected status: {other:?}"),
        }

        assert_eq!(parse_status_for("checking", "1.9.0"), UpdateStatus::Checking);
        assert!(matches!(
            parse_status_for("error", "1.9.0"),
            UpdateStatus::Failed { .. }
        ));
    }

    #[test]
    fn status_parsing_does_not_offer_an_older_version() {
        assert!(matches!(
            parse_status_for("update|1.9.0", "1.9.0"),
            UpdateStatus::UpToDate { .. }
        ));
        assert!(matches!(
            parse_status_for("update|v1.10.0", "1.9.0"),
            UpdateStatus::UpdateAvailable { .. }
        ));
    }
}
