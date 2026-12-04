//! Basic geometry tests for images and the shared page-axis transform.
//!
//! The full handle/modifier matrix lives in `page_scale_tests.rs`.

use eframe::egui::{Modifiers, Pos2};
use emerald_note::image_item::Image;
use emerald_note::select::{self, Handle};
use emerald_note::shape::{Shape, ShapeKind};
use emerald_note::settings::Settings;

#[test]
fn image_center_is_the_unrotated_box_center() {
    let img = Image::new(
        "test.png".to_string(),
        Pos2::new(10.0, 20.0),
        100.0,
        50.0,
    );
    assert!((img.center().x - 60.0).abs() < 1e-6);
    assert!((img.center().y - 45.0).abs() < 1e-6);
}

#[test]
fn image_rotates_around_its_center_like_a_shape() {
    let mut img = Image::new(
        "test.png".to_string(),
        Pos2::new(0.0, 0.0),
        100.0,
        50.0,
    );
    let center = img.center();
    img.rotate(center, std::f32::consts::FRAC_PI_2);
    // A rotation about the centre must not move the centre.
    assert!((img.center().x - center.x).abs() < 1e-4);
    assert!((img.center().y - center.y).abs() < 1e-4);
    // 90 degrees turns the 100x50 box into a 50x100 axis-aligned box.
    let aabb = img.aabb();
    assert!((aabb.width() - 50.0).abs() < 1e-4, "width {}", aabb.width());
    assert!((aabb.height() - 100.0).abs() < 1e-4, "height {}", aabb.height());
}

#[test]
fn image_aabb_encloses_all_corners() {
    let mut img = Image::new(
        "test.png".to_string(),
        Pos2::new(0.0, 0.0),
        100.0,
        50.0,
    );
    img.rotation = 37.0_f32.to_radians();
    let aabb = img.aabb();
    for corner in img.corners() {
        assert!(aabb.contains(corner), "corner {corner:?} not in {aabb:?}");
    }
}

#[test]
fn image_without_transform_is_a_plain_rectangle() {
    let img = Image::new(
        "test.png".to_string(),
        Pos2::new(10.0, 20.0),
        100.0,
        50.0,
    );
    let corners = img.corners();
    let expected = [
        Pos2::new(10.0, 20.0),
        Pos2::new(110.0, 20.0),
        Pos2::new(110.0, 70.0),
        Pos2::new(10.0, 70.0),
    ];
    for (got, want) in corners.iter().zip(expected.iter()) {
        assert!((got.x - want.x).abs() < 1e-6);
        assert!((got.y - want.y).abs() < 1e-6);
    }
    assert!(img.transform.is_none());
}

#[test]
fn uniform_page_scale_of_a_rotated_shape_keeps_its_angle() {
    let mut shape = Shape::from_drag(
        ShapeKind::Rectangle,
        Pos2::new(0.0, 0.0),
        Pos2::new(100.0, 50.0),
        eframe::egui::Color32::WHITE,
        2.0,
    );
    let center = shape.center();
    shape.rotate(center, 37.0_f32.to_radians());
    let angle_before = shape.rotation();

    let bounds = shape.outline_bounds();
    let grab = Handle::BottomRight.position(bounds);
    let anchor = Handle::BottomRight.anchor(bounds);
    let pointer = anchor + (grab - anchor) * 1.7;
    let (a, sx, sy) =
        select::resize_factors(bounds, Handle::BottomRight, pointer, &Modifiers::NONE);
    shape.scale(a, sx, sy);

    assert!((shape.rotation() - angle_before).abs() < 1e-4);
}

#[test]
fn non_uniform_scale_of_a_rotated_image_stores_a_transform() {
    let mut img = Image::new(
        "test.png".to_string(),
        Pos2::new(100.0, 80.0),
        160.0,
        90.0,
    );
    let center = img.center();
    img.rotate(center, 30.0_f32.to_radians());

    let bounds = img.aabb();
    let anchor = Handle::BottomRight.anchor(bounds);
    img.scale(anchor, 1.3, 0.7);
    assert!(img.transform.is_some());

    // The four corners must still be an exact parallelogram.
    let c = img.corners();
    let u = (c[1] - c[0]) * 0.5;
    let v = (c[3] - c[0]) * 0.5;
    assert!(((c[2] - c[0]) - (u + v) * 2.0).length() < 1e-4);
}

#[test]
fn sheared_image_transform_survives_save_and_load() {
    let mut img = Image::new(
        "test.png".to_string(),
        Pos2::new(100.0, 80.0),
        160.0,
        90.0,
    );
    let center = img.center();
    img.rotate(center, 30.0_f32.to_radians());
    let anchor = Handle::Right.anchor(img.aabb());
    img.scale(anchor, 1.4, 1.0);
    assert!(img.transform.is_some());

    let before = img.corners();
    let json = serde_json::to_string(&img).expect("image should serialise");
    assert!(json.contains("transform"), "new field missing from {json}");
    let loaded: Image = serde_json::from_str(&json).expect("image should load");
    let after = loaded.corners();

    for (a, b) in before.iter().zip(after.iter()) {
        assert!((a.x - b.x).abs() < 1e-4 && (a.y - b.y).abs() < 1e-4);
    }
}

#[test]
fn sheared_image_hit_testing_uses_the_transformed_outline() {
    let mut img = Image::new(
        "test.png".to_string(),
        Pos2::new(100.0, 80.0),
        160.0,
        90.0,
    );
    let center = img.center();
    img.rotate(center, 30.0_f32.to_radians());
    let anchor = Handle::Right.anchor(img.aabb());
    img.scale(anchor, 1.4, 1.0);
    assert!(img.transform.is_some());

    let expected_uv = [
        Pos2::new(0.0, 0.0),
        Pos2::new(1.0, 0.0),
        Pos2::new(1.0, 1.0),
        Pos2::new(0.0, 1.0),
    ];
    for (corner, want) in img.corners().iter().zip(expected_uv.iter()) {
        let uv = img.uv_at(*corner).expect("corner should be inside the outline");
        assert!((uv.x - want.x).abs() < 1e-4 && (uv.y - want.y).abs() < 1e-4);
    }

    assert!(img.hit(img.center(), 0.0));
    assert!(!img.hit(img.center() + eframe::egui::Vec2::new(500.0, 0.0), 0.0));
}

#[test]
fn settings_defaults_include_new_fields() {
    let settings = Settings::default();
    assert!((settings.brush_size - 6.0).abs() < 1e-6);
    assert!((settings.brush_pressure - 0.7).abs() < 1e-6);
    assert!((settings.eraser_size - 20.0).abs() < 1e-6);
}
