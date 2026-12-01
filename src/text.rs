//! Text boxes: a little block of typed text on the page.
//!
//! Only the top-left corner, the wrap width, the font size and the text are
//! stored. The height is not stored: it follows from the text, so the box
//! always fits its contents.
//!
//! Everything is in page units, like ink. When painting we scale by the camera
//! zoom, which keeps letters crisp at every zoom level instead of stretching
//! a picture of the text.

use eframe::egui::{self, Color32, FontId, Painter, Pos2, Rect, Vec2};
use crate::canvas::Camera;
use crate::fonts::TextFontFamily;
use crate::serde_helpers::{deserialize_color32, deserialize_pos2, serialize_color32, serialize_pos2};
use uuid::Uuid;

/// Empty space between the box edge and the first letter, in page units.
pub const PADDING: f32 = 4.0;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct TextBox {
    /// Top-left corner, in page coordinates.
    #[serde(
        serialize_with = "serialize_pos2",
        deserialize_with = "deserialize_pos2"
    )]
    pub pos: Pos2,
    /// Wrap width, in page units.
    pub width: f32,
    pub text: String,
    /// Font size, in page units.
    pub font_size: f32,
    /// Font family.
    #[serde(default)]
    pub font_family: TextFontFamily,
    /// Color of this text (stored when text box is created).
    #[serde(default = "default_text_color", serialize_with = "serialize_color32", deserialize_with = "deserialize_color32")]
    pub color: Color32,
    /// Unique identifier for this text box.
    #[serde(default = "uuid::Uuid::new_v4")]
    pub id: uuid::Uuid,
}

fn default_text_color() -> Color32 {
    // Light gray - visible on dark page
    Color32::from_gray(232)
}

impl TextBox {
    pub fn new(pos: Pos2) -> Self {
        Self {
            pos,
            width: 320.0,
            text: String::new(),
            font_size: 22.0,
            font_family: TextFontFamily::default(),
            color: default_text_color(),
            id: Uuid::new_v4(),
        }
    }

    pub fn font(&self, zoom: f32) -> FontId {
        self.font_family.font_id_safe(self.font_size * zoom)
    }

    /// The width available for letters, in page units.
    pub fn inner_width(&self) -> f32 {
        (self.width - 2.0 * PADDING).max(16.0)
    }

    /// Height of the laid-out text plus padding, in page units.
    ///
    /// Laying out text needs the font system, which lives in the egui context,
    /// so we ask it for the size instead of guessing.
    pub fn height(&self, ctx: &egui::Context) -> f32 {
        let galley = ctx.fonts_mut(|fonts| {
            fonts.layout(
                self.text.clone(),
                self.font_family.font_id_safe(self.font_size),
                Color32::PLACEHOLDER,
                self.inner_width(),
            )
        });
        galley.size().y + 2.0 * PADDING
    }

    /// The box rectangle, in page coordinates.
    pub fn bounds(&self, ctx: &egui::Context) -> Rect {
        Rect::from_min_size(self.pos, Vec2::new(self.width, self.height(ctx)))
    }

    pub fn paint(&self, painter: &Painter, camera: &Camera, viewport: Rect, color: Color32) {
        if self.text.is_empty() {
            return;
        }
        let origin = camera.world_to_screen(self.pos + Vec2::splat(PADDING), viewport);
        let galley = painter.layout(
            self.text.clone(),
            self.font(camera.zoom),
            color,
            self.inner_width() * camera.zoom,
        );
        painter.galley(origin, galley, color);
    }
}
