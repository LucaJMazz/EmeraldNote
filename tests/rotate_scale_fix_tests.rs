//! Regression tests for the round-5 page-axis scaling rule.
//!
//! The exhaustive matrix of handles/modifiers/angles is in
//! `page_scale_tests.rs`; these are the small, readable cases that used to
//! fail when scaling was done in the item's rotated frame.

use eframe::egui::{Color32, Modifiers, Pos2, Vec2};
use emerald_note::image_item::Image;
use emerald_note::select::{self, Handle};
use emerald_note::shape::{Shape, ShapeKind};

fn rectangle() -> Shape {
    Shape::from_drag(
        ShapeKind::Rectangle,
        Pos2::new(100.0, 100.0),
        Pos2::new(200.0, 150.0),
        Color32::WHITE,
        2.0,
    )
}

fn image() -> Image {
    Image::new(
        "test.png".to_string(),
        Pos2::new(100.0, 100.0),
        100.0,
        50.0,
    )
}

#[test]
fn rotated_rectangle_scales_from_the_opposite_corner_on_page_axes() {
    let mut shape = rectangle();
    let center = shape.center();
    shape.rotate(center, 30.0_f32.to_radians());

    let bounds = shape.outline_bounds();
    let anchor = Handle::BottomRight.anchor(bounds);
    let pointer = Handle::BottomRight.position(bounds) + Vec2::new(30.0, 20.0);
    let (a, sx, sy) =
        select::resize_factors(bounds, Handle::BottomRight, pointer, &Modifiers::NONE);

    let before = match &shape.body {
        emerald_note::shape::Body::Points(points) => points.clone(),
        _ => unreachable!(),
    };
    shape.scale(a, sx, sy);
    let after = match &shape.body {
        emerald_note::shape::Body::Points(points) => points.clone(),
        _ => unreachable!(),
    };

    for (p, q) in before.iter().zip(after.iter()) {
        let expected = Pos2::new(a.x + (p.x - a.x) * sx, a.y + (p.y - a.y) * sy);
        assert!((q.x - expected.x).abs() < 1e-4);
        assert!((q.y - expected.y).abs() < 1e-4);
    }
    assert!((anchor.x - a.x).abs() < 1e-6 && (anchor.y - a.y).abs() < 1e-6);
}

#[test]
fn rotated_image_scales_from_the_opposite_corner_on_page_axes() {
    let mut img = image();
    let center = img.center();
    img.rotate(center, 30.0_f32.to_radians());

    let bounds = img.aabb();
    let anchor = Handle::BottomRight.anchor(bounds);
    let pointer = Handle::BottomRight.position(bounds) + Vec2::new(30.0, 20.0);
    let (a, sx, sy) =
        select::resize_factors(bounds, Handle::BottomRight, pointer, &Modifiers::NONE);

    let before = img.corners();
    img.scale(a, sx, sy);
    let after = img.corners();

    for (p, q) in before.iter().zip(after.iter()) {
        let expected = Pos2::new(a.x + (p.x - a.x) * sx, a.y + (p.y - a.y) * sy);
        assert!((q.x - expected.x).abs() < 1e-4);
        assert!((q.y - expected.y).abs() < 1e-4);
    }
    assert!((img.center().x - (a.x + (center.x - a.x) * sx)).abs() < 1e-4);
    assert!((img.center().y - (a.y + (center.y - a.y) * sy)).abs() < 1e-4);
}

#[test]
fn side_handles_only_change_their_page_axis() {
    let mut img = image();
    let center = img.center();
    img.rotate(center, 137.0_f32.to_radians());

    let bounds = img.aabb();
    let before = img.corners();
    let pointer = Handle::Right.position(bounds) + Vec2::new(25.0, 19.0);
    let (a, sx, sy) = select::resize_factors(bounds, Handle::Right, pointer, &Modifiers::NONE);
    assert_eq!(sy, 1.0);

    img.scale(a, sx, sy);
    let after = img.corners();
    for (p, q) in before.iter().zip(after.iter()) {
        let expected = Pos2::new(a.x + (p.x - a.x) * sx, p.y);
        assert!((q.x - expected.x).abs() < 1e-4);
        assert!((q.y - expected.y).abs() < 1e-4);
    }
}

#[test]
fn rotate_scale_rotate_scale_does_not_drift() {
    let mut img = image();
    let center = img.center();
    img.rotate(center, 30.0_f32.to_radians());
    let before = img.corners();

    for _ in 0..3 {
        let c = img.center();
        img.rotate(c, 29.0_f32.to_radians());
        img.scale(c, 1.4, 1.4);
        img.rotate(c, -29.0_f32.to_radians());
        img.scale(c, 1.0 / 1.4, 1.0 / 1.4);
    }

    let after = img.corners();
    for (p, q) in before.iter().zip(after.iter()) {
        assert!((p.x - q.x).abs() < 1e-3, "drift x: {p:?} -> {q:?}");
        assert!((p.y - q.y).abs() < 1e-3, "drift y: {p:?} -> {q:?}");
    }
}
