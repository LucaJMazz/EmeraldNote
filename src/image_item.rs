//! Images: pasted or dragged onto the page.
//!
//! An image is stored as a file path (relative to the page's assets folder) plus
//! its geometry on the page.  The geometry is a centre and two half-axis
//! vectors (a 2x2 matrix).  That can represent the parallelogram produced when
//! a rotated image is scaled non-uniformly on the page's axes.
//!
//! Older notes only have `pos`, `width`, `height` and `rotation`.  When the
//! optional `transform` field is missing, those fields describe an ordinary
//! rotated rectangle and are used exactly as before.

use std::collections::HashMap;
use std::path::Path;

use eframe::{egui, epaint};
use eframe::egui::{Color32, Context, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::canvas::Camera;
use crate::serde_helpers::{deserialize_pos2, serialize_pos2};
use crate::transform;

/// A general image transform: a centre and a 2x2 matrix.
///
/// `matrix` is stored as two column vectors `[u, v]`.  A point at local
/// coordinates `(x, y)` in `[-1, 1]` maps to:
///
/// ```text
/// world = centre + u * x + v * y
/// ```
///
/// For an ordinary unrotated image, `u = (width/2, 0)` and
/// `v = (0, height/2)`.  This field is only saved when the image has been
/// sheared (a non-uniform scale of a rotated image); simple rectangles keep
/// using the old `pos`/`width`/`height`/`rotation` fields.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ImageTransform {
    pub center: [f32; 2],
    /// Column-major: `matrix[0]` is the local x half-axis, `matrix[1]` the y
    /// half-axis.
    pub matrix: [[f32; 2]; 2],
}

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
    /// General 2x2 transform.  Missing in old notes; `None` means the image is
    /// an ordinary rotated rectangle described by `pos`/`width`/`height`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<ImageTransform>,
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
            transform: None,
            id: Uuid::new_v4(),
        }
    }

    /// The image's true centre in page coordinates.
    pub fn center(&self) -> Pos2 {
        if let Some(t) = self.transform {
            Pos2::new(t.center[0], t.center[1])
        } else {
            self.pos + Vec2::new(self.width * 0.5, self.height * 0.5)
        }
    }

    /// The two half-axis vectors from the centre to the middle of the right
    /// and bottom edges.  Together they are the 2x2 transform matrix.
    pub fn axes(&self) -> (Vec2, Vec2) {
        if let Some(t) = self.transform {
            (
                Vec2::new(t.matrix[0][0], t.matrix[0][1]),
                Vec2::new(t.matrix[1][0], t.matrix[1][1]),
            )
        } else {
            let (sin, cos) = self.rotation.sin_cos();
            (
                Vec2::new(cos * self.width * 0.5, sin * self.width * 0.5),
                Vec2::new(-sin * self.height * 0.5, cos * self.height * 0.5),
            )
        }
    }

    /// The four corners in `[top-left, top-right, bottom-right, bottom-left]`
    /// order.  For a sheared image this is a parallelogram.
    pub fn corners(&self) -> [Pos2; 4] {
        let center = self.center();
        let (u, v) = self.axes();
        [
            center - u - v,
            center + u - v,
            center + u + v,
            center - u + v,
        ]
    }

    /// Axis-aligned bounding box of the transformed outline.
    pub fn aabb(&self) -> Rect {
        Rect::from_points(&self.corners())
    }

    /// The item's page-space bounds.  Selection boxes use this axis-aligned box.
    pub fn bounds(&self) -> Rect {
        self.aabb()
    }

    /// Is `world` close enough to count as touching this image?
    pub fn hit(&self, world: Pos2, tolerance: f32) -> bool {
        let (u, v) = self.axes();
        let det = u.x * v.y - u.y * v.x;
        if det.abs() < 1e-6 {
            return world.distance(self.center()) <= tolerance;
        }

        let d = world - self.center();
        let a = (d.x * v.y - d.y * v.x) / det;
        let b = (u.x * d.y - u.y * d.x) / det;

        let pad_u = tolerance / u.length().max(1e-6);
        let pad_v = tolerance / v.length().max(1e-6);
        a >= -1.0 - pad_u && a <= 1.0 + pad_u && b >= -1.0 - pad_v && b <= 1.0 + pad_v
    }

    /// Convert a page point to normalised image coordinates in `[0, 1]`.
    /// Returns `None` when the point is outside the transformed outline.
    pub fn uv_at(&self, world: Pos2) -> Option<Vec2> {
        let (u, v) = self.axes();
        let det = u.x * v.y - u.y * v.x;
        if det.abs() < 1e-6 {
            return None;
        }
        let d = world - self.center();
        let a = (d.x * v.y - d.y * v.x) / det;
        let b = (u.x * d.y - u.y * d.x) / det;

        // Corners can solve to a hair outside `[-1, 1]` because of f32
        // rounding.  Accept that tiny slack, then clamp to the texture edge.
        const EDGE_SLACK: f32 = 1e-5;
        if !(-1.0 - EDGE_SLACK..=1.0 + EDGE_SLACK).contains(&a)
            || !(-1.0 - EDGE_SLACK..=1.0 + EDGE_SLACK).contains(&b)
        {
            return None;
        }
        Some(Vec2::new(
            ((a + 1.0) * 0.5).clamp(0.0, 1.0),
            ((b + 1.0) * 0.5).clamp(0.0, 1.0),
        ))
    }

    /// Move the image.
    pub fn translate(&mut self, delta: Vec2) {
        let center = self.center() + delta;
        let (u, v) = self.axes();
        self.set_geometry(center, u, v);
    }

    /// Scale on the page's axes around `anchor`.
    ///
    /// This is the same rule as `Shape::scale`: every corner and the centre
    /// follow `p' = A + diag(sx, sy) * (p - A)`.  A uniform scale keeps the
    /// image a rotated rectangle; a non-uniform scale of a rotated image is
    /// stored as a general (sheared) transform.
    pub fn scale(&mut self, anchor: Pos2, sx: f32, sy: f32) {
        let center = transform::scale_point(self.center(), anchor, sx, sy);
        let (u, v) = self.axes();
        // Apply the page diagonal to each axis vector component by component.
        let u = Vec2::new(u.x * sx, u.y * sy);
        let v = Vec2::new(v.x * sx, v.y * sy);
        self.set_geometry(center, u, v);
    }

    /// Rotate around `pivot` (the item's centre when rotating from the knob).
    /// The rotation is applied on top of the current 2x2 transform.
    pub fn rotate(&mut self, pivot: Pos2, radians: f32) {
        let center = transform::rotate_point(self.center(), pivot, radians);
        let (u, v) = self.axes();
        let u = transform::rotate_vec(u, radians);
        let v = transform::rotate_vec(v, radians);
        self.set_geometry(center, u, v);
    }

    /// Adjust an image loaded from an old page so it looks exactly the same as
    /// it did before this version.
    ///
    /// The old renderer rotated the saved rectangle around
    /// `pos + R * (width/2, height/2)` (its "visual centre"), which is not the
    /// centre of the box.  The new model rotates around the box centre, so a
    /// rotated old image would jump on load.  For those images, store the old
    /// outline as an explicit transform instead; they keep their appearance
    /// and later rotations use the normal centre pivot.
    ///
    /// Unrotated images need nothing: both models describe the same rectangle.
    pub fn migrate_legacy_rotation(&mut self) {
        if self.transform.is_some() || self.rotation.abs() < 1e-6 {
            return;
        }

        let (sin, cos) = self.rotation.sin_cos();
        let half = Vec2::new(self.width * 0.5, self.height * 0.5);

        // The old corners are `pos + R * (corner - pos)`.
        let u = Vec2::new(half.x * cos, half.x * sin);
        let v = Vec2::new(-half.y * sin, half.y * cos);
        let center = self.pos + u + v;

        self.transform = Some(ImageTransform {
            center: [center.x, center.y],
            matrix: [[u.x, u.y], [v.x, v.y]],
        });
    }

    /// Store a centre and two half-axis vectors, collapsing back to the old
    /// `pos`/`width`/`height`/`rotation` fields whenever possible.
    fn set_geometry(&mut self, center: Pos2, u: Vec2, v: Vec2) {
        let u_len = u.length();
        let v_len = v.length();
        let rotation = if u_len > 1e-6 {
            u.angle()
        } else {
            self.rotation
        };
        let (sin, cos) = rotation.sin_cos();

        // Try the legacy representation: a rotated rectangle whose v axis is
        // exactly +90 degrees from u.  If it reproduces both axes (to f32
        // rounding), use the old fields.  Any real shear, including a very
        // small one from a side handle on a rotated image, keeps the general
        // matrix instead of being rounded away.
        let legacy_u = Vec2::new(cos * u_len, sin * u_len);
        let legacy_v = Vec2::new(-sin * v_len, cos * v_len);
        let error = (legacy_u - u).length().max((legacy_v - v).length());
        let tolerance = 1e-6 * u_len.max(v_len).max(1.0);
        if error <= tolerance {
            let width = 2.0 * u_len;
            let height = 2.0 * v_len;
            self.pos = center - Vec2::new(width * 0.5, height * 0.5);
            self.width = width;
            self.height = height;
            self.rotation = transform::normalize_angle(rotation);
            self.transform = None;
        } else {
            let width = 2.0 * u_len;
            let height = 2.0 * v_len;
            self.transform = Some(ImageTransform {
                center: [center.x, center.y],
                matrix: [[u.x, u.y], [v.x, v.y]],
            });
            // Keep the legacy fields sensible for older readers/tools.
            self.pos = center - Vec2::new(width * 0.5, height * 0.5);
            self.width = width;
            self.height = height;
            if u_len > 1e-6 {
                self.rotation = transform::normalize_angle(u.angle());
            }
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
        if !texture_cache.contains_key(&self.path) {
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
            let color_image = egui::ColorImage::from_rgba_unmultiplied(
                [rgba_image.width() as usize, rgba_image.height() as usize],
                rgba_image.as_flat_samples().as_slice(),
            );

            let texture = ctx.load_texture(
                self.path.clone(),
                color_image,
                TextureOptions {
                    magnification: egui::TextureFilter::Linear,
                    minification: egui::TextureFilter::Linear,
                    wrap_mode: egui::TextureWrapMode::ClampToEdge,
                    mipmap_mode: Some(egui::TextureFilter::Linear),
                },
            );
            texture_cache.insert(self.path.clone(), texture);
        }

        let texture = texture_cache.get(&self.path).expect("texture was just cached");
        let screen_corners: [Pos2; 4] = self
            .corners()
            .map(|corner| camera.world_to_screen(corner, viewport));

        let mesh = epaint::Mesh {
            texture_id: texture.id(),
            vertices: [
                epaint::Vertex {
                    pos: screen_corners[0],
                    uv: Pos2::new(0.0, 0.0),
                    color: Color32::WHITE,
                },
                epaint::Vertex {
                    pos: screen_corners[1],
                    uv: Pos2::new(1.0, 0.0),
                    color: Color32::WHITE,
                },
                epaint::Vertex {
                    pos: screen_corners[2],
                    uv: Pos2::new(1.0, 1.0),
                    color: Color32::WHITE,
                },
                epaint::Vertex {
                    pos: screen_corners[3],
                    uv: Pos2::new(0.0, 1.0),
                    color: Color32::WHITE,
                },
            ]
            .into(),
            indices: vec![0, 1, 2, 0, 2, 3],
        };
        painter.add(egui::Shape::Mesh(std::sync::Arc::new(mesh)));
    }

    /// Draw a placeholder when image fails to load.
    fn draw_placeholder(&self, painter: &Painter, camera: &Camera, viewport: Rect) {
        let screen_corners: Vec<Pos2> = self
            .corners()
            .iter()
            .map(|corner| camera.world_to_screen(*corner, viewport))
            .collect();
        painter.add(egui::Shape::convex_polygon(
            screen_corners,
            Color32::from_rgba_unmultiplied(100, 100, 100, 180),
            egui::Stroke::new(2.0, Color32::from_gray(150)),
        ));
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
