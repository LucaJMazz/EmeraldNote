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

/// Shape dropdown icons (drawn - no SVGs provided).
///
/// All eight use the same square, margin and plain stroke weight, centred in
/// the requested rectangle, so the dropdown reads as one set.
fn shape_stroke(rect: Rect) -> egui::Stroke {
    egui::Stroke::new((rect.width() * 0.11).max(1.25), theme::ICON)
}

/// The common drawing box: a centred square with a small margin.
fn shape_box(rect: Rect) -> Rect {
    let side = rect.width().min(rect.height());
    let square = Rect::from_center_size(rect.center(), Vec2::splat(side));
    square.shrink(side * 0.16)
}

/// Line
pub fn line(painter: &Painter, rect: Rect) {
    let r = shape_box(rect);
    painter.line_segment([r.left_bottom(), r.right_top()], shape_stroke(rect));
}

/// DashedLine
pub fn dashed_line(painter: &Painter, rect: Rect) {
    let r = shape_box(rect);
    let stroke = shape_stroke(rect);
    let y = r.center().y;
    let dash = r.width() / 7.0;
    let gap = dash * 0.7;
    let mut x = r.left();
    while x < r.right() {
        let end = (x + dash).min(r.right());
        painter.line_segment(
            [egui::pos2(x, y), egui::pos2(end, y)],
            stroke,
        );
        x = end + gap;
    }
}

/// DottedLine
pub fn dotted_line(painter: &Painter, rect: Rect) {
    let r = shape_box(rect);
    let y = r.center().y;
    let radius = (rect.width() * 0.055).max(0.8);
    let step = r.width() / 5.0;
    for i in 0..=5 {
        painter.circle_filled(
            egui::pos2(r.left() + i as f32 * step, y),
            radius,
            theme::ICON,
        );
    }
}

/// Arrow (plain stroke: shaft plus an open V head)
pub fn arrow(painter: &Painter, rect: Rect) {
    let r = shape_box(rect);
    let stroke = shape_stroke(rect);
    let y = r.center().y;
    painter.line_segment(
        [egui::pos2(r.left(), y), egui::pos2(r.right(), y)],
        stroke,
    );
    let head = r.width() * 0.28;
    painter.line_segment(
        [egui::pos2(r.right() - head, y - head), egui::pos2(r.right(), y)],
        stroke,
    );
    painter.line_segment(
        [egui::pos2(r.right() - head, y + head), egui::pos2(r.right(), y)],
        stroke,
    );
}

/// DoubleArrow (plain stroke: shaft plus two open V heads)
pub fn double_arrow(painter: &Painter, rect: Rect) {
    let r = shape_box(rect);
    let stroke = shape_stroke(rect);
    let y = r.center().y;
    painter.line_segment(
        [egui::pos2(r.left(), y), egui::pos2(r.right(), y)],
        stroke,
    );
    let head = r.width() * 0.24;
    painter.line_segment(
        [egui::pos2(r.left() + head, y - head), egui::pos2(r.left(), y)],
        stroke,
    );
    painter.line_segment(
        [egui::pos2(r.left() + head, y + head), egui::pos2(r.left(), y)],
        stroke,
    );
    painter.line_segment(
        [egui::pos2(r.right() - head, y - head), egui::pos2(r.right(), y)],
        stroke,
    );
    painter.line_segment(
        [egui::pos2(r.right() - head, y + head), egui::pos2(r.right(), y)],
        stroke,
    );
}

/// Rectangle
pub fn rectangle(painter: &Painter, rect: Rect) {
    let r = shape_box(rect);
    painter.rect_stroke(r, 1.0, shape_stroke(rect), egui::StrokeKind::Middle);
}

/// Ellipse
pub fn ellipse(painter: &Painter, rect: Rect) {
    let r = shape_box(rect);
    let stroke = shape_stroke(rect);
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

/// Axes (X/Y crosshair with open arrow tips)
pub fn axes(painter: &Painter, rect: Rect) {
    let r = shape_box(rect);
    let stroke = shape_stroke(rect);
    let origin = egui::pos2(r.left(), r.bottom());
    let top = egui::pos2(r.left(), r.top());
    let right = egui::pos2(r.right(), r.bottom());

    painter.line_segment([origin, right], stroke);
    painter.line_segment([origin, top], stroke);

    let head = r.width() * 0.22;
    // Y arrow head
    painter.line_segment(
        [egui::pos2(top.x - head, top.y + head), top],
        stroke,
    );
    painter.line_segment(
        [egui::pos2(top.x + head, top.y + head), top],
        stroke,
    );
    // X arrow head
    painter.line_segment(
        [egui::pos2(right.x - head, right.y - head), right],
        stroke,
    );
    painter.line_segment(
        [egui::pos2(right.x - head, right.y + head), right],
        stroke,
    );
}
