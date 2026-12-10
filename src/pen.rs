//! Reading pen pressure and tilt from macOS.
//!
//! egui and its windowing layer (winit) only give us mouse positions, clicks
//! and scrolls. They do not pass on pen pressure or tilt. So we go one level
//! lower: macOS's AppKit framework keeps a "tablet event" for every pen
//! sample, and we install a small observer ("local event monitor") that copies
//! the pressure and tilt into a global variable our drawing code can read.
//!
//! This file is macOS-specific. That is fine: version 1 is macOS only.

use std::ptr::NonNull;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use block2::RcBlock;
use eframe::egui;
use objc2_app_kit::{NSEvent, NSEventMask, NSEventSubtype, NSEventType, NSWindow};
use objc2_foundation::MainThreadMarker;

/// AppKit only allows `-[NSEvent subtype]` on some event types.
///
/// Asking a tablet event for its subtype throws an Objective-C assertion and
/// aborts the whole app. macOS sends `NSEventTypeTabletProximity` as soon as a
/// pen comes near the tablet, so the first move of a real pen used to crash
/// Emerald Note before the pen even touched the screen.
///
/// The subtype is only needed for mouse events because a tablet can send its
/// pen samples as mouse events with `TabletPoint` in the subtype. The two
/// tablet event types are recognised by their type alone.
fn subtype_is_safe(kind: NSEventType) -> bool {
    matches!(
        kind,
        NSEventType::LeftMouseDown
            | NSEventType::LeftMouseUp
            | NSEventType::LeftMouseDragged
            | NSEventType::RightMouseDragged
            | NSEventType::OtherMouseDragged
            | NSEventType::MouseMoved
            | NSEventType::AppKitDefined
            | NSEventType::SystemDefined
            | NSEventType::ApplicationDefined
            | NSEventType::Periodic
    )
}

/// Read the event subtype only when AppKit says that is allowed.
fn safe_subtype(kind: NSEventType, event: &NSEvent) -> NSEventSubtype {
    if subtype_is_safe(kind) {
        event.subtype()
    } else {
        NSEventSubtype(0)
    }
}

/// Replace a non-finite number with a known-good fallback.
fn finite_or(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

/// Keep pressure inside the range AppKit documents.
///
/// A `NaN` has no meaningful position between 0 and 1, so we keep the last
/// good pressure instead of inventing a pen lift. Infinities are clamped.
fn sanitize_pressure(value: f32, fallback: f32) -> f32 {
    if value.is_nan() {
        finite_or(fallback, 0.0).clamp(0.0, 1.0)
    } else {
        value.clamp(0.0, 1.0)
    }
}

/// Keep tilt inside the documented -1..=1 range. Broken tilt only affects
/// brush width, so zero (upright pen) is a safe replacement.
fn sanitize_tilt(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// Rotation in degrees. A broken value is not useful, so use zero.
fn sanitize_rotation(value: f32) -> f32 {
    finite_or(value, 0.0)
}

/// A position we can actually draw at. A broken position must be dropped:
/// there is no safe place to put the ink.
fn sanitize_position(x: f32, y: f32) -> Option<egui::Pos2> {
    if x.is_finite() && y.is_finite() {
        Some(egui::Pos2::new(x, y))
    } else {
        None
    }
}

/// Do not flood stderr if a tablet sends a burst of broken samples.
static LAST_INVALID_PEN_LOG: Mutex<Option<Instant>> = Mutex::new(None);

fn log_invalid_pen_sample(reason: &str) {
    let now = Instant::now();
    if let Ok(mut last) = LAST_INVALID_PEN_LOG.lock() {
        let should_log = (*last).is_none_or(|t| now.duration_since(t).as_secs_f32() >= 1.0);
        if should_log {
            eprintln!("pen: ignored invalid sample: {reason}");
            *last = Some(now);
        }
    }
}

/// A raw pen sample: position in screen points, pressure, tilt, timestamp.
#[derive(Clone, Copy)]
pub struct RawPenSample {
    pub pos: egui::Pos2,
    pub pressure: f32,
    pub tilt_x: f32,
    pub tilt_y: f32,
    pub rotation: f32,
    pub time: Instant,
}

/// The most recent pen information we have seen.
///
/// `Copy` means this struct is cheap to duplicate (it is just a few numbers),
/// so `read()` can hand out a copy instead of borrowing the global.
#[derive(Clone, Copy)]
pub struct PenState {
    /// 0.0 = not touching, 1.0 = full pressure.
    pub pressure: f32,
    /// Side-to-side tilt, roughly -1.0 ..= 1.0.
    pub tilt_x: f32,
    /// Front-to-back tilt, roughly -1.0 ..= 1.0.
    pub tilt_y: f32,
    /// Rotation of the pen around its own axis, in degrees (0 if unsupported).
    pub rotation: f32,
    /// When we last saw a real tablet event. `None` until the first one.
    pub last_tablet: Option<Instant>,
    /// Raw AppKit event type / subtype, kept for debugging.
    pub event_type: u64,
    pub event_subtype: i16,
}

impl PenState {
    /// `const fn` = a function the compiler can run at compile time. We need
    /// that to build the global below, because statics are set up before the
    /// program starts running.
    const fn empty() -> Self {
        Self {
            pressure: 0.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
            rotation: 0.0,
            last_tablet: None,
            event_type: 0,
            event_subtype: 0,
        }
    }

    /// How far the pen is leaning away from straight up, in degrees.
    ///
    /// AppKit reports tilt as x/y values whose length is the sine of the
    /// angle, so `asin` turns it back into an angle.
    pub fn angle_degrees(&self) -> f32 {
        let tilt_x = finite_or(self.tilt_x, 0.0);
        let tilt_y = finite_or(self.tilt_y, 0.0);
        let length = (tilt_x * tilt_x + tilt_y * tilt_y).sqrt().min(1.0);
        length.asin().to_degrees()
    }

    /// True if we heard from the pen in the last two seconds.
    pub fn is_pen(&self) -> bool {
        self.last_tablet
            .is_some_and(|t| t.elapsed().as_secs_f32() < 2.0)
    }

    /// True if a REAL tablet event arrived within the last 30 ms, or a pen stroke is open.
    /// This is used to distinguish pen-generated mouse events (pen echoes) from
    /// real mouse/trackpad events. A mouse event is a pen echo only if a REAL
    /// tablet event arrived within the last 30 ms, or a pen stroke is currently open.
    pub fn is_pen_echo(&self, stroke_open: bool) -> bool {
        // Pen echo if stroke is open, or REAL tablet event within last 30ms
        if stroke_open {
            return true;
        }
        if let Some(last) = self.last_tablet {
            if last.elapsed().as_millis() < 30 {
                return true;
            }
        }
        false
    }
}

/// The one global copy. A `Mutex` is a lock: it makes sure two threads cannot
/// read and write the value at the same time. `static` = lives for the whole
/// program.
static PEN: Mutex<PenState> = Mutex::new(PenState::empty());

/// Debug: collect every raw tablet event position for visualization.
/// Only active when `debug_collect_samples()` is called.
static RAW_SAMPLES: Mutex<Vec<RawPenSample>> = Mutex::new(Vec::new());
static DEBUG_ENABLED: Mutex<bool> = Mutex::new(false);

/// Stroke sample queue: every pen sample goes here while a stroke is in progress.
/// The drawing code takes all pending samples each frame.
static STROKE_SAMPLES: Mutex<Vec<RawPenSample>> = Mutex::new(Vec::new());

/// Whether a stroke is currently open (pressure > 0).
static STROKE_OPEN: Mutex<bool> = Mutex::new(false);

/// Enable debug collection of raw pen samples.
pub fn debug_enable() {
    if let Ok(mut enabled) = DEBUG_ENABLED.lock() {
        *enabled = true;
    }
}

/// Disable debug collection of raw pen samples.
pub fn debug_disable() {
    if let Ok(mut enabled) = DEBUG_ENABLED.lock() {
        *enabled = false;
    }
}

/// Get and clear the collected raw samples.
pub fn debug_take_samples() -> Vec<RawPenSample> {
    if let Ok(mut samples) = RAW_SAMPLES.lock() {
        std::mem::take(&mut *samples)
    } else {
        Vec::new()
    }
}

/// Take all pending stroke samples. Call once per frame while drawing.
pub fn take_stroke_samples() -> Vec<RawPenSample> {
    if let Ok(mut samples) = STROKE_SAMPLES.lock() {
        std::mem::take(&mut *samples)
    } else {
        Vec::new()
    }
}

/// Mark stroke as open/closed. Called when pressure crosses zero.
pub fn set_stroke_open(open: bool) {
    if let Ok(mut state) = STROKE_OPEN.lock() {
        *state = open;
    }
}

/// Check if a stroke is currently open.
pub fn is_stroke_open() -> bool {
    STROKE_OPEN.lock().map(|s| *s).unwrap_or(false)
}

/// Decide when a pen stroke must be closed even though the "pen lifted" event
/// never arrived (pen left the window, tablet disconnected, or Space panning
/// interrupted the sample stream). The 0.2 second timeout prevents a stroke
/// from staying "open" forever.
pub fn stroke_should_end(
    latest_pressure: Option<f32>,
    stroke_open: bool,
    pen_recent: bool,
    idle: Duration,
) -> bool {
    latest_pressure.is_some_and(|pressure| pressure <= 0.01)
        || !stroke_open
        || !pen_recent
        || idle.as_secs_f32() > 0.2
}

/// Push a sample to the stroke queue if a stroke is open.
fn push_stroke_sample(sample: RawPenSample) {
    if let Ok(open) = STROKE_OPEN.lock() {
        if *open {
            if let Ok(mut samples) = STROKE_SAMPLES.lock() {
                samples.push(sample);
            }
        }
    }
}

/// Convert a macOS window coordinate (bottom-left origin) to egui coordinate (top-left origin).
/// Uses the window's content view bounds height for the flip.
fn pen_pos_to_egui(pos: egui::Pos2, window: &NSWindow, _mtm: MainThreadMarker) -> egui::Pos2 {
    // Get the content view of the window.
    if let Some(content_view) = window.contentView() {
        // contentView.bounds() gives the size in points, origin (0,0) at bottom-left of content.
        let bounds = content_view.bounds();
        let content_height = bounds.size.height as f32;
        // Flip Y: macOS origin is bottom-left, egui origin is top-left.
        egui::Pos2::new(pos.x, content_height - pos.y)
    } else {
        // Fallback: use the window's frame (includes title bar).
        let frame = window.frame();
        let frame_height = frame.size.height as f32;
        egui::Pos2::new(pos.x, frame_height - pos.y)
    }
}

/// Take a snapshot of the latest pen state.
pub fn read() -> PenState {
    // A poisoned lock means another thread panicked while holding it. Drawing
    // can continue with safe defaults; a panic here would turn a single bad
    // event into a lost note.
    PEN.lock().map(|state| *state).unwrap_or(PenState::empty())
}

/// Get the last known pen hover position (in egui screen coordinates).
/// Returns None if no pen position is available.
pub fn last_hover_pos() -> Option<egui::Pos2> {
    let state = PEN.lock().map(|state| *state).unwrap_or(PenState::empty());
    if state.last_tablet.is_some() && state.pressure >= 0.0 {
        // We don't store hover position separately, but we can approximate
        // from the last tablet event. Since we don't store it directly,
        // return None - the app will fall back to pointer position.
        None
    } else {
        None
    }
}

/// Start listening for pen events. Call this once, at startup.
pub fn install() {
    // Disable macOS mouse event coalescing so we receive every pen sample
    // instead of one merged event per screen frame.
    // NSEvent.setMouseCoalescingEnabled(false) is a class method.
    let _ = NSEvent::setMouseCoalescingEnabled(false);

    // Which events we want to be told about. Tablet events are the ones that
    // carry pressure and tilt; the mouse ones are needed because macOS often
    // delivers tablet samples as mouse events with a "tablet" subtype.
    let mask = NSEventMask::LeftMouseDown
        | NSEventMask::LeftMouseUp
        | NSEventMask::LeftMouseDragged
        | NSEventMask::RightMouseDragged
        | NSEventMask::OtherMouseDragged
        | NSEventMask::MouseMoved
        | NSEventMask::TabletPoint
        | NSEventMask::TabletProximity;

    // `RcBlock` wraps a Rust closure so Objective-C can call it. This closure
    // runs on the main thread, once per event, before the event reaches egui.
    let block = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
        let pointer = event.as_ptr();

        // SAFETY: AppKit gives us a valid NSEvent that lives for the duration
        // of this call, and we only use it inside this block.
        let event = unsafe { event.as_ref() };

        let kind = event.r#type();
        // NEVER call this for TabletPoint/TabletProximity: AppKit throws an
        // assertion and aborts the app. The type alone identifies those.
        let subtype = safe_subtype(kind, event);

        // A "tablet point" is one pen sample: position + pressure + tilt.
        // macOS sends it either as its own event type (TabletPoint) or as a mouse event
        // whose subtype says "tablet" (LeftMouseDragged with TabletPoint subtype).
        // Handle BOTH cases.
        let is_tablet_point = kind == NSEventType::TabletPoint
            || subtype == NSEventSubtype::TabletPoint;

        if is_tablet_point {
            let tilt = event.tilt();
            let tilt_x = sanitize_tilt(tilt.x as f32);
            let tilt_y = sanitize_tilt(tilt.y as f32);
            let rotation = sanitize_rotation(event.rotation());
            let raw_pressure = event.pressure();

            // Keep one lock while reading the previous pressure and writing the
            // sanitised sample, so another event cannot slip in between.
            let (prev_pressure, pressure) = {
                let Ok(mut state) = PEN.lock() else {
                    log_invalid_pen_sample("pen state lock is poisoned");
                    return pointer;
                };
                let pressure = sanitize_pressure(raw_pressure, state.pressure);
                let prev = state.pressure;
                state.pressure = pressure;
                state.tilt_x = tilt_x;
                state.tilt_y = tilt_y;
                state.rotation = rotation;
                state.last_tablet = Some(Instant::now());
                state.event_type = kind.0 as u64;
                state.event_subtype = subtype.0;
                (prev, pressure)
            };

            // Stroke lifecycle: open when pressure rises from 0, close when it returns to 0.
            if prev_pressure == 0.0 && pressure > 0.0 {
                set_stroke_open(true);
            } else if prev_pressure > 0.0 && pressure == 0.0 {
                set_stroke_open(false);
            }

            // event.locationInWindow() gives screen coordinates in points (bottom-left origin).
            let loc = event.locationInWindow();
            let Some(raw_pos) = sanitize_position(loc.x as f32, loc.y as f32) else {
                log_invalid_pen_sample("position is not finite");
                return pointer;
            };
            // Get the window and convert to egui coordinates (top-left origin).
            let Some(mtm) = MainThreadMarker::new() else {
                log_invalid_pen_sample("tablet event was not on the main thread");
                return pointer;
            };
            let window = match event.window(mtm) {
                Some(w) => w,
                None => {
                    // Tablet event has no window (e.g., proximity), skip this sample.
                    return pointer;
                }
            };
            let egui_pos = pen_pos_to_egui(raw_pos, &window, mtm);
            let Some(egui_pos) = sanitize_position(egui_pos.x, egui_pos.y) else {
                log_invalid_pen_sample("window position is not finite");
                return pointer;
            };
            // macOS tilt y is bottom-up; flip to match egui's top-down Y.
            let tilt_y_egui = -tilt_y;
            let sample = RawPenSample {
                pos: egui_pos,
                pressure,
                tilt_x,
                tilt_y: tilt_y_egui,
                rotation,
                time: Instant::now(),
            };

            // Push to stroke queue if stroke is open.
            push_stroke_sample(sample);

            // Also push to debug queue if debug enabled.
            if let Ok(enabled) = DEBUG_ENABLED.lock() {
                if *enabled {
                    if let Ok(mut samples) = RAW_SAMPLES.lock() {
                        samples.push(sample);
                    }
                }
            }
        } else if kind == NSEventType::TabletProximity {
            // The pen entered or left the tablet's range. Not needed for
            // drawing, but it tells us a real pen is nearby.
            //
            // Do not call `subtype` here (see `safe_subtype`). This branch is
            // the exact place where the old code aborted on the first pen move.
            let Ok(mut state) = PEN.lock() else {
                log_invalid_pen_sample("pen state lock is poisoned");
                return pointer;
            };
            state.event_type = kind.0 as u64;
            state.event_subtype = NSEventSubtype::TabletProximity.0;
            if event.isEnteringProximity() {
                let now = Instant::now();
                state.last_tablet = Some(now);
            }
        }

        // Returning the same pointer lets the event continue to the rest of
        // the app. Returning null here would swallow it.
        pointer
    });

    // SAFETY: the mask is valid and the block has the required signature.
    let token = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &block) };

    // The monitor has to stay alive for as long as the app runs. We never
    // remove it, so we deliberately "forget" these two values instead of
    // dropping them (dropping would remove the monitor).
    std::mem::forget(block);
    std::mem::forget(token);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtype_is_never_read_for_tablet_events() {
        // This is the regression test for the 0.1.0 crash: asking a tablet
        // proximity event for its subtype made AppKit abort the process.
        assert!(!subtype_is_safe(NSEventType::TabletPoint));
        assert!(!subtype_is_safe(NSEventType::TabletProximity));
        assert!(subtype_is_safe(NSEventType::LeftMouseDragged));
        assert!(subtype_is_safe(NSEventType::MouseMoved));
    }

    #[test]
    fn pressure_is_always_finite_and_in_range() {
        assert_eq!(sanitize_pressure(f32::NAN, 0.4), 0.4);
        assert_eq!(sanitize_pressure(f32::NAN, f32::NAN), 0.0);
        assert_eq!(sanitize_pressure(f32::INFINITY, 0.4), 1.0);
        assert_eq!(sanitize_pressure(f32::NEG_INFINITY, 0.4), 0.0);
        assert_eq!(sanitize_pressure(-2.0, 0.4), 0.0);
        assert_eq!(sanitize_pressure(2.0, 0.4), 1.0);
        assert_eq!(sanitize_pressure(0.35, 0.4), 0.35);
    }

    #[test]
    fn tilt_and_rotation_are_always_finite() {
        assert_eq!(sanitize_tilt(f32::NAN), 0.0);
        assert_eq!(sanitize_tilt(f32::INFINITY), 0.0);
        assert_eq!(sanitize_tilt(4.0), 1.0);
        assert_eq!(sanitize_tilt(-4.0), -1.0);
        assert_eq!(sanitize_rotation(f32::NAN), 0.0);
        assert_eq!(sanitize_rotation(f32::INFINITY), 0.0);
    }

    #[test]
    fn broken_positions_are_dropped_instead_of_drawn() {
        assert!(sanitize_position(10.0, 20.0).is_some());
        assert!(sanitize_position(f32::NAN, 20.0).is_none());
        assert!(sanitize_position(10.0, f32::INFINITY).is_none());
    }

    #[test]
    fn pen_angle_survives_broken_tilt() {
        let mut state = PenState::empty();
        state.tilt_x = f32::NAN;
        state.tilt_y = f32::INFINITY;
        assert_eq!(state.angle_degrees(), 0.0);
    }

    #[test]
    fn a_stroke_that_never_ends_is_closed_by_the_timeout() {
        // No lift event, pressure still high, and no new samples: the old
        // stroke must end after 200 ms instead of staying open forever.
        assert!(!stroke_should_end(
            Some(0.8),
            true,
            true,
            Duration::from_millis(100)
        ));
        assert!(stroke_should_end(
            Some(0.8),
            true,
            true,
            Duration::from_millis(300)
        ));
    }

    #[test]
    fn lifted_or_abandoned_strokes_end_immediately() {
        assert!(stroke_should_end(
            Some(0.0),
            true,
            true,
            Duration::from_millis(10)
        ));
        assert!(stroke_should_end(
            Some(0.8),
            false,
            true,
            Duration::from_millis(10)
        ));
        assert!(stroke_should_end(
            Some(0.8),
            true,
            false,
            Duration::from_millis(10)
        ));
    }
}
