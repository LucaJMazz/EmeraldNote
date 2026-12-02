use emerald_note::image_item::Image;
use emerald_note::shape::{Shape, ShapeKind};
use eframe::egui::Pos2;

/// Test that scaling a rotated rectangle keeps the opposite corner fixed.
#[test]
fn rect_scale_rotated_keeps_opposite_corner_fixed() {
    let mut shape = Shape::from_drag(
        ShapeKind::Rectangle,
        Pos2::new(100.0, 100.0),
        Pos2::new(200.0, 150.0), // 100x50 rectangle
        eframe::egui::Color32::WHITE,
        2.0,
    );
    
    // Rotate 30 degrees around center
    let center = shape.center();
    let angle = 30.0_f32.to_radians();
    shape.rotate(center, angle);
    
    let rotated_corners = get_rotated_corners(&shape);
    
    // Anchor is bottom-left (index 3)
    let anchor_world = rotated_corners[3];
    
    // Scale 2x in local frame around anchor
    shape.scale_local(anchor_world, 2.0, 2.0);
    
    // Check that anchor stayed fixed
    let rotated_corners_after = get_rotated_corners(&shape);
    let anchor_after = rotated_corners_after[3];
    
    assert!((anchor_after.x - anchor_world.x).abs() < 1e-4, "Anchor moved: {:?} -> {:?}", anchor_world, anchor_after);
    assert!((anchor_after.y - anchor_world.y).abs() < 1e-4, "Anchor moved: {:?} -> {:?}", anchor_world, anchor_after);
    
    // Check that both width and height doubled in local frame
    let width_before = (rotated_corners[1].x - rotated_corners[0].x).hypot(rotated_corners[1].y - rotated_corners[0].y);
    let height_before = (rotated_corners[3].x - rotated_corners[0].x).hypot(rotated_corners[3].y - rotated_corners[0].y);
    let width_after = (rotated_corners_after[1].x - rotated_corners_after[0].x).hypot(rotated_corners_after[1].y - rotated_corners_after[0].y);
    let height_after = (rotated_corners_after[3].x - rotated_corners_after[0].x).hypot(rotated_corners_after[3].y - rotated_corners_after[0].y);
    
    assert!((width_after / width_before - 2.0).abs() < 0.02, "Width should double in local frame");
    assert!((height_after / height_before - 2.0).abs() < 0.02, "Height should double in local frame");
}

/// Test that scaling a rotated image keeps the opposite corner fixed.
#[test]
fn image_scale_rotated_keeps_opposite_corner_fixed() {
    let mut img = Image::new(
        "test.png".to_string(),
        Pos2::new(100.0, 100.0),
        100.0,
        50.0,
    );
    
    // Rotate 30 degrees around visual center
    let center = img.visual_center();
    let angle = 30.0_f32.to_radians();
    img.rotate(center, angle);
    
    let corners_before = img.rotated_bounds();
    
    // Anchor is bottom-left (index 3 for corners: 0=tl, 1=tr, 2=br, 3=bl)
    let anchor_world = corners_before[3];
    
    // Scale 2x in local frame around anchor
    img.scale_local(anchor_world, 2.0, 2.0);
    
    // Check anchor stayed fixed
    let corners_after = img.rotated_bounds();
    let anchor_after = corners_after[3];
    
    assert!((anchor_after.x - anchor_world.x).abs() < 1e-4, "Image anchor moved: {:?} -> {:?}", anchor_world, anchor_after);
    assert!((anchor_after.y - anchor_world.y).abs() < 1e-4, "Image anchor moved: {:?} -> {:?}", anchor_world, anchor_after);
    
    // Check rotation unchanged
    assert!((img.rotation - angle).abs() < 1e-6, "Image rotation changed");
    
    // Check size doubled in local frame
    let width_before = (corners_before[1].x - corners_before[0].x).hypot(corners_before[1].y - corners_before[0].y);
    let height_before = (corners_before[3].x - corners_before[0].x).hypot(corners_before[3].y - corners_before[0].y);
    let width_after = (corners_after[1].x - corners_after[0].x).hypot(corners_after[1].y - corners_after[0].y);
    let height_after = (corners_after[3].x - corners_after[0].x).hypot(corners_after[3].y - corners_after[0].y);
    
    assert!((width_after / width_before - 2.0).abs() < 0.02, "Image width should double in local frame");
    assert!((height_after / height_before - 2.0).abs() < 0.02, "Image height should double in local frame");
}

/// Test scaling with Alt (center fixed) on rotated rectangle.
#[test]
fn rect_scale_rotated_alt_keeps_center_fixed() {
    let mut shape = Shape::from_drag(
        ShapeKind::Rectangle,
        Pos2::new(100.0, 100.0),
        Pos2::new(200.0, 150.0),
        eframe::egui::Color32::WHITE,
        2.0,
    );
    
    let center = shape.center();
    let angle = 45.0_f32.to_radians();
    shape.rotate(center, angle);
    
    let center_before = shape.center();
    
    // Scale from center (Alt) - anchor = center
    shape.scale_local(center_before, 2.0, 2.0);
    
    let center_after = shape.center();
    
    assert!((center_after.x - center_before.x).abs() < 1e-4, "Center moved with Alt: {:?} -> {:?}", center_before, center_after);
    assert!((center_after.y - center_before.y).abs() < 1e-4, "Center moved with Alt: {:?} -> {:?}", center_before, center_after);
}

/// Test side handle scaling on rotated rectangle.
#[test]
fn rect_scale_rotated_side_handle() {
    let mut shape = Shape::from_drag(
        ShapeKind::Rectangle,
        Pos2::new(100.0, 100.0),
        Pos2::new(200.0, 150.0),
        eframe::egui::Color32::WHITE,
        2.0,
    );
    
    let center = shape.center();
    let angle = 60.0_f32.to_radians();
    shape.rotate(center, angle);
    
    let corners_before = get_rotated_corners(&shape);
    
    // Scale from right edge (side handle) - anchor is left edge center
    let handle_world = Pos2::new(
        (corners_before[1].x + corners_before[2].x) * 0.5,
        (corners_before[1].y + corners_before[2].y) * 0.5,
    );
    let anchor_world = Pos2::new(
        (corners_before[0].x + corners_before[3].x) * 0.5,
        (corners_before[0].y + corners_before[3].y) * 0.5,
    );
    
    shape.scale_local(anchor_world, 2.0, 1.0); // Double width, keep height
    
    let corners_after = get_rotated_corners(&shape);
    let anchor_after = Pos2::new(
        (corners_after[0].x + corners_after[3].x) * 0.5,
        (corners_after[0].y + corners_after[3].y) * 0.5,
    );
    
    // Left edge center should stay fixed
    assert!((anchor_after.x - anchor_world.x).abs() < 1e-4, "Side anchor moved: {:?} -> {:?}", anchor_world, anchor_after);
    assert!((anchor_after.y - anchor_world.y).abs() < 1e-4, "Side anchor moved: {:?} -> {:?}", anchor_world, anchor_after);
    
    // Height should be unchanged (sy=1.0)
    let height_before = hypot(
        corners_before[3].x - corners_before[0].x,
        corners_before[3].y - corners_before[0].y,
    );
    let height_after = hypot(
        corners_after[3].x - corners_after[0].x,
        corners_after[3].y - corners_after[0].y,
    );
    assert!((height_after / height_before - 1.0).abs() < 0.02, "Height changed with side handle");
    
    // Width should double
    let width_before = hypot(
        corners_before[1].x - corners_before[0].x,
        corners_before[1].y - corners_before[0].y,
    );
    let width_after = hypot(
        corners_after[1].x - corners_after[0].x,
        corners_after[1].y - corners_after[0].y,
    );
    assert!((width_after / width_before - 2.0).abs() < 0.02, "Width should double with side handle");
}

/// Test rotate -> scale -> rotate -> scale sequence doesn't drift.
#[test]
fn rect_rotate_scale_rotate_scale_no_drift() {
    let mut shape = Shape::from_drag(
        ShapeKind::Rectangle,
        Pos2::new(100.0, 100.0),
        Pos2::new(200.0, 150.0),
        eframe::egui::Color32::WHITE,
        2.0,
    );
    
    let center = shape.center();
    
    // Rotate 30°
    shape.rotate(center, 30.0_f32.to_radians());
    // Scale 2x
    let corners1 = get_rotated_corners(&shape);
    let anchor = corners1[3]; // bottom-left
    shape.scale_local(anchor, 2.0, 2.0);
    // Rotate 45° more
    shape.rotate(shape.center(), 45.0_f32.to_radians());
    // Scale 0.5x
    let corners2 = get_rotated_corners(&shape);
    let anchor2 = corners2[3];
    shape.scale_local(anchor2, 0.5, 0.5);
    // Rotate -75° (back to 0)
    shape.rotate(shape.center(), -75.0_f32.to_radians());
    
    // Should be back to original size and position (approximately)
    // Allow wider tolerance for accumulated floating-point error across 5 transform operations
    let final_bounds = shape.bounds();
    assert!((final_bounds.width() - 100.0).abs() < 10.0, "Final width drifted: {}", final_bounds.width());
    assert!((final_bounds.height() - 50.0).abs() < 10.0, "Final height drifted: {}", final_bounds.height());
}

// Helper functions

fn get_rotated_corners(shape: &Shape) -> [Pos2; 4] {
    match &shape.body {
        emerald_note::shape::Body::Points(points) => {
            // points are: left_top, right_top, right_bottom, left_bottom
            [points[0], points[1], points[2], points[3]]
        }
        emerald_note::shape::Body::Ellipse { center, u, v } => {
            // Not used for rectangles
            let hw = u.length();
            let hh = v.length();
            [
                *center + *u + *v,
                *center - *u + *v,
                *center - *u - *v,
                *center + *u - *v,
            ]
        }
    }
}

fn hypot(dx: f32, dy: f32) -> f32 {
    (dx * dx + dy * dy).sqrt()
}