use emerald_note::image_item::Image;
use emerald_note::shape::{Shape, ShapeKind};
use emerald_note::settings::Settings;
use eframe::egui::{Pos2, Vec2};

#[test]
fn image_visual_center_matches_bounds_when_unrotated() {
    let img = Image::new(
        "test.png".to_string(),
        Pos2::new(10.0, 20.0),
        100.0,
        50.0,
    );
    // Unrotated: visual center should equal bounds center
    let bounds_center = img.bounds().center();
    let visual_center = img.visual_center();
    assert!((visual_center.x - bounds_center.x).abs() < 1e-6);
    assert!((visual_center.y - bounds_center.y).abs() < 1e-6);
}

#[test]
fn image_visual_center_changes_with_rotation() {
    let mut img = Image::new(
        "test.png".to_string(),
        Pos2::new(0.0, 0.0),
        100.0,
        50.0,
    );
    img.rotation = std::f32::consts::FRAC_PI_2; // 90 degrees
    // Visual center should be at the original center (50, 25) rotated by 90 degrees around the visual center
    // The visual center is the center of the rotated image
    let visual_center = img.visual_center();
    // For an image at (0,0) with size 100x50 rotated 90 degrees around its center:
    // The center stays at the same world position (50, 25) relative to pos (0,0) rotated...
    // Actually pos is the top-left of unrotated. After 90° rotation, pos moves.
    // The visual center should be the unrotated center rotated by 90° around the pivot used during rotation.
    // Since we only changed rotation without going through rotate(), the visual center calculation
    // uses the current pos and rotation.
    // pos=(0,0), width=100, height=50, rotation=90°
    // local_center = (50, 25)
    // rotated 90°: (-25, 50)
    // visual_center = pos + rotated = (0,0) + (-25, 50) = (-25, 50)
    // cos(π/2) is not exactly 0 in floating point, so use a slightly larger tolerance
    assert!((visual_center.x - (-25.0)).abs() < 1e-5);
    assert!((visual_center.y - 50.0).abs() < 1e-5);
}

#[test]
fn image_rotated_bounds_correct_for_90_degrees() {
    let mut img = Image::new(
        "test.png".to_string(),
        Pos2::new(0.0, 0.0),
        100.0,
        50.0,
    );
    img.rotation = std::f32::consts::FRAC_PI_2; // 90 degrees
    let corners = img.rotated_bounds();
    // Visual center = (-25, 50)
    // Original corners: (0,0), (100,0), (100,50), (0,50)
    // Rotated 90° around visual center (-25, 50):
    // (0,0): v=(25,-50) -> v'=(50,25) -> (25, 75)
    // (100,0): v=(125,-50) -> v'=(50,125) -> (25, 175)
    // (100,50): v=(125,0) -> v'=(0,125) -> (-25, 175)
    // (0,50): v=(25,0) -> v'=(0,25) -> (-25, 75)
    let expected = [
        Pos2::new(25.0, 75.0),
        Pos2::new(25.0, 175.0),
        Pos2::new(-25.0, 175.0),
        Pos2::new(-25.0, 75.0),
    ];
    for (actual, exp) in corners.iter().zip(expected.iter()) {
        assert!((actual.x - exp.x).abs() < 1e-5, "x: {} vs {}", actual.x, exp.x);
        assert!((actual.y - exp.y).abs() < 1e-5, "y: {} vs {}", actual.y, exp.y);
    }
}

#[test]
fn image_aabb_encloses_rotated_bounds() {
    let mut img = Image::new(
        "test.png".to_string(),
        Pos2::new(0.0, 0.0),
        100.0,
        50.0,
    );
    img.rotation = std::f32::consts::FRAC_PI_2; // 90 degrees
    let aabb = img.aabb();
    let corners = img.rotated_bounds();
    for corner in corners {
        assert!(aabb.contains(corner), "corner {:?} not in aabb {:?}", corner, aabb);
    }
}

#[test]
fn image_scale_local_preserves_rotation() {
    let mut img = Image::new(
        "test.png".to_string(),
        Pos2::new(0.0, 0.0),
        100.0,
        50.0,
    );
    img.rotation = std::f32::consts::FRAC_PI_2; // 90 degrees
    let rotation_before = img.rotation;
    let visual_center_before = img.visual_center();
    
    // Scale by 2x in local frame around visual center
    img.scale_local(img.visual_center(), 2.0, 2.0);
    
    assert!((img.rotation - rotation_before).abs() < 1e-6, "rotation changed");
    assert!((img.width - 200.0).abs() < 1e-6, "width not doubled");
    assert!((img.height - 100.0).abs() < 1e-6, "height not doubled");
    // Visual center should stay the same when scaling around it
    let visual_center_after = img.visual_center();
    // Use relaxed tolerance for f32 floating-point error in trig computations
    assert!((visual_center_after.x - visual_center_before.x).abs() < 1e-4);
    assert!((visual_center_after.y - visual_center_before.y).abs() < 1e-4);
}

#[test]
fn shape_scale_local_preserves_rotation() {
    // Create a rectangle
    let mut shape = Shape::from_drag(
        ShapeKind::Rectangle,
        Pos2::new(0.0, 0.0),
        Pos2::new(100.0, 50.0),
        eframe::egui::Color32::WHITE,
        2.0,
    );
    // Rotate 45 degrees around center
    let center = shape.center();
    shape.rotate(center, std::f32::consts::FRAC_PI_4);
    
    // Store original dimensions
    let bounds_before = shape.bounds();
    let width_before = bounds_before.width();
    let height_before = bounds_before.height();
    
    // Scale by 2x in local frame around center
    shape.scale_local(center, 2.0, 2.0);
    
    let bounds_after = shape.bounds();
    let width_after = bounds_after.width();
    let height_after = bounds_after.height();
    
    // Dimensions should roughly double (allowing for rotation effects)
    assert!(width_after > width_before * 1.9);
    assert!(height_after > height_before * 1.9);
}

#[test]
fn settings_defaults_include_new_fields() {
    let settings = Settings::default();
    assert!((settings.brush_size - 6.0).abs() < 1e-6);
    assert!((settings.brush_pressure - 0.7).abs() < 1e-6);
    assert!((settings.eraser_size - 20.0).abs() < 1e-6);
}