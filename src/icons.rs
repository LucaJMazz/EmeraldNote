//! Icon rendering using pre-rendered PNG assets.
//!
//! SVGs are converted to PNGs at build time by build.rs. At runtime we just
//! load the PNGs. Only the chevrons and shape-dropdown icons are drawn
//! programmatically.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use eframe::egui::{
    self, Color32, Context, Painter, Rect, TextureHandle, TextureOptions, Vec2,
};

use crate::theme;

/// Cache of loaded textures.
static TEXTURE_CACHE: LazyLock<Mutex<HashMap<String, TextureHandle>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Get the path to the pre-rendered icons directory.
fn icons_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("emerald_icons")
}

/// Load an icon by name (without extension) and return a texture handle.
/// The texture is cached per egui Context.
fn get_texture(ctx: &Context, name: &str) -> Option<TextureHandle> {
    let cache_key = name.to_string();
    if let Some(tex) = TEXTURE_CACHE.lock().unwrap().get(&cache_key) {
        return Some(tex.clone());
    }

    let path = icons_dir().join(format!("{}.png", name));
    if !path.exists() {
        eprintln!("Icon not found: {}", path.display());
        return None;
    }

    let png_data = std::fs::read(&path).ok()?;
    let img = image::load_from_memory(&png_data).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    let color_image = egui::ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize],
        &img,
    );
    let tex = ctx.load_texture(
        format!("icon_{}", name),
        color_image,
        TextureOptions::LINEAR,
    );

    TEXTURE_CACHE.lock().unwrap().insert(cache_key.clone(), tex.clone());
    Some(tex)
}

/// Draw an icon texture into the given rect, tinted to `color` (for SVGs)
/// or untinted (for PNG logo). The icon is scaled to fit the rect preserving
/// aspect ratio.
fn draw_icon(ctx: &Context, painter: &Painter, name: &str, rect: Rect, color: Color32) {
    if let Some(tex) = get_texture(ctx, name) {
        let tex_size = tex.size_vec2();
        let scale = (rect.width() / tex_size.x).min(rect.height() / tex_size.y);
        let draw_size = tex_size * scale;
        let draw_rect = Rect::from_center_size(rect.center(), draw_size);

        // For SVG icons, we tint by using a modulated color.
        // The PNG logo should not be tinted.
        let is_png = name == "emeraldNote_LQ";
        let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        if is_png {
            painter.image(tex.id(), draw_rect, uv, Color32::WHITE);
        } else {
            painter.image(tex.id(), draw_rect, uv, color);
        }
    } else {
        // Missing icon - draw a red X so it's obvious.
        let stroke = egui::Stroke::new(2.0, Color32::RED);
        painter.line_segment([rect.min, rect.max], stroke);
        painter.line_segment([rect.min + Vec2::new(rect.width(), 0.0), rect.max - Vec2::new(rect.width(), 0.0)], stroke);
    }
}

/// Rail: Folders (Document.svg)
pub fn document(ctx: &Context, painter: &Painter, rect: Rect) {
    draw_icon(ctx, painter, "Document", rect, Color32::WHITE);
}

/// Rail: Page Settings (Spiral Bound Booklet.svg)
pub fn notebook(ctx: &Context, painter: &Painter, rect: Rect, background: Color32) {
    // The SVG has a transparent background; we draw the background behind it.
    painter.rect_filled(rect, 4.0, background);
    draw_icon(ctx, painter, "Spiral Bound Booklet", rect, Color32::WHITE);
}

/// Rail: Settings (Settings.svg)
pub fn gear(ctx: &Context, painter: &Painter, rect: Rect, background: Color32) {
    painter.rect_filled(rect, 4.0, background);
    draw_icon(ctx, painter, "Settings", rect, Color32::WHITE);
}

/// Toolbar: Pen (Ball Point Pen.svg)
pub fn pen(ctx: &Context, painter: &Painter, rect: Rect) {
    draw_icon(ctx, painter, "Ball Point Pen", rect, Color32::WHITE);
}

/// Toolbar: Eraser (Eraser.svg)
pub fn eraser(ctx: &Context, painter: &Painter, rect: Rect) {
    draw_icon(ctx, painter, "Eraser", rect, Color32::WHITE);
}

/// Toolbar: Select/Hand (Hand Cursor.svg)
pub fn hand(ctx: &Context, painter: &Painter, rect: Rect) {
    draw_icon(ctx, painter, "Hand Cursor", rect, Color32::WHITE);
}

/// Toolbar: Text (Text.svg)
pub fn text(ctx: &Context, painter: &Painter, rect: Rect) {
    draw_icon(ctx, painter, "Text", rect, Color32::WHITE);
}

/// Toolbar: Zoom (Zoom In.svg)
pub fn zoom(ctx: &Context, painter: &Painter, rect: Rect) {
    draw_icon(ctx, painter, "Zoom In", rect, Color32::WHITE);
}

/// Toolbar: Shapes - Pentagon.svg (generic shapes icon)
pub fn shapes(ctx: &Context, painter: &Painter, rect: Rect) {
    draw_icon(ctx, painter, "Pentagon", rect, Color32::WHITE);
}

/// Toolbar: Calculator (Calculator.svg)
pub fn calculator(ctx: &Context, painter: &Painter, rect: Rect) {
    draw_icon(ctx, painter, "Calculator", rect, Color32::WHITE);
}

/// Toolbar: Undo (Undo.svg)
pub fn undo(ctx: &Context, painter: &Painter, rect: Rect) {
    draw_icon(ctx, painter, "Undo", rect, Color32::WHITE);
}

/// Toolbar: Redo (Redo.svg)
pub fn redo(ctx: &Context, painter: &Painter, rect: Rect) {
    draw_icon(ctx, painter, "Redo", rect, Color32::WHITE);
}

/// Toolbar: Import PDF (Import Pdf.svg)
pub fn import_pdf(ctx: &Context, painter: &Painter, rect: Rect) {
    draw_icon(ctx, painter, "Import Pdf", rect, Color32::WHITE);
}

/// Toolbar: Import Image (Image.svg)
pub fn import_image(ctx: &Context, painter: &Painter, rect: Rect) {
    draw_icon(ctx, painter, "Image", rect, Color32::WHITE);
}

/// Toolbar: Colour Swap (Sorting Arrows Horizontal.svg)
pub fn swap_colors(ctx: &Context, painter: &Painter, rect: Rect) {
    draw_icon(ctx, painter, "Sorting Arrows Horizontal", rect, Color32::WHITE);
}

/// Logo - use the PNG file, no tinting
pub fn logo(ctx: &Context, painter: &Painter, rect: Rect) {
    draw_icon(ctx, painter, "emeraldNote_LQ", rect, Color32::WHITE);
}

/// Chevron right (for collapsed folders) - drawn
pub fn chevron_right(painter: &Painter, rect: Rect) {
    let stroke = egui::Stroke::new((rect.width() * 0.1).max(1.8), theme::ICON);
    let center = rect.center();
    let w = rect.width() * 0.4;
    let h = rect.height() * 0.4;
    painter.line_segment(
        [center + Vec2::new(-w * 0.3, -h * 0.5), center + Vec2::new(w * 0.3, 0.0)],
        stroke,
    );
    painter.line_segment(
        [center + Vec2::new(w * 0.3, 0.0), center + Vec2::new(-w * 0.3, h * 0.5)],
        stroke,
    );
}

/// Chevron down (for expanded folders) - drawn
pub fn chevron_down(painter: &Painter, rect: Rect) {
    let stroke = egui::Stroke::new((rect.width() * 0.1).max(1.8), theme::ICON);
    let center = rect.center();
    let w = rect.width() * 0.4;
    let h = rect.height() * 0.4;
    painter.line_segment(
        [center + Vec2::new(-w * 0.5, -h * 0.3), center + Vec2::new(0.0, h * 0.3)],
        stroke,
    );
    painter.line_segment(
        [center + Vec2::new(0.0, h * 0.3), center + Vec2::new(w * 0.5, -h * 0.3)],
        stroke,
    );
}

/// Shape dropdown icons (drawn - no SVGs provided)
/// Line
pub fn line(painter: &Painter, rect: Rect) {
    let stroke = egui::Stroke::new((rect.width() * 0.12).max(1.5), theme::ICON);
    let margin = rect.width() * 0.15;
    painter.line_segment(
        [rect.min + Vec2::new(margin, rect.height() - margin), rect.max - Vec2::new(margin, margin)],
        stroke,
    );
}

/// DashedLine
pub fn dashed_line(painter: &Painter, rect: Rect) {
    let stroke = egui::Stroke::new((rect.width() * 0.12).max(1.5), theme::ICON);
    let margin = rect.width() * 0.15;
    let y = rect.center().y;
    let dash_len = (rect.width() - 2.0 * margin) / 6.0;
    for i in 0..3 {
        let x1 = margin + i as f32 * 2.0 * dash_len;
        let x2 = x1 + dash_len;
        painter.line_segment(
            [rect.min + Vec2::new(x1, y), rect.min + Vec2::new(x2, y)],
            stroke,
        );
    }
}

/// DottedLine
pub fn dotted_line(painter: &Painter, rect: Rect) {
    let stroke = egui::Stroke::new((rect.width() * 0.15).max(2.0), theme::ICON);
    let margin = rect.width() * 0.15;
    let y = rect.center().y;
    let dot_spacing = (rect.width() - 2.0 * margin) / 7.0;
    for i in 0..8 {
        let x = margin + i as f32 * dot_spacing;
        painter.circle_filled(rect.min + Vec2::new(x, y), stroke.width * 0.5, theme::ICON);
    }
}

/// Arrow
pub fn arrow(painter: &Painter, rect: Rect) {
    let stroke = egui::Stroke::new((rect.width() * 0.1).max(1.4), theme::ICON);
    let r = rect.shrink(rect.width() * 0.15);
    let shaft_w = r.width() * 0.3;
    let head_h = r.height() * 0.35;
    // Shaft
    painter.rect_filled(
        Rect::from_min_max(
            egui::pos2(r.center().x - shaft_w * 0.5, r.top()),
            egui::pos2(r.center().x + shaft_w * 0.5, r.bottom() - head_h),
        ),
        0.0,
        theme::ICON,
    );
    // Head (triangle)
    let head_tip = egui::pos2(r.center().x, r.bottom());
    let head_left = egui::pos2(r.center().x - r.width() * 0.35, r.bottom() - head_h);
    let head_right = egui::pos2(r.center().x + r.width() * 0.35, r.bottom() - head_h);
    painter.add(egui::Shape::convex_polygon(
        vec![head_tip, head_left, head_right],
        theme::ICON,
        egui::Stroke::NONE,
    ));
}

/// DoubleArrow
pub fn double_arrow(painter: &Painter, rect: Rect) {
    let stroke = egui::Stroke::new((rect.width() * 0.1).max(1.4), theme::ICON);
    let r = rect.shrink(rect.width() * 0.15);
    let shaft_w = r.width() * 0.25;
    let head_h = r.height() * 0.3;
    // Top arrow (pointing up)
    painter.rect_filled(
        Rect::from_min_max(
            egui::pos2(r.center().x - shaft_w * 0.5, r.top()),
            egui::pos2(r.center().x + shaft_w * 0.5, r.center().y - head_h),
        ),
        0.0,
        theme::ICON,
    );
    let tip1 = egui::pos2(r.center().x, r.top());
    let left1 = egui::pos2(r.center().x - r.width() * 0.3, r.top() + head_h);
    let right1 = egui::pos2(r.center().x + r.width() * 0.3, r.top() + head_h);
    painter.add(egui::Shape::convex_polygon(vec![tip1, left1, right1], theme::ICON, egui::Stroke::NONE));
    // Bottom arrow (pointing down)
    painter.rect_filled(
        Rect::from_min_max(
            egui::pos2(r.center().x - shaft_w * 0.5, r.center().y + head_h),
            egui::pos2(r.center().x + shaft_w * 0.5, r.bottom()),
        ),
        0.0,
        theme::ICON,
    );
    let tip2 = egui::pos2(r.center().x, r.bottom());
    let left2 = egui::pos2(r.center().x - r.width() * 0.3, r.bottom() - head_h);
    let right2 = egui::pos2(r.center().x + r.width() * 0.3, r.bottom() - head_h);
    painter.add(egui::Shape::convex_polygon(vec![tip2, left2, right2], theme::ICON, egui::Stroke::NONE));
}

/// Rectangle
pub fn rectangle(painter: &Painter, rect: Rect) {
    let stroke = egui::Stroke::new((rect.width() * 0.1).max(1.4), theme::ICON);
    let r = rect.shrink(rect.width() * 0.15);
    let radius = (r.width() * 0.08) as u8;
    painter.rect_stroke(r, radius, stroke, egui::StrokeKind::Middle);
}

/// Ellipse
pub fn ellipse(painter: &Painter, rect: Rect) {
    let stroke = egui::Stroke::new((rect.width() * 0.1).max(1.4), theme::ICON);
    let r = rect.shrink(rect.width() * 0.15);
    let center = r.center();
    let rx = r.width() * 0.5;
    let ry = r.height() * 0.5;
    let mut points = Vec::new();
    for i in 0..=32 {
        let angle = i as f32 * std::f32::consts::TAU / 32.0;
        let (sin, cos) = angle.sin_cos();
        points.push(center + Vec2::new(cos * rx, sin * ry));
    }
    painter.add(egui::Shape::closed_line(points, stroke));
}

/// Axes (crosshair)
pub fn axes(painter: &Painter, rect: Rect) {
    let stroke = egui::Stroke::new((rect.width() * 0.1).max(1.4), theme::ICON);
    let center = rect.center();
    let r = rect.width().min(rect.height()) * 0.35;
    // Vertical line
    painter.line_segment(
        [center + Vec2::new(0.0, -r), center + Vec2::new(0.0, r)],
        stroke,
    );
    // Horizontal line
    painter.line_segment(
        [center + Vec2::new(-r, 0.0), center + Vec2::new(r, 0.0)],
        stroke,
    );
    // Arrow tips on ends
    let tip_len = r * 0.15;
    // Top
    painter.line_segment(
        [center + Vec2::new(-tip_len, -r + tip_len), center + Vec2::new(0.0, -r)],
        stroke,
    );
    painter.line_segment(
        [center + Vec2::new(tip_len, -r + tip_len), center + Vec2::new(0.0, -r)],
        stroke,
    );
    // Bottom
    painter.line_segment(
        [center + Vec2::new(-tip_len, r - tip_len), center + Vec2::new(0.0, r)],
        stroke,
    );
    painter.line_segment(
        [center + Vec2::new(tip_len, r - tip_len), center + Vec2::new(0.0, r)],
        stroke,
    );
    // Left
    painter.line_segment(
        [center + Vec2::new(-r + tip_len, -tip_len), center + Vec2::new(-r, 0.0)],
        stroke,
    );
    painter.line_segment(
        [center + Vec2::new(-r + tip_len, tip_len), center + Vec2::new(-r, 0.0)],
        stroke,
    );
    // Right
    painter.line_segment(
        [center + Vec2::new(r - tip_len, -tip_len), center + Vec2::new(r, 0.0)],
        stroke,
    );
    painter.line_segment(
        [center + Vec2::new(r - tip_len, tip_len), center + Vec2::new(r, 0.0)],
        stroke,
    );
}