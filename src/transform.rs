//! The one page-space transform used by every rotatable item.
//!
//! Scaling is always done on the page's own axes.  A point `p` is mapped with
//!
//! ```text
//! p' = A + diag(sx, sy) * (p - A)
//! ```
//!
//! where `A` is the fixed anchor (opposite corner/side, or the centre with
//! Alt).  Shapes keep their geometry in page coordinates, so applying this to
//! every point is enough.  Images keep a centre plus two half-axis vectors
//! (a 2x2 matrix) and apply the same function to those three values.

use eframe::egui::{Pos2, Vec2};

/// Map one page-space point through the page-axis scale.
pub fn scale_point(point: Pos2, anchor: Pos2, sx: f32, sy: f32) -> Pos2 {
    Pos2::new(
        anchor.x + (point.x - anchor.x) * sx,
        anchor.y + (point.y - anchor.y) * sy,
    )
}

/// Rotate a point around a pivot.
pub fn rotate_point(point: Pos2, pivot: Pos2, radians: f32) -> Pos2 {
    let (sin, cos) = radians.sin_cos();
    let d = point - pivot;
    pivot + Vec2::new(d.x * cos - d.y * sin, d.x * sin + d.y * cos)
}

/// Rotate a free vector (a direction, not a position).
pub fn rotate_vec(v: Vec2, radians: f32) -> Vec2 {
    let (sin, cos) = radians.sin_cos();
    Vec2::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos)
}

/// Keep an angle in `[-pi, pi]`.
pub fn normalize_angle(mut angle: f32) -> f32 {
    while angle > std::f32::consts::PI {
        angle -= std::f32::consts::TAU;
    }
    while angle < -std::f32::consts::PI {
        angle += std::f32::consts::TAU;
    }
    angle
}
