//! The camera: the maths that turns "world" coordinates into screen pixels.
//!
//! The page is endless, so it has no pixels of its own. Instead we keep a
//! camera that says "which point of the page is in the middle of the window,
//! and how far in are we zoomed". Everything else is a multiplication.

use eframe::egui::{Pos2, Rect, Vec2};

use crate::serde_helpers::{deserialize_pos2, serialize_pos2};

/// How far out you can zoom (10%) and how far in (800%).
pub const MIN_ZOOM: f32 = 0.1;
pub const MAX_ZOOM: f32 = 8.0;

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct Camera {
    /// The point of the page shown in the middle of the window.
    #[serde(
        serialize_with = "serialize_pos2",
        deserialize_with = "deserialize_pos2"
    )]
    pub center: Pos2,
    /// 1.0 = 100% (one page unit = one screen point).
    pub zoom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            center: Pos2::ZERO,
            zoom: 1.0,
        }
    }
}

impl Camera {
    /// Page coordinates -> screen coordinates.
    pub fn world_to_screen(&self, world: Pos2, viewport: Rect) -> Pos2 {
        viewport.center() + (world - self.center) * self.zoom
    }

    /// Screen coordinates -> page coordinates.
    pub fn screen_to_world(&self, screen: Pos2, viewport: Rect) -> Pos2 {
        self.center + (screen - viewport.center()) / self.zoom
    }

    /// The part of the page that is currently visible. Used to draw only the
    /// paper lines that are on screen instead of all of them.
    pub fn visible_world(&self, viewport: Rect) -> Rect {
        Rect::from_min_max(
            self.screen_to_world(viewport.min, viewport),
            self.screen_to_world(viewport.max, viewport),
        )
    }

    /// Move the view. `screen_delta` is how far the content should move on
    /// screen, in points.
    pub fn pan(&mut self, screen_delta: Vec2) {
        self.center -= screen_delta / self.zoom;
    }

    /// Zoom in/out while keeping the page point under `screen_anchor` fixed.
    pub fn zoom_at(&mut self, screen_anchor: Pos2, factor: f32, viewport: Rect) {
        let world_anchor = self.screen_to_world(screen_anchor, viewport);
        self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        // Put the anchor back under the same screen point with the new zoom.
        self.center = world_anchor - (screen_anchor - viewport.center()) / self.zoom;
    }

    /// Zoom around the middle of the screen (used by the +/- buttons).
    pub fn zoom_center(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
    }

    /// Back to 100%, same spot on the page.
    pub fn reset_zoom(&mut self) {
        self.zoom = 1.0;
    }
}
