//! Images: pasted or dragged onto the page.
//!
//! An image is stored as a file path (relative to the page's assets folder) plus
//! its position, size, and rotation on the page. The actual image data lives in
//! the assets folder on disk.

use std::collections::HashMap;
use std::path::Path;

use eframe::{egui, epaint};
use eframe::egui::{Color32, Context, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::canvas::Camera;
use crate::serde_helpers::{deserialize_pos2, serialize_pos2};

/// An image on the page.
#[derive(Clone, Serialize, Deserialize)]
pub struct Image {
    /// Relative path to the image file (e.g. "assets/page-uuid/image.png").
    pub path: String,
    /// Top-left corner of the unrotated image in page coordinates.
    #[serde(
        serialize_with = "serialize_pos2",
        deserialize_with = "deserialize_pos2"
    )]
    pub pos: Pos2,
    /// Display width in page units (unrotated).
    pub width: f32,
    /// Display height in page units (unrotated).
    pub height: f32,
    /// Rotation in radians around the visual center.
    pub rotation: f32,
    /// Unique identifier for this image.
    #[serde(default = "uuid::Uuid::new_v4")]
    pub id: uuid::Uuid,
}

impl Image {
    /// Create a new image at the given position with default size.
    pub fn new(path: String, pos: Pos2, original_width: f32, original_height: f32) -> Self {
        // Scale down if too large (max 800px on either dimension).
        let max_dim = 800.0;
        let scale = (max_dim / original_width.max(original_height)).min(1.0);
        Self {
            path,
            pos,
            width: original_width * scale,
            height: original_height * scale,
            rotation: 0.0,
            id: Uuid::new_v4(),
        }
    }

    /// The bounding rectangle in page coordinates (unrotated).
    /// This is the rectangle before rotation is applied.
    pub fn bounds(&self) -> Rect {
        Rect::from_min_size(self.pos, Vec2::new(self.width, self.height))
    }

    /// The visual center of the image in world coordinates, accounting for rotation.
    /// This is the point around which the image visually rotates.
    pub fn visual_center(&self) -> Pos2 {
        if self.rotation.abs() < 1e-6 {
            return self.bounds().center();
        }
        let local_center = Vec2::new(self.width * 0.5, self.height * 0.5);
        let (sin, cos) = self.rotation.sin_cos();
        let rotated = Vec2::new(local_center.x * cos - local_center.y * sin, local_center.x * sin + local_center.y * cos);
        self.pos + rotated
    }

    /// Center of the unrotated bounds (for backward compatibility).
    pub fn center(&self) -> Pos2 {
        self.bounds().center()
    }

    /// The rotated bounding rectangle in page coordinates.
    /// Returns the four corners of the rotated image.
    pub fn rotated_bounds(&self) -> [Pos2; 4] {
        let rect = self.bounds();
        let center = self.visual_center();
        let corners = [
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
        ];
        let (sin, cos) = self.rotation.sin_cos();
        corners.map(|corner| {
            let v = corner - center;
            center + Vec2::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos)
        })
    }

    /// Axis-aligned bounding box of the rotated image.
    /// Useful for hit-testing and culling.
    pub fn aabb(&self) -> Rect {
        if self.rotation.abs() < 1e-6 {
            return self.bounds();
        }
        let corners = self.rotated_bounds();
        Rect::from_points(&corners)
    }

    /// Is `world` close enough to count as touching this image?
    pub fn hit(&self, world: Pos2, tolerance: f32) -> bool {
        // For rotated images, check distance to rotated rectangle.
        if self.rotation.abs() < 1e-4 {
            self.bounds().expand(tolerance).contains(world)
        } else {
            // Simple approach: check if point is inside rotated rectangle.
            // We inverse-rotate the point and check against unrotated bounds.
            let center = self.bounds().center();
            let v = world - center;
            let (sin, cos) = (-self.rotation).sin_cos();
            let local = center + Vec2::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos);
            self.bounds().expand(tolerance).contains(local)
        }
    }

    /// Move the image.
    pub fn translate(&mut self, delta: Vec2) {
        self.pos += delta;
    }

    /// Scale around anchor in world coordinates.
    /// For rotated images, this scales in world space, not local space.
    /// Use `scale_local` for scaling in the image's local (rotated) frame.
    pub fn scale(&mut self, anchor: Pos2, sx: f32, sy: f32) {
        self.pos = Pos2::new(
            anchor.x + (self.pos.x - anchor.x) * sx,
            anchor.y + (self.pos.y - anchor.y) * sy,
        );
        self.width *= sx;
        self.height *= sy;
    }

    /// Scale in the image's local (rotated) coordinate frame.
    /// This preserves the rotation and scales around the anchor as if the image were not rotated.
    pub fn scale_local(&mut self, anchor: Pos2, sx: f32, sy: f32) {
        if self.rotation.abs() < 1e-6 {
            self.scale(anchor, sx, sy);
            return;
        }
        let center = self.visual_center();
        let (sin, cos) = self.rotation.sin_cos();
        // Anchor in local space (relative to center): rotate (anchor - center) by -rotation
        let dx = anchor.x - center.x;
        let dy = anchor.y - center.y;
        let local_anchor = Pos2::new(
            dx * cos + dy * sin,
            -dx * sin + dy * cos,
        );
        // Image's local origin (pos) in local space (relative to center)
        let dx = self.pos.x - center.x;
        let dy = self.pos.y - center.y;
        let local_pos = Pos2::new(
            dx * cos + dy * sin,
            -dx * sin + dy * cos,
        );
        // Scale in local space: new_local_pos = local_anchor + (local_pos - local_anchor) * s
        let new_local_pos = Pos2::new(
            local_anchor.x + (local_pos.x - local_anchor.x) * sx,
            local_anchor.y + (local_pos.y - local_anchor.y) * sy,
        );
        let new_width = self.width * sx;
        let new_height = self.height * sy;
        // Local to world: rotate by +rotation
        self.pos = Pos2::new(
            center.x + new_local_pos.x * cos - new_local_pos.y * sin,
            center.y + new_local_pos.x * sin + new_local_pos.y * cos,
        );
        self.width = new_width;
        self.height = new_height;
    }

    /// Rotate around pivot.
    pub fn rotate(&mut self, pivot: Pos2, radians: f32) {
        let v = self.pos - pivot;
        let (sin, cos) = radians.sin_cos();
        self.pos = pivot + Vec2::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos);
        self.rotation += radians;
        // Normalize rotation to [-pi, pi]
        if self.rotation > std::f32::consts::PI {
            self.rotation -= std::f32::consts::TAU;
        } else if self.rotation < -std::f32::consts::PI {
            self.rotation += std::f32::consts::TAU;
        }
    }

    /// Draw the image using a cached texture.
    ///
    /// The cache owns the `TextureHandle`, not just its ID. egui frees a
    /// texture as soon as its last handle is dropped, so keeping only the ID
    /// would make the image disappear after the first frame.
    pub fn paint(
        &self,
        painter: &Painter,
        camera: &Camera,
        viewport: Rect,
        ctx: &Context,
        notes_root: &Path,
        texture_cache: &mut HashMap<String, TextureHandle>,
    ) {
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));

        // Already loaded: draw it and keep the handle alive in the cache.
        if let Some(texture) = texture_cache.get(&self.path) {
            if self.rotation.abs() < 1e-6 {
                let screen_pos = camera.world_to_screen(self.pos, viewport);
                let screen_size = Vec2::new(self.width * camera.zoom, self.height * camera.zoom);
                let screen_rect = Rect::from_min_size(screen_pos, screen_size);
                painter.image(texture.id(), screen_rect, uv, Color32::WHITE);
            } else {
                // Draw rotated image using a mesh with four corners
                let corners = self.rotated_bounds();
                let screen_corners: [Pos2; 4] = corners.map(|c| camera.world_to_screen(c, viewport));
                let mesh = epaint::Mesh {
                    texture_id: texture.id(),
                    vertices: [
                        epaint::Vertex { pos: screen_corners[0], uv: Pos2::new(0.0, 0.0), color: Color32::WHITE },
                        epaint::Vertex { pos: screen_corners[1], uv: Pos2::new(1.0, 0.0), color: Color32::WHITE },
                        epaint::Vertex { pos: screen_corners[2], uv: Pos2::new(1.0, 1.0), color: Color32::WHITE },
                        epaint::Vertex { pos: screen_corners[3], uv: Pos2::new(0.0, 1.0), color: Color32::WHITE },
                    ].into(),
                    indices: vec![0, 1, 2, 0, 2, 3],
                };
                painter.add(egui::Shape::Mesh(std::sync::Arc::new(mesh)));
            }
            return;
        }

        // Not cached yet: load from disk once.
        let image_path = notes_root.join(&self.path);
        let image = match image::ImageReader::open(&image_path) {
            Ok(reader) => match reader.decode() {
                Ok(img) => img,
                Err(_) => {
                    self.draw_placeholder(painter, camera, viewport);
                    return;
                }
            },
            Err(_) => {
                self.draw_placeholder(painter, camera, viewport);
                return;
            }
        };

        let rgba_image = image.to_rgba8();
        let color_image = eframe::egui::ColorImage::from_rgba_unmultiplied(
            [rgba_image.width() as usize, rgba_image.height() as usize],
            rgba_image.as_flat_samples().as_slice(),
        );

        let texture = ctx.load_texture(
            self.path.clone(),
            color_image,
            TextureOptions {
                magnification: eframe::egui::TextureFilter::Linear,
                minification: eframe::egui::TextureFilter::Linear,
                wrap_mode: eframe::egui::TextureWrapMode::ClampToEdge,
                mipmap_mode: Some(eframe::egui::TextureFilter::Linear),
            },
        );

        // Draw the newly loaded texture
        let screen_pos = camera.world_to_screen(self.pos, viewport);
        let screen_size = Vec2::new(self.width * camera.zoom, self.height * camera.zoom);
        let screen_rect = Rect::from_min_size(screen_pos, screen_size);
        if self.rotation.abs() < 1e-6 {
            painter.image(texture.id(), screen_rect, uv, Color32::WHITE);
        } else {
            let corners = self.rotated_bounds();
            let screen_corners: [Pos2; 4] = corners.map(|c| camera.world_to_screen(c, viewport));
            let mesh = epaint::Mesh {
                texture_id: texture.id(),
                vertices: [
                    epaint::Vertex { pos: screen_corners[0], uv: Pos2::new(0.0, 0.0), color: Color32::WHITE },
                    epaint::Vertex { pos: screen_corners[1], uv: Pos2::new(1.0, 0.0), color: Color32::WHITE },
                    epaint::Vertex { pos: screen_corners[2], uv: Pos2::new(1.0, 1.0), color: Color32::WHITE },
                    epaint::Vertex { pos: screen_corners[3], uv: Pos2::new(0.0, 1.0), color: Color32::WHITE },
                ].into(),
                indices: vec![0, 1, 2, 0, 2, 3],
            };
            painter.add(egui::Shape::Mesh(std::sync::Arc::new(mesh)));
        }
        texture_cache.insert(self.path.clone(), texture);
    }

    /// Draw a placeholder when image fails to load.
    fn draw_placeholder(&self, painter: &Painter, camera: &Camera, viewport: Rect) {
        let bounds = self.bounds();
        let screen_min = camera.world_to_screen(bounds.min, viewport);
        let screen_max = camera.world_to_screen(bounds.max, viewport);
        let screen_rect = Rect::from_min_max(screen_min, screen_max);
        painter.rect_filled(
            screen_rect,
            4.0,
            Color32::from_rgba_unmultiplied(100, 100, 100, 180),
        );
        painter.rect_stroke(
            screen_rect,
            4.0,
            eframe::egui::Stroke::new(2.0, Color32::from_gray(150)),
            eframe::egui::StrokeKind::Middle,
        );
    }
}

/// Load an image from clipboard or file and return its dimensions.
pub fn load_image_dimensions(path: &std::path::Path) -> Option<(u32, u32)> {
    image::ImageReader::open(path)
        .ok()?
        .decode()
        .ok()
        .map(|img| (img.width(), img.height()))
}
