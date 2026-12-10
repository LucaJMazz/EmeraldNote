//! Ink: one pen stroke, stored in page coordinates.
//!
//! A stroke is a list of samples. Each sample remembers where the pen was and
//! how wide the line should be there. Width is stored in *page* units, so when
//! you zoom in the ink gets thicker, exactly like real ink on paper.
//!
//! Drawing turns the stored samples directly into a ribbon of triangles with a
//! soft edge. There is deliberately no smoothing: what the pen records is what
//! gets drawn.

use eframe::egui::{
    Color32, Painter, Pos2, Rect, Shape, Vec2,
    epaint::{Mesh, Vertex, WHITE_UV},
};
use crate::canvas::Camera;
use crate::serde_helpers::{deserialize_color32, deserialize_pos2, serialize_color32, serialize_pos2};

/// How soft the edge of the ink is, in screen points.
const FEATHER: f32 = 0.75;

fn default_stroke_color() -> Color32 {
    // Default to the original ink color
    Color32::from_rgb(90, 220, 170)
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct InkPoint {
    /// Where the pen was, in page coordinates.
    #[serde(
        serialize_with = "serialize_pos2",
        deserialize_with = "deserialize_pos2"
    )]
    pub pos: Pos2,
    /// Half the line width, in page units.
    pub half_width: f32,
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Stroke {
    pub points: Vec<InkPoint>,
    /// Color of this stroke (stored when stroke is created).
    #[serde(default = "default_stroke_color", serialize_with = "serialize_color32", deserialize_with = "deserialize_color32")]
    pub color: Color32,
    /// Unique identifier for this stroke.
    #[serde(default = "uuid::Uuid::new_v4")]
    pub id: uuid::Uuid,
}

impl Stroke {
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// True if every point can be drawn without producing NaN geometry.
    ///
    /// A broken tablet sample must never reach the document: one NaN position
    /// poisons bounds and the whole page's hit-testing, and a NaN width makes
    /// the triangle mesh invalid.
    pub fn is_valid(&self) -> bool {
        self.points.iter().all(|point| {
            point.pos.x.is_finite()
                && point.pos.y.is_finite()
                && point.half_width.is_finite()
                && point.half_width >= 0.0
        })
    }

    /// The smallest page-space rectangle that contains the whole stroke.
    /// The line width is included, so a thick stroke gets a fatter box.
    pub fn bounds(&self) -> Rect {
        let mut rect = Rect::NOTHING;
        for point in &self.points {
            let radius = Vec2::splat(point.half_width);
            rect = rect.union(Rect::from_min_max(point.pos - radius, point.pos + radius));
        }
        rect
    }

    /// How far `world` is from the ink, in page units. A negative answer
    /// means the point is inside the line.
    pub fn distance_to(&self, world: Pos2) -> f32 {
        match self.points.as_slice() {
            [] => f32::INFINITY,
            [only] => world.distance(only.pos) - only.half_width,
            points => points
                .windows(2)
                .map(|pair| {
                    let radius = pair[0].half_width.max(pair[1].half_width);
                    distance_to_segment(world, pair[0].pos, pair[1].pos) - radius
                })
                .fold(f32::INFINITY, f32::min),
        }
    }

    /// Is `world` within `tolerance` page units of the ink?
    pub fn hit(&self, world: Pos2, tolerance: f32) -> bool {
        self.distance_to(world) <= tolerance
    }

    pub fn paint(&self, painter: &Painter, camera: &Camera, viewport: Rect, color: Color32) {
        let points = &self.points;
        let count = points.len();
        if count == 0 {
            return;
        }

        // Page -> screen, once per point.
        let screen: Vec<(Pos2, f32)> = points
            .iter()
            .map(|p| {
                (
                    camera.world_to_screen(p.pos, viewport),
                    p.half_width * camera.zoom,
                )
            })
            .collect();

        if count == 1 {
            painter.circle_filled(screen[0].0, screen[0].1, color);
            return;
        }

        // A transparent copy of the ink colour, for the soft outer edge.
        let clear = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 0);

        let mut mesh = Mesh::default();

        // Four vertices per point: outer edge, inner edge, inner edge, outer
        // edge. The outer pair is transparent, which fakes anti-aliasing.
        for i in 0..count {
            let (p, w) = screen[i];
            let prev = if i == 0 { p } else { screen[i - 1].0 };
            let next = if i + 1 == count { p } else { screen[i + 1].0 };

            let mut direction = next - prev;
            if direction.length_sq() < 1e-6 {
                direction = Vec2::X;
            }
            let direction = direction.normalized();
            // The normal is the direction turned 90 degrees.
            let normal = Vec2::new(-direction.y, direction.x);

            mesh.vertices.push(Vertex {
                pos: p + normal * (w + FEATHER),
                uv: WHITE_UV,
                color: clear,
            });
            mesh.vertices.push(Vertex {
                pos: p + normal * w,
                uv: WHITE_UV,
                color,
            });
            mesh.vertices.push(Vertex {
                pos: p - normal * w,
                uv: WHITE_UV,
                color,
            });
            mesh.vertices.push(Vertex {
                pos: p - normal * (w + FEATHER),
                uv: WHITE_UV,
                color: clear,
            });
        }

        // Stitch neighbouring points together with three quads each: left
        // soft edge, solid middle, right soft edge.
        for i in 0..count - 1 {
            let base = (i * 4) as u32;
            for edge in 0..3 {
                let a = base + edge;
                let b = base + edge + 1;
                let c = a + 4;
                let d = b + 4;
                mesh.indices.extend_from_slice(&[a, b, c, b, d, c]);
            }
        }

        painter.add(Shape::mesh(mesh));

        // Round off the two ends.
        painter.circle_filled(screen[0].0, screen[0].1, color);
        painter.circle_filled(screen[count - 1].0, screen[count - 1].1, color);
    }

    /// Paint the stroke using Catmull-Rom spline smoothing.
    /// This produces a single smooth filled shape with rounded ends,
    /// handling sharp turns and loops without gaps or pinches.
    pub fn paint_smooth(&self, painter: &Painter, camera: &Camera, viewport: Rect, color: Color32) {
        let points = &self.points;
        let count = points.len();
        if count == 0 {
            return;
        }
        if count == 1 {
            let (p, w) = (
                camera.world_to_screen(points[0].pos, viewport),
                points[0].half_width * camera.zoom,
            );
            painter.circle_filled(p, w, color);
            return;
        }

        // Convert to screen coordinates.
        let screen: Vec<(Pos2, f32)> = points
            .iter()
            .map(|p| {
                (
                    camera.world_to_screen(p.pos, viewport),
                    p.half_width * camera.zoom,
                )
            })
            .collect();

        // Catmull-Rom spline interpolation.
        // We generate a smooth curve passing through all points.
        // For a closed loop or sharp turns, we handle the control points carefully.
        const SUBDIVISIONS: usize = 8; // segments between each original point
        let mut spline_points: Vec<(Pos2, f32)> = Vec::new();

        // Helper to interpolate between 4 control points using Catmull-Rom.
        // Convert Pos2 to Vec2 for math, then back.
        fn catmull_rom(p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2, t: f32) -> Pos2 {
            let p0 = p0.to_vec2();
            let p1 = p1.to_vec2();
            let p2 = p2.to_vec2();
            let p3 = p3.to_vec2();
            let t2 = t * t;
            let t3 = t2 * t;
            // Standard Catmull-Rom coefficients (uniform, tension = 0.5)
            let result = 0.5 * (
                (2.0 * p1) +
                (-p0 + p2) * t +
                (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2 +
                (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3
            );
            Pos2::new(result.x, result.y)
        }

        // Helper to interpolate width along the spline.
        fn catmull_rom_width(w0: f32, w1: f32, w2: f32, w3: f32, t: f32) -> f32 {
            let t2 = t * t;
            let t3 = t2 * t;
            0.5 * (
                (2.0 * w1) +
                (-w0 + w2) * t +
                (2.0 * w0 - 5.0 * w1 + 4.0 * w2 - w3) * t2 +
                (-w0 + 3.0 * w1 - 3.0 * w2 + w3) * t3
            )
        }

        // For each segment between points[i] and points[i+1], generate SUBDIVISIONS points.
        for i in 0..count - 1 {
            // Get 4 control points for Catmull-Rom.
            let p0 = if i == 0 { screen[0].0 } else { screen[i - 1].0 };
            let p1 = screen[i].0;
            let p2 = screen[i + 1].0;
            let p3 = if i + 2 < count { screen[i + 2].0 } else { screen[count - 1].0 };

            let w0 = if i == 0 { screen[0].1 } else { screen[i - 1].1 };
            let w1 = screen[i].1;
            let w2 = screen[i + 1].1;
            let w3 = if i + 2 < count { screen[i + 2].1 } else { screen[count - 1].1 };

            // Add the start point of this segment (except for i=0, we add it before loop).
            if i == 0 {
                spline_points.push((p1, w1));
            }

            for s in 1..=SUBDIVISIONS {
                let t = s as f32 / SUBDIVISIONS as f32;
                let interp_pos = catmull_rom(p0, p1, p2, p3, t);
                let interp_width = catmull_rom_width(w0, w1, w2, w3, t);
                spline_points.push((interp_pos, interp_width));
            }
        }

        // Ensure the very last point is included.
        if let Some(last) = screen.last() {
            if spline_points.last().map(|(p, _)| *p) != Some(last.0) {
                spline_points.push(*last);
            }
        }

        // Build triangle mesh from spline points.
        // Each point generates 4 vertices: outer-left, inner-left, inner-right, outer-right.
        // The outer pair is transparent for feathered edge.
        let clear = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 0);
        const FEATHER: f32 = 0.75;

        let mut mesh = Mesh::default();
        let spline_count = spline_points.len();

        // Calculate normals at each spline point using finite differences.
        let mut normals = Vec::with_capacity(spline_count);
        for i in 0..spline_count {
            let prev = if i == 0 { spline_points[0].0 } else { spline_points[i - 1].0 };
            let next = if i + 1 == spline_count { spline_points[spline_count - 1].0 } else { spline_points[i + 1].0 };
            let mut dir = next - prev;
            if dir.length_sq() < 1e-6 {
                dir = Vec2::X;
            }
            normals.push(Vec2::new(-dir.y, dir.x).normalized());
        }

        // Add vertices.
        for i in 0..spline_count {
            let (p, w) = spline_points[i];
            let n = normals[i];
            mesh.vertices.push(Vertex { pos: p + n * (w + FEATHER), uv: WHITE_UV, color: clear });
            mesh.vertices.push(Vertex { pos: p + n * w, uv: WHITE_UV, color });
            mesh.vertices.push(Vertex { pos: p - n * w, uv: WHITE_UV, color });
            mesh.vertices.push(Vertex { pos: p - n * (w + FEATHER), uv: WHITE_UV, color: clear });
        }

        // Stitch neighbouring points with quads (3 quads per segment = 6 triangles).
        for i in 0..spline_count - 1 {
            let base = (i * 4) as u32;
            for edge in 0..3 {
                let a = base + edge;
                let b = base + edge + 1;
                let c = a + 4;
                let d = b + 4;
                mesh.indices.extend_from_slice(&[a, b, c, b, d, c]);
            }
        }

        painter.add(Shape::mesh(mesh));

        // Rounded caps at start and end.
        if let Some((first_pos, first_width)) = spline_points.first() {
            painter.circle_filled(*first_pos, *first_width, color);
        }
        if let Some((last_pos, last_width)) = spline_points.last() {
            painter.circle_filled(*last_pos, *last_width, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: f32, y: f32, half_width: f32) -> InkPoint {
        InkPoint {
            pos: Pos2::new(x, y),
            half_width,
        }
    }

    #[test]
    fn empty_stroke_is_empty_but_valid() {
        let stroke = Stroke::default();
        assert!(stroke.is_empty());
        assert!(stroke.is_valid());
        assert_eq!(stroke.bounds(), Rect::NOTHING);
        assert!(stroke.distance_to(Pos2::ZERO).is_infinite());
    }

    #[test]
    fn one_point_stroke_has_finite_bounds_and_distance() {
        let stroke = Stroke {
            points: vec![point(10.0, 20.0, 3.0)],
            ..Stroke::default()
        };
        let bounds = stroke.bounds();
        assert!(bounds.min.x.is_finite() && bounds.max.x.is_finite());
        assert!(bounds.min.y.is_finite() && bounds.max.y.is_finite());
        assert!(stroke.distance_to(Pos2::new(10.0, 20.0)).is_finite());
    }

    #[test]
    fn a_stroke_with_nan_or_infinite_points_is_rejected() {
        for bad in [
            point(f32::NAN, 0.0, 1.0),
            point(0.0, f32::INFINITY, 1.0),
            point(0.0, 0.0, f32::NAN),
            point(0.0, 0.0, -1.0),
        ] {
            let stroke = Stroke {
                points: vec![bad],
                ..Stroke::default()
            };
            assert!(!stroke.is_valid());
        }
    }
}

/// Shortest distance from point `p` to the line segment from `a` to `b`.
fn distance_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let length_sq = ab.length_sq();
    if length_sq < 1e-9 {
        return p.distance(a);
    }
    // Where along the segment the nearest point lies, kept between the ends.
    let t = ((p - a).dot(ab) / length_sq).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}
