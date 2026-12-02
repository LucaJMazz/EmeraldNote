//! Shapes: lines, arrows, rectangles, ellipses, triangles and x/y axes.
//!
//! Every shape is stored as plain geometry in *page* coordinates (the same
//! coordinates the ink uses). A rectangle is four corner points, a triangle is
//! three points, an arrow is its two ends, and an ellipse is a centre plus two
//! "half axis" vectors.
//!
//! Storing geometry instead of "a box plus an angle" means one simple rule:
//! moving, resizing or rotating a shape is just moving its points. The same
//! code in `app.rs` already does that for pen strokes, so it works for every
//! kind here too, with no special cases.

use std::f32::consts::TAU;

use eframe::egui::{
    Color32, Painter, Pos2, Rect, Shape as EguiShape, Stroke as LineStroke, Vec2, pos2,
};

use crate::canvas::Camera;
use crate::serde_helpers::{deserialize_color32, deserialize_pos2, deserialize_vec2, serialize_color32, serialize_pos2, serialize_vec2};
use serde::{Deserializer, Serializer};
use uuid::Uuid;

fn default_shape_color() -> Color32 {
    // Default to the original ink color
    Color32::from_rgb(90, 220, 170)
}

fn default_line_width() -> f32 {
    // Default line width matching the original LINE_WIDTH constant
    2.2
}

/// The eight shapes on the toolbar.
#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ShapeKind {
    Line,
    DashedLine,
    DottedLine,
    Arrow,
    DoubleArrow,
    Rectangle,
    Ellipse,
    Axes,
}

impl ShapeKind {
    /// Every kind, in toolbar order.
    pub const ALL: [Self; 8] = [
        Self::Line,
        Self::DashedLine,
        Self::DottedLine,
        Self::Arrow,
        Self::DoubleArrow,
        Self::Rectangle,
        Self::Ellipse,
        Self::Axes,
    ];

    /// The short name shown on the toolbar button.
    pub fn label(self) -> &'static str {
        match self {
            Self::Line => "Line",
            Self::DashedLine => "Dashed",
            Self::DottedLine => "Dotted",
            Self::Arrow => "Arrow",
            Self::DoubleArrow => "Double arrow",
            Self::Rectangle => "Rectangle",
            Self::Ellipse => "Ellipse",
            Self::Axes => "X/Y axes",
        }
    }

    /// A one-line hint for the tooltip.
    pub fn hint(self) -> &'static str {
        match self {
            Self::Line => "Drag to draw a straight line",
            Self::DashedLine => "Drag to draw a dashed line",
            Self::DottedLine => "Drag to draw a dotted line",
            Self::Arrow => "Drag from the tail to the arrow tip",
            Self::DoubleArrow => "Drag with an arrow at both ends",
            Self::Rectangle => "Drag out a rectangle",
            Self::Ellipse => "Drag out a circle or ellipse",
            Self::Axes => "Drag out a pair of x/y axes",
        }
    }
}

/// The actual geometry of a shape, in page coordinates.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub enum Body {
    /// Corner points or endpoints, in page coordinates. How they are joined
    /// depends on `ShapeKind`.
    #[serde(
        serialize_with = "serialize_vec_pos2",
        deserialize_with = "deserialize_vec_pos2"
    )]
    Points(Vec<Pos2>),
    /// An ellipse: a centre and two vectors that reach from the centre to the
    /// edge. `centre + u * cos(t) + v * sin(t)` traces the outline.
    Ellipse {
        #[serde(
            serialize_with = "serialize_pos2",
            deserialize_with = "deserialize_pos2"
        )]
        center: Pos2,
        #[serde(
            serialize_with = "serialize_vec2",
            deserialize_with = "deserialize_vec2"
        )]
        u: Vec2,
        #[serde(
            serialize_with = "serialize_vec2",
            deserialize_with = "deserialize_vec2"
        )]
        v: Vec2,
    },
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Shape {
    pub kind: ShapeKind,
    pub body: Body,
    /// Color of this shape (stored when shape is created).
    #[serde(default = "default_shape_color", serialize_with = "serialize_color32", deserialize_with = "deserialize_color32")]
    pub color: Color32,
    /// Line width of this shape (stored when shape is created), in page units.
    #[serde(default = "default_line_width")]
    pub line_width: f32,
    /// Unique identifier for this shape.
    #[serde(default = "uuid::Uuid::new_v4")]
    pub id: uuid::Uuid,
}

// Helper functions for serializing Vec<Pos2>.
fn serialize_vec_pos2<S>(vec: &Vec<Pos2>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    use serde::ser::SerializeSeq;
    let mut seq = serializer.serialize_seq(Some(vec.len()))?;
    for pos in vec {
        seq.serialize_element(&[pos.x, pos.y])?;
    }
    seq.end()
}

fn deserialize_vec_pos2<'de, D>(deserializer: D) -> Result<Vec<Pos2>, D::Error>
where
    D: Deserializer<'de>,
{
    struct VecPos2Visitor;
    impl<'de> serde::de::Visitor<'de> for VecPos2Visitor {
        type Value = Vec<Pos2>;
        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("a sequence of [x, y] pairs")
        }
        fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
        where
            A: serde::de::SeqAccess<'de>,
        {
            let mut vec = Vec::new();
            while let Some(arr) = seq.next_element::<[f32; 2]>()? {
                vec.push(Pos2::new(arr[0], arr[1]));
            }
            Ok(vec)
        }
    }
    deserializer.deserialize_seq(VecPos2Visitor)
}

impl Shape {
    /// Create a simple line from `start` to `end` with the given line width.
    pub fn line(start: Pos2, end: Pos2, _width: f32, line_width: f32) -> Self {
        Self {
            kind: ShapeKind::Line,
            body: Body::Points(vec![start, end]),
            color: default_shape_color(),
            line_width,
            id: Uuid::new_v4(),
        }
    }

    /// Build the shape for a drag that started at `start` and is now at `end`.
    pub fn from_drag(kind: ShapeKind, start: Pos2, end: Pos2, color: Color32, line_width: f32) -> Self {
        let rect = Rect::from_two_pos(start, end);

        let body = match kind {
            // Open lines just remember the two ends.
            ShapeKind::Line
            | ShapeKind::DashedLine
            | ShapeKind::DottedLine
            | ShapeKind::Arrow
            | ShapeKind::DoubleArrow => Body::Points(vec![start, end]),

            // A rectangle is its four corners, in order.
            ShapeKind::Rectangle => Body::Points(vec![
                rect.left_top(),
                rect.right_top(),
                rect.right_bottom(),
                rect.left_bottom(),
            ]),

            // The axes are two separate segments. Point 0 -> 1 is the
            // horizontal axis, point 2 -> 3 is the vertical one. Keeping all
            // four points means rotating and resizing work like any other shape.
            ShapeKind::Axes => {
                let center = rect.center();
                Body::Points(vec![
                    pos2(rect.left(), center.y),
                    pos2(rect.right(), center.y),
                    pos2(center.x, rect.bottom()),
                    pos2(center.x, rect.top()),
                ])
            }

            // An ellipse starts as a circle/ellipse aligned with the page.
            ShapeKind::Ellipse => Body::Ellipse {
                center: rect.center(),
                u: Vec2::new(rect.width() * 0.5, 0.0),
                v: Vec2::new(0.0, rect.height() * 0.5),
            },
        };

        Self { kind, body, color, line_width, id: Uuid::new_v4() }
    }

    /// The box around the shape's points, before any padding.
    fn raw_bounds(&self) -> Rect {
        match &self.body {
            Body::Points(points) => {
                let mut rect = Rect::NOTHING;
                for point in points {
                    rect = rect.union(Rect::from_min_max(*point, *point));
                }
                rect
            }
            Body::Ellipse { center, u, v } => {
                // The furthest the outline reaches on each axis.
                let x = (u.x * u.x + v.x * v.x).sqrt();
                let y = (u.y * u.y + v.y * v.y).sqrt();
                // Add half line width to account for stroke width
                let hw = self.line_width * 0.5;
                Rect::from_center_size(*center, Vec2::new(2.0 * x + hw * 2.0, 2.0 * y + hw * 2.0))
            }
        }
    }

    /// The box used for selection handles and hit tests. It is padded a little
    /// so the handles are not glued to the line itself.
    pub fn bounds(&self) -> Rect {
        self.raw_bounds().expand(self.line_width * 0.5 + 2.0)
    }

    /// The size of the shape itself, without the padding. Used to ignore a
    /// click that never became a drag.
    pub fn size(&self) -> Vec2 {
        self.raw_bounds().size()
    }

    /// Is `world` close enough to count as touching this shape?
    pub fn hit(&self, world: Pos2, tolerance: f32) -> bool {
        let reach = tolerance + self.line_width * 0.5;

        match &self.body {
            Body::Ellipse { center, u, v } => ellipse_hit(world, *center, *u, *v, reach),
            Body::Points(points) => {
                if points.len() < 2 {
                    return false;
                }

                let near = |a: Pos2, b: Pos2| distance_to_segment(world, a, b) <= reach;

                match self.kind {
                    // The axes are two separate segments, not one path.
                    ShapeKind::Axes => near(points[0], points[1]) || near(points[2], points[3]),

                    // Closed shapes can also be picked by clicking inside.
                    ShapeKind::Rectangle => {
                        if points.len() >= 3 && point_in_polygon(world, points) {
                            return true;
                        }
                        let count = points.len();
                        (0..count).any(|i| near(points[i], points[(i + 1) % count]))
                    }

                    // Open lines: any segment of the path.
                    _ => points.windows(2).any(|pair| near(pair[0], pair[1])),
                }
            }
        }
    }

    /// Move every point.
    pub fn translate(&mut self, delta: Vec2) {
        match &mut self.body {
            Body::Points(points) => {
                for point in points {
                    *point += delta;
                }
            }
            Body::Ellipse { center, .. } => *center += delta,
        }
    }

    /// Stretch around `anchor`. `sx` and `sy` are the stretch factors: 1.0
    /// leaves that axis alone, 0.5 halves it, 2.0 doubles it.
    /// This scales in world coordinates.
    pub fn scale(&mut self, anchor: Pos2, sx: f32, sy: f32) {
        let map = |point: Pos2| {
            pos2(
                anchor.x + (point.x - anchor.x) * sx,
                anchor.y + (point.y - anchor.y) * sy,
            )
        };

        match &mut self.body {
            Body::Points(points) => {
                for point in points {
                    *point = map(*point);
                }
            }
            Body::Ellipse { center, u, v } => {
                *center = map(*center);
                // For ellipses, u and v are axis vectors.
                // Scale their LENGTHS by sx, sy, not their components.
                // This preserves the angle between axes for rotated ellipses.
                let u_len = u.length();
                let v_len = v.length();
                if u_len > 0.0 {
                    *u = u.normalized() * (u_len * sx);
                }
                if v_len > 0.0 {
                    *v = v.normalized() * (v_len * sy);
                }
            }
        }
    }

    /// Scale in the shape's local (rotated) coordinate frame.
    /// This preserves the rotation and scales around the anchor as if the shape were not rotated.
    pub fn scale_local(&mut self, anchor: Pos2, sx: f32, sy: f32) {
        let center = self.center();
        // Get the shape's rotation by computing the angle of one of its axes
        let rotation = match &self.body {
            Body::Ellipse { u, .. } => u.angle(), // u is the horizontal axis
            Body::Points(points) if !points.is_empty() => {
                // For rectangles, use the angle of the first edge
                if points.len() >= 2 {
                    (points[1] - points[0]).angle()
                } else {
                    0.0
                }
            }
            _ => 0.0,
        };
        
        if rotation.abs() < 1e-6 {
            self.scale(anchor, sx, sy);
            return;
        }
        
        let (sin, cos) = rotation.sin_cos();
        // Anchor in local space (relative to center): rotate (anchor - center) by -rotation
        let dx = anchor.x - center.x;
        let dy = anchor.y - center.y;
        let local_anchor = Pos2::new(
            dx * cos + dy * sin,
            -dx * sin + dy * cos,
        );
        
        match &mut self.body {
            Body::Points(points) => {
                for point in points {
                    // World to local: rotate (point - center) by -rotation
                    let dx = point.x - center.x;
                    let dy = point.y - center.y;
                    let local = Pos2::new(
                        dx * cos + dy * sin,
                        -dx * sin + dy * cos,
                    );
                    // Scale in local space (all coordinates relative to center)
                    let scaled_local = Pos2::new(
                        local_anchor.x + (local.x - local_anchor.x) * sx,
                        local_anchor.y + (local.y - local_anchor.y) * sy,
                    );
                    // Local to world: rotate by +rotation
                    *point = Pos2::new(
                        center.x + scaled_local.x * cos - scaled_local.y * sin,
                        center.y + scaled_local.x * sin + scaled_local.y * cos,
                    );
                }
            }
            Body::Ellipse { center: _, u, v } => {
                // For ellipses, scale the axis vectors in local space
                *u = *u * sx;
                *v = *v * sy;
            }
        }
    }

    /// Ensure the shape's points form a valid, non-degenerate shape.
    /// Call this after transforms that might reorder points (e.g., negative scaling).
    pub fn normalize(&mut self) {
        match &mut self.body {
            Body::Points(points) => {
                // Compute bounds directly from points to avoid borrow issues
                if self.kind == ShapeKind::Rectangle && points.len() == 4 {
                    let (min_x, max_x, min_y, max_y) = points.iter().fold(
                        (f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::NEG_INFINITY),
                        |(min_x, max_x, min_y, max_y), p| {
                            (min_x.min(p.x), max_x.max(p.x), min_y.min(p.y), max_y.max(p.y))
                        }
                    );
                    points[0] = Pos2::new(min_x, min_y);  // left_top
                    points[1] = Pos2::new(max_x, min_y);  // right_top
                    points[2] = Pos2::new(max_x, max_y);  // right_bottom
                    points[3] = Pos2::new(min_x, max_y);  // left_bottom

                }
            }
            Body::Ellipse { u, v, .. } => {
                let u_len = u.length().max(1e-3);
                let v_len = v.length().max(1e-3);
                *u = u.normalized() * u_len;
                *v = v.normalized() * v_len;
            }
        }
    }

    /// Get the center of the shape (center of raw bounds).
    pub fn center(&self) -> Pos2 {
        self.raw_bounds().center()
    }

    /// Get the current rotation angle of the shape in radians.
    /// For rectangles, this is the angle of the first edge (left_top -> right_top).
    /// For ellipses, this is the angle of the u axis vector.
    pub fn rotation(&self) -> f32 {
        match &self.body {
            Body::Points(points) if points.len() >= 2 => {
                (points[1] - points[0]).angle()
            }
            Body::Ellipse { u, .. } => u.angle(),
            _ => 0.0,
        }
    }

    /// Turn every point around `pivot` by `radians`.
    pub fn rotate(&mut self, pivot: Pos2, radians: f32) {
        let (sin, cos) = radians.sin_cos();

        let map = |point: Pos2| {
            let d = point - pivot;
            pivot + Vec2::new(d.x * cos - d.y * sin, d.x * sin + d.y * cos)
        };

        match &mut self.body {
            Body::Points(points) => {
                for point in points {
                    *point = map(*point);
                }
            }
            Body::Ellipse { center, u, v } => {
                *center = map(*center);
                // Rotate the two axis vectors without moving them.
                *u = Vec2::new(u.x * cos - u.y * sin, u.x * sin + u.y * cos);
                *v = Vec2::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos);
            }
        }
    }

    /// Draw the shape. Everything is converted to screen coordinates first,
    /// so dash lengths and arrow heads stay comfortable at every zoom level.
    pub fn paint(&self, painter: &Painter, camera: &Camera, viewport: Rect, color: Color32) {
        let width = (self.line_width * camera.zoom).max(1.0);
        let stroke = LineStroke::new(width, color);

        match &self.body {
            Body::Points(points) => {
                let screen: Vec<Pos2> = points
                    .iter()
                    .map(|point| camera.world_to_screen(*point, viewport))
                    .collect();

                if screen.len() < 2 {
                    return;
                }

                // Debug: ensure all screen points are finite
                for p in &screen {
                    assert!(p.x.is_finite() && p.y.is_finite(), "Invalid screen point: {:?}", p);
                }

                match self.kind {
                    ShapeKind::Line => {
                        painter.line_segment([screen[0], screen[1]], stroke);
                    }
                    ShapeKind::DashedLine => {
                        // The dash pattern is anchored to the line's own start
                        // point and measured in page units, so panning or
                        // clipping the ends cannot make it crawl along the line.
                        // Multiplying by zoom keeps the pattern scaling with it.
                        let dash = (12.0 * width).max(2.0);
                        let gap = (8.0 * width).max(1.5);
                        paint_dashed_segment(painter, viewport, screen[0], screen[1], dash, gap, stroke);
                    }
                    ShapeKind::DottedLine => {
                        let spacing = (11.0 * width).max(3.0);
                        let radius = (width * 0.55).max(0.75);
                        paint_dotted_segment(painter, viewport, screen[0], screen[1], spacing, radius, color);
                    }
                    ShapeKind::Arrow => {
                        draw_arrow(painter, screen[0], screen[1], self.line_width, camera.zoom, color, false, false, viewport);
                    }
                    ShapeKind::DoubleArrow => {
                        draw_arrow(painter, screen[0], screen[1], self.line_width, camera.zoom, color, true, false, viewport);
                    }
                    ShapeKind::Rectangle => {
                        painter.add(EguiShape::closed_line(screen, stroke));
                    }
                    ShapeKind::Axes => {
                        // Axes use simple line segments with arrow heads at positive ends (using filled triangles)
                        painter.line_segment([screen[0], screen[1]], stroke);
                        painter.line_segment([screen[2], screen[3]], stroke);
                        draw_arrow(painter, screen[0], screen[1], self.line_width, camera.zoom, color, false, false, viewport);
                        draw_arrow(painter, screen[2], screen[3], self.line_width, camera.zoom, color, false, false, viewport);
                    }
                    // Ellipse uses Body::Ellipse body type, but handle gracefully if it somehow ends up here.
                    ShapeKind::Ellipse => {}
                }
            }
            Body::Ellipse { center, u, v } => {
                // An ellipse has no corners, so we trace it with many short
                // straight pieces. 96 is plenty to look smooth.
                let steps = 96;
                let mut screen = Vec::with_capacity(steps);
                for i in 0..steps {
                    let angle = i as f32 / steps as f32 * TAU;
                    // Use the axis vectors correctly: u*cos + v*sin
                    let point = *center + *u * angle.cos() + *v * angle.sin();
                    screen.push(camera.world_to_screen(point, viewport));
                }
                if screen.len() >= 2 {
                    painter.add(EguiShape::closed_line(screen, stroke));
                }
            }
        }
    }
}

/// Draw an arrow (single or double) with filled triangular heads.
///
/// Design:
/// - Head is a filled triangle, not thick strokes.
/// - Shaft ends at base of head with tiny overlap.
/// - Head length = 4.5 × width + 8, capped at 45% of total length.
/// - Head half-width = 0.42 × head length (~46° tip).
/// - Heads are solid even for dashed/dotted shafts.
fn draw_arrow(
    painter: &Painter,
    from: Pos2,
    to: Pos2,
    line_width_page: f32,
    zoom: f32,
    color: Color32,
    double: bool,
    dashed: bool,
    viewport: Rect,
) {
    let along = to - from;
    let length = along.length();
    if length < 1.0 {
        return;
    }

    let direction = along / length;
    let normal = Vec2::new(-direction.y, direction.x);

    // Head dimensions in PAGE UNITS (design spec), then convert to screen points
    let head_len_page = (line_width_page * 4.5 + 8.0).min(length / zoom * 0.45);
    let head_len = head_len_page * zoom;
    let head_half_width = head_len * 0.42;

    // Shaft width in screen points
    let width = line_width_page * zoom;

    // Base of head triangle (where shaft meets head)
    let head_base = to - direction * head_len;
    let left_wing = head_base + normal * head_half_width;
    let right_wing = head_base - normal * head_half_width;

    // Shaft ends at head base with tiny overlap to avoid gap
    let shaft_end = to - direction * (head_len - width * 0.5);
    let shaft_start = from;

    if double {
        // Double arrow: head at both ends, shaft shortened at both
        let head_base2 = from + direction * head_len;
        let left_wing2 = head_base2 + normal * head_half_width;
        let right_wing2 = head_base2 - normal * head_half_width;
        let shaft_start2 = from + direction * (head_len - width * 0.5);

        if dashed {
            // Dashed shaft only, heads solid
            let shaft_stroke = LineStroke::new(width, color);
            paint_dashed_segment(painter, viewport, shaft_start2, shaft_end, 12.0 * width, 8.0 * width, shaft_stroke);
        } else {
            painter.line_segment([shaft_start2, shaft_end], LineStroke::new(width, color));
        }

        // Heads (solid, filled triangles)
        let head_color = color;
        painter.add(EguiShape::convex_polygon(
            vec![to, left_wing, right_wing],
            head_color,
            LineStroke::NONE,
        ));
        painter.add(EguiShape::convex_polygon(
            vec![from, right_wing2, left_wing2],
            head_color,
            LineStroke::NONE,
        ));
    } else {
        // Single arrow
        if dashed {
            let shaft_stroke = LineStroke::new(width, color);
            paint_dashed_segment(painter, viewport, shaft_start, shaft_end, 12.0 * width, 8.0 * width, shaft_stroke);
        } else {
            painter.line_segment([shaft_start, shaft_end], LineStroke::new(width, color));
        }

        // Head (solid, filled triangle)
        painter.add(EguiShape::convex_polygon(
            vec![to, left_wing, right_wing],
            color,
            LineStroke::NONE,
        ));
    }
}

/// Legacy arrow head for axes (two stroke wings).
fn paint_arrow_head(painter: &Painter, tip: Pos2, from: Pos2, stroke: LineStroke) {
    let along = tip - from;
    let length = along.length();
    if length < 1.0 {
        return;
    }

    let direction = along / length;
    let normal = Vec2::new(-direction.y, direction.x);
    let head = (length * 0.22).clamp(8.0, 30.0);
    let wing = head * 0.5;
    let base = tip - direction * head;

    painter.line_segment([tip, base + normal * wing], stroke);
    painter.line_segment([tip, base - normal * wing], stroke);
}

/// Is `point` inside the ellipse? We convert the point into the ellipse's own
/// coordinate system, where the outline is simply a unit circle.
fn ellipse_hit(point: Pos2, center: Pos2, u: Vec2, v: Vec2, reach: f32) -> bool {
    let det = u.x * v.y - u.y * v.x;
    if det.abs() < 1e-6 {
        // A flat ellipse is just a line; fall back to a distance test.
        return point.distance(center) <= reach;
    }

    let d = point - center;
    // Solve  d = u * s + v * t  with two equations.
    let s = (d.x * v.y - d.y * v.x) / det;
    let t = (u.x * d.y - u.y * d.x) / det;

    // On the outline, s² + t² = 1. A little slack converts the screen-space
    // tolerance into this unit-circle space.
    // Use the geometric mean of axis lengths for radius calculation.
    let u_len = u.length().max(1e-3);
    let v_len = v.length().max(1e-3);
    let radius = (u_len * v_len).sqrt();
    let distance = (s * s + t * t).sqrt();
    distance <= 1.0 + reach / radius
}

/// Standard "ray casting" test for a point inside a polygon.
fn point_in_polygon(point: Pos2, points: &[Pos2]) -> bool {
    if points.len() < 3 {
        return false;
    }

    let mut inside = false;
    let mut previous = points.len() - 1;

    for current in 0..points.len() {
        let a = points[current];
        let b = points[previous];

        // Does the horizontal ray from the point cross this edge?
        if (a.y > point.y) != (b.y > point.y) {
            let crossing_x = a.x + (point.y - a.y) / (b.y - a.y) * (b.x - a.x);
            if point.x < crossing_x {
                inside = !inside;
            }
        }

        previous = current;
    }

    inside
}

/// Shortest distance from `p` to the line segment from `a` to `b`.
fn distance_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let length_sq = ab.length_sq();
    if length_sq < 1e-9 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / length_sq).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

/// Clip a screen-space segment to `rect` using Liang–Barsky.
///
/// Returns the clipped ends plus how far the clipped start lies from the
/// original start. That distance is the dash phase: it keeps the pattern tied
/// to the page-space line even when one end is off-screen.
fn clip_segment_to_rect(a: Pos2, b: Pos2, rect: Rect) -> Option<(Pos2, Pos2, f32)> {
    let d = b - a;
    let length = d.length();
    if length < 1e-6 {
        return None;
    }

    let mut t0 = 0.0_f32;
    let mut t1 = 1.0_f32;
    let p = [-d.x, d.x, -d.y, d.y];
    let q = [
        a.x - rect.min.x,
        rect.max.x - a.x,
        a.y - rect.min.y,
        rect.max.y - a.y,
    ];

    for i in 0..4 {
        if p[i].abs() < 1e-9 {
            if q[i] < 0.0 {
                return None;
            }
        } else {
            let r = q[i] / p[i];
            if p[i] < 0.0 {
                if r > t1 {
                    return None;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    return None;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }

    Some((a + d * t0, a + d * t1, length * t0))
}

/// Draw a dashed segment whose pattern is locked to the original segment.
fn paint_dashed_segment(
    painter: &Painter,
    viewport: Rect,
    a: Pos2,
    b: Pos2,
    dash: f32,
    gap: f32,
    stroke: LineStroke,
) {
    let clip = viewport.expand(dash + gap + 4.0);
    let Some((ca, cb, offset)) = clip_segment_to_rect(a, b, clip) else {
        return;
    };
    let full = cb - ca;
    let total = full.length();
    if total < 0.5 {
        return;
    }
    let unit = full / total;

    let cycle = dash + gap;
    if cycle <= 0.5 {
        painter.line_segment([ca, cb], stroke);
        return;
    }

    let phase = offset % cycle;
    let mut start = -phase;
    while start + dash <= 0.0 {
        start += cycle;
    }

    while start < total {
        let from = start.max(0.0);
        let to = (start + dash).min(total);
        if to > from {
            painter.line_segment([ca + unit * from, ca + unit * to], stroke);
        }
        start += cycle;
    }
}

/// Draw dotted points locked to the original segment, including partial lines.
fn paint_dotted_segment(
    painter: &Painter,
    viewport: Rect,
    a: Pos2,
    b: Pos2,
    spacing: f32,
    radius: f32,
    color: Color32,
) {
    let clip = viewport.expand(spacing + radius + 4.0);
    let Some((ca, cb, offset)) = clip_segment_to_rect(a, b, clip) else {
        return;
    };
    let full = cb - ca;
    let total = full.length();
    if total < 0.5 || spacing <= 0.5 {
        return;
    }
    let unit = full / total;

    let phase = offset % spacing;
    let mut distance = -phase;
    while distance < 0.0 {
        distance += spacing;
    }
    while distance <= total {
        painter.circle_filled(ca + unit * distance, radius, color);
        distance += spacing;
    }
}
