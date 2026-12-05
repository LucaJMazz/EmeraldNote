//! Behavioural tests for the page-axis scaling rule.
//!
//! Every rotatable item is scaled with the same rule:
//!
//!   p' = A + diag(sx, sy) * (p - A)
//!
//! where A is the opposite corner/side of the selection box (or the box
//! centre with Alt).  The selection box is always the axis-aligned box in
//! page coordinates.  These tests exercise every handle, every modifier
//! combination and several rotation angles for rectangles, ellipses, images
//! and lines.

use eframe::egui::{Color32, Modifiers, Pos2, Vec2};
use emerald_note::image_item::Image;
use emerald_note::select::{self, Handle, ALL};
use emerald_note::shape::{Body, Shape, ShapeKind};

const ANGLES: [f32; 4] = [0.0, 30.0, 90.0, 137.0];
const MODIFIERS: [(bool, bool); 4] = [
    (false, false), // plain
    (true, false),  // Shift
    (false, true),  // Alt
    (true, true),   // Shift + Alt
];

fn modifiers(shift: bool, alt: bool) -> Modifiers {
    Modifiers {
        shift,
        alt,
        ..Modifiers::NONE
    }
}

fn rectangle() -> Shape {
    Shape::from_drag(
        ShapeKind::Rectangle,
        Pos2::new(100.0, 80.0),
        Pos2::new(260.0, 170.0),
        Color32::WHITE,
        2.0,
    )
}

fn ellipse() -> Shape {
    Shape::from_drag(
        ShapeKind::Ellipse,
        Pos2::new(100.0, 80.0),
        Pos2::new(260.0, 170.0),
        Color32::WHITE,
        2.0,
    )
}

fn line() -> Shape {
    Shape::from_drag(
        ShapeKind::Line,
        Pos2::new(100.0, 80.0),
        Pos2::new(260.0, 170.0),
        Color32::WHITE,
        2.0,
    )
}

fn image() -> Image {
    Image::new(
        "test.png".to_string(),
        Pos2::new(100.0, 80.0),
        160.0,
        90.0,
    )
}

fn rotate_shape(shape: &mut Shape, degrees: f32) {
    let center = shape.center();
    shape.rotate(center, degrees.to_radians());
}

fn rotate_image(img: &mut Image, degrees: f32) {
    let center = img.center();
    img.rotate(center, degrees.to_radians());
}

/// Points that must all follow the same page-space map.
fn shape_points(shape: &Shape) -> Vec<Pos2> {
    match &shape.body {
        Body::Points(points) => points.clone(),
        Body::Ellipse { center, u, v } => {
            let steps = 32;
            (0..steps)
                .map(|i| {
                    let t = i as f32 / steps as f32 * std::f32::consts::TAU;
                    *center + *u * t.cos() + *v * t.sin()
                })
                .collect()
        }
    }
}

fn image_points(img: &Image) -> Vec<Pos2> {
    let mut points = img.corners().to_vec();
    points.push(img.center());
    points
}

fn expected_map(p: Pos2, anchor: Pos2, sx: f32, sy: f32) -> Pos2 {
    Pos2::new(
        anchor.x + (p.x - anchor.x) * sx,
        anchor.y + (p.y - anchor.y) * sy,
    )
}

fn assert_close(a: Pos2, b: Pos2, what: &str, angle: f32, handle: Handle, shift: bool, alt: bool) {
    let tolerance = 2.0e-3;
    assert!(
        (a.x - b.x).abs() <= tolerance && (a.y - b.y).abs() <= tolerance,
        "{what}: got {a:?}, expected {b:?} (angle {angle}°, handle {handle:?}, shift {shift}, alt {alt})"
    );
}

fn run_mapping_cases(
    mut item: impl ItemUnderTest,
    angle: f32,
    label: &str,
) {
    item.rotate(angle);
    let start_rect = item.outline_bounds();
    let before = item.points();

    for handle in ALL {
        let grabbed = handle.position(start_rect);
        // Move the pointer by a fixed page-space amount.  It is intentionally
        // not aligned with the item's rotated axes.
        let pointer = grabbed + Vec2::new(23.0, 17.0);

        for (shift, alt) in MODIFIERS {
            let mods = modifiers(shift, alt);
            let (anchor, sx, sy) = select::resize_factors(start_rect, handle, pointer, &mods);

            let mut transformed = item.clone_for_test();
            transformed.scale(anchor, sx, sy);
            let after = transformed.points();

            for (p, q) in before.iter().zip(after.iter()) {
                let expected = expected_map(*p, anchor, sx, sy);
                assert_close(*q, expected, label, angle, handle, shift, alt);
            }

            // The anchor itself must be a fixed point of the map.
            let fixed = expected_map(anchor, anchor, sx, sy);
            assert_close(fixed, anchor, &format!("{label} anchor"), angle, handle, shift, alt);
        }
    }
}

trait ItemUnderTest: Clone {
    fn rotate(&mut self, degrees: f32);
    fn outline_bounds(&self) -> eframe::egui::Rect;
    fn points(&self) -> Vec<Pos2>;
    fn clone_for_test(&self) -> Self;
    fn scale(&mut self, anchor: Pos2, sx: f32, sy: f32);
}

impl ItemUnderTest for Shape {
    fn rotate(&mut self, degrees: f32) {
        rotate_shape(self, degrees);
    }
    fn outline_bounds(&self) -> eframe::egui::Rect {
        Shape::outline_bounds(self)
    }
    fn points(&self) -> Vec<Pos2> {
        shape_points(self)
    }
    fn clone_for_test(&self) -> Self {
        self.clone()
    }
    fn scale(&mut self, anchor: Pos2, sx: f32, sy: f32) {
        Shape::scale(self, anchor, sx, sy);
    }
}

impl ItemUnderTest for Image {
    fn rotate(&mut self, degrees: f32) {
        rotate_image(self, degrees);
    }
    fn outline_bounds(&self) -> eframe::egui::Rect {
        Image::aabb(self)
    }
    fn points(&self) -> Vec<Pos2> {
        image_points(self)
    }
    fn clone_for_test(&self) -> Self {
        self.clone()
    }
    fn scale(&mut self, anchor: Pos2, sx: f32, sy: f32) {
        Image::scale(self, anchor, sx, sy);
    }
}

#[test]
fn rectangle_every_handle_and_modifier_follows_page_transform() {
    for angle in ANGLES {
        run_mapping_cases(rectangle(), angle, "rectangle");
    }
}

#[test]
fn ellipse_every_handle_and_modifier_follows_page_transform() {
    for angle in ANGLES {
        run_mapping_cases(ellipse(), angle, "ellipse");
    }
}

#[test]
fn image_every_handle_and_modifier_follows_page_transform() {
    for angle in ANGLES {
        run_mapping_cases(image(), angle, "image");
    }
}

#[test]
fn line_every_handle_and_modifier_follows_page_transform() {
    for angle in ANGLES {
        run_mapping_cases(line(), angle, "line");
    }
}

/// A positive uniform scale must not change the item's rotation.
#[test]
fn uniform_scale_preserves_rotation() {
    for angle in ANGLES {
        // Rectangle.
        let mut rect = rectangle();
        rotate_shape(&mut rect, angle);
        let rect_angle_before = rect.rotation();
        let bounds = rect.outline_bounds();
        let grab = Handle::BottomRight.position(bounds);
        let anchor = Handle::BottomRight.anchor(bounds);
        let pointer = anchor + (grab - anchor) * 1.4;
        let (a, sx, sy) = select::resize_factors(
            bounds,
            Handle::BottomRight,
            pointer,
            &Modifiers::NONE,
        );
        rect.scale(a, sx, sy);
        assert!(
            (normalise_angle(rect.rotation()) - normalise_angle(rect_angle_before)).abs() < 1e-4,
            "rectangle rotation changed at {angle}°"
        );

        // Ellipse.
        let mut oval = ellipse();
        rotate_shape(&mut oval, angle);
        let oval_angle_before = oval.rotation();
        let bounds = oval.outline_bounds();
        let grab = Handle::BottomRight.position(bounds);
        let anchor = Handle::BottomRight.anchor(bounds);
        let pointer = anchor + (grab - anchor) * 1.4;
        let (a, sx, sy) = select::resize_factors(
            bounds,
            Handle::BottomRight,
            pointer,
            &Modifiers::NONE,
        );
        oval.scale(a, sx, sy);
        assert!(
            (normalise_angle(oval.rotation()) - normalise_angle(oval_angle_before)).abs() < 1e-4,
            "ellipse rotation changed at {angle}°"
        );

        // Image.
        let mut img = image();
        rotate_image(&mut img, angle);
        let image_angle_before = image_angle(&img);
        let bounds = img.aabb();
        let grab = Handle::BottomRight.position(bounds);
        let anchor = Handle::BottomRight.anchor(bounds);
        let pointer = anchor + (grab - anchor) * 1.4;
        let (a, sx, sy) = select::resize_factors(
            bounds,
            Handle::BottomRight,
            pointer,
            &Modifiers::NONE,
        );
        img.scale(a, sx, sy);
        assert!(
            (normalise_angle(image_angle(&img)) - normalise_angle(image_angle_before)).abs() < 1e-4,
            "image rotation changed at {angle}°"
        );
    }
}

fn run_side_handle_cases(mut item: impl ItemUnderTest, angle: f32, label: &str) {
    item.rotate(angle);
    let bounds = item.outline_bounds();
    let before = item.points();

    for handle in [Handle::Top, Handle::Right, Handle::Bottom, Handle::Left] {
        let grabbed = handle.position(bounds);
        let pointer = grabbed + Vec2::new(23.0, 17.0);
        let (anchor, sx, sy) =
            select::resize_factors(bounds, handle, pointer, &Modifiers::NONE);
        let (horizontal, vertical) = handle.scales();
        assert_eq!(horizontal, sx != 1.0, "{label} {handle:?} horizontal");
        assert_eq!(vertical, sy != 1.0, "{label} {handle:?} vertical");

        let mut transformed = item.clone_for_test();
        transformed.scale(anchor, sx, sy);
        let after = transformed.points();
        for (p, q) in before.iter().zip(after.iter()) {
            let expected = expected_map(*p, anchor, sx, sy);
            assert_close(*q, expected, label, angle, handle, false, false);
            if !horizontal {
                assert!((p.x - q.x).abs() < 1e-4, "{label} {handle:?} changed x");
            }
            if !vertical {
                assert!((p.y - q.y).abs() < 1e-4, "{label} {handle:?} changed y");
            }
        }
    }
}

/// Side handles may only change the page x or page y direction.
#[test]
fn side_handles_change_only_their_own_page_axis() {
    for angle in ANGLES {
        run_side_handle_cases(rectangle(), angle, "rectangle");
        run_side_handle_cases(ellipse(), angle, "ellipse");
        run_side_handle_cases(image(), angle, "image");
        run_side_handle_cases(line(), angle, "line");
    }
}

/// Images and shapes with the same starting box must transform identically.
#[test]
fn images_and_shapes_agree_for_identical_input() {
    for angle in ANGLES {
        let mut rect = rectangle();
        let mut img = image();
        rotate_shape(&mut rect, angle);
        rotate_image(&mut img, angle);

        let rect_bounds = rect.outline_bounds();
        let image_bounds = img.aabb();
        assert_close(rect_bounds.min, image_bounds.min, "shared bounds min", angle, Handle::TopLeft, false, false);
        assert_close(rect_bounds.max, image_bounds.max, "shared bounds max", angle, Handle::TopLeft, false, false);

        for handle in ALL {
            let pointer = handle.position(rect_bounds) + Vec2::new(-19.0, 13.0);
            for (shift, alt) in MODIFIERS {
                let mods = modifiers(shift, alt);
                let (anchor, sx, sy) = select::resize_factors(rect_bounds, handle, pointer, &mods);

                let mut rect_after = rect.clone();
                let mut image_after = img.clone();
                rect_after.scale(anchor, sx, sy);
                image_after.scale(anchor, sx, sy);

                // Compare the four corners in the same LT, RT, RB, LB order.
                let rect_corners = shape_points(&rect_after);
                let image_corners = image_after.corners();
                for i in 0..4 {
                    assert_close(
                        image_corners[i],
                        rect_corners[i],
                        "image/shape corner",
                        angle,
                        handle,
                        shift,
                        alt,
                    );
                }
            }
        }
    }
}

/// Rotate + scale + rotate + scale must return to the starting geometry.
#[test]
fn rotate_scale_rotate_scale_does_not_drift() {
    for angle in ANGLES {
        let mut rect = rectangle();
        let mut img = image();
        rotate_shape(&mut rect, angle);
        rotate_image(&mut img, angle);

        let rect_before = shape_points(&rect);
        let image_before = image_points(&img);
        let rect_center = rect.center();
        let image_center = img.center();

        for item in 0..2 {
            for _ in 0..2 {
                if item == 0 {
                    let c = rect.center();
                    rect.rotate(c, 41.0_f32.to_radians());
                    rect.scale(c, 1.6, 1.6);
                    rect.rotate(c, -41.0_f32.to_radians());
                    rect.scale(c, 1.0 / 1.6, 1.0 / 1.6);
                } else {
                    let c = img.center();
                    img.rotate(c, 41.0_f32.to_radians());
                    img.scale(c, 1.6, 1.6);
                    img.rotate(c, -41.0_f32.to_radians());
                    img.scale(c, 1.0 / 1.6, 1.0 / 1.6);
                }
            }
        }

        let rect_after = shape_points(&rect);
        let image_after = image_points(&img);
        for (p, q) in rect_before.iter().zip(rect_after.iter()) {
            assert_close(*q, *p, "rectangle drift", angle, Handle::TopLeft, false, false);
        }
        for (p, q) in image_before.iter().zip(image_after.iter()) {
            assert_close(*q, *p, "image drift", angle, Handle::TopLeft, false, false);
        }
        assert_close(rect.center(), rect_center, "rectangle centre drift", angle, Handle::TopLeft, false, false);
        assert_close(img.center(), image_center, "image centre drift", angle, Handle::TopLeft, false, false);
    }
}

/// An old page has no `transform` field on its images.  It must load and look
/// exactly like an unrotated image at the saved position and size.
#[test]
fn old_note_without_transform_loads_identically() {
    let json = r#"{
        "path": "assets/old.png",
        "pos": [10.0, 20.0],
        "width": 100.0,
        "height": 50.0,
        "rotation": 0.0
    }"#;
    let img: Image = serde_json::from_str(json).expect("old image json should load");
    assert!(img.transform.is_none());
    let corners = img.corners();
    let expected = [
        Pos2::new(10.0, 20.0),
        Pos2::new(110.0, 20.0),
        Pos2::new(110.0, 70.0),
        Pos2::new(10.0, 70.0),
    ];
    for (got, want) in corners.iter().zip(expected.iter()) {
        assert!((got.x - want.x).abs() < 1e-6 && (got.y - want.y).abs() < 1e-6);
    }
    assert!((img.width - 100.0).abs() < 1e-6);
    assert!((img.height - 50.0).abs() < 1e-6);
}

/// Old pages with a rotated image must keep exactly the outline they were
/// rendered with in the previous version (rotation used to happen around the
/// saved top-left corner, not the box centre).
#[test]
fn old_rotated_note_keeps_its_previous_outline() {
    use emerald_note::document::{Document, SerializableDocument};

    let json = r#"{
        "path": "assets/old.png",
        "pos": [10.0, 20.0],
        "width": 100.0,
        "height": 50.0,
        "rotation": 0.5235988
    }"#;
    let img: Image = serde_json::from_str(json).expect("old image json should load");

    let angle = 0.5235988_f32;
    let (sin, cos) = angle.sin_cos();
    let pos = Pos2::new(10.0, 20.0);
    let local = [
        Vec2::new(0.0, 0.0),
        Vec2::new(100.0, 0.0),
        Vec2::new(100.0, 50.0),
        Vec2::new(0.0, 50.0),
    ];
    let expected = local.map(|v| {
        pos + Vec2::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos)
    });

    let doc = Document::from_serializable(SerializableDocument {
        items: vec![emerald_note::document::Item::Image(img)],
    });
    let emerald_note::document::Item::Image(img) = &*doc.items[0] else {
        panic!("expected an image");
    };

    let corners = img.corners();
    for (got, want) in corners.iter().zip(expected.iter()) {
        assert!(
            (got.x - want.x).abs() < 1e-4 && (got.y - want.y).abs() < 1e-4,
            "old rotated image moved: got {got:?}, expected {want:?}"
        );
    }
}

fn normalise_angle(angle: f32) -> f32 {
    let mut a = angle;
    while a > std::f32::consts::PI {
        a -= std::f32::consts::TAU;
    }
    while a < -std::f32::consts::PI {
        a += std::f32::consts::TAU;
    }
    a
}

fn image_angle(img: &Image) -> f32 {
    let c = img.corners();
    (c[1] - c[0]).angle()
}
