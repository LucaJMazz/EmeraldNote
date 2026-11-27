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
use std::time::Instant;

use block2::RcBlock;
use eframe::egui;
use objc2_app_kit::{NSEvent, NSEventMask, NSEventSubtype, NSEventType, NSWindow};
use objc2_foundation::MainThreadMarker;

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
        let length = (self.tilt_x * self.tilt_x + self.tilt_y * self.tilt_y)
            .sqrt()
            .min(1.0);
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
    // `.lock().unwrap()` takes the lock. `unwrap()` panics if another thread
    // panicked while holding it, which cannot happen here.
    *PEN.lock().unwrap()
}

/// Get the last known pen hover position (in egui screen coordinates).
/// Returns None if no pen position is available.
pub fn last_hover_pos() -> Option<egui::Pos2> {
    let state = PEN.lock().unwrap();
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
        let subtype = event.subtype();

        // DEBUG: Print all mouse/tablet events
        if kind.0 != 0 {
            println!("NSEVENT: type={} subtype={} is_tablet_point={}", kind.0, subtype.0, 
                kind == NSEventType::TabletPoint || subtype == NSEventSubtype::TabletPoint);
        }

        // A "tablet point" is one pen sample: position + pressure + tilt.
        // macOS sends it either as its own event type or as a mouse event
        // whose subtype says "tablet".
        // Only actual tablet events (not mouse echoes) are tablet points.
        let is_tablet_point = kind == NSEventType::TabletPoint;

        if is_tablet_point {
            let tilt = event.tilt();
            let pressure = event.pressure();
            let prev_pressure = {
                let state = PEN.lock().unwrap();
                state.pressure
            };

            // Update global pen state.
            {
                let mut state = PEN.lock().unwrap();
                let first_ever = state.event_type == 0;
                state.pressure = pressure;
                state.tilt_x = tilt.x as f32;
                state.tilt_y = tilt.y as f32;
                state.rotation = event.rotation();
                let now = Instant::now();
                state.last_tablet = Some(now);
                state.event_type = kind.0 as u64;
                state.event_subtype = subtype.0;
                if first_ever {
                    println!(
                        "First tablet event: type {} subtype {} pressure {:.2}",
                        kind.0, subtype.0, pressure
                    );
                }
            }

            // Stroke lifecycle: open when pressure rises from 0, close when it returns to 0.
            if prev_pressure == 0.0 && pressure > 0.0 {
                set_stroke_open(true);
            } else if prev_pressure > 0.0 && pressure == 0.0 {
                set_stroke_open(false);
            }

            // event.locationInWindow() gives screen coordinates in points (bottom-left origin).
            let loc = event.locationInWindow();
            // Get the window and convert to egui coordinates (top-left origin).
            let mtm = MainThreadMarker::new().expect("pen event on main thread");
            let window = match event.window(mtm) {
                Some(w) => w,
                None => {
                    // Tablet event has no window (e.g., proximity), skip this sample.
                    return pointer;
                }
            };
            let egui_pos = pen_pos_to_egui(
                egui::Pos2::new(loc.x as f32, loc.y as f32),
                &window,
                mtm,
            );
            // macOS tilt y is bottom-up; flip to match egui's top-down Y.
            let tilt_y_egui = -tilt.y as f32;
            let sample = RawPenSample {
                pos: egui_pos,
                pressure,
                tilt_x: tilt.x as f32,
                tilt_y: tilt_y_egui,
                rotation: event.rotation(),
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
            let mut state = PEN.lock().unwrap();
            state.event_type = kind.0 as u64;
            state.event_subtype = subtype.0;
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

    println!(
        "Pen bridge installed: listening for macOS tablet events (monitor active: {}).",
        token.is_some()
    );

    // The monitor has to stay alive for as long as the app runs. We never
    // remove it, so we deliberately "forget" these two values instead of
    // dropping them (dropping would remove the monitor).
    std::mem::forget(block);
    std::mem::forget(token);
}
