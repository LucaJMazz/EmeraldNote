//! Stage 5: shapes.
//!
//! The shape buttons draw a straight line, a dashed line, a dotted line, an
//! arrow, a double arrow, a rectangle, an ellipse, or a pair of
//! x/y axes. A shape is added to the page when you let go of the mouse/pen.
//! After that the Select tool can move it, resize it with the square handles,
//! rotate it with the round knob, or delete it with the Delete key.

use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::Instant;

use eframe::egui::{
    self, Color32, CursorIcon, Key, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, Rect, Vec2,
};

use crate::calculator::Calculator;
use crate::canvas::Camera;
use crate::document::{Document, History, Item};
use crate::fonts::TextFontFamily;
use crate::icons;
use crate::image_item::Image;
use image::ImageReader;
use crate::ink::{InkPoint, Stroke};
use crate::paper::{self, Paper};
use crate::pdf::open_pdf_items_from_path;
use crate::pen;
use crate::select::{self, Handle};
use crate::settings::{Action, Settings, shortcut_held, shortcut_held_allow_shift, shortcut_pressed};
use crate::shape::{Body, Shape, ShapeKind};
use uuid::Uuid;
use crate::sidebar::{PanelSection, SidebarAction, SidebarState};
use crate::storage::{
    create_folder, create_page, delete_folder, delete_page, folder_default_paper, load_page,
    rename_page, save_page, set_folder_default_paper,
};
use crate::text::{PADDING, TextBox};
use crate::theme;

/// Compress an error into one short line for the toast.
fn short_message(message: &str) -> String {
    let line = message.lines().next().unwrap_or(message).trim();
    let mut text: String = line.chars().take(120).collect();
    if line.chars().count() > 120 {
        text.push('…');
    }
    text
}

/// Relative path used in saved pages for an image asset.
///
/// Both clipboard paste and file import use this shape: `folder/assets/name`.
pub fn image_asset_relative_path(folder_id: &str, filename: &str) -> String {
    format!("{}/assets/{}", folder_id, filename)
}

/// Copy an image into `<notes_root>/<folder_id>/assets/` and build its item.
///
/// This is the single file-import path (paste uses the same asset layout), so
/// the saved page can find the image again after reloading.
pub fn import_image_asset(
    notes_root: &std::path::Path,
    folder_id: &str,
    src_path: &std::path::Path,
    pos: Pos2,
) -> Result<crate::image_item::Image, String> {
    use image::GenericImageView;

    let img = image::open(src_path).map_err(|e| format!("Failed to load image: {}", e))?;
    let (orig_w, orig_h) = img.dimensions();

    let assets_dir = notes_root.join(folder_id).join("assets");
    std::fs::create_dir_all(&assets_dir)
        .map_err(|e| format!("Failed to create assets dir: {}", e))?;

    let ext = src_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png");
    let filename = format!("{}.{}", uuid::Uuid::new_v4(), ext);
    let dest_path = assets_dir.join(&filename);

    std::fs::copy(src_path, &dest_path).map_err(|e| format!("Failed to copy image: {}", e))?;

    let rel_path = image_asset_relative_path(folder_id, &filename);
    Ok(crate::image_item::Image::new(
        rel_path,
        pos,
        orig_w as f32,
        orig_h as f32,
    ))
}

/// Run an image picker and import only when something was picked.
///
/// Cancelling is `Ok(())` and must never touch the page or show an error.
pub fn pick_and_import_image<P, I>(pick: P, import: I) -> Result<(), String>
where
    P: FnOnce() -> Option<std::path::PathBuf>,
    I: FnOnce(&std::path::Path) -> Result<(), String>,
{
    match pick() {
        Some(path) => import(&path),
        None => Ok(()),
    }
}

/// Check if a point is inside a polygon using ray casting.
pub fn point_in_polygon(point: Pos2, polygon: &[Pos2]) -> bool {
    if polygon.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut prev = polygon.len() - 1;
    for curr in 0..polygon.len() {
        let a = polygon[curr];
        let b = polygon[prev];
        if (a.y > point.y) != (b.y > point.y) {
            let x_intersect = a.x + (point.y - a.y) / (b.y - a.y) * (b.x - a.x);
            if point.x < x_intersect {
                inside = !inside;
            }
        }
        prev = curr;
    }
    inside
}

/// Sample points along a line segment.
pub fn sample_segment(a: Pos2, b: Pos2, count: usize) -> Vec<Pos2> {
    let mut points = Vec::with_capacity(count);
    for i in 0..count {
        let t = i as f32 / count as f32;
        points.push(Pos2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t));
    }
    points
}

/// Colour of the ink. A soft emerald green.
const INK: egui::Color32 = egui::Color32::from_rgb(90, 220, 170);

/// Colour of typed text.
const TEXT_COLOR: egui::Color32 = egui::Color32::from_gray(232);

/// Colour of selection boxes and the editing outline.
const ACCENT: egui::Color32 = crate::theme::ACCENT;

/// How many undo steps we keep. "Deep" history.
const HISTORY_LIMIT: usize = 200;

/// How far from a stroke a click still counts as hitting it, in screen points.
const PICK_SLOP: f32 = 5.0;

// The eraser's radius, in screen points, is settings.eraser_size * 0.5.

/// A selection smaller than this (in screen points, in both directions) has
/// its handles piled on top of each other, so the whole box just moves.
const MIN_HANDLE_BOX: f32 = 24.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Pen,
    Select,
    Text,
    Eraser,
    /// Pick a colour from whatever is under the pointer.
    Eyedropper,
    /// Zoom tool: click and drag to zoom in/out (like Photoshop).
    Zoom,
    /// One of the nine shape tools. The kind is remembered inside the tool so
    /// the toolbar button can stay highlighted while you draw.
    Shape(ShapeKind),
}

/// Which colour the colour picker is currently editing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ColorPickerTarget {
    Primary,
    Secondary,
    PageColour,
    LineColour,
    Text,
}

/// Where a stroke came from: Pen (tablet) or Mouse/trackpad.


/// What the current mouse/pen drag is doing.
///
/// We decide this once, when the drag starts, so that pressing Space halfway
/// through a stroke does not turn the rest of the stroke into a pan.
#[derive(Clone, Copy, PartialEq)]
enum DragMode {
    Idle,
    Draw,
    Pan,
    Zoom,
    Transform,
    Erase,
    Shape,
    BrushSize,
    Lasso,
}

#[derive(Clone, Copy, PartialEq)]
enum TransformKind {
    Move,
    Resize(Handle),
    Rotate,
}

/// The item's shape when a transform drag started.
enum StartShape {
    Stroke(Vec<InkPoint>),
    Text {
        pos: Pos2,
        width: f32,
        font_size: f32,
        text: String,
    },
    Shape(Shape),
    Image(Image),
}

/// The shape a transform drag wants to produce.
enum Change {
    Stroke(Vec<InkPoint>),
    Text {
        pos: Pos2,
        width: f32,
        font_size: f32,
    },
    Shape(Shape),
    Image(Image),
}

/// Everything we need while a selection is being dragged.
///
/// We keep the shape as it was when the drag started and rebuild it from that
/// every frame, so the result never drifts and undo sees one clean change.
struct TransformDrag {
    /// Which item in `doc.items` we are changing.
    id: uuid::Uuid,
    kind: TransformKind,
    /// Pointer position when the drag started, in page coordinates.
    start_pointer: Pos2,
    /// The item's box when the drag started, in page coordinates.
    start_rect: Rect,
    shape: StartShape,
    /// True once we have made a change worth undoing.
    recorded: bool,
}

/// Everything we need while a GROUP of items is being dragged.
struct GroupTransformDrag {
    /// IDs of all items being transformed.
    ids: Vec<uuid::Uuid>,
    kind: TransformKind,
    /// Pointer position when the drag started, in page coordinates.
    start_pointer: Pos2,
    /// The group's bounding box when the drag started, in page coordinates.
    start_rect: Rect,
    /// Snapshot of each item's state at drag start.
    item_snapshots: Vec<(uuid::Uuid, StartShape)>,
    /// True once we have made a change worth undoing.
    recorded: bool,
}

/// A text box being typed into.
///
/// A brand new box is only added to the document once it has some text, so
/// cancelling an empty one leaves no trace and no undo step.
struct TextEditState {
    pos: Pos2,
    width: f32,
    font_size: f32,
    font_family: TextFontFamily,
    text: String,
    color: Color32,
    /// The UUID of the text box being edited.
    id: Option<uuid::Uuid>,
    /// True if this edit session created the box.
    created: bool,
    /// True once an undo snapshot exists for this edit.
    recorded: bool,
    /// Ask for keyboard focus on the next frame.
    request_focus: bool,
}

pub struct EmeraldNote {
    camera: Camera,
    paper: Paper,
    doc: Document,
    history: History,
    /// The stroke currently under the pen, not yet in the document.
    current: Option<Stroke>,
    /// The stroke currently being drawn with the mouse, not yet in the document.
    mouse_stroke: Option<Stroke>,
    /// True if this stroke is being drawn with a real pen (not a mouse).
    /// Decided when the stroke starts, so the line width does not jump.
    using_pen: bool,
    tool: Tool,
    /// Whether the small brush settings panel is visible.
    show_brush_panel: bool,
    /// Set of selected item IDs.
    selected: std::collections::HashSet<uuid::Uuid>,
    transform: Option<TransformDrag>,
    group_transform: Option<GroupTransformDrag>,
    drag_mode: DragMode,
    /// Where the eraser was last frame, in page coordinates.
    erase_last: Option<Pos2>,
    /// True once this eraser sweep has recorded an undo step.
    erase_recorded: bool,
    /// The text box being typed into, if any.
    editing: Option<TextEditState>,
    /// Screen rectangle of the typing area last frame. Used to tell a click
    /// inside the editor from a click that means "I am done".
    editor_rect: Option<Rect>,
    /// Where a shape drag started, in page coordinates.
    shape_start: Option<Pos2>,
    /// The shape being dragged out right now, drawn as a live preview.
    shape_preview: Option<Shape>,
    /// The last shape the user picked, so the Shape key reuses it.
    last_shape: ShapeKind,
    /// Where a zoom drag started, in screen coordinates.
    zoom_start: Option<Pos2>,
    /// Lasso tool state.
    lasso_points: Vec<Pos2>,           // World coordinates of the lasso loop
    lasso_using_pen: bool,             // True if using real pen
    lasso_last_sample: Option<Instant>, // Last pen sample time
    /// Select tool state (for pen input).
    select_using_pen: bool,            // True if select drag uses real pen
    select_drag_kind: Option<TransformKind>, // What the select drag means
    select_start_pointer: Option<Pos2>, // World pos when drag started
    /// Eyedropper: the tool to return to when the hold key is released.
    eyedropper_hold_return: Option<Tool>,
    /// Eyedropper: true once the current pen press has already picked.
    eyedropper_using_pen: bool,
    /// True while the picker's eyedropper button is armed.
    eyedropper_armed: bool,
    /// Tool to go back to after the armed eyedropper is done.
    eyedropper_armed_return: Option<Tool>,
    /// Sidebar state: folders, pages, current page settings.
    sidebar: SidebarState,
    /// True when the side panel is visible.
    side_panel_open: bool,
    /// Which side panel the rail has selected.
    active_panel: PanelSection,
    /// Current folder ID (for saving).
    current_folder_id: Option<String>,
    /// Current page ID (for saving).
    current_page_id: Option<String>,
    /// User settings (shortcuts, preferences).
    settings: Settings,
    /// True when brush settings changed and still need saving.
    settings_dirty: bool,
    /// Last time we wrote the settings file.
    last_settings_save: std::time::Instant,
    /// Floating calculator panel.
    calculator: Calculator,
    /// Context menu state for right-clicking items.
    context_menu: Option<ContextMenuState>,
    /// Toast error message to show to user.
    toast: Option<String>,
    /// Toast timer.
    toast_timer: Option<std::time::Instant>,
    /// Cached textures for images: path -> handle.
    ///
    /// We keep the `TextureHandle` itself, not just its ID, because egui frees
    /// the texture when the last handle is dropped.
    image_textures: std::collections::HashMap<String, egui::TextureHandle>,
    /// Cached decoded image pixels: path -> (width, height, pixels).
    /// Pixels are stored as RGBA bytes (4 bytes per pixel).
    image_pixels: std::collections::HashMap<String, (u32, u32, std::sync::Arc<Vec<u8>>)>,
    /// Debug: show raw pen samples as dots and print count per second.
    debug_pen: bool,
    /// Samples collected this second for debug printing.
    debug_pen_count: u32,
    /// Last time we printed the sample count.
    debug_pen_last_print: std::time::Instant,
    /// Frames rendered this second for FPS printing.
    debug_frame_count: u32,
    /// Last time we printed FPS.
    debug_frame_last_print: std::time::Instant,
    /// True when Shift is held during a pen stroke -> straight line mode.
    straight_line_mode: bool,
    /// Start position of the straight line (in page coordinates).
    straight_line_start: Option<Pos2>,
    /// Color picker panel state.
    color_picker_open: bool,
    /// Temporary hue value for color picker (0-360).
    color_picker_hue: f32,
    /// Temporary saturation value for color picker (0-1).
    color_picker_saturation: f32,
    /// Temporary brightness value for color picker (0-1).
    color_picker_brightness: f32,
    /// Hex input string for color picker.
    color_picker_hex: String,
    /// Whether the hex input box has keyboard focus.
    color_picker_hex_focus: bool,
    /// Which colour the colour picker is currently editing.
    color_picker_target: ColorPickerTarget,
    /// Snapshot of the page/line colour when picker opened (for Cancel/Escape).
    color_picker_snapshot: Option<egui::Color32>,
    /// True on a frame where the shortcut editor handled the keyboard. It
    /// stops the same key press from also running an app shortcut.
    shortcut_capture_frame: bool,

    /// State for async file pickers (PDF, Image, etc.).
    /// Uses a channel to receive the picked file path from a background task.
    file_picker: Option<FilePickerState>,
}

/// Which kind of file picker is open.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FilePickerKind {
    Pdf,
    Image,
}

/// State for an async file picker.
struct FilePickerState {
    kind: FilePickerKind,
    /// Channel receiver for the picked file path.
    receiver: mpsc::Receiver<Option<PathBuf>>,
    /// The folder ID at the time the picker was opened (for PDF import).
    folder_id: String,
    /// The position where the imported items should be placed.
    start_pos: Pos2,
}

/// Context menu state for right-clicking anywhere on the canvas.
#[derive(Clone)]
struct ContextMenuState {
    /// Screen position where the menu should appear.
    pos: Pos2,
    /// ID of the item that was right-clicked, if any.
    index: Option<uuid::Uuid>,
}

/// What the user asked the clipboard to do this frame.
///
/// egui's winit integration turns Cmd+C / Cmd+V into `Event::Copy` and
/// `Event::Paste` / `Event::PasteImage` and *swallows the key press*, so
/// watching for `Key::C` / `Key::V` alone never works. We accept all forms.
#[derive(Clone, Debug, PartialEq)]
pub enum ClipboardCommand {
    Copy,
    /// Text was on the clipboard; the caller can still try for an image.
    PasteText(String),
    /// An image was on the clipboard, already decoded by egui.
    PasteImage(Arc<egui::ColorImage>),
}

/// Work out the clipboard action requested by this frame's events.
pub fn clipboard_command(events: &[egui::Event]) -> Option<ClipboardCommand> {
    for event in events {
        match event {
            egui::Event::Copy | egui::Event::Cut => return Some(ClipboardCommand::Copy),
            egui::Event::Paste(text) => {
                return Some(ClipboardCommand::PasteText(text.clone()));
            }
            egui::Event::PasteImage(image) => {
                return Some(ClipboardCommand::PasteImage(image.clone()));
            }
            // Fallback for integrations that do not translate the shortcuts.
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } if modifiers.command => match key {
                Key::C | Key::X => return Some(ClipboardCommand::Copy),
                Key::V => return Some(ClipboardCommand::PasteText(String::new())),
                _ => {}
            },
            _ => {}
        }
    }
    None
}

impl EmeraldNote {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        // egui's own Cmd+0 / Cmd+plus shortcuts would fight with our canvas.
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);

        // Turn the Stage 1 pen bridge back on.
        pen::install();

        // Ensure the notes directory exists.
        crate::storage::ensure_root();

        // Load user settings (shortcuts, etc.).
        let settings = Settings::load();

        let mut sidebar = SidebarState::default();
        sidebar.refresh();

        // Try to load the first page of the first folder, or create a default.
        let (current_folder_id, current_page_id, paper, camera, doc) =
            if let Some(first_folder) = sidebar.folders.first() {
                let folder_id = first_folder.meta.id.clone();
                if let Some(first_page) = first_folder.pages.first() {
                    let page_id = first_page.id.clone();
                    if let Some(page_file) = load_page(&folder_id, &page_id) {
                        sidebar.current_paper = page_file.paper.clone();
                        sidebar.current_folder_id = Some(folder_id.clone());
                        sidebar.current_page_id = Some(page_id.clone());
                        sidebar.current_page_title = page_file.meta.title.clone();
                        sidebar.selected_page = Some((folder_id.clone(), page_id.clone()));
                        (
                            Some(folder_id),
                            Some(page_id),
                            page_file.paper,
                            page_file.camera,
                            Document::from_serializable(page_file.document),
                        )
                    } else {
                        // Create a new page with folder default paper.
                        let paper = folder_default_paper(&folder_id);
                        let camera = Camera::default();
                        let doc = Document::default();
                        (Some(folder_id), None, paper, camera, doc)
                    }
                } else {
                    // Folder exists but no pages - create one.
                    let paper = folder_default_paper(&folder_id);
                    let camera = Camera::default();
                    let doc = Document::default();
                    (Some(folder_id), None, paper, camera, doc)
                }
            } else {
                // No folders at all - create a default folder and page.
                let paper = Paper::default();
                let camera = Camera::default();
                let doc = Document::default();
                (None, None, paper, camera, doc)
            };

        Self {
            camera,
            paper,
            doc,
            history: History::new(HISTORY_LIMIT),
            current: None,
            mouse_stroke: None,
            using_pen: false,
            tool: Tool::Pen,
            show_brush_panel: false,
            selected: std::collections::HashSet::new(),
            transform: None,
            group_transform: None,
            drag_mode: DragMode::Idle,
            erase_last: None,
            erase_recorded: false,
            editing: None,
            editor_rect: None,
            shape_start: None,
            shape_preview: None,
            last_shape: ShapeKind::Line,
            zoom_start: None,
            lasso_points: Vec::new(),
            lasso_using_pen: false,
            lasso_last_sample: None,
            select_using_pen: false,
            select_drag_kind: None,
            select_start_pointer: None,
            eyedropper_hold_return: None,
            eyedropper_using_pen: false,
            eyedropper_armed: false,
            eyedropper_armed_return: None,
            sidebar,
            side_panel_open: true,
            active_panel: PanelSection::Folders,
            current_folder_id,
            current_page_id,
            settings,
            settings_dirty: false,
            last_settings_save: std::time::Instant::now(),
            calculator: Calculator::default(),
            context_menu: None,
            toast: None,
            toast_timer: None,
            image_textures: std::collections::HashMap::new(),
            image_pixels: std::collections::HashMap::new(),
            debug_pen: false,
            debug_pen_count: 0,
            debug_pen_last_print: std::time::Instant::now(),
            debug_frame_count: 0,
            debug_frame_last_print: std::time::Instant::now(),
            straight_line_mode: false,
            straight_line_start: None,
            color_picker_open: false,
            color_picker_hue: 0.0,
            color_picker_saturation: 1.0,
            color_picker_brightness: 1.0,
            color_picker_hex: String::new(),
            color_picker_hex_focus: false,
            color_picker_target: ColorPickerTarget::Primary,
            color_picker_snapshot: None,
            shortcut_capture_frame: false,
            file_picker: None,
        }
    }

    /// The narrow icon rail on the far left.
    fn rail_ui(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(8.0);
        ui.vertical_centered(|ui| {
            for section in [
                PanelSection::Folders,
                PanelSection::PageSettings,
                PanelSection::Settings,
            ] {
                let (rect, response) = ui.allocate_exact_size(
                    egui::Vec2::splat(theme::RAIL_BUTTON),
                    egui::Sense::click(),
                );
                let active = self.side_panel_open && self.active_panel == section;

                let fill = if active {
                    Some(theme::HIGHLIGHT)
                } else if response.hovered() {
                    Some(theme::HOVER)
                } else {
                    None
                };
                if let Some(fill) = fill {
                    ui.painter()
                        .rect_filled(rect, egui::CornerRadius::same(8), fill);
                }

                let icon_rect = rect.shrink(4.0);
                let ctx = ui.ctx();
                match section {
                    PanelSection::Folders => icons::document(ctx, ui.painter(), icon_rect),
                    PanelSection::PageSettings => {
                        let cutout = fill.unwrap_or(theme::CHROME);
                        icons::notebook(ctx, ui.painter(), icon_rect, cutout);
                    }
                    PanelSection::Settings => {
                        let cutout = fill.unwrap_or(theme::CHROME);
                        icons::gear(ctx, ui.painter(), icon_rect, cutout);
                    }
                }

                if response
                    .on_hover_text(section.title())
                    .clicked()
                {
                    if active {
                        // Clicking the open icon hides the panel and clears its highlight.
                        self.side_panel_open = false;
                    } else {
                        // Clicking another icon switches; clicking while hidden opens.
                        self.active_panel = section;
                        self.side_panel_open = true;
                    }
                }

                ui.add_space(theme::RAIL_ROW_HEIGHT - theme::RAIL_BUTTON);
            }
        });
    }

    /// A small floating error message that does not change the toolbar height.
    fn toast_overlay(&mut self, ctx: &egui::Context) {
        let Some(toast) = self.toast.clone() else {
            return;
        };
        let Some(timer) = self.toast_timer else {
            self.toast = None;
            return;
        };
        if timer.elapsed().as_secs_f32() >= 4.0 {
            self.toast = None;
            self.toast_timer = None;
            return;
        }

        egui::Area::new(egui::Id::new("emerald_toast"))
            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, theme::TOOLBAR_HEIGHT + 12.0))
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(egui::Color32::from_black_alpha(210))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        ui.colored_label(theme::ERROR, toast);
                    });
            });
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("top_bar")
            .exact_size(theme::TOOLBAR_HEIGHT)
            .resizable(false)
            .frame(
                egui::Frame::NONE
                    .fill(theme::CHROME)
                    .inner_margin(egui::Margin {
                        left: 12,
                        right: 10,
                        top: 0,
                        bottom: 0,
                    }),
            )
            .show(ui, |ui| {
                egui::ScrollArea::horizontal()
                    .id_salt("toolbar_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // One fixed-height row that scrolls sideways in narrow windows.
                        ui.horizontal_centered(|ui| {
                            ui.visuals_mut().selection.bg_fill = theme::TOOL_SELECTED;
                            ui.spacing_mut().item_spacing.x = 4.0;

                            // Logo
                            let (logo_rect, _) = ui.allocate_exact_size(
                                egui::Vec2::splat(theme::LOGO_SIZE),
                                egui::Sense::hover(),
                            );
                            let ctx = ui.ctx();
                            icons::logo(ctx, ui.painter(), logo_rect);
                            ui.add_space(12.0);

                            // Tool buttons (icon-based)
                            let tool_button_size = theme::TOOL_BUTTON;
                            let icon_size = tool_button_size * 0.55;

                            // Pen
                            if self.tool_button(ui, "Pen", icons::pen, icon_size, tool_button_size,
                                self.tool == Tool::Pen, self.tooltip_for_action(Action::ToolPen)) {
                                self.choose_tool(Tool::Pen);
                            }
                            // Eraser
                            if self.tool_button(ui, "Eraser", icons::eraser, icon_size, tool_button_size,
                                self.tool == Tool::Eraser, self.tooltip_for_action(Action::ToolEraser)) {
                                self.choose_tool(Tool::Eraser);
                            }
                            // Select (Hand)
                            if self.tool_button(ui, "Select", icons::hand, icon_size, tool_button_size,
                                self.tool == Tool::Select, self.tooltip_for_action(Action::ToolSelect)) {
                                self.choose_tool(Tool::Select);
                            }
                            // Text
                            if self.tool_button(ui, "Text", icons::text, icon_size, tool_button_size,
                                self.tool == Tool::Text, self.tooltip_for_action(Action::ToolText)) {
                                self.choose_tool(Tool::Text);
                            }
                            // Zoom
                            if self.tool_button(ui, "Zoom", icons::zoom, icon_size, tool_button_size,
                                self.tool == Tool::Zoom, self.tooltip_for_action(Action::ToolZoom)) {
                                self.choose_tool(Tool::Zoom);
                            }
                            // Shapes (S)
                            if self.tool_button(ui, "Shapes", icons::shapes, icon_size, tool_button_size,
                                matches!(self.tool, Tool::Shape(_)), self.tooltip_for_action(Action::ToolShape)) {
                                self.choose_tool(Tool::Shape(self.last_shape));
                            }
                            // Calculator
                            if self.tool_button(ui, "Calculator", icons::calculator, icon_size, tool_button_size,
                                self.calculator.visible, self.tooltip_for_action(Action::Calculator)) {
                                self.calculator.toggle();
                            }
                            // Undo
                            if self.tool_button(ui, "Undo", icons::undo, icon_size, tool_button_size,
                                false, self.tooltip_for_action(Action::Undo)) {
                                self.undo();
                            }
                            // Redo
                            if self.tool_button(ui, "Redo", icons::redo, icon_size, tool_button_size,
                                false, self.tooltip_for_action(Action::Redo)) {
                                self.redo();
                            }
                            // Import PDF
                            if self.tool_button(ui, "Import PDF", icons::import_pdf, icon_size, tool_button_size,
                                false, self.tooltip_for_action(Action::ImportPdf)) {
                                self.request_pdf_picker(ui.ctx());
                            }
                            // Import Image (new)
                            if self.tool_button(ui, "Import Image", icons::import_image, icon_size, tool_button_size,
                                false, self.tooltip_for_action(Action::ImportImage)) {
                                self.request_image_picker(ui.ctx());
                            }

                            ui.add_space(8.0);
                            ui.separator();
                            ui.add_space(4.0);

                            // Colour squares (always visible)
                            self.colour_squares_ui(ui);

                            ui.add_space(4.0);
                            ui.separator();
                            ui.add_space(8.0);

                            // Tool settings row (dynamic based on selected tool)
                            self.tool_settings_ui(ui);
                        });
                    });
            });
    }

    /// Draw a tool button with icon. Returns true if clicked.
    fn tool_button(
        &mut self,
        ui: &mut egui::Ui,
        _name: &str,
        draw_fn: fn(&egui::Context, &egui::Painter, egui::Rect),
        icon_size: f32,
        button_size: f32,
        active: bool,
        tooltip: String,
    ) -> bool {
        let (rect, response) = ui.allocate_exact_size(
            egui::Vec2::splat(button_size),
            egui::Sense::click(),
        );

        // Background
        let fill = if active {
            Some(theme::TOOL_SELECTED)
        } else if response.hovered() {
            Some(theme::HOVER)
        } else {
            None
        };
        let stroke = if active {
            egui::Stroke::new(1.5, theme::ACCENT)
        } else if response.hovered() {
            egui::Stroke::new(1.0, theme::TOOL_BORDER_SELECTED)
        } else {
            egui::Stroke::new(1.0, theme::TOOL_BORDER)
        };

        if let Some(fill) = fill {
            ui.painter().rect_filled(rect, egui::CornerRadius::same(8), fill);
        }
        ui.painter().rect_stroke(rect, egui::CornerRadius::same(8), stroke, egui::StrokeKind::Middle);

        // Icon centered
        let icon_rect = Rect::from_center_size(rect.center(), egui::Vec2::splat(icon_size));
        let ctx = ui.ctx();
        draw_fn(ctx, ui.painter(), icon_rect);

        response.on_hover_text(tooltip).clicked()
    }

    /// Colour squares UI (primary in front, secondary behind, swap button)
    fn colour_squares_ui(&mut self, ui: &mut egui::Ui) {
        let primary_color = self.settings.primary_color;
        let secondary_color = self.settings.secondary_color;
        let selected = self.settings.selected_color_index;
        let swatch = theme::COLOR_SWATCH;

        ui.horizontal(|ui| {
            ui.add_space(4.0);
            // Secondary color square (behind, offset down-right)
            let (sec_rect, _) = ui.allocate_exact_size(egui::Vec2::splat(swatch), egui::Sense::click());
            ui.painter().rect_filled(
                sec_rect.translate(egui::vec2(3.0, 3.0)),
                3.0,
                secondary_color,
            );
            ui.painter().rect_stroke(
                sec_rect.translate(egui::vec2(3.0, 3.0)),
                3.0,
                if selected == 1 {
                    egui::Stroke::new(1.5, theme::ACCENT)
                } else {
                    egui::Stroke::new(1.0, theme::FIELD_BORDER)
                },
                egui::StrokeKind::Middle,
            );
            // Primary color square (in front, offset up-left)
            let (pri_rect, _) = ui.allocate_exact_size(egui::Vec2::splat(swatch), egui::Sense::click());
            ui.painter().rect_filled(pri_rect, 3.0, primary_color);
            ui.painter().rect_stroke(
                pri_rect,
                3.0,
                if selected == 0 {
                    egui::Stroke::new(1.5, theme::ACCENT)
                } else {
                    egui::Stroke::new(1.0, theme::FIELD_BORDER)
                },
                egui::StrokeKind::Middle,
            );
            // Swap button
            let (swap_rect, _) = ui.allocate_exact_size(egui::vec2(28.0, swatch), egui::Sense::click());
            let ctx = ui.ctx();
            icons::swap_colors(ctx, ui.painter(), swap_rect.shrink(3.0));

            // Handle clicks
            let pri_response = ui.interact(pri_rect, ui.id().with("primary_color"), egui::Sense::click());
            let sec_response = ui.interact(sec_rect, ui.id().with("secondary_color"), egui::Sense::click());
            let swap_response = ui.interact(swap_rect, ui.id().with("swap_colors"), egui::Sense::click());
            if pri_response.clicked() {
                self.settings.selected_color_index = 0;
                self.color_picker_target = ColorPickerTarget::Primary;
                self.open_color_picker_for_selected();
            }
            if sec_response.clicked() {
                self.settings.selected_color_index = 1;
                self.color_picker_target = ColorPickerTarget::Secondary;
                self.open_color_picker_for_selected();
            }
            if swap_response.clicked() {
                self.swap_colors();
            }
        });
    }

    /// Tool settings row - shows only the settings for the currently selected tool.
    fn tool_settings_ui(&mut self, ui: &mut egui::Ui) {
        match self.tool {
            Tool::Pen => self.pen_settings_ui(ui),
            Tool::Text => self.text_settings_ui(ui),
            Tool::Shape(_) => self.shape_settings_ui(ui),
            Tool::Zoom => self.zoom_settings_ui(ui),
            Tool::Eraser => self.eraser_settings_ui(ui),
            Tool::Select | Tool::Eyedropper => {
                // Show text settings if text boxes are selected, or if we're editing.
                if self.has_selected_text_boxes() || self.editing.is_some() {
                    self.text_settings_ui(ui);
                }
            }
        }
    }

    /// Returns true if any selected item is a text box.
    fn has_selected_text_boxes(&self) -> bool {
        self.selected.iter().any(|id| {
            self.doc
                .items
                .iter()
                .any(|item| item.id() == *id && matches!(item.as_ref(), Item::Text(_)))
        })
    }

    /// Pen settings: Size, Sensitivity
    fn pen_settings_ui(&mut self, ui: &mut egui::Ui) {
        // Size
        ui.label("Size");
        let mut size = self.settings.brush_size;
        ui.add(egui::DragValue::new(&mut size)
            .speed(0.2)
            .range(1.0..=64.0)
            .suffix("pt"))
            .on_hover_text("Brush size (shortcut: [ / ] or Opt+Cmd drag)")
            .changed();
        if size != self.settings.brush_size {
            self.settings.brush_size = size;
            let _ = self.settings.save();
        }

        ui.add_space(8.0);
        // Sensitivity (0 = pressure has no effect, 1 = full effect)
        ui.label("Sensitivity");
        let mut sens = self.settings.brush_pressure;
        let changed = ui
            .add(egui::DragValue::new(&mut sens)
                .speed(0.01)
                .range(0.0..=1.0)
                .suffix("x"))
            .on_hover_text("Pressure sensitivity (0 = no effect, 1 = full)")
            .changed();
        if changed {
            self.settings.brush_pressure = sens;
            let _ = self.settings.save();
        }
    }

    /// Eraser settings: Size
    fn eraser_settings_ui(&mut self, ui: &mut egui::Ui) {
        ui.label("Size");
        let mut size = self.settings.eraser_size;
        let changed = ui
            .add(egui::DragValue::new(&mut size)
                .speed(0.2)
                .range(1.0..=200.0)
                .suffix("pt"))
            .on_hover_text("Eraser size (shortcut: [ / ])")
            .changed();
        if changed {
            self.settings.eraser_size = size;
            let _ = self.settings.save();
        }
    }

    /// Text settings: Size, Font dropdown, Text colour
    ///
    /// Priority:
    /// 1. If actively editing a text box, show and change that box.
    /// 2. Else if text boxes are selected, show and change all selected boxes.
    /// 3. Else show and change the defaults for the next new text box.
    fn text_settings_ui(&mut self, ui: &mut egui::Ui) {
        // Determine which text boxes we're targeting.
        let editing_id = self.editing.as_ref().and_then(|e| e.id);
        let has_selection = !self.selected.is_empty();
        let targets_selection = !editing_id.is_some() && has_selection && self.has_selected_text_boxes();

        // Collect selected text box IDs for batch updates.
        let selected_text_ids: Vec<uuid::Uuid> = if targets_selection {
            self.selected
                .iter()
                .filter(|id| {
                    self.doc
                        .items
                        .iter()
                        .any(|item| item.id() == **id && matches!(item.as_ref(), Item::Text(_)))
                })
                .copied()
                .collect()
        } else {
            Vec::new()
        };

        // Helper to get the current value for display.
        let current_size = if let Some(edit) = &self.editing {
            edit.font_size
        } else if targets_selection && !selected_text_ids.is_empty() {
            // Show the size of the first selected text box.
            self.doc
                .items
                .iter()
                .find(|item| item.id() == selected_text_ids[0])
                .and_then(|item| match item.as_ref() {
                    Item::Text(t) => Some(t.font_size),
                    _ => None,
                })
                .unwrap_or(self.settings.text_size_for_new)
        } else {
            self.settings.text_size_for_new
        };

        let current_family = if let Some(edit) = &self.editing {
            edit.font_family
        } else if targets_selection && !selected_text_ids.is_empty() {
            self.doc
                .items
                .iter()
                .find(|item| item.id() == selected_text_ids[0])
                .and_then(|item| match item.as_ref() {
                    Item::Text(t) => Some(t.font_family),
                    _ => None,
                })
                .unwrap_or(self.settings.text_font_for_new)
        } else {
            self.settings.text_font_for_new
        };

        let current_colour = if let Some(edit) = &self.editing {
            edit.color
        } else if targets_selection && !selected_text_ids.is_empty() {
            self.doc
                .items
                .iter()
                .find(|item| item.id() == selected_text_ids[0])
                .and_then(|item| match item.as_ref() {
                    Item::Text(t) => Some(t.color),
                    _ => None,
                })
                .unwrap_or(self.settings.text_colour_for_new)
        } else {
            self.settings.text_colour_for_new
        };

        // Size
        ui.label("Size");
        let mut size = current_size;
        let response = ui.add(egui::DragValue::new(&mut size)
            .speed(0.5)
            .range(8.0..=144.0)
            .suffix("pt"));
        if response.changed() {
            if let Some(edit) = &mut self.editing {
                edit.font_size = size;
            } else if targets_selection {
                for item in &mut self.doc.items {
                    if selected_text_ids.contains(&item.id()) {
                        if let Item::Text(text) = Arc::make_mut(item) {
                            text.font_size = size;
                        }
                    }
                }
            } else {
                self.settings.text_size_for_new = size;
            }
        }

        ui.add_space(8.0);
        // Font dropdown
        ui.label("Font");
        let mut new_family = current_family;
        egui::ComboBox::from_id_salt("toolbar_font_family")
            .selected_text(current_family.name())
            .width(100.0)
            .show_ui(ui, |ui| {
                for family in TextFontFamily::ALL {
                    ui.selectable_value(&mut new_family, family, family.name());
                }
            });
        if new_family != current_family {
            if let Some(edit) = &mut self.editing {
                edit.font_family = new_family;
            } else if targets_selection {
                for item in &mut self.doc.items {
                    if selected_text_ids.contains(&item.id()) {
                        if let Item::Text(text) = Arc::make_mut(item) {
                            text.font_family = new_family;
                        }
                    }
                }
            } else {
                self.settings.text_font_for_new = new_family;
            }
        }

        ui.add_space(8.0);
        // Text colour
        ui.label("Text colour");
        let (colour_rect, _) = ui.allocate_exact_size(egui::Vec2::splat(theme::COLOR_SWATCH), egui::Sense::click());
        ui.painter().rect_filled(colour_rect, 3.0, current_colour);
        ui.painter().rect_stroke(colour_rect, 3.0,
            egui::Stroke::new(1.0, theme::FIELD_BORDER),
            egui::StrokeKind::Middle);
        let response = ui.interact(colour_rect, ui.id().with("text_colour"), egui::Sense::click());
        if response.clicked() {
            self.color_picker_target = ColorPickerTarget::Text;
            self.open_color_picker_for_selected();
        }
    }

    /// Shape settings: Shape dropdown with icons, Width
    fn shape_settings_ui(&mut self, ui: &mut egui::Ui) {
        ui.label("Shape");
        let current_kind = match self.tool {
            Tool::Shape(k) => k,
            _ => ShapeKind::Rectangle,
        };
        let mut new_kind = current_kind;
        let dropdown_width = 130.0;
        egui::ComboBox::from_id_salt("toolbar_shape_kind")
            .selected_text(current_kind.label())
            .width(dropdown_width)
            .show_ui(ui, |ui| {
                for kind in ShapeKind::ALL {
                    ui.horizontal(|ui| {
                        // Small icon
                        let (icon_r, _) = ui.allocate_exact_size(egui::Vec2::splat(16.0), egui::Sense::hover());
                        match kind {
                            ShapeKind::Line => icons::line(ui.painter(), icon_r),
                            ShapeKind::DashedLine => icons::dashed_line(ui.painter(), icon_r),
                            ShapeKind::DottedLine => icons::dotted_line(ui.painter(), icon_r),
                            ShapeKind::Arrow => icons::arrow(ui.painter(), icon_r),
                            ShapeKind::DoubleArrow => icons::double_arrow(ui.painter(), icon_r),
                            ShapeKind::Rectangle => icons::rectangle(ui.painter(), icon_r),
                            ShapeKind::Ellipse => icons::ellipse(ui.painter(), icon_r),
                            ShapeKind::Axes => icons::axes(ui.painter(), icon_r),
                        }
                        ui.add_space(6.0);
                        let tip = self.tooltip_for_action(Self::action_for_shape(kind));
                        if ui
                            .selectable_label(current_kind == kind, kind.label())
                            .on_hover_text(tip)
                            .clicked()
                        {
                            new_kind = kind;
                        }
                    });
                }
            });
        if new_kind != current_kind {
            self.choose_tool(Tool::Shape(new_kind));
        }

        ui.add_space(8.0);
        // Width (same as brush size)
        ui.label("Width");
        let mut width = self.settings.brush_size;
        let response = ui.add(egui::DragValue::new(&mut width)
            .speed(0.2)
            .range(1.0..=64.0)
            .suffix("pt"));
        if response.changed() {
            self.settings.brush_size = width;
            let _ = self.settings.save();
        }
    }

    /// Zoom settings: - / % / + (Cmd+0 resets)
    fn zoom_settings_ui(&mut self, ui: &mut egui::Ui) {
        if ui.small_button("-").on_hover_text("Zoom out").clicked() {
            self.camera.zoom_center(1.0 / 1.25);
        }
        ui.add_space(4.0);
        ui.monospace(format!("{:>4.0}%", self.camera.zoom * 100.0));
        ui.add_space(4.0);
        if ui.small_button("+").on_hover_text("Zoom in").clicked() {
            self.camera.zoom_center(1.25);
        }
        ui.add_space(4.0);
        let reset_tip = self.tooltip_for_action(Action::ResetZoom);
        ui.label("Reset zoom").on_hover_text(reset_tip);
    }

    /// Request opening the PDF file picker (runs on background thread).
    /// Returns immediately; the result is processed in `check_file_picker`.
    fn request_pdf_picker(&mut self, ctx: &egui::Context) {
        // Ignore if a picker is already open.
        if self.file_picker.is_some() {
            return;
        }
        let Some(folder_id) = self.current_folder_id.clone() else {
            self.toast = Some("No folder selected".to_string());
            self.toast_timer = Some(std::time::Instant::now());
            return;
        };
        let start_pos = self.camera.center;

        // Spawn the file picker on a background thread to avoid blocking the main event loop.
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let path = rfd::FileDialog::new()
                .add_filter("PDF", &["pdf"])
                .set_title("Import PDF")
                .pick_file();
            let _ = tx.send(path);
        });

        self.file_picker = Some(FilePickerState {
            kind: FilePickerKind::Pdf,
            receiver: rx,
            folder_id,
            start_pos,
        });
        // Request a repaint so we can poll the receiver soon.
        ctx.request_repaint();
    }

    /// Request opening the Image file picker (runs on background thread).
    /// Returns immediately; the result is processed in `check_file_picker`.
    fn request_image_picker(&mut self, ctx: &egui::Context) {
        // Ignore if a picker is already open.
        if self.file_picker.is_some() {
            return;
        }
        let Some(folder_id) = self.current_folder_id.clone() else {
            self.toast = Some("No folder selected".to_string());
            self.toast_timer = Some(std::time::Instant::now());
            return;
        };
        let start_pos = self.camera.center;

        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let path = rfd::FileDialog::new()
                .add_filter(
                    "Images",
                    &["png", "jpg", "jpeg", "gif", "bmp", "webp", "tiff"],
                )
                .set_title("Import Image")
                .pick_file();
            let _ = tx.send(path);
        });

        self.file_picker = Some(FilePickerState {
            kind: FilePickerKind::Image,
            receiver: rx,
            folder_id,
            start_pos,
        });
        ctx.request_repaint();
    }

    /// Check for file picker results and process them.
    /// Called each frame.
    fn check_file_picker(&mut self, ctx: &egui::Context) {
        let Some(state) = self.file_picker.take() else {
            return;
        };

        // Try to receive the result without blocking.
        match state.receiver.try_recv() {
            Ok(Some(path)) => {
                // File was picked, process it.
                match state.kind {
                    FilePickerKind::Pdf => {
                        match crate::pdf::open_pdf_items_from_path(&state.folder_id, &path, state.start_pos) {
                            Ok(items) => {
                                self.history.record(self.doc.clone());
                                for item in items {
                                    self.doc.items.push(Arc::new(item));
                                }
                                self.sidebar.dirty = true;
                            }
                            Err(e) => {
                                self.toast = Some(short_message(&format!("Could not import PDF: {}", e)));
                                self.toast_timer = Some(std::time::Instant::now());
                            }
                        }
                    }
                    FilePickerKind::Image => {
                        match self.import_image_file(&state.folder_id, &path, state.start_pos) {
                            Ok(image) => {
                                self.history.record(self.doc.clone());
                                self.doc.items.push(Arc::new(crate::document::Item::Image(image)));
                                self.sidebar.dirty = true;
                            }
                            Err(e) => {
                                self.toast = Some(short_message(&format!("Could not import image: {}", e)));
                                self.toast_timer = Some(std::time::Instant::now());
                            }
                        }
                    }
                }
            }
            Ok(None) => {
                // User cancelled the picker - silent no-op.
            }
            Err(mpsc::TryRecvError::Empty) => {
                // Result not ready yet, put the state back.
                self.file_picker = Some(state);
                // Request another repaint to keep polling.
                ctx.request_repaint();
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                // Channel closed unexpectedly - treat as cancel.
            }
        }
    }

    /// Import an image file: copy to assets folder and create Image item
    fn import_image_file(
        &self,
        folder_id: &str,
        src_path: &std::path::Path,
        pos: Pos2,
    ) -> Result<crate::image_item::Image, String> {
        import_image_asset(&crate::storage::notes_root(), folder_id, src_path, pos)
    }

    /// Open the Nth page in the current folder (1-indexed).
    ///
    /// The order matches the Folders panel. If the page does not exist this
    /// does nothing at all, as requested.
    fn open_page_by_index(&mut self, index: usize) {
        let Some(folder_id) = self.current_folder_id.clone() else {
            return;
        };
        let page_id = self
            .sidebar
            .folders
            .iter()
            .find(|f| f.meta.id == folder_id)
            .and_then(|f| f.pages.get(index - 1))
            .map(|p| p.id.clone());
        if let Some(page_id) = page_id {
            self.handle_sidebar_action(SidebarAction::LoadPage { folder_id, page_id });
        }
    }

    /// Open the Nth folder (1-indexed) and load its first page.
    ///
    /// If the folder has no pages, select and expand it in the Folders panel
    /// instead. If the folder does not exist, do nothing at all.
    fn open_folder_by_index(&mut self, index: usize) {
        let Some(folder) = self.sidebar.folders.get(index - 1) else {
            return;
        };
        let folder_id = folder.meta.id.clone();
        let first_page_id = folder.pages.first().map(|p| p.id.clone());
        match first_page_id {
            Some(page_id) => {
                self.handle_sidebar_action(SidebarAction::LoadPage { folder_id, page_id });
            }
            None => {
                // There is no page to load, so select the folder itself.
                // An empty page id marks "folder selected, no page selected";
                // no page can match it, so only the folder row highlights.
                self.sidebar.selected_page = Some((folder_id.clone(), String::new()));
                self.sidebar.expanded_folders.insert(folder_id.clone());
                if let Some(folder) = self
                    .sidebar
                    .folders
                    .iter_mut()
                    .find(|f| f.meta.id == folder_id)
                {
                    folder.expanded = true;
                }
            }
        }
    }

    /// The small floating brush panel: size and pressure sensitivity.
    ///
    /// There is deliberately no smoothing control. The pen samples are drawn
    /// exactly as recorded.
    fn brush_panel(&mut self, ctx: &egui::Context) {
        if !self.show_brush_panel {
            return;
        }

        let mut open = self.show_brush_panel;
        let mut changed = false;

        egui::Window::new("Brush")
            .id(egui::Id::unique("emerald_brush_panel"))
            .open(&mut open)
            .resizable(false)
            .collapsible(true)
            .default_pos(ctx.content_rect().right_top() + egui::vec2(-280.0, 72.0))
            .show(ctx, |ui| {
                ui.set_min_width(220.0);

                ui.label("Size");
                let size = ui.add(
                    egui::Slider::new(&mut self.settings.brush_size, 1.0..=200.0)
                        .suffix(" px")
                        .logarithmic(true),
                );
                if (size.changed() && !size.dragged()) || size.drag_stopped() {
                    changed = true;
                }

                ui.add_space(4.0);
                ui.label("Pressure sensitivity");
                let pressure = ui.add(
                    egui::Slider::new(&mut self.settings.brush_pressure, 0.0..=1.0)
                        .fixed_decimals(2),
                );
                if (pressure.changed() && !pressure.dragged()) || pressure.drag_stopped() {
                    changed = true;
                }

                ui.add_space(6.0);
                ui.weak("Size: [ and ]  •  Option+Cmd-drag left/right");
                ui.weak("Low sensitivity: pressure barely changes the width.");
                ui.weak("Smoothing is off — the pen samples are drawn as recorded.");
            });

        self.show_brush_panel = open;
        if changed {
            self.settings_dirty = true;
        }
    }

    fn color_picker_panel(&mut self, ctx: &egui::Context) {
        if !self.color_picker_open {
            return;
        }

        let mut changed = false;

        // While the eyedropper is armed, make the window see-through so the
        // page underneath is easy to aim at. The window can also be dragged.
        let style = ctx.style_of(egui::Theme::Dark);
        let mut window_frame = egui::Frame::window(&style);
        if self.eyedropper_armed {
            let fill = style.visuals.window_fill();
            window_frame = window_frame.fill(egui::Color32::from_rgba_unmultiplied(
                fill.r(),
                fill.g(),
                fill.b(),
                130,
            ));
        }

        let _response = egui::Window::new("Color Picker")
            .id(egui::Id::unique("emerald_color_picker"))
            .resizable(false)
            .collapsible(false)
            .frame(window_frame)
            .default_pos(ctx.content_rect().left_top() + egui::vec2(24.0, 72.0))
            .show(ctx, |ui| {
                // Store window rect for click-outside detection
                _ = ui.memory(|mem| mem.area_rect(egui::Id::unique("emerald_color_picker")));
                // Close button sets open = false
                ui.set_min_width(300.0);

                // The "Current" swatch is frozen when the picker opens, so it
                // only ever shows the colour you started from.
                let current_color = self
                    .color_picker_snapshot
                    .unwrap_or_else(|| self.picker_target_color());

                // Current vs new color preview
                let new_color = Self::hsv_to_rgb(
                    self.color_picker_hue / 360.0,
                    self.color_picker_saturation,
                    self.color_picker_brightness,
                );
                let new_color32 = egui::Color32::from_rgb(
                    (new_color.0 * 255.0) as u8,
                    (new_color.1 * 255.0) as u8,
                    (new_color.2 * 255.0) as u8,
                );

                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label("Current");
                        let rect = ui.allocate_response(
                            egui::vec2(60.0, 60.0),
                            egui::Sense::hover(),
                        ).rect;
                        ui.painter().rect_filled(rect, 3.0, current_color);
                        ui.painter().rect_stroke(rect, 3.0, egui::Stroke::new(1.0, egui::Color32::from_gray(100)), egui::StrokeKind::Middle);
                    });
                    ui.vertical(|ui| {
                        ui.label("New");
                        let rect = ui.allocate_response(
                            egui::vec2(60.0, 60.0),
                            egui::Sense::hover(),
                        ).rect;
                        ui.painter().rect_filled(rect, 3.0, new_color32);
                        ui.painter().rect_stroke(rect, 3.0, egui::Stroke::new(1.0, egui::Color32::from_gray(100)), egui::StrokeKind::Middle);
                    });
                });

                ui.add_space(8.0);

                // Saturation-Brightness square
                ui.label("Saturation / Brightness");
                
                // Allocate response for SB square FIRST (before drawing) for proper interaction
                let sb_response = ui.allocate_response(
                    egui::vec2(200.0, 200.0),
                    egui::Sense::click_and_drag(),
                );
                let sb_rect = sb_response.rect;

                // Draw the saturation-brightness gradient using a mesh (much faster).
                let hue = self.color_picker_hue / 360.0;
                let mut sb_mesh = egui::epaint::Mesh::default();
                for x in 0..200 {
                    for y in 0..200 {
                        let sat = x as f32 / 200.0;
                        let bright = 1.0 - y as f32 / 200.0;
                        let (r, g, b) = Self::hsv_to_rgb(hue, sat, bright);
                        let c = egui::Color32::from_rgb(
                            (r * 255.0) as u8,
                            (g * 255.0) as u8,
                            (b * 255.0) as u8,
                        );
                        let pos = sb_rect.min + egui::vec2(x as f32, y as f32);
                        sb_mesh.vertices.push(egui::epaint::Vertex {
                            pos,
                            uv: egui::epaint::WHITE_UV,
                            color: c,
                        });
                    }
                }
                // Add indices for a grid of quads
                for x in 0..199 {
                    for y in 0..199 {
                        let a = (x * 200 + y) as u32;
                        let b = a + 1;
                        let c = a + 200;
                        let d = b + 200;
                        sb_mesh.indices.extend_from_slice(&[a, b, c, b, d, c]);
                    }
                }

                ui.painter().add(egui::Shape::mesh(sb_mesh));

                // Draw marker at current saturation/brightness
                let marker_x = self.color_picker_saturation * 200.0;
                let marker_y = (1.0 - self.color_picker_brightness) * 200.0;
                let marker_pos = sb_rect.min + egui::vec2(marker_x, marker_y);
                ui.painter().circle_stroke(
                    marker_pos,
                    8.0,
                    egui::Stroke::new(2.0, egui::Color32::WHITE),
                );
                ui.painter().circle_stroke(
                    marker_pos,
                    6.0,
                    egui::Stroke::new(1.0, egui::Color32::BLACK),
                );

                // Handle click/drag on SB square
                if sb_response.dragged() || sb_response.clicked() {
                    if let Some(pos) = sb_response.interact_pointer_pos() {
                        let local = pos - sb_rect.min;
                        self.color_picker_saturation = (local.x / 200.0).clamp(0.0, 1.0);
                        self.color_picker_brightness = (1.0 - local.y / 200.0).clamp(0.0, 1.0);
                        changed = true;
                        // Live apply to target
                        let rgb = Self::hsv_to_rgb(
                            self.color_picker_hue / 360.0,
                            self.color_picker_saturation,
                            self.color_picker_brightness,
                        );
                        let live_color = egui::Color32::from_rgb(
                            (rgb.0 * 255.0) as u8,
                            (rgb.1 * 255.0) as u8,
                            (rgb.2 * 255.0) as u8,
                        );
                        self.apply_live_color(live_color);
                        println!("PICKER: h={:.0} s={:.2} v={:.2} -> rgb=({:.0},{:.0},{:.0}) target={:?}",
                            self.color_picker_hue, self.color_picker_saturation, self.color_picker_brightness,
                            (rgb.0 * 255.0) as u8, (rgb.1 * 255.0) as u8, (rgb.2 * 255.0) as u8,
                            self.color_picker_target
                        );
                    }
                }

                ui.add_space(8.0);

                // Hue slider - allocate response FIRST
                let hue_response = ui.allocate_response(egui::vec2(200.0, 20.0), egui::Sense::click_and_drag());
                let hue_rect = hue_response.rect;

                // Hue label
                ui.label("Hue");

                // Draw hue gradient using a mesh (faster).
                let mut hue_mesh = egui::epaint::Mesh::default();
                for x in 0..200 {
                    let h = x as f32 / 200.0;
                    let (r, g, b) = Self::hsv_to_rgb(h, 1.0, 1.0);
                    let c = egui::Color32::from_rgb(
                        (r * 255.0) as u8,
                        (g * 255.0) as u8,
                        (b * 255.0) as u8,
                    );
                    let y0 = hue_rect.min.y;
                    let y1 = hue_rect.max.y;
                    let x0 = hue_rect.min.x + x as f32;
                    let x1 = x0 + 1.0;
                    hue_mesh.vertices.push(egui::epaint::Vertex { pos: egui::Pos2::new(x0, y0), uv: egui::epaint::WHITE_UV, color: c });
                    hue_mesh.vertices.push(egui::epaint::Vertex { pos: egui::Pos2::new(x0, y1), uv: egui::epaint::WHITE_UV, color: c });
                    hue_mesh.vertices.push(egui::epaint::Vertex { pos: egui::Pos2::new(x1, y1), uv: egui::epaint::WHITE_UV, color: c });
                    hue_mesh.vertices.push(egui::epaint::Vertex { pos: egui::Pos2::new(x1, y0), uv: egui::epaint::WHITE_UV, color: c });
                }
                // Add indices for quads
                for x in 0..199 {
                    let base = (x * 4) as u32;
                    hue_mesh.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
                }
                ui.painter().add(egui::Shape::mesh(hue_mesh));

                // Hue marker
                let hue_marker_x = (self.color_picker_hue / 360.0) * 200.0;
                ui.painter().rect_stroke(
                    egui::Rect::from_min_size(
                        hue_rect.min + egui::vec2(hue_marker_x - 1.0, -2.0),
                        egui::vec2(2.0, 24.0),
                    ),
                    0.0,
                    egui::Stroke::new(2.0, egui::Color32::WHITE),
                    egui::StrokeKind::Middle,
                );

                // Hue slider interaction
                if hue_response.dragged() || hue_response.clicked() {
                    if let Some(pos) = hue_response.interact_pointer_pos() {
                        self.color_picker_hue = ((pos.x - hue_rect.min.x) / 200.0).clamp(0.0, 1.0) * 360.0;
                        changed = true;
                        // Live apply to target
                        let rgb = Self::hsv_to_rgb(
                            self.color_picker_hue / 360.0,
                            self.color_picker_saturation,
                            self.color_picker_brightness,
                        );
                        let live_color = egui::Color32::from_rgb(
                            (rgb.0 * 255.0) as u8,
                            (rgb.1 * 255.0) as u8,
                            (rgb.2 * 255.0) as u8,
                        );
                        self.apply_live_color(live_color);
                        println!("PICKER: h={:.0} s={:.2} v={:.2} -> rgb=({:.0},{:.0},{:.0}) target={:?}",
                            self.color_picker_hue, self.color_picker_saturation, self.color_picker_brightness,
                            (rgb.0 * 255.0) as u8, (rgb.1 * 255.0) as u8, (rgb.2 * 255.0) as u8,
                            self.color_picker_target
                        );
                    }
                }

                ui.add_space(8.0);

                // Hex input
                ui.horizontal(|ui| {
                    ui.label("Hex:");
                    let hex_response = ui.add(
                        egui::TextEdit::singleline(&mut self.color_picker_hex)
                            .desired_width(100.0)
                            .font(egui::FontId::monospace(14.0))
                            .return_key(Some(egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::Enter)))
                            .hint_text("#RRGGBB"),
                    );

                    // Arm the eyedropper: the next canvas click picks a colour.
                    let eyedropper_button = ui
                        .add(egui::Button::new("◉").selected(self.eyedropper_armed))
                        .on_hover_text("Pick a colour from the page");
                    if eyedropper_button.clicked() {
                        if self.eyedropper_armed {
                            self.disarm_eyedropper();
                        } else {
                            self.arm_eyedropper();
                        }
                    }

                    // Track focus state. While focused, the text belongs to the user.
                    let hex_has_focus = hex_response.has_focus();
                    self.color_picker_hex_focus = hex_has_focus;

                    // Enter (or clicking away) commits. While typing, a valid
                    // hex code applies straight away so the preview follows.
                    let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let commit = hex_response.lost_focus() || (hex_has_focus && enter_pressed);

                    if hex_has_focus || commit {
                        if let Some(c) = Self::hex_to_color(&self.color_picker_hex) {
                            let (h, s, v) = Self::rgb_to_hsv(c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0);
                            self.color_picker_hue = h * 360.0;
                            self.color_picker_saturation = s;
                            self.color_picker_brightness = v;
                            changed = true;
                            // Live apply to target on commit
                            if commit {
                                let rgb = Self::hsv_to_rgb(
                                    self.color_picker_hue / 360.0,
                                    self.color_picker_saturation,
                                    self.color_picker_brightness,
                                );
                                let live_color = egui::Color32::from_rgb(
                                    (rgb.0 * 255.0) as u8,
                                    (rgb.1 * 255.0) as u8,
                                    (rgb.2 * 255.0) as u8,
                                );
                                self.apply_live_color(live_color);
                                println!("PICKER: h={:.0} s={:.2} v={:.2} -> rgb=({:.0},{:.0},{:.0}) target={:?}",
                                    self.color_picker_hue, self.color_picker_saturation, self.color_picker_brightness,
                                    (rgb.0 * 255.0) as u8, (rgb.1 * 255.0) as u8, (rgb.2 * 255.0) as u8,
                                    self.color_picker_target
                                );
                            }
                        }
                    }

                    // Never rewrite the text while it has focus. When it loses
                    // focus, show the current colour again (drops partial input).
                    if !hex_has_focus {
                        let (r, g, b) = Self::hsv_to_rgb(
                            self.color_picker_hue / 360.0,
                            self.color_picker_saturation,
                            self.color_picker_brightness,
                        );
                        let color = egui::Color32::from_rgb(
                            (r * 255.0) as u8,
                            (g * 255.0) as u8,
                            (b * 255.0) as u8,
                        );
                        self.color_picker_hex = Self::color_to_hex(color);
                    }
                    if ui.button("OK").clicked() {
                        self.disarm_eyedropper();
                        self.apply_color_picker_color_to_target(new_color32);
                        self.color_picker_open = false;
                        self.color_picker_snapshot = None;
                        self.color_picker_target = if self.settings.selected_color_index == 0 { ColorPickerTarget::Primary } else { ColorPickerTarget::Secondary };
                        self.color_picker_hex_focus = false;
                        self.sidebar.current_paper = self.paper.clone();
                    }
                    if ui.button("Cancel").clicked() {
                        self.disarm_eyedropper();
                        // Restore snapshot
                        if let Some(snapshot) = self.color_picker_snapshot {
                            self.apply_live_color(snapshot);
                        }
                        self.color_picker_open = false;
                        self.color_picker_snapshot = None;
                        self.color_picker_target = if self.settings.selected_color_index == 0 { ColorPickerTarget::Primary } else { ColorPickerTarget::Secondary };
                        self.color_picker_hex_focus = false;
                        self.sidebar.current_paper = self.paper.clone();
                    }
                });

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(4.0);

                // Swatches
                ui.label("Swatches");
                self.draw_swatches(ui, &mut changed);

                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);

                // Recent colors
                if !self.settings.recent_colors.is_empty() {
                    ui.label("Recent");
                    self.draw_recent_colors(ui, &mut changed);
                }
            
            // Escape disarms the eyedropper, or closes the window when it is
            // not armed.
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                if self.eyedropper_armed {
                    self.disarm_eyedropper();
                } else {
                    // Restore snapshot on Escape
                    if let Some(snapshot) = self.color_picker_snapshot {
                        self.apply_live_color(snapshot);
                    }
                    self.color_picker_open = false;
                    self.color_picker_snapshot = None;
                    self.color_picker_target = if self.settings.selected_color_index == 0 { ColorPickerTarget::Primary } else { ColorPickerTarget::Secondary };
                    self.color_picker_hex_focus = false;
                    self.sidebar.current_paper = self.paper.clone();
                }
            }
            });

        if changed {
            self.settings_dirty = true;
        }
    }

    /// Draw the swatches grid.
    fn draw_swatches(&mut self, ui: &mut egui::Ui, changed: &mut bool) {
        // Default swatches - a spread of colors
        let default_swatches = [
            // Brights
            egui::Color32::from_rgb(255, 0, 0),    // Red
            egui::Color32::from_rgb(255, 128, 0),  // Orange
            egui::Color32::from_rgb(255, 255, 0),  // Yellow
            egui::Color32::from_rgb(0, 255, 0),    // Green
            egui::Color32::from_rgb(0, 255, 255),  // Cyan
            egui::Color32::from_rgb(0, 0, 255),    // Blue
            egui::Color32::from_rgb(255, 0, 255),  // Magenta
            egui::Color32::from_rgb(255, 128, 255),// Pink
            // Darks
            egui::Color32::from_rgb(128, 0, 0),    // Dark red
            egui::Color32::from_rgb(128, 64, 0),   // Dark orange
            egui::Color32::from_rgb(128, 128, 0),  // Olive
            egui::Color32::from_rgb(0, 128, 0),    // Dark green
            egui::Color32::from_rgb(0, 128, 128),  // Teal
            egui::Color32::from_rgb(0, 0, 128),    // Navy
            egui::Color32::from_rgb(128, 0, 128),  // Purple
            egui::Color32::from_rgb(128, 64, 128), // Dark pink
            // Lights
            egui::Color32::from_rgb(255, 200, 200),// Light red
            egui::Color32::from_rgb(255, 230, 200),// Light orange
            egui::Color32::from_rgb(255, 255, 200),// Light yellow
            egui::Color32::from_rgb(200, 255, 200),// Light green
            egui::Color32::from_rgb(200, 255, 255),// Light cyan
            egui::Color32::from_rgb(200, 200, 255),// Light blue
            egui::Color32::from_rgb(255, 200, 255),// Light magenta
            egui::Color32::from_rgb(255, 230, 240),// Light pink
            // Greys
            egui::Color32::from_gray(255), // White
            egui::Color32::from_gray(220),
            egui::Color32::from_gray(180),
            egui::Color32::from_gray(140),
            egui::Color32::from_gray(100),
            egui::Color32::from_gray(60),
            egui::Color32::from_gray(20),
            egui::Color32::from_gray(0),   // Black
        ];

        // Get the current target color for highlight
        let target_color = match self.color_picker_target {
            ColorPickerTarget::Primary => self.settings.primary_color,
            ColorPickerTarget::Secondary => self.settings.secondary_color,
            ColorPickerTarget::PageColour => self.paper.background,
            ColorPickerTarget::LineColour => self.paper.line_color,
            ColorPickerTarget::Text => {
                if self.editing.is_some() {
                    self.editing.as_ref().unwrap().color
                } else if let Some(item) = self.doc.items.iter().find(|item| self.selected.contains(&item.id())) {
                    if let Item::Text(text) = &**item {
                        text.color
                    } else {
                        self.settings.primary_color
                    }
                } else {
                    self.settings.primary_color
                }
            }
        };

        // Clone custom swatches to avoid borrow issues
        let custom_swatches = self.settings.custom_swatches.clone();
        let all_swatches: Vec<egui::Color32> = custom_swatches
            .iter()
            .chain(default_swatches.iter())
            .copied()
            .collect();

        let mut to_remove = None;
        egui::Grid::new("swatches_grid")
            .num_columns(12)
            .spacing([4.0, 4.0])
            .show(ui, |ui| {
                for (i, color) in all_swatches.iter().enumerate() {
                    let rect = ui.allocate_response(
                        egui::vec2(24.0, 24.0),
                        egui::Sense::click(),
                    ).rect;
                    ui.painter().rect_filled(rect, 3.0, *color);
                    ui.painter().rect_stroke(
                        rect,
                        3.0,
                        if target_color == *color {
                            egui::Stroke::new(2.0, egui::Color32::from_rgb(0, 200, 255))
                        } else {
                            egui::Stroke::new(1.0, egui::Color32::from_gray(100))
                        },
                        egui::StrokeKind::Middle,
                    );
                    let response = ui.interact(rect, ui.scope_id().with(format!("swatch_{}", i)), egui::Sense::click());
                    if response.clicked() {
                        // Update picker state from the swatch color
                        let (h, s, v) = Self::rgb_to_hsv(color.r() as f32 / 255.0, color.g() as f32 / 255.0, color.b() as f32 / 255.0);
                        self.color_picker_hue = h * 360.0;
                        self.color_picker_saturation = s;
                        self.color_picker_brightness = v;
                        self.color_picker_hex = Self::color_to_hex(*color);
                        // Live apply to target
                        self.apply_live_color(*color);
                        self.settings.add_recent_color(*color);
                        *changed = true;
                        let rgb = Self::hsv_to_rgb(
                            self.color_picker_hue / 360.0,
                            self.color_picker_saturation,
                            self.color_picker_brightness,
                        );
                        println!("PICKER: h={:.0} s={:.2} v={:.2} -> rgb=({:.0},{:.0},{:.0}) target={:?}",
                            self.color_picker_hue, self.color_picker_saturation, self.color_picker_brightness,
                            (rgb.0 * 255.0) as u8, (rgb.1 * 255.0) as u8, (rgb.2 * 255.0) as u8,
                            self.color_picker_target
                        );
                    }
                    if response.secondary_clicked() && i < self.settings.custom_swatches.len() {
                        to_remove = Some(i);
                    }
                    if (i + 1) % 12 == 0 {
                        ui.end_row();
                    }
                }
            });
        if let Some(idx) = to_remove {
            self.settings.remove_custom_swatch(idx);
            *changed = true;
        }

        // Add current color button
        ui.add_space(4.0);
        let target_color = match self.color_picker_target {
            ColorPickerTarget::Primary => self.settings.primary_color,
            ColorPickerTarget::Secondary => self.settings.secondary_color,
            ColorPickerTarget::PageColour => self.paper.background,
            ColorPickerTarget::LineColour => self.paper.line_color,
            ColorPickerTarget::Text => {
                if self.editing.is_some() {
                    self.editing.as_ref().unwrap().color
                } else if let Some(item) = self.doc.items.iter().find(|item| self.selected.contains(&item.id())) {
                    if let Item::Text(text) = &**item {
                        text.color
                    } else {
                        self.settings.primary_color
                    }
                } else {
                    self.settings.primary_color
                }
            }
        };
        if ui.button("+ Add current color to swatches").clicked() {
            self.settings.add_custom_swatch(target_color);
            *changed = true;
        }
    }

    /// Draw recent colors.
    fn draw_recent_colors(&mut self, ui: &mut egui::Ui, changed: &mut bool) {
        if self.settings.recent_colors.is_empty() {
            return;
        }
        // Get the current target color for highlight
        let target_color = match self.color_picker_target {
            ColorPickerTarget::Primary => self.settings.primary_color,
            ColorPickerTarget::Secondary => self.settings.secondary_color,
            ColorPickerTarget::PageColour => self.paper.background,
            ColorPickerTarget::LineColour => self.paper.line_color,
            ColorPickerTarget::Text => {
                if self.editing.is_some() {
                    self.editing.as_ref().unwrap().color
                } else if let Some(item) = self.doc.items.iter().find(|item| self.selected.contains(&item.id())) {
                    if let Item::Text(text) = &**item {
                        text.color
                    } else {
                        self.settings.primary_color
                    }
                } else {
                    self.settings.primary_color
                }
            }
        };

        // Clone the colors to avoid borrow issues
        let recent_colors = self.settings.recent_colors.clone();
        egui::Grid::new("recent_colors_grid")
            .num_columns(10)
            .spacing([4.0, 4.0])
            .show(ui, |ui| {
                for (i, color) in recent_colors.iter().enumerate() {
                    let rect = ui.allocate_response(
                        egui::vec2(24.0, 24.0),
                        egui::Sense::click(),
                    ).rect;
                    ui.painter().rect_filled(rect, 3.0, *color);
                    ui.painter().rect_stroke(
                        rect,
                        3.0,
                        if target_color == *color {
                            egui::Stroke::new(2.0, egui::Color32::from_rgb(0, 200, 255))
                        } else {
                            egui::Stroke::new(1.0, egui::Color32::from_gray(100))
                        },
                        egui::StrokeKind::Middle,
                    );
                    let response = ui.interact(rect, ui.scope_id().with(format!("recent_{}", i)), egui::Sense::click());
                    if response.clicked() {
                        // Update picker state from the recent color
                        let (h, s, v) = Self::rgb_to_hsv(color.r() as f32 / 255.0, color.g() as f32 / 255.0, color.b() as f32 / 255.0);
                        self.color_picker_hue = h * 360.0;
                        self.color_picker_saturation = s;
                        self.color_picker_brightness = v;
                        self.color_picker_hex = Self::color_to_hex(*color);
                        // Live apply to target
                        self.apply_live_color(*color);
                        self.settings.add_recent_color(*color);
                        *changed = true;
                        let rgb = Self::hsv_to_rgb(
                            self.color_picker_hue / 360.0,
                            self.color_picker_saturation,
                            self.color_picker_brightness,
                        );
                        println!("PICKER: h={:.0} s={:.2} v={:.2} -> rgb=({:.0},{:.0},{:.0}) target={:?}",
                            self.color_picker_hue, self.color_picker_saturation, self.color_picker_brightness,
                            (rgb.0 * 255.0) as u8, (rgb.1 * 255.0) as u8, (rgb.2 * 255.0) as u8,
                            self.color_picker_target
                        );
                    }
                    if (i + 1) % 10 == 0 {
                        ui.end_row();
                    }
                }
            });
    }

    /// Apply the color picker color to the selected slot (primary or secondary).
    fn apply_color_picker_color(&mut self, color: egui::Color32) {
        // Update picker state from the applied color
        let (h, s, v) = Self::rgb_to_hsv(color.r() as f32 / 255.0, color.g() as f32 / 255.0, color.b() as f32 / 255.0);
        self.color_picker_hue = h * 360.0;
        self.color_picker_saturation = s;
        self.color_picker_brightness = v;
        self.color_picker_hex = Self::color_to_hex(color);
        
        self.settings.set_current_color(color);
        self.settings.add_recent_color(color);
        self.color_picker_open = false;
        
        let rgb = Self::hsv_to_rgb(
            self.color_picker_hue / 360.0,
            self.color_picker_saturation,
            self.color_picker_brightness,
        );
        println!("PICKER: h={:.0} s={:.2} v={:.2} -> rgb=({:.0},{:.0},{:.0}) selected={}",
            self.color_picker_hue, self.color_picker_saturation, self.color_picker_brightness,
            (rgb.0 * 255.0) as u8, (rgb.1 * 255.0) as u8, (rgb.2 * 255.0) as u8,
            if self.settings.selected_color_index == 0 { "primary" } else { "secondary" }
        );
    }

    /// Apply the live color to the current target (for live preview while dragging).
    fn apply_live_color(&mut self, color: egui::Color32) {
        match self.color_picker_target {
            ColorPickerTarget::Primary => self.settings.primary_color = color,
            ColorPickerTarget::Secondary => self.settings.secondary_color = color,
            ColorPickerTarget::PageColour => self.paper.background = color,
            ColorPickerTarget::LineColour => self.paper.line_color = color,
            ColorPickerTarget::Text => {
                // Apply live color to selected text boxes and/or current edit
                if self.editing.is_some() {
                    if let Some(edit) = &mut self.editing {
                        edit.color = color;
                    }
                }
                for item in &mut self.doc.items {
                    if self.selected.contains(&item.id()) {
                        if let Item::Text(text) = Arc::make_mut(item) {
                            text.color = color;
                        }
                    }
                }
            }
        }
    }

    /// Apply the color picker color to the current target (for OK button).
    fn apply_color_picker_color_to_target(&mut self, color: egui::Color32) {
        // Update picker state
        let (h, s, v) = Self::rgb_to_hsv(color.r() as f32 / 255.0, color.g() as f32 / 255.0, color.b() as f32 / 255.0);
        self.color_picker_hue = h * 360.0;
        self.color_picker_saturation = s;
        self.color_picker_brightness = v;
        self.color_picker_hex = Self::color_to_hex(color);
        
        // Apply to target
        match self.color_picker_target {
            ColorPickerTarget::Primary => {
                self.settings.primary_color = color;
            }
            ColorPickerTarget::Secondary => {
                self.settings.secondary_color = color;
            }
            ColorPickerTarget::PageColour => {
                self.paper.background = color;
            }
            ColorPickerTarget::LineColour => {
                self.paper.line_color = color;
            }
            ColorPickerTarget::Text => {
                // Apply color to selected text boxes and/or current edit
                if self.editing.is_some() {
                    if let Some(edit) = &mut self.editing {
                        edit.color = color;
                    }
                }
                for item in &mut self.doc.items {
                    if self.selected.contains(&item.id()) {
                        if let Item::Text(text) = Arc::make_mut(item) {
                            text.color = color;
                        }
                    }
                }
            }
        }
        self.settings.add_recent_color(color);
        self.color_picker_open = false;
        
        let rgb = Self::hsv_to_rgb(
            self.color_picker_hue / 360.0,
            self.color_picker_saturation,
            self.color_picker_brightness,
        );
        println!("PICKER: h={:.0} s={:.2} v={:.2} -> rgb=({:.0},{:.0},{:.0}) target={:?}",
            self.color_picker_hue, self.color_picker_saturation, self.color_picker_brightness,
            (rgb.0 * 255.0) as u8, (rgb.1 * 255.0) as u8, (rgb.2 * 255.0) as u8,
            self.color_picker_target
        );
    }

    /// Make the brush one step larger or smaller with [ and ].
    /// When the Eraser is selected, the same keys resize the eraser instead.
    fn nudge_brush_size(&mut self, direction: f32) {
        let (value, target_is_eraser) = if self.tool == Tool::Eraser {
            (self.settings.eraser_size, true)
        } else {
            (self.settings.brush_size, false)
        };
        let size = value.clamp(1.0, 200.0);
        let step = (size * 0.15).max(1.0);
        let new_size = (size + direction * step).clamp(1.0, 200.0);
        if target_is_eraser {
            self.settings.eraser_size = new_size;
        } else {
            self.settings.brush_size = new_size;
        }
        self.settings_dirty = true;
    }

    /// Change the brush size continuously while Option+Cmd is dragged.
    fn scale_brush_size(&mut self, factor: f32) {
        self.settings.brush_size = (self.settings.brush_size * factor).clamp(1.0, 200.0);
        self.settings_dirty = true;
    }

    /// Switch tools and drop anything that only belonged to the old tool.
    fn choose_tool(&mut self, tool: Tool) {
        // Picking another tool cancels an armed picker eyedropper.
        if tool != Tool::Eyedropper && self.eyedropper_armed {
            self.eyedropper_armed = false;
            self.eyedropper_armed_return = None;
        }
        // Leaving the tool also ends any typing session.
        self.finish_text_edit();
        if let Tool::Shape(kind) = tool {
            self.last_shape = kind;
        }
        self.tool = tool;
        // A selection only makes sense for the Select tool.
        self.selected.clear();
        self.transform = None;
        self.shape_start = None;
        self.shape_preview = None;
    }

    /// Get tooltip text for an action, using the live keybind.
    fn tooltip_for_action(&self, action: Action) -> String {
        crate::settings::shortcut_tooltip_text(
            action.label(),
            self.settings.effective_shortcut(action).as_ref(),
        )
    }

    /// The action that picks a given shape, for live tooltips.
    fn action_for_shape(kind: ShapeKind) -> Action {
        match kind {
            ShapeKind::Line => Action::ShapeLine,
            ShapeKind::DashedLine => Action::ShapeDashedLine,
            ShapeKind::DottedLine => Action::ShapeDottedLine,
            ShapeKind::Arrow => Action::ShapeArrow,
            ShapeKind::DoubleArrow => Action::ShapeDoubleArrow,
            ShapeKind::Rectangle => Action::ShapeRectangle,
            ShapeKind::Ellipse => Action::ShapeEllipse,
            ShapeKind::Axes => Action::ShapeAxes,
        }
    }

    fn open_color_picker_for_selected(&mut self) {
        let color = self.picker_target_color();
        let (h, s, v) = Self::rgb_to_hsv(color.r() as f32 / 255.0, color.g() as f32 / 255.0, color.b() as f32 / 255.0);
        self.color_picker_hue = h * 360.0;
        self.color_picker_saturation = s;
        self.color_picker_brightness = v;
        self.color_picker_hex = Self::color_to_hex(color);
        self.color_picker_open = true;
        // Freeze the starting colour for the "Current" swatch and for Cancel.
        self.color_picker_snapshot = Some(color);
        let rgb = Self::hsv_to_rgb(
            self.color_picker_hue / 360.0,
            self.color_picker_saturation,
            self.color_picker_brightness,
        );
        println!("PICKER: h={:.0} s={:.2} v={:.2} -> rgb=({:.0},{:.0},{:.0}) selected={}",
            self.color_picker_hue, self.color_picker_saturation, self.color_picker_brightness,
            (rgb.0 * 255.0) as u8, (rgb.1 * 255.0) as u8, (rgb.2 * 255.0) as u8,
            if self.settings.selected_color_index == 0 { "primary" } else { "secondary" }
        );
    }

    /// The colour the picker is currently editing, read from its target.
    fn picker_target_color(&self) -> egui::Color32 {
        match self.color_picker_target {
            ColorPickerTarget::PageColour => self.paper.background,
            ColorPickerTarget::LineColour => self.paper.line_color,
            ColorPickerTarget::Text => {
                if let Some(edit) = &self.editing {
                    edit.color
                } else if let Some(item) = self
                    .doc
                    .items
                    .iter()
                    .find(|item| self.selected.contains(&item.id()))
                {
                    if let Item::Text(text) = &**item {
                        text.color
                    } else {
                        self.settings.primary_color
                    }
                } else {
                    self.settings.primary_color
                }
            }
            ColorPickerTarget::Secondary => self.settings.secondary_color,
            ColorPickerTarget::Primary => self.settings.primary_color,
        }
    }

    /// Open the colour picker for a specific target (page colour or line colour from sidebar).
    fn open_color_picker_for_target(&mut self, target: ColorPickerTarget) {
        let color = match target {
            ColorPickerTarget::PageColour => self.paper.background,
            ColorPickerTarget::LineColour => self.paper.line_color,
            _ => self.paper.background, // fallback
        };
        let (h, s, v) = Self::rgb_to_hsv(color.r() as f32 / 255.0, color.g() as f32 / 255.0, color.b() as f32 / 255.0);
        self.color_picker_hue = h * 360.0;
        self.color_picker_saturation = s;
        self.color_picker_brightness = v;
        self.color_picker_hex = Self::color_to_hex(color);
        self.color_picker_open = true;
        self.color_picker_target = target;
        // Save snapshot for Cancel/Escape
        self.color_picker_snapshot = Some(color);
        let rgb = Self::hsv_to_rgb(
            self.color_picker_hue / 360.0,
            self.color_picker_saturation,
            self.color_picker_brightness,
        );
        println!("PICKER: h={:.0} s={:.2} v={:.2} -> rgb=({:.0},{:.0},{:.0}) target={:?}",
            self.color_picker_hue, self.color_picker_saturation, self.color_picker_brightness,
            (rgb.0 * 255.0) as u8, (rgb.1 * 255.0) as u8, (rgb.2 * 255.0) as u8,
            self.color_picker_target
        );
    }

    fn swap_colors(&mut self) {
        // The X key and the swap button always swap the two drawing colours,
        // whatever the colour picker last edited.
        std::mem::swap(
            &mut self.settings.primary_color,
            &mut self.settings.secondary_color,
        );
        self.settings_dirty = true;

        // If the picker is editing one of those two colours, move its marker
        // to the newly selected colour. A text/page/line target stays put.
        if matches!(
            self.color_picker_target,
            ColorPickerTarget::Primary | ColorPickerTarget::Secondary
        ) {
            let color = self.settings.current_color();
            let (h, s, v) = Self::rgb_to_hsv(
                color.r() as f32 / 255.0,
                color.g() as f32 / 255.0,
                color.b() as f32 / 255.0,
            );
            self.color_picker_hue = h * 360.0;
            self.color_picker_saturation = s;
            self.color_picker_brightness = v;
            self.color_picker_hex = Self::color_to_hex(color);
            let rgb = Self::hsv_to_rgb(
                self.color_picker_hue / 360.0,
                self.color_picker_saturation,
                self.color_picker_brightness,
            );
            println!("PICKER: h={:.0} s={:.2} v={:.2} -> rgb=({:.0},{:.0},{:.0}) target={:?}",
                self.color_picker_hue, self.color_picker_saturation, self.color_picker_brightness,
                (rgb.0 * 255.0) as u8, (rgb.1 * 255.0) as u8, (rgb.2 * 255.0) as u8,
                self.color_picker_target
            );
        }
    }

    /// Arm the eyedropper: the next canvas click/tap picks a colour.
    /// If the colour picker window is open, it stays open.
    fn arm_eyedropper(&mut self) {
        if self.color_picker_open {
            self.eyedropper_armed = true;
            self.eyedropper_armed_return = Some(self.tool);
            self.tool = Tool::Eyedropper;
        }
    }

    /// Disarm the eyedropper: restore the previous tool and clear armed state.
    fn disarm_eyedropper(&mut self) {
        if self.eyedropper_armed {
            self.eyedropper_armed = false;
            if let Some(previous) = self.eyedropper_armed_return.take() {
                self.tool = previous;
            }
        }
    }

    /// Finish an eyedropper pick: apply the colour to the picker's current target,
    /// then disarm. If the picker is armed, the colour goes into the picker's
    /// active target (primary, secondary, page colour, line colour).
    /// If it's a hold-I pick, shift selects secondary.
    fn finish_eyedropper_pick(&mut self, color: egui::Color32, _shift: bool) {
        if self.eyedropper_armed {
            // Apply the picked colour to the picker's active target
            match self.color_picker_target {
                ColorPickerTarget::Primary => self.settings.primary_color = color,
                ColorPickerTarget::Secondary => self.settings.secondary_color = color,
                ColorPickerTarget::PageColour => self.paper.background = color,
                ColorPickerTarget::LineColour => self.paper.line_color = color,
                ColorPickerTarget::Text => {
                    if self.editing.is_some() {
                        if let Some(edit) = &mut self.editing {
                            edit.color = color;
                        }
                    }
                    for item in &mut self.doc.items {
                        if self.selected.contains(&item.id()) {
                            if let Item::Text(text) = Arc::make_mut(item) {
                                text.color = color;
                            }
                        }
                    }
                }
            }
            self.settings.add_recent_color(color);
            // Update picker state to match
            let (h, s, v) = Self::rgb_to_hsv(color.r() as f32 / 255.0, color.g() as f32 / 255.0, color.b() as f32 / 255.0);
            self.color_picker_hue = h * 360.0;
            self.color_picker_saturation = s;
            self.color_picker_brightness = v;
            self.color_picker_hex = Self::color_to_hex(color);
            self.settings_dirty = true;
            self.disarm_eyedropper();
        } else {
            // Hold-I temporary eyedropper (not armed): shift selects secondary
            if _shift {
                self.settings.secondary_color = color;
            } else {
                self.settings.primary_color = color;
            }
            self.settings.add_recent_color(color);
            self.settings_dirty = true;
        }
    }


    /// Convert RGB (0-1) to HSV.
    fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;
        let h = if delta == 0.0 {
            0.0
        } else if max == r {
            60.0 * (((g - b) / delta).rem_euclid(6.0))
        } else if max == g {
            60.0 * (((b - r) / delta) + 2.0)
        } else {
            60.0 * (((r - g) / delta) + 4.0)
        };
        // Ensure hue is positive
        let h = if h < 0.0 { h + 360.0 } else { h };
        let s = if max == 0.0 { 0.0 } else { delta / max };
        let v = max;
        (h / 360.0, s, v)
    }

    /// Convert HSV to RGB (0-1).
    fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
        let h = h * 360.0;
        let c = v * s;
        let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
        let m = v - c;
        let (r, g, b) = if h < 60.0 {
            (c, x, 0.0)
        } else if h < 120.0 {
            (x, c, 0.0)
        } else if h < 180.0 {
            (0.0, c, x)
        } else if h < 240.0 {
            (0.0, x, c)
        } else if h < 300.0 {
            (x, 0.0, c)
        } else {
            (c, 0.0, x)
        };
        (r + m, g + m, b + m)
    }

    /// Convert Color32 to hex string like "#RRGGBB".
    fn color_to_hex(color: egui::Color32) -> String {
        format!("#{:02X}{:02X}{:02X}", color.r(), color.g(), color.b())
    }

    /// Parse hex string like "#RRGGBB", "#RRGGBBAA", "#RGB", or "#RGBA" to Color32.
    fn hex_to_color(hex: &str) -> Option<egui::Color32> {
        let hex = hex.trim_start_matches('#');
        if hex.len() == 6 {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some(egui::Color32::from_rgb(r, g, b))
        } else if hex.len() == 8 {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some(egui::Color32::from_rgba_unmultiplied(r, g, b, a))
        } else if hex.len() == 3 {
            // Short form #RGB
            let r = u8::from_str_radix(&hex[0..1].repeat(2), 16).ok()?;
            let g = u8::from_str_radix(&hex[1..2].repeat(2), 16).ok()?;
            let b = u8::from_str_radix(&hex[2..3].repeat(2), 16).ok()?;
            Some(egui::Color32::from_rgb(r, g, b))
        } else if hex.len() == 4 {
            // Short form #RGBA
            let r = u8::from_str_radix(&hex[0..1].repeat(2), 16).ok()?;
            let g = u8::from_str_radix(&hex[1..2].repeat(2), 16).ok()?;
            let b = u8::from_str_radix(&hex[2..3].repeat(2), 16).ok()?;
            let a = u8::from_str_radix(&hex[3..4].repeat(2), 16).ok()?;
            Some(egui::Color32::from_rgba_unmultiplied(r, g, b, a))
        } else {
            None
        }
    }

    fn undo(&mut self) {
        // A half-finished gesture is thrown away, not undone.
        self.cancel_drag();
        if let Some(previous) = self.history.undo(self.doc.clone()) {
            self.doc = previous;
            // Keep selection for items that still exist.
            self.selected.retain(|id| self.doc.items.iter().any(|item| item.id() == *id));
        }
    }

    fn redo(&mut self) {
        self.cancel_drag();
        if let Some(next) = self.history.redo(self.doc.clone()) {
            self.doc = next;
            // Keep selection for items that still exist.
            self.selected.retain(|id| self.doc.items.iter().any(|item| item.id() == *id));
        }
    }

    fn cancel_drag(&mut self) {
        self.current = None;
        self.transform = None;
        self.erase_last = None;
        self.shape_start = None;
        self.shape_preview = None;
        self.drag_mode = DragMode::Idle;
    }

    fn handle_input(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        viewport: egui::Rect,
        pen: &pen::PenState,
    ) {
        // The shortcut editor owns the keyboard while it is capturing. The
        // flag covers the frame where the capture also made the editor close.
        if self.shortcut_capture_frame {
            self.shortcut_capture_frame = false;
            return;
        }

        // While a text box is open, the text editor owns the keyboard and the
        // pointer. `ui()` closes it on Escape or a click outside.
        if self.editing.is_some() {
            return;
        }

        // A focused text field (such as the colour picker's hex box) owns the
        // keyboard, so no app shortcut may run while it is being typed into.
        if ui.ctx().egui_wants_keyboard_input() {
            return;
        }

        let input = ui.input(|i| i.clone());

        // Brush size with [ and ]. These work whenever the canvas owns the
        // keyboard, so they do not depend on the brush panel being open.
        if shortcut_pressed(&input, &self.settings, Action::BrushSmaller) {
            self.nudge_brush_size(-1.0);
        }
        if shortcut_pressed(&input, &self.settings, Action::BrushBigger) {
            self.nudge_brush_size(1.0);
        }

        // Shortcuts from settings.
        if shortcut_pressed(&input, &self.settings, Action::Undo) {
            self.undo();
        }
        if shortcut_pressed(&input, &self.settings, Action::Redo) {
            self.redo();
        }
        if shortcut_pressed(&input, &self.settings, Action::ResetZoom) {
            self.camera.reset_zoom();
        }
        if shortcut_pressed(&input, &self.settings, Action::Calculator) {
            if self.calculator.visible {
                self.calculator.visible = false;
            } else {
                // Open at the pointer (or viewport centre) and start fresh.
                let pos = crate::pen::last_hover_pos()
                    .or_else(|| ui.ctx().input(|i| i.pointer.hover_pos()))
                    .unwrap_or(viewport.center());
                self.calculator.open_at(pos);
                self.calculator.clear_on_open = true;
                self.calculator.request_focus = true;

                // Swallow the key and its text event so the shortcut letter is
                // not typed into the field on the next frame.
                if let Some(sc) = self.settings.effective_shortcut(Action::Calculator) {
                    if let Some(key) = Key::from_name(&sc.key) {
                        ui.ctx().input_mut(|i| i.consume_key(i.modifiers, key));
                    }
                    let letter = sc.key.to_lowercase();
                    ui.ctx().input_mut(|i| {
                        i.events.retain(|e| {
                            !matches!(e, egui::Event::Text(t) if t.to_lowercase() == letter)
                        });
                    });
                }
            }
        }

        // F1 toggles pen debug visualization.
        if input.key_pressed(Key::F1) {
            self.debug_pen = !self.debug_pen;
            if self.debug_pen {
                crate::pen::debug_enable();
                println!("Pen debug ON - drawing a plus sign will show raw samples");
            } else {
                crate::pen::debug_disable();
                println!("Pen debug OFF");
            }
        }

        // Swap colours: bare X. Goes through the shortcut system so it
        // respects exact modifier matching (Shift+X does NOT swap).
        if shortcut_pressed(&input, &self.settings, Action::SwapColors) {
            if self.editing.is_none() && !self.color_picker_hex_focus {
                self.swap_colors();
            }
        }

        // Delete the selected item(s) - works with any tool when items are selected.
        if shortcut_pressed(&input, &self.settings, Action::Delete) {
            self.delete_selected();
        }
        if self.tool == Tool::Select {
            if shortcut_pressed(&input, &self.settings, Action::ToolSelect) {
                self.selected.clear();
            }
        }

        // Escape clears selection (any tool).
        if input.key_pressed(Key::Escape) && !self.editing.is_some() {
            if !self.selected.is_empty() {
                self.selected.clear();
                self.transform = None;
                self.group_transform = None;
            }
        }

        // 1. Handle native clipboard events from egui (Cmd+C/V/X from the OS/winit layer).
        // These are the primary path on macOS where egui translates shortcuts.
        if let Some(cmd) = clipboard_command(&input.events) {
            match cmd {
                ClipboardCommand::Copy => {
                    if let Some(id) = self.selected.iter().next() {
                        if let Some(arc_item) = self.doc.items.iter().find(|item| item.id() == *id) {
                            if let Item::Image(img) = arc_item.as_ref() {
                                self.copy_image_to_clipboard(img);
                            }
                        }
                    }
                }
                ClipboardCommand::PasteText(_) => {
                    // Text paste not used for images; fallback below will try arboard.
                }
                ClipboardCommand::PasteImage(image) => {
                    let world = response.interact_pointer_pos().unwrap_or(viewport.center());
                    let world = self.camera.screen_to_world(world, viewport);
                    self.paste_egui_image(image, world);
                }
            }
        }

        // 2. Fallback for cases where egui didn't translate the shortcut (e.g. focus issues).
        // Only react to *pressed* Cmd+C/V/X to avoid double-handling.
        for event in &input.events {
            if let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            {
                if modifiers.command && !modifiers.shift && !modifiers.alt {
                    match key {
                        Key::C => {
                            if let Some(id) = self.selected.iter().next() {
                                if let Some(arc_item) = self.doc.items.iter().find(|item| item.id() == *id) {
                                    if let Item::Image(img) = arc_item.as_ref() {
                                        self.copy_image_to_clipboard(img);
                                    }
                                }
                            }
                        }
                        Key::V => {
                            if let Some(mut clipboard) = arboard::Clipboard::new().ok() {
                                if let Ok(clip_img) = clipboard.get_image() {
                                    let world = response
                                        .interact_pointer_pos()
                                        .unwrap_or(viewport.center());
                                    let world = self.camera.screen_to_world(world, viewport);
                                    self.paste_image(clip_img, world);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        // Hold shortcuts for pan/zoom.
        let space_held = shortcut_held(&input, &self.settings, Action::Pan);
        let z_held = shortcut_held(&input, &self.settings, Action::Zoom);

        // Scroll and pinch only count while the pointer is over the canvas.
        if response.hovered() || response.dragged() {
            let mut pan_by = egui::Vec2::ZERO;
            let mut zoom_by = 1.0;
            let pointer = ui.input(|i| i.pointer.hover_pos());

            ui.input(|i| {
                for event in &i.events {
                    match event {
                        egui::Event::MouseWheel {
                            unit,
                            delta,
                            source,
                            ..
                        } => {
                            // A physical wheel zooms; a trackpad pans.
                            let is_wheel =
                                *source == MouseWheelSource::Wheel || *unit == MouseWheelUnit::Line;
                            if is_wheel {
                                zoom_by *= (delta.y * 0.12).exp();
                            } else {
                                pan_by += *delta;
                            }
                        }
                        egui::Event::Zoom(factor) => zoom_by *= factor,
                        _ => {}
                    }
                }
            });

            if pan_by != egui::Vec2::ZERO {
                self.camera.pan(pan_by);
            }
            if (zoom_by - 1.0).abs() > 1e-4 {
                let anchor = pointer.unwrap_or(viewport.center());
                self.camera.zoom_at(anchor, zoom_by, viewport);
            }
        }

        // Tool shortcuts (only when not dragging, not typing).
        if !response.dragged() && self.editing.is_none() {
            // Shape tool (S) reopens the last shape used; Line the first time.
            if shortcut_pressed(&input, &self.settings, Action::ToolShape) {
                let tool = Tool::Shape(self.last_shape);
                if self.tool != tool {
                    self.choose_tool(tool);
                }
            }

            // Tool shortcuts
            for action in Action::ALL {
                // The eyedropper is a hold-only tool, handled just below.
                // The Shape key is handled above so it can reuse the last shape.
                if action == Action::ToolEyedropper || action == Action::ToolShape {
                    continue;
                }
                if let Some(tool) = action.tool() {
                    if shortcut_pressed(&input, &self.settings, action) && self.tool != tool {
                        self.choose_tool(tool);
                        break; // Only one tool per frame.
                    }
                }
            }

            // Import PDF (Cmd+P)
            if shortcut_pressed(&input, &self.settings, Action::ImportPdf) {
                self.request_pdf_picker(ui.ctx());
            }
            // Import Image (Cmd+I)
            if shortcut_pressed(&input, &self.settings, Action::ImportImage) {
                self.request_image_picker(ui.ctx());
            }
            // Open Page 1-9 (Cmd+1..9)
            for i in 1..=9 {
                let action = match i {
                    1 => Action::OpenPage1,
                    2 => Action::OpenPage2,
                    3 => Action::OpenPage3,
                    4 => Action::OpenPage4,
                    5 => Action::OpenPage5,
                    6 => Action::OpenPage6,
                    7 => Action::OpenPage7,
                    8 => Action::OpenPage8,
                    9 => Action::OpenPage9,
                    _ => unreachable!(),
                };
                if shortcut_pressed(&input, &self.settings, action) {
                    self.open_page_by_index(i);
                }
            }
            // Open Folder 1-9 (Cmd+Shift+1..9)
            for i in 1..=9 {
                let action = match i {
                    1 => Action::OpenFolder1,
                    2 => Action::OpenFolder2,
                    3 => Action::OpenFolder3,
                    4 => Action::OpenFolder4,
                    5 => Action::OpenFolder5,
                    6 => Action::OpenFolder6,
                    7 => Action::OpenFolder7,
                    8 => Action::OpenFolder8,
                    9 => Action::OpenFolder9,
                    _ => unreachable!(),
                };
                if shortcut_pressed(&input, &self.settings, action) {
                    self.open_folder_by_index(i);
                }
            }
        }

        // Eyedropper: hold its shortcut to use it, release to go back to the
        // tool you had before (the same idea as the held pan/zoom keys).
        let eyedropper_held = shortcut_held_allow_shift(&input, &self.settings, Action::ToolEyedropper);
        if eyedropper_held {
            if self.eyedropper_hold_return.is_none() && self.tool != Tool::Eyedropper {
                self.eyedropper_hold_return = Some(self.tool);
                self.choose_tool(Tool::Eyedropper);
            }
        } else if let Some(previous) = self.eyedropper_hold_return.take() {
            self.choose_tool(previous);
        }

        // -------------------------------------------------------------
        // PEN STROKE HANDLING — driven by raw pen pressure, not egui drag.
        // -------------------------------------------------------------
        //
        // A stroke STARTS when pen pressure goes 0 -> >0 over the canvas.
        // A stroke ENDS when pressure goes >0 -> 0, pen leaves window,
        // window loses focus, or no pen sample for 200 ms.
        //
        // We take ALL pending samples from the pen reader each frame.
        // No egui drag state is used for pen strokes.

        // Track time since last pen sample for safety timeout.
        let now = std::time::Instant::now();
        let samples = crate::pen::take_stroke_samples();

        // Check if we have a pen stroke in progress.
        let stroke_open = crate::pen::is_stroke_open();
        let pen_recent = pen.last_tablet.is_some_and(|t| t.elapsed().as_secs_f32() < 1.0);

        if self.tool == Tool::Pen && stroke_open {
            // Don't start or continue a stroke while panning with Space.
            let panning = space_held && self.tool == Tool::Pen;

            // Start stroke if not already started.
            if self.current.is_none() && !panning {
                // Only start if pointer is over the canvas (not toolbar/sidebar).
                if let Some(pos) = response.interact_pointer_pos() {
                    // Check that the press is inside the viewport (canvas area).
                    if viewport.contains(pos) {
                        self.current = Some(Stroke {
                            points: Vec::new(),
                            color: self.settings.primary_color,
                            id: Uuid::new_v4(),
                        });
                        self.using_pen = true;

                        // Check if Shift is held -> straight line mode.
                        if input.modifiers.shift {
                            self.straight_line_mode = true;
                            self.straight_line_start = Some(self.camera.screen_to_world(pos, viewport));
                            // Clear any existing points and add the start point.
                            if let Some(stroke) = &mut self.current {
                                stroke.points.clear();
                                stroke.color = self.settings.primary_color;
                                let world = self.straight_line_start.unwrap();
                                let pressure = pen.pressure.clamp(0.0, 1.0);
                                let tilt_len = (pen.tilt_x * pen.tilt_x + pen.tilt_y * pen.tilt_y).sqrt().min(1.0);
                                let tilt_angle = tilt_len.asin().to_degrees();
                                let tilt = ((tilt_angle - 35.0) / 45.0).clamp(0.0, 1.0);
                                let half_width = self.settings.brush_half_width(pressure, tilt);
                                stroke.points.push(InkPoint { pos: world, half_width });
                            }
                        }
                    }
                }
            }

            // Add pending pen samples to the stroke.
            // Pause drawing when panning with Space (but keep stroke alive for resume).
            if let Some(stroke) = &mut self.current && !panning {
                if self.straight_line_mode {
                    // Straight line mode: replace all points with start + current end.
                    if let Some(start) = self.straight_line_start {
                        if let Some(sample) = samples.last() {
                            let world = self.camera.screen_to_world(sample.pos, viewport);
                            let pressure = sample.pressure.clamp(0.0, 1.0);
                            let tilt_len = (sample.tilt_x * sample.tilt_x + sample.tilt_y * sample.tilt_y).sqrt().min(1.0);
                            let tilt_angle = tilt_len.asin().to_degrees();
                            let tilt = ((tilt_angle - 35.0) / 45.0).clamp(0.0, 1.0);
                            let half_width = self.settings.brush_half_width(pressure, tilt);
                            stroke.points.clear();
                            stroke.points.push(InkPoint { pos: start, half_width });
                            stroke.points.push(InkPoint { pos: world, half_width });
                        }
                    }
                } else {
                    // Normal freehand stroke.
                    for sample in &samples {
                        let world = self.camera.screen_to_world(sample.pos, viewport);
                        let pressure = sample.pressure.clamp(0.0, 1.0);
                        let tilt_len = (sample.tilt_x * sample.tilt_x + sample.tilt_y * sample.tilt_y).sqrt().min(1.0);
                        let tilt_angle = tilt_len.asin().to_degrees();
                        let tilt = ((tilt_angle - 35.0) / 45.0).clamp(0.0, 1.0);
                        let half_width = self.settings.brush_half_width(pressure, tilt);
                        stroke.points.push(InkPoint { pos: world, half_width });
                    }
                }
            }
        }

        // End stroke if pen pressure went to 0, or safety timeout.
        // ONLY applies to pen-sourced strokes (mouse strokes use mouse_stroke).
        if self.current.is_some() {
            // Check if the pen was lifted by examining the latest sample pressure.
            // This detects pen lift more reliably than stroke_open alone.
            let pen_lifted = samples.last().map_or(false, |s| s.pressure <= 0.01);
            let ended = pen_lifted
                || !stroke_open
                || !pen_recent
                || now.duration_since(pen.last_tablet.unwrap_or(now)).as_secs_f32() > 0.2;

            if ended {
                // If straight line mode, keep as a Stroke with just two points (start + end).
                if self.straight_line_mode {
                    if let Some(stroke) = self.current.take() {
                        if stroke.points.len() >= 2 {
                            // Keep only the first and last point for a clean straight line.
                            let start = stroke.points[0];
                            let end = stroke.points[stroke.points.len() - 1];
                            let straight_stroke = Stroke {
                                points: vec![start, end],
                                color: stroke.color,
                                id: Uuid::new_v4(),
                            };
                            self.history.record(self.doc.clone());
                            self.doc.items.push(Arc::new(Item::Stroke(straight_stroke)));
                        }
                    }
                    self.straight_line_mode = false;
                    self.straight_line_start = None;
                } else {
                    self.finish_stroke(ui.ctx());
                }
                // Reset pen flag so mouse drawing works after pen stroke ends.
                self.using_pen = false;
            }
        }

        // -------------------------------------------------------------
        // SELECT TOOL PEN HANDLING — use raw pen pressure like strokes.
        // -------------------------------------------------------------
        if self.tool == Tool::Select && stroke_open {
            // Check if pointer is over canvas (not toolbar/sidebar)
            if let Some(screen_pos) = response.interact_pointer_pos() {
                if viewport.contains(screen_pos) {
                    let world = self.camera.screen_to_world(screen_pos, viewport);
                    
                    if !self.select_using_pen {
                        // Pen just touched down: decide what this press means
                        self.select_using_pen = true;
                        self.select_start_pointer = Some(world);
                        self.decide_select_drag(ui.ctx(), world, viewport, input.modifiers.shift);
                    } else {
                        // Pen already down: continue the drag
                        self.continue_select_drag(ui.ctx(), world, viewport);
                    }
                }
            }
        } else if self.select_using_pen && !stroke_open {
            // Pen lifted: end the select drag
            self.end_select_drag(ui.ctx());
        }

        // -------------------------------------------------------------
        // EYEDROPPER — one pick per press, with pen or mouse.
        // It never starts a stroke or a selection.
        // -------------------------------------------------------------
        if self.tool == Tool::Eyedropper || self.eyedropper_armed {
            let pointer_pos = response
                .interact_pointer_pos()
                .or_else(|| input.pointer.hover_pos());
            let over_canvas = response.contains_pointer()
                && pointer_pos.is_some_and(|pos| viewport.contains(pos));

            // Pen: the same rule as the Pen tool — a press is pressure 0 -> >0.
            if stroke_open {
                if !self.eyedropper_using_pen {
                    self.eyedropper_using_pen = true;
                    if over_canvas {
                        let world = self.camera.screen_to_world(pointer_pos.unwrap(), viewport);
                        let color = self.color_at(ui.ctx(), world);
                        self.finish_eyedropper_pick(color, input.modifiers.shift);
                    }
                }
            } else {
                // Pen lifted: the next press may pick again.
                self.eyedropper_using_pen = false;
            }

            // Mouse/trackpad: pick on the press that starts the click.
            // A tablet's synthetic mouse press is skipped so a pen click is
            // not handled twice.
            if !stroke_open
                && !pen.is_pen_echo(stroke_open)
                && input.pointer.button_pressed(egui::PointerButton::Primary)
                && over_canvas
            {
                let world = self.camera.screen_to_world(pointer_pos.unwrap(), viewport);
                let color = self.color_at(ui.ctx(), world);
                self.finish_eyedropper_pick(color, input.modifiers.shift);
            }
        } else {
            self.eyedropper_using_pen = false;
        }

        // -------------------------------------------------------------
        // PEN TOOL MOUSE HANDLING — for mouse/trackpad (no pen pressure).
        // Runs when pen tool is active and we're NOT using a real pen.
        // -------------------------------------------------------------
        if self.tool == Tool::Pen && !self.using_pen && !stroke_open {
            // Check mouse button state from input
            let primary_down = input.pointer.button_down(egui::PointerButton::Primary);
            let primary_pressed = input.pointer.button_pressed(egui::PointerButton::Primary);
            let primary_released = input.pointer.button_released(egui::PointerButton::Primary);
            
            // Skip mouse events that came from the tablet (prevents double strokes).
            // A mouse event is a pen echo if tablet event within 30ms or stroke open.
            let mouse_from_tablet = pen.is_pen_echo(stroke_open);
            if mouse_from_tablet {
                // This mouse event was generated by the tablet pen, ignore it.
                // Pen samples are already handled above via stroke_open.
            } else {
                // Also check if pointer is over canvas
                let pointer_pos = response.interact_pointer_pos().or_else(|| input.pointer.hover_pos());
                let pointer_over_canvas = pointer_pos.map(|pos| viewport.contains(pos)).unwrap_or(false);
                
                if primary_pressed && pointer_over_canvas && self.mouse_stroke.is_none() && !space_held {
                    // Check if Shift is held -> straight line mode
                    let straight_line = input.modifiers.shift;
                    let straight_line_start = if straight_line {
                        Some(self.camera.screen_to_world(pointer_pos.unwrap(), viewport))
                    } else {
                        None
                    };
                    
                    self.mouse_stroke = Some(Stroke {
                        points: Vec::new(),
                        color: self.settings.primary_color,
                        id: Uuid::new_v4(),
                    });
                    self.using_pen = false; // Mouse stroke
                    self.straight_line_mode = straight_line;
                    self.straight_line_start = straight_line_start;
                    
                    // Add first point at press position
                    let world = self.camera.screen_to_world(pointer_pos.unwrap(), viewport);
                    let half_width = self.settings.brush_half_width(0.5, 0.0); // Medium pressure, no tilt
                    if let Some(stroke) = &mut self.mouse_stroke {
                        stroke.points.push(InkPoint { pos: world, half_width });
                    }
                }
            }
            
            // Only add points for mouse strokes
            if self.mouse_stroke.is_some() && primary_down {
                // Request repaint so the live preview updates every frame while dragging
                ui.ctx().request_repaint();
                // Collect ALL mouse positions from this frame's drag events
                let mut mouse_positions = Vec::new();
                for event in &input.events {
                    if let egui::Event::PointerMoved(pos) = event {
                        if viewport.contains(*pos) {
                            mouse_positions.push(*pos);
                        }
                    }
                }
                // Also include the current pointer position
                if let Some(pos) = response.interact_pointer_pos().or_else(|| input.pointer.hover_pos()) {
                    if viewport.contains(pos) {
                        mouse_positions.push(pos);
                    }
                }
                
                // Add points for all positions (with straight line constraint if active)
                if let Some(stroke) = &mut self.mouse_stroke {
                    // Check if Shift is currently held for straight line mode
                    let shift_held = input.modifiers.shift;
                    let in_straight_line = self.straight_line_mode && shift_held;
                    
                    if in_straight_line {
                        // Straight line mode: replace all points with start + current end
                        if let Some(start) = self.straight_line_start {
                            if let Some(pos) = mouse_positions.last() {
                                let world = self.camera.screen_to_world(*pos, viewport);
                                let half_width = self.settings.brush_half_width(0.5, 0.0);
                                stroke.points.clear();
                                stroke.points.push(InkPoint { pos: start, half_width });
                                stroke.points.push(InkPoint { pos: world, half_width });
                            }
                        }
                    } else {
                        // Normal freehand stroke - also handle Shift release
                        if self.straight_line_mode && !shift_held {
                            // Shift was released: exit straight line mode, keep existing points as freehand
                            self.straight_line_mode = false;
                            self.straight_line_start = None;
                        }
                        for pos in mouse_positions {
                            let world = self.camera.screen_to_world(pos, viewport);
                            let half_width = self.settings.brush_half_width(0.5, 0.0);
                            // Skip if too close to last point (0.7 screen points threshold)
                            if let Some(last) = stroke.points.last() {
                                let last_screen = self.camera.world_to_screen(last.pos, viewport);
                                if last_screen.distance(pos) >= 0.7 {
                                    stroke.points.push(InkPoint { pos: world, half_width });
                                }
                            } else {
                                stroke.points.push(InkPoint { pos: world, half_width });
                            }
                        }
                    }
                }
            }
            
            // If Space is pressed mid-stroke, end the stroke and let panning take over.
            if self.mouse_stroke.is_some() && space_held {
                if let Some(stroke) = self.mouse_stroke.take() {
                    let point_count = stroke.points.len();
                    if point_count > 1 || (point_count == 1 && !self.straight_line_mode) {
                        if self.straight_line_mode && stroke.points.len() >= 2 {
                            // Straight line mode: keep only first and last point for clean straight line
                            let start = stroke.points[0];
                            let end = stroke.points[stroke.points.len() - 1];
                            let straight_stroke = Stroke {
                                points: vec![start, end],
                                color: stroke.color,
                                id: Uuid::new_v4(),
                            };
                            self.history.record(self.doc.clone());
                            self.doc.items.push(Arc::new(Item::Stroke(straight_stroke)));
                        } else {
                            self.history.record(self.doc.clone());
                            self.doc.items.push(Arc::new(Item::Stroke(stroke)));
                        }
                    }
                }
                self.straight_line_mode = false;
                self.straight_line_start = None;
            }
            
            // Only end stroke for mouse-sourced strokes on release
            if primary_released && self.mouse_stroke.is_some() {
                // Mouse released: end stroke
                if let Some(stroke) = self.mouse_stroke.take() {
                    let point_count = stroke.points.len();
                    if point_count == 0 {
                        // Nothing drawn
                    } else if point_count == 1 {
                        // Single point = dot (rounded ends handled by drawing)
                        self.history.record(self.doc.clone());
                        self.doc.items.push(Arc::new(Item::Stroke(stroke)));
                    } else if self.straight_line_mode {
                        // Straight line mode: keep only first and last point for clean straight line
                        if stroke.points.len() >= 2 {
                            let start = stroke.points[0];
                            let end = stroke.points[stroke.points.len() - 1];
                            let straight_stroke = Stroke {
                                points: vec![start, end],
                                color: stroke.color,
                                id: Uuid::new_v4(),
                            };
                            self.history.record(self.doc.clone());
                            self.doc.items.push(Arc::new(Item::Stroke(straight_stroke)));
                        } else {
                            self.history.record(self.doc.clone());
                            self.doc.items.push(Arc::new(Item::Stroke(stroke)));
                        }
                    } else {
                        self.history.record(self.doc.clone());
                        self.doc.items.push(Arc::new(Item::Stroke(stroke)));
                    }
                }
                ui.ctx().request_repaint();
                // Reset straight line mode
                self.straight_line_mode = false;
                self.straight_line_start = None;
            }
            
            // Safety: end stroke if window loses focus or mouse leaves (mouse strokes only)
            let pointer_pos = response.interact_pointer_pos().or_else(|| input.pointer.hover_pos());
            let pointer_over_canvas = pointer_pos.map(|pos| viewport.contains(pos)).unwrap_or(false);
            if self.mouse_stroke.is_some() && !primary_down && !pointer_over_canvas {
                // Force-end if mouse left canvas area without proper release
                if let Some(stroke) = self.mouse_stroke.take() {
                    if !stroke.points.is_empty() {
                        if self.straight_line_mode && stroke.points.len() >= 2 {
                            // Straight line mode: keep only first and last point
                            let start = stroke.points[0];
                            let end = stroke.points[stroke.points.len() - 1];
                            let straight_stroke = Stroke {
                                points: vec![start, end],
                                color: stroke.color,
                                id: Uuid::new_v4(),
                            };
                            self.history.record(self.doc.clone());
                            self.doc.items.push(Arc::new(Item::Stroke(straight_stroke)));
                        } else {
                            self.history.record(self.doc.clone());
                            self.doc.items.push(Arc::new(Item::Stroke(stroke)));
                        }
                    }
                }
                ui.ctx().request_repaint();
                // Reset straight line mode
                self.straight_line_mode = false;
                self.straight_line_start = None;
            }

            }
        // -------------------------------------------------------------
        // EGUI DRAG HANDLING — for non-pen tools only (mouse fallback).
        // -------------------------------------------------------------

        // Decide what this drag means, then keep doing that until release.
        if response.drag_started() {
            if self.tool == Tool::Pen && input.modifiers.alt && input.modifiers.command {
                // Photoshop-style: Option+Cmd+drag left/right changes the size
                // instead of drawing a stroke.
                self.drag_mode = DragMode::BrushSize;
            } else if space_held {
                self.drag_mode = DragMode::Pan;
            } else if z_held {
                self.drag_mode = DragMode::Zoom;
            } else {
                match self.tool {
                    Tool::Pen => {
                        // Pen strokes are handled above via pressure.
                        // This block only runs if pressure didn't start a stroke.
                        self.drag_mode = DragMode::Idle;
                    }
                    Tool::Eyedropper => {
                        // The pick happens on the press above; dragging does nothing.
                        self.drag_mode = DragMode::Idle;
                    }
                    Tool::Select => {
                        if let Some(pos) = response.interact_pointer_pos() {
                            let world = self.camera.screen_to_world(pos, viewport);
                            // Mouse fallback: use egui's drag state, but decide once
                            self.decide_select_drag(ui.ctx(), world, viewport, input.modifiers.shift);
                        }
                    }
                    Tool::Text => {
                        if let Some(pos) = response.interact_pointer_pos() {
                            self.text_tool_click(ui.ctx(), pos, viewport);
                        }
                    }
                    Tool::Eraser => {
                        self.drag_mode = DragMode::Erase;
                        self.erase_recorded = false;
                        self.erase_last = None;
                        self.selected.clear();
                        if let Some(pos) = response.interact_pointer_pos() {
                            self.erase_to(ui.ctx(), pos, viewport);
                        }
                    }
                    Tool::Zoom => {
                        self.drag_mode = DragMode::Zoom;
                        if let Some(pos) = response.interact_pointer_pos() {
                            self.zoom_start = Some(pos);
                        }
                    }
                    Tool::Shape(kind) => {
                        self.drag_mode = DragMode::Shape;
                        if let Some(pos) = response.interact_pointer_pos() {
                            let world = self.camera.screen_to_world(pos, viewport);
                            self.shape_start = Some(world);
                            self.shape_preview = Some(Shape {
                                kind,
                                body: Body::Points(vec![world, world]),
                                color: self.settings.primary_color,
                                line_width: self.settings.shape_line_width(),
                                id: Uuid::new_v4(),
                            });
                        }
                    }
                }
            }
        }

        if response.dragged() {
            // Pen drag is handled above via pressure samples.
            if self.tool != Tool::Pen || self.current.is_none() {
                match self.drag_mode {
                    DragMode::Pan => self.camera.pan(response.drag_delta()),
                    DragMode::Zoom => {
                        let delta = response.drag_delta();
                        // Photoshop scrubby zoom: primarily horizontal (right = in, left = out)
                        // Vertical is inverted (up = in, down = out) with reduced weight
                        // Screen coords: right=+X, down=+Y → zoom_delta = X - 0.3*Y
                        let zoom_delta = (delta.x - delta.y * 0.3) * 0.005;
                        let factor = zoom_delta.exp();
                        let anchor = self.zoom_start.unwrap_or(viewport.center());
                        self.camera.zoom_at(anchor, factor, viewport);
                    }
                    DragMode::Transform => {
                        if let Some(pos) = response.interact_pointer_pos() {
                            let world = self.camera.screen_to_world(pos, viewport);
                            if self.selected.len() > 1 && self.group_transform.is_some() {
                                self.drag_group_transform(ui.ctx(), world);
                            } else {
                                self.drag_transform(ui.ctx(), world);
                            }
                        }
                    }
                    DragMode::Erase => {
                        if let Some(pos) = response.interact_pointer_pos() {
                            self.erase_to(ui.ctx(), pos, viewport);
                        }
                    }
                    DragMode::Shape => {
                        if let (Some(start), Some(pos), Tool::Shape(kind)) =
                            (self.shape_start, response.interact_pointer_pos(), self.tool)
                        {
                            let world = self.camera.screen_to_world(pos, viewport);
                            self.shape_preview = Some(Shape::from_drag(kind, start, world, self.settings.primary_color, self.settings.shape_line_width()));
                        }
                    }
                    DragMode::BrushSize => {
                        let dx = response.drag_delta().x;
                        if dx.abs() > 0.0 {
                            self.scale_brush_size((dx * 0.01).exp());
                        }
                    }
                    DragMode::Lasso => {
                        if let Some(pos) = response.interact_pointer_pos() {
                            let world = self.camera.screen_to_world(pos, viewport);
                            // Skip points too close to the last one (2 pixels in screen space)
                            if let Some(last) = self.lasso_points.last() {
                                let screen_last = self.camera.world_to_screen(*last, viewport);
                                if screen_last.distance(pos) < 2.0 {
                                    // Too close, skip
                                } else {
                                    self.lasso_points.push(world);
                                }
                            } else {
                                self.lasso_points.push(world);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        if response.drag_stopped() {
            match self.drag_mode {
                DragMode::Draw => {
                    // Pen strokes already finished above.
                    if self.tool != Tool::Pen {
                        self.finish_stroke(ui.ctx());
                    }
                }
                DragMode::Transform => {
                    self.transform = None;
                    self.group_transform = None;
                }
                DragMode::Erase => self.erase_last = None,
                DragMode::Zoom => self.zoom_start = None,
                DragMode::Shape => self.finish_shape(),
                DragMode::BrushSize => {
                    self.settings_dirty = true;
                }
                DragMode::Lasso => {
                    self.finish_lasso(ui.ctx());
                }
                _ => {}
            }
            self.drag_mode = DragMode::Idle;
        }

        // Click to select/deselect with the Select tool (a pure click, not a drag).
        // Also closes an open context menu.
        // Shift+click toggles item in selection.
        if self.tool == Tool::Select && response.clicked() {
            if self.context_menu.is_some() {
                self.context_menu = None;
            } else if let Some(pos) = response.interact_pointer_pos() {
                let world = self.camera.screen_to_world(pos, viewport);
                let input = ui.input(|i| i.clone());
                if let Some(id) = self.pick(ui.ctx(), world) {
                    if input.modifiers.shift {
                        // Shift+click: toggle
                        if self.selected.contains(&id) {
                            self.selected.remove(&id);
                        } else {
                            self.selected.insert(id);
                        }
                    } else {
                        // Normal click: select only this item
                        self.selected.clear();
                        self.selected.insert(id);
                    }
                } else if !input.modifiers.shift {
                    // Click empty space without Shift: clear selection
                    self.selected.clear();
                }
            }
        }

        // Click to erase with the Eraser tool (a pure click, not a drag).
        if self.tool == Tool::Eraser && response.clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                self.erase_recorded = false;
                self.erase_last = None;
                self.erase_to(ui.ctx(), pos, viewport);
                self.erase_last = None;
            }
        }

        // Click to edit text with the Text tool (a pure click, not a drag).
        if self.tool == Tool::Text && response.clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                self.text_tool_click(ui.ctx(), pos, viewport);
            }
        }


        // Double-clicking text with the Select tool opens it for typing.
        let double_click = ui.input(|i| i.pointer.button_double_clicked(PointerButton::Primary));
        if self.tool == Tool::Select && double_click && response.hovered() {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                let world = self.camera.screen_to_world(pos, viewport);
                if let Some(id) = self.pick(ui.ctx(), world) {
                    if let Some(item) = self.doc.items.iter().find(|item| item.id() == id) {
                        if matches!(&**item, Item::Text(_)) {
                            self.start_text_edit(id);
                        }
                    }
                }
            }
        }

        // Cursor feedback.
        let brush_resizing = self.drag_mode == DragMode::BrushSize
            || (self.tool == Tool::Pen && input.modifiers.alt && input.modifiers.command);
        
        // If a transform drag is active, its cursor takes priority and persists
        // for the entire drag, even when pointer moves off the handle.
        let cursor = if let Some(drag) = &self.transform {
            match drag.kind {
                TransformKind::Move => CursorIcon::Move,
                TransformKind::Resize(handle) => handle.cursor(),
                TransformKind::Rotate => CursorIcon::Grabbing,
            }
        } else if let Some(group_drag) = &self.group_transform {
            match group_drag.kind {
                TransformKind::Move => CursorIcon::Move,
                TransformKind::Resize(handle) => handle.cursor(),
                TransformKind::Rotate => CursorIcon::Grabbing,
            }
        } else if brush_resizing {
            CursorIcon::ResizeHorizontal
        } else if space_held {
            if response.dragged() {
                CursorIcon::Grabbing
            } else {
                CursorIcon::Grab
            }
        } else if z_held {
            CursorIcon::ZoomIn
        } else if self.tool == Tool::Select && (response.hovered() || response.dragged()) {
            ui.input(|i| i.pointer.hover_pos())
                .map(|pos| self.hover_cursor(ui.ctx(), pos, viewport))
                .unwrap_or_default()
        } else if self.tool == Tool::Text && response.hovered() {
            CursorIcon::Text
        } else if self.tool == Tool::Eraser && (response.hovered() || response.dragged()) {
            CursorIcon::Crosshair
        } else if self.tool == Tool::Zoom && (response.hovered() || response.dragged()) {
            CursorIcon::ZoomIn
        } else if matches!(self.tool, Tool::Shape(_)) && response.hovered() {
            CursorIcon::Crosshair
        } else if self.tool == Tool::Pen && (response.hovered() || response.dragged()) {
            // Pen tool: show brush size circle cursor over canvas
            CursorIcon::Crosshair
        } else {
            CursorIcon::Default
        };
        if cursor != CursorIcon::Default {
            ui.ctx().set_cursor_icon(cursor);
        }
    }

    /// Compute the group bounds of all selected items.
    fn compute_group_bounds(&self, ctx: &egui::Context) -> Rect {
        let mut bounds = Rect::NOTHING;
        for id in &self.selected {
            if let Some(item) = self.doc.items.iter().find(|item| item.id() == *id) {
                let item_bounds = match item.as_ref() {
                    Item::Image(img) => img.aabb(),
                    _ => item.bounds(ctx),
                };
                bounds = bounds.union(item_bounds);
            }
        }
        bounds
    }

    /// Decide what a Select tool press means, based on what's under the pointer.
    /// Called when pen touches down or mouse drag starts.
    fn decide_select_drag(&mut self, ctx: &egui::Context, world: Pos2, viewport: Rect, shift_held: bool) {
        let screen_pos = self.camera.world_to_screen(world, viewport);
        
        // If multiple items selected, check the group box first
        if self.selected.len() > 1 {
            let bounds = self.compute_group_bounds(ctx);
            if bounds != Rect::NOTHING {
                let box_on_screen = Self::to_screen(bounds, &self.camera, viewport);
                let handle_hit = select::hit(box_on_screen, screen_pos);
                let kind = if select::hit_rotate(box_on_screen, screen_pos) {
                    Some(TransformKind::Rotate)
                } else if let Some(handle) = handle_hit {
                    Some(TransformKind::Resize(handle))
                } else if box_on_screen.expand(PICK_SLOP).contains(screen_pos) {
                    Some(TransformKind::Move)
                } else {
                    None
                };
                if let Some(kind) = kind {
                    self.select_drag_kind = Some(kind);
                    self.drag_mode = DragMode::Transform;
                    self.begin_group_transform(ctx, kind, world);
                    return;
                }
            }
        }

        // 1. Check handles of single selected item (if only one selected)
        if self.selected.len() == 1 {
            if let Some(id) = self.selected.iter().next() {
                if let Some(item) = self.doc.items.iter().find(|item| item.id() == *id) {
                    let bounds = match item.as_ref() {
                        Item::Image(img) => img.aabb(),
                        _ => item.bounds(ctx),
                    };
                    let box_on_screen = Self::to_screen(bounds, &self.camera, viewport);
                    let handle_hit = select::hit(box_on_screen, screen_pos);
                    let kind = if item.can_rotate() && select::hit_rotate(box_on_screen, screen_pos) {
                        Some(TransformKind::Rotate)
                    } else if let Some(handle) = handle_hit {
                        Some(TransformKind::Resize(handle))
                    } else if box_on_screen.expand(PICK_SLOP).contains(screen_pos) {
                        Some(TransformKind::Move)
                    } else {
                        None
                    };
                    if let Some(kind) = kind {
                        self.select_drag_kind = Some(kind);
                        self.drag_mode = DragMode::Transform;
                        self.begin_transform(ctx, *id, kind, world);
                        return;
                    }
                }
            }
        }

        // 2. An item under the pointer: pick it
        if let Some(id) = self.pick(ctx, world) {
            if shift_held {
                // Shift+press: toggle selection
                if self.selected.contains(&id) {
                    self.selected.remove(&id);
                    // If we removed it and nothing else selected, no drag
                    if self.selected.is_empty() {
                        self.drag_mode = DragMode::Idle;
                        return;
                    }
                } else {
                    self.selected.insert(id);
                }
            } else {
                // Normal press: replace selection with this item
                self.selected.clear();
                self.selected.insert(id);
            }
            
            // Start moving the (new) selection
            if self.selected.len() == 1 {
                self.select_drag_kind = Some(TransformKind::Move);
                self.drag_mode = DragMode::Transform;
                self.begin_transform(ctx, id, TransformKind::Move, world);
            } else {
                // Multiple items selected (via Shift+click): move group
                self.select_drag_kind = Some(TransformKind::Move);
                self.drag_mode = DragMode::Transform;
                self.begin_group_transform(ctx, TransformKind::Move, world);
            }
            return;
        }

        // 3. Empty space: start lasso
        self.select_drag_kind = None;
        self.drag_mode = DragMode::Lasso;
        self.lasso_points.clear();
        self.lasso_using_pen = self.select_using_pen;
        self.lasso_last_sample = Some(std::time::Instant::now());
        self.lasso_points.push(world);
    }

    /// Continue an ongoing Select tool drag.
    fn continue_select_drag(&mut self, ctx: &egui::Context, world: Pos2, viewport: Rect) {
        let screen_pos = self.camera.world_to_screen(world, viewport);
        
        match self.drag_mode {
            DragMode::Transform => {
                if self.selected.len() > 1 && self.group_transform.is_some() {
                    self.drag_group_transform(ctx, world);
                } else if self.transform.is_some() {
                    self.drag_transform(ctx, world);
                }
            }
            DragMode::Lasso => {
                // Skip points too close to the last one (2 pixels in screen space)
                if let Some(last) = self.lasso_points.last() {
                    let screen_last = self.camera.world_to_screen(*last, viewport);
                    if screen_last.distance(screen_pos) >= 2.0 {
                        self.lasso_points.push(world);
                    }
                } else {
                    self.lasso_points.push(world);
                }
            }
            _ => {}
        }
    }

    /// End the Select tool drag.
    fn end_select_drag(&mut self, ctx: &egui::Context) {
        match self.drag_mode {
            DragMode::Transform => {
                self.transform = None;
                self.group_transform = None;
            }
            DragMode::Lasso => {
                // Check if it was a tap (very small movement)
                let is_tap = self.lasso_points.len() < 3;
                
                if is_tap {
                    // Tap on empty space without Shift: clear selection
                    // Tap with Shift: do nothing (just add to selection, but there's nothing)
                    if !self.select_using_pen || !self.lasso_using_pen {
                        // For mouse, we already know it's a click
                    }
                    if self.lasso_using_pen {
                        // For pen, we need to check if Shift was held when starting
                        // For simplicity: if lasso has < 3 points, treat as tap
                    }
                    // The click handler below will handle tap on empty space
                } else {
                    self.finish_lasso(ctx);
                }
            }
            _ => {}
        }
        self.drag_mode = DragMode::Idle;
        self.select_using_pen = false;
        self.select_drag_kind = None;
        self.select_start_pointer = None;
    }

    fn begin_transform(
        &mut self,
        ctx: &egui::Context,
        id: uuid::Uuid,
        kind: TransformKind,
        start_pointer: Pos2,
    ) {
        let Some(item) = self.doc.items.iter().find(|item| item.id() == id) else {
            return;
        };
        let start_rect = match item.as_ref() {
            Item::Image(img) => {
                // Use rotated bounds for images so handles are in the right place
                let corners = img.rotated_bounds();
                Rect::from_points(&corners)
            }
            _ => item.bounds(ctx),
        };
        let start = match &**item {
            Item::Stroke(stroke) => StartShape::Stroke(stroke.points.clone()),
            Item::Text(text) => StartShape::Text {
                pos: text.pos,
                width: text.width,
                font_size: text.font_size,
                text: text.text.clone(),
            },
            Item::Shape(shape) => StartShape::Shape(shape.clone()),
            Item::Image(image) => StartShape::Image(image.clone()),
        };
        self.transform = Some(TransformDrag {
            id,
            kind,
            start_pointer,
            start_rect,
            shape: start,
            recorded: false,
        });
        self.drag_mode = DragMode::Transform;
    }

    /// Rebuild the selected item from its shape at the start of the drag.
    fn drag_transform(&mut self, ctx: &egui::Context, pointer: Pos2) {
        let Some(mut drag) = self.transform.take() else {
            return;
        };

        // Do not create an undo step for a click that never moved.
        let moved = pointer.distance(drag.start_pointer) * self.camera.zoom;
        if !drag.recorded && moved < 1.0 {
            self.transform = Some(drag);
            return;
        }

        let change = match (&drag.shape, drag.kind) {
            (StartShape::Stroke(points), TransformKind::Move) => {
                let delta = pointer - drag.start_pointer;
                Some(Change::Stroke(
                    points
                        .iter()
                        .map(|p| InkPoint {
                            pos: p.pos + delta,
                            half_width: p.half_width,
                        })
                        .collect(),
                ))
            }
            (StartShape::Stroke(points), TransformKind::Resize(handle)) => {
                let (anchor, sx, sy) = Self::resize_factors(drag.start_rect, handle, pointer);
                // The line gets thicker or thinner with the box.
                let width_scale = ((sx.abs() + sy.abs()) * 0.5).max(0.05);

                Some(Change::Stroke(
                    points
                        .iter()
                        .map(|p| InkPoint {
                            pos: Pos2::new(
                                anchor.x + (p.pos.x - anchor.x) * sx,
                                anchor.y + (p.pos.y - anchor.y) * sy,
                            ),
                            half_width: p.half_width * width_scale,
                        })
                        .collect(),
                ))
            }
            (StartShape::Stroke(points), TransformKind::Rotate) => {
                let center = drag.start_rect.center();
                let start_angle = (drag.start_pointer - center).angle();
                let now_angle = (pointer - center).angle();
                let (sin, cos) = (now_angle - start_angle).sin_cos();

                Some(Change::Stroke(
                    points
                        .iter()
                        .map(|p| {
                            let v = p.pos - center;
                            InkPoint {
                                pos: center
                                    + egui::vec2(v.x * cos - v.y * sin, v.x * sin + v.y * cos),
                                half_width: p.half_width,
                            }
                        })
                        .collect(),
                ))
            }
            // Text boxes have no rotate knob, so this cannot happen.
            (StartShape::Text { .. }, TransformKind::Rotate) => None,
            (
                StartShape::Text {
                    pos,
                    width,
                    font_size,
                    ..
                },
                TransformKind::Move,
            ) => Some(Change::Text {
                pos: *pos + (pointer - drag.start_pointer),
                width: *width,
                font_size: *font_size,
            }),
            (
                StartShape::Text {
                    pos,
                    width,
                    font_size,
                    text,
                },
                TransformKind::Resize(handle),
            ) => {
                let (anchor, sx, sy) = Self::resize_factors(drag.start_rect, handle, pointer);

                // Use uniform scale for text (average of sx, sy) for more intuitive feel.
                // Only use independent sx/sy for non-corner handles.
                let (scale_x, scale_y) = handle.scales();
                let uniform_scale = if scale_x && scale_y {
                    // Corner handle: use geometric mean for uniform scaling
                    (sx.abs() * sy.abs()).sqrt() * (if sx * sy >= 0.0 { 1.0 } else { -1.0 })
                } else if scale_x {
                    sx
                } else {
                    sy
                };
                
                let new_width = (*width * sx).clamp(40.0, 4000.0);
                let new_font = (*font_size * uniform_scale).clamp(6.0, 300.0);

                // Height follows from the new wrapping, so ask for it.
                let probe = TextBox {
                    pos: Pos2::ZERO,
                    width: new_width,
                    text: text.clone(),
                    font_size: new_font,
                    font_family: TextFontFamily::Sans,
                    color: eframe::egui::Color32::PLACEHOLDER,
                    id: Uuid::new_v4(),
                };
                let new_height = probe.height(ctx);

                Some(Change::Text {
                    pos: Pos2::new(
                        if handle.is_left() {
                            anchor.x - new_width
                        } else {
                            pos.x
                        },
                        if handle.is_top() {
                            anchor.y - new_height
                        } else {
                            pos.y
                        },
                    ),
                    width: new_width,
                    font_size: new_font,
                })
            }
            // Shapes are just geometry, so we copy the shape as it was when
            // the drag started and move/stretch/turn every point.
            (StartShape::Shape(shape), TransformKind::Move) => {
                let mut moved = shape.clone();
                moved.translate(pointer - drag.start_pointer);
                Some(Change::Shape(moved))
            }
            (StartShape::Shape(shape), TransformKind::Resize(handle)) => {
                // Compute the shape's local unrotated rect in world space
                let local_rect = match &shape.body {
                    crate::shape::Body::Points(points) if points.len() >= 4 => {
                        // Rectangle: width = distance between first two points, height = distance between first and last
                        let width = (points[1] - points[0]).length();
                        let height = (points[3] - points[0]).length();
                        Rect::from_center_size(shape.center(), Vec2::new(width, height))
                    }
                    crate::shape::Body::Ellipse { center, u, v } => {
                        // Ellipse: u and v are axis vectors
                        let width = u.length() * 2.0;
                        let height = v.length() * 2.0;
                        Rect::from_center_size(*center, Vec2::new(width, height))
                    }
                    _ => {
                        // Fallback: use the rotated AABB
                        drag.start_rect
                    }
                };
                // Compute scaling factors in the shape's local frame
                let (anchor, sx, sy) = Self::resize_factors_shape(
                    drag.start_rect, 
                    handle, 
                    pointer, 
                    shape.rotation(), 
                    shape.center(),
                    local_rect
                );
                let mut resized = shape.clone();
                // Scale in local (rotated) frame to preserve rotation
                resized.scale_local(anchor, sx, sy);
                // Do NOT call normalize() here - it would destroy the rotation by
                // reordering points to be axis-aligned in world space.
                Some(Change::Shape(resized))
            }
            (StartShape::Shape(shape), TransformKind::Rotate) => {
                // Use the shape's actual center (from raw bounds), not the padded bounds center
                let center = shape.center();
                let start_angle = (drag.start_pointer - center).angle();
                let now_angle = (pointer - center).angle();
                let mut rotated = shape.clone();
                rotated.rotate(center, now_angle - start_angle);
                Some(Change::Shape(rotated))
            }
            // Images are transformed just like shapes (they have translate, scale, rotate methods).
            (StartShape::Image(image), TransformKind::Move) => {
                let mut moved = image.clone();
                moved.translate(pointer - drag.start_pointer);
                Some(Change::Image(moved))
            }
            (StartShape::Image(image), TransformKind::Resize(handle)) => {
                let mods = ctx.input(|i| i.modifiers);
                // Use rotated bounds for handle hit-testing, but compute factors in local space
                let rotated_bounds = image.rotated_bounds();
                let start_rect = Rect::from_points(&rotated_bounds);
                // The local rect is the unrotated image centered at visual_center
                let local_rect = Rect::from_center_size(image.visual_center(), Vec2::new(image.width, image.height));
                let (anchor, sx, sy) =
                    Self::resize_factors_image(start_rect, handle, pointer, mods, image.rotation, image.visual_center(), local_rect);
                let mut resized = image.clone();
                // Scale in local (rotated) frame to preserve rotation
                resized.scale_local(anchor, sx, sy);
                Some(Change::Image(resized))
            }
            (StartShape::Image(image), TransformKind::Rotate) => {
                let center = image.visual_center();
                let start_angle = (drag.start_pointer - center).angle();
                let now_angle = (pointer - center).angle();
                let mut rotated = image.clone();
                rotated.rotate(center, now_angle - start_angle);
                Some(Change::Image(rotated))
            }
        };

        let Some(change) = change else {
            self.transform = Some(drag);
            return;
        };

        if !drag.recorded {
            // Remember the old shape first. `Arc::make_mut` below then clones
            // the item instead of changing the copy history is holding.
            self.history.record(self.doc.clone());
            drag.recorded = true;
        }

        if let Some(item) = self.doc.items.iter_mut().find(|item| item.id() == drag.id) {
            match change {
                Change::Stroke(points) => {
                    if let Item::Stroke(stroke) = Arc::make_mut(item) {
                        stroke.points = points;
                    }
                }
                Change::Text {
                    pos,
                    width,
                    font_size,
                } => {
                    if let Item::Text(text) = Arc::make_mut(item) {
                        text.pos = pos;
                        text.width = width;
                        text.font_size = font_size;
                    }
                }
                Change::Shape(shape) => {
                    if let Item::Shape(existing) = Arc::make_mut(item) {
                        *existing = shape;
                    }
                }
                Change::Image(image) => {
                    if let Item::Image(existing) = Arc::make_mut(item) {
                        *existing = image;
                    }
                }
            }
        }
        self.transform = Some(drag);
    }

    /// Start a group transform drag (move, resize, rotate multiple items).
    fn begin_group_transform(
        &mut self,
        ctx: &egui::Context,
        kind: TransformKind,
        start_pointer: Pos2,
    ) {
        if self.selected.is_empty() {
            return;
        }
        let ids: Vec<uuid::Uuid> = self.selected.iter().copied().collect();
        let mut item_snapshots = Vec::new();
        let mut bounds = Rect::NOTHING;

        for id in &ids {
            if let Some(item) = self.doc.items.iter().find(|item| item.id() == *id) {
                let item_bounds = match item.as_ref() {
                    Item::Image(img) => img.aabb(),
                    _ => item.bounds(ctx),
                };
                bounds = bounds.union(item_bounds);
                let start = match &**item {
                    Item::Stroke(stroke) => StartShape::Stroke(stroke.points.clone()),
                    Item::Text(text) => StartShape::Text {
                        pos: text.pos,
                        width: text.width,
                        font_size: text.font_size,
                        text: text.text.clone(),
                    },
                    Item::Shape(shape) => StartShape::Shape(shape.clone()),
                    Item::Image(image) => StartShape::Image(image.clone()),
                };
                item_snapshots.push((*id, start));
            }
        }

        if item_snapshots.is_empty() {
            return;
        }

        self.group_transform = Some(GroupTransformDrag {
            ids,
            kind,
            start_pointer,
            start_rect: bounds,
            item_snapshots,
            recorded: false,
        });
        self.drag_mode = DragMode::Transform;
    }

    /// Rebuild all selected items from their shapes at the start of the group drag.
    fn drag_group_transform(&mut self, ctx: &egui::Context, pointer: Pos2) {
        let Some(mut drag) = self.group_transform.take() else {
            return;
        };

        // Do not create an undo step for a click that never moved.
        let moved = pointer.distance(drag.start_pointer) * self.camera.zoom;
        if !drag.recorded && moved < 1.0 {
            self.group_transform = Some(drag);
            return;
        }

        // Compute the transform for each item
        let center = drag.start_rect.center();
        for (id, start_shape) in &drag.item_snapshots {
            let change = match (start_shape, drag.kind) {
                (StartShape::Stroke(points), TransformKind::Move) => {
                    let delta = pointer - drag.start_pointer;
                    Some(Change::Stroke(
                        points
                            .iter()
                            .map(|p| InkPoint {
                                pos: p.pos + delta,
                                half_width: p.half_width,
                            })
                            .collect(),
                    ))
                }
                (StartShape::Stroke(points), TransformKind::Resize(handle)) => {
                    let (anchor, sx, sy) = Self::resize_factors(drag.start_rect, handle, pointer);
                    let width_scale = ((sx.abs() + sy.abs()) * 0.5).max(0.05);
                    Some(Change::Stroke(
                        points
                            .iter()
                            .map(|p| InkPoint {
                                pos: Pos2::new(
                                    anchor.x + (p.pos.x - anchor.x) * sx,
                                    anchor.y + (p.pos.y - anchor.y) * sy,
                                ),
                                half_width: p.half_width * width_scale,
                            })
                            .collect(),
                    ))
                }
                (StartShape::Stroke(points), TransformKind::Rotate) => {
                    let start_angle = (drag.start_pointer - center).angle();
                    let now_angle = (pointer - center).angle();
                    let (sin, cos) = (now_angle - start_angle).sin_cos();
                    Some(Change::Stroke(
                        points
                            .iter()
                            .map(|p| {
                                let v = p.pos - center;
                                InkPoint {
                                    pos: center
                                        + egui::vec2(v.x * cos - v.y * sin, v.x * sin + v.y * cos),
                                    half_width: p.half_width,
                                }
                            })
                            .collect(),
                    ))
                }
                (StartShape::Text { pos, width, font_size, .. }, TransformKind::Move) => {
                    Some(Change::Text {
                        pos: *pos + (pointer - drag.start_pointer),
                        width: *width,
                        font_size: *font_size,
                    })
                }
                (StartShape::Text { pos, width, font_size, text }, TransformKind::Resize(handle)) => {
                    let (anchor, sx, sy) = Self::resize_factors(drag.start_rect, handle, pointer);
                    let (scale_x, scale_y) = handle.scales();
                    let uniform_scale = if scale_x && scale_y {
                        (sx.abs() * sy.abs()).sqrt() * (if sx * sy >= 0.0 { 1.0 } else { -1.0 })
                    } else if scale_x {
                        sx
                    } else {
                        sy
                    };
                    let new_width = (*width * sx).clamp(40.0, 4000.0);
                    let new_font = (*font_size * uniform_scale).clamp(6.0, 300.0);
                    let probe = TextBox {
                        pos: Pos2::ZERO,
                        width: new_width,
                        text: text.clone(),
                        font_size: new_font,
                        font_family: TextFontFamily::Sans,
                        color: eframe::egui::Color32::PLACEHOLDER,
                        id: Uuid::new_v4(),
                    };
                    let new_height = probe.height(ctx);
                    Some(Change::Text {
                        pos: Pos2::new(
                            if handle.is_left() {
                                anchor.x - new_width
                            } else {
                                pos.x
                            },
                            if handle.is_top() {
                                anchor.y - new_height
                            } else {
                                pos.y
                            },
                        ),
                        width: new_width,
                        font_size: new_font,
                    })
                }
                (StartShape::Text { .. }, TransformKind::Rotate) => None,
                (StartShape::Shape(shape), TransformKind::Move) => {
                    let mut moved = shape.clone();
                    moved.translate(pointer - drag.start_pointer);
                    Some(Change::Shape(moved))
                }
                (StartShape::Shape(shape), TransformKind::Resize(handle)) => {
                    // Compute the shape's local unrotated rect in world space
                    let local_rect = match &shape.body {
                        crate::shape::Body::Points(points) if points.len() >= 4 => {
                            // Rectangle: width = distance between first two points, height = distance between first and last
                            let width = (points[1] - points[0]).length();
                            let height = (points[3] - points[0]).length();
                            Rect::from_center_size(shape.center(), Vec2::new(width, height))
                        }
                        crate::shape::Body::Ellipse { center, u, v } => {
                            // Ellipse: u and v are axis vectors
                            let width = u.length() * 2.0;
                            let height = v.length() * 2.0;
                            Rect::from_center_size(*center, Vec2::new(width, height))
                        }
                        _ => {
                            // Fallback: use the rotated AABB
                            drag.start_rect
                        }
                    };
                    // Compute scaling factors in the shape's local frame
                    let (anchor, sx, sy) = Self::resize_factors_shape(
                        drag.start_rect,
                        handle,
                        pointer,
                        shape.rotation(),
                        shape.center(),
                        local_rect
                    );
                    let mut resized = shape.clone();
                    // Scale in local (rotated) frame to preserve rotation
                    resized.scale_local(anchor, sx, sy);
                    // Do NOT call normalize() here - it would destroy the rotation by
                    // reordering points to be axis-aligned in world space.
                    Some(Change::Shape(resized))
                }
                (StartShape::Shape(shape), TransformKind::Rotate) => {
                    let shape_center = shape.center();
                    let start_angle = (drag.start_pointer - shape_center).angle();
                    let now_angle = (pointer - shape_center).angle();
                    let mut rotated = shape.clone();
                    rotated.rotate(shape_center, now_angle - start_angle);
                    Some(Change::Shape(rotated))
                }
                (StartShape::Image(image), TransformKind::Move) => {
                    let mut moved = image.clone();
                    moved.translate(pointer - drag.start_pointer);
                    Some(Change::Image(moved))
                }
                (StartShape::Image(image), TransformKind::Resize(handle)) => {
                    let mods = ctx.input(|i| i.modifiers);
                    // Use rotated bounds for handle hit-testing, but compute factors in local space
                    let rotated_bounds = image.rotated_bounds();
                    let start_rect = Rect::from_points(&rotated_bounds);
                    // The local rect is the unrotated image centered at visual_center
                    let local_rect = Rect::from_center_size(image.visual_center(), Vec2::new(image.width, image.height));
                    let (anchor, sx, sy) =
                        Self::resize_factors_image(start_rect, handle, pointer, mods, image.rotation, image.visual_center(), local_rect);
                    let mut resized = image.clone();
                    // Scale in local (rotated) frame to preserve rotation
                    resized.scale_local(anchor, sx, sy);
                    Some(Change::Image(resized))
                }
                (StartShape::Image(image), TransformKind::Rotate) => {
                    let center = image.visual_center();
                    let start_angle = (drag.start_pointer - center).angle();
                    let now_angle = (pointer - center).angle();
                    let mut rotated = image.clone();
                    rotated.rotate(center, now_angle - start_angle);
                    Some(Change::Image(rotated))
                }
            };

            if let Some(change) = change {
                if !drag.recorded {
                    self.history.record(self.doc.clone());
                    drag.recorded = true;
                }

                if let Some(item) = self.doc.items.iter_mut().find(|item| item.id() == *id) {
                    match change {
                        Change::Stroke(points) => {
                            if let Item::Stroke(stroke) = Arc::make_mut(item) {
                                stroke.points = points;
                            }
                        }
                        Change::Text { pos, width, font_size } => {
                            if let Item::Text(text) = Arc::make_mut(item) {
                                text.pos = pos;
                                text.width = width;
                                text.font_size = font_size;
                            }
                        }
                        Change::Shape(shape) => {
                            if let Item::Shape(existing) = Arc::make_mut(item) {
                                *existing = shape;
                            }
                        }
                        Change::Image(image) => {
                            if let Item::Image(existing) = Arc::make_mut(item) {
                                *existing = image;
                            }
                        }
                    }
                }
            }
        }
        self.group_transform = Some(drag);
    }

    fn delete_selected(&mut self) {
        if self.selected.is_empty() {
            return;
        }
        // Record once for the whole group
        self.history.record(self.doc.clone());
        // Remove all selected items
        let ids: Vec<uuid::Uuid> = self.selected.iter().copied().collect();
        for id in ids {
            if let Some(pos) = self.doc.items.iter().position(|item| item.id() == id) {
                self.doc.items.remove(pos);
            }
        }
        self.selected.clear();
        self.transform = None;
        self.group_transform = None;
        self.drag_mode = DragMode::Idle;
    }

    /// Remove every item the eraser touches on its way to `screen_pos`.
    fn erase_to(&mut self, _ctx: &egui::Context, screen_pos: Pos2, viewport: Rect) {
        let world = self.camera.screen_to_world(screen_pos, viewport);
        let from = self.erase_last.unwrap_or(world);
        self.erase_last = Some(world);

        let radius = (self.settings.eraser_size * 0.5) / self.camera.zoom;

        // Walk along the path so a fast sweep cannot jump over a thin line.
        let steps = ((from.distance(world) / (radius * 0.5)).ceil() as usize).max(1);
        let samples: Vec<Pos2> = (0..=steps)
            .map(|i| from + (world - from) * (i as f32 / steps as f32))
            .collect();

        // Eraser only erases pen strokes (ink), not shapes, text, or images.
        let touches = |item: &Item| match item {
            Item::Stroke(stroke) => samples.iter().any(|p| stroke.hit(*p, radius)),
            _ => false,
        };
        let any = self.doc.items.iter().any(|item| touches(item.as_ref()));
        if !any {
            return;
        }

        if !self.erase_recorded {
            self.history.record(self.doc.clone());
            self.erase_recorded = true;
        }
        // Collect IDs of items that will be erased, to update selection.
        let erased_ids: std::collections::HashSet<uuid::Uuid> = self.doc.items.iter()
            .filter(|item| touches(item.as_ref()))
            .map(|item| item.id())
            .collect();
        self.doc.items.retain(|item| !touches(item.as_ref()));
        // Remove only the selected IDs that were erased.
        self.selected.retain(|id| !erased_ids.contains(id));
    }

    /// The topmost item within reach of `world`.
    fn pick(&self, ctx: &egui::Context, world: Pos2) -> Option<uuid::Uuid> {
        let tolerance = PICK_SLOP / self.camera.zoom;
        (0..self.doc.items.len())
            .rev()
            .find(|&index| self.doc.items[index].hit(ctx, world, tolerance))
            .map(|index| self.doc.items[index].id())
    }

    /// The colour the eyedropper would pick at `world`: the topmost item's
    /// colour, or the page background on empty space.
    fn color_at(&mut self, ctx: &egui::Context, world: Pos2) -> egui::Color32 {
        let tolerance = PICK_SLOP / self.camera.zoom;
        // Collect items that hit, to avoid borrow conflicts with image_color_at
        let hits: Vec<Arc<Item>> = self.doc.items.iter().rev()
            .filter(|item| item.hit(ctx, world, tolerance))
            .cloned()
            .collect();
        
        for item in hits {
            let item_ref: &Item = item.as_ref();
            match item_ref {
                Item::Stroke(stroke) => return stroke.color,
                Item::Shape(shape) => return shape.color,
                Item::Text(text) => return text.color,
                Item::Image(image) => {
                    if let Some(color) = self.image_color_at(image, world) {
                        return color;
                    }
                }
            }
        }
        self.paper.background
    }

    /// Get the colour of an image at a world position, if the point hits the image.
    /// Returns None if the point is outside the image or the pixel is transparent.
    fn image_color_at(&mut self, image: &Image, world: Pos2) -> Option<egui::Color32> {
        // Get pixel data first (releases mutable borrow immediately)
        let (img_width, img_height, pixels) = self.get_image_pixels(image)?;
        
        // Convert world position to image coordinates
        let center = image.bounds().center();
        let v = world - center;
        let (sin, cos) = (-image.rotation).sin_cos();
        let local = center + Vec2::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos);
        let bounds = image.bounds();
        let local_in_bounds = local - bounds.min;
        
        // Check if point is within image display bounds
        if local_in_bounds.x < 0.0 || local_in_bounds.y < 0.0 ||
           local_in_bounds.x >= image.width || local_in_bounds.y >= image.height {
            return None;
        }
        
        // Convert to pixel coordinates
        let px = (local_in_bounds.x / image.width * img_width as f32) as u32;
        let py = (local_in_bounds.y / image.height * img_height as f32) as u32;
        
        // Check bounds
        if px >= img_width || py >= img_height {
            return None;
        }
        
        // Get pixel data (clone the Arc to avoid borrow issues)
        let (_, _, pixels) = self.get_image_pixels(image)?;
        
        let idx = (py * img_width + px) as usize * 4;
        if idx + 3 >= pixels.len() {
            return None;
        }
        
        let r = pixels[idx];
        let g = pixels[idx + 1];
        let b = pixels[idx + 2];
        let a = pixels[idx + 3];
        
        // Skip almost transparent pixels (alpha < 10)
        if a < 10 {
            return None;
        }
        
        Some(egui::Color32::from_rgba_unmultiplied(r, g, b, a))
    }

    /// Get cached image pixels, loading from disk if needed.
    /// Returns (width, height, Arc<Vec<u8>>) where pixels are RGBA bytes.
    fn get_image_pixels(&mut self, image: &Image) -> Option<(u32, u32, Arc<Vec<u8>>)> {
        if let Some(cached) = self.image_pixels.get(&image.path) {
            return Some(cached.clone());
        }
        
        // Load from disk
        let image_path = crate::storage::notes_root().join(&image.path);
        let reader = match ImageReader::open(&image_path) {
            Ok(reader) => reader,
            Err(_) => return None,
        };
        
        let img = match reader.decode() {
            Ok(img) => img,
            Err(_) => return None,
        };
        
        let rgba = img.to_rgba8();
        let (width, height) = rgba.dimensions();
        let pixels = Arc::new(rgba.into_raw());
        
        let result = (width, height, pixels.clone());
        self.image_pixels.insert(image.path.clone(), result.clone());
        Some(result)
    }

    /// Set the primary (or secondary) colour from the eyedropper, and keep the
    /// colour picker in step exactly like clicking a swatch does.
    fn apply_eyedropper_color(&mut self, color: egui::Color32, secondary: bool) {
        if secondary {
            self.settings.secondary_color = color;
        } else {
            self.settings.primary_color = color;
        }
        self.settings.add_recent_color(color);
        let (h, s, v) = Self::rgb_to_hsv(
            color.r() as f32 / 255.0,
            color.g() as f32 / 255.0,
            color.b() as f32 / 255.0,
        );
        self.color_picker_hue = h * 360.0;
        self.color_picker_saturation = s;
        self.color_picker_brightness = v;
        self.color_picker_hex = Self::color_to_hex(color);
        self.settings_dirty = true;
    }

    /// What cursor the Select tool should show at this screen position.
    fn hover_cursor(&self, ctx: &egui::Context, screen_pos: Pos2, viewport: Rect) -> CursorIcon {
        if let Some(id) = self.selected.iter().next() {
            if let Some(item) = self.doc.items.iter().find(|item| item.id() == *id) {
                let bounds = match item.as_ref() {
                    Item::Image(img) => img.aabb(),
                    _ => item.bounds(ctx),
                };
                let box_on_screen = Self::to_screen(bounds, &self.camera, viewport);
                if item.can_rotate() && select::hit_rotate(box_on_screen, screen_pos) {
                    return CursorIcon::Grab;
                }
                if Self::handles_usable(box_on_screen) {
                    if let Some(handle) = select::hit(box_on_screen, screen_pos) {
                        return handle.cursor();
                    }
                }
                if box_on_screen.expand(PICK_SLOP).contains(screen_pos) {
                    return CursorIcon::Move;
                }
            }
        }

        let world = self.camera.screen_to_world(screen_pos, viewport);
        if self.pick(ctx, world).is_some() {
            CursorIcon::PointingHand
        } else {
            CursorIcon::Default
        }
    }

    // ----------------------------------------------------------------- text

    /// The Text tool was clicked. Edit a box if one is under the pointer,
    /// otherwise start a new one there.
    fn text_tool_click(&mut self, ctx: &egui::Context, screen_pos: Pos2, viewport: Rect) {
        let world = self.camera.screen_to_world(screen_pos, viewport);
        if let Some(id) = self.pick(ctx, world) {
            if let Some(item) = self.doc.items.iter().find(|item| item.id() == id) {
                if matches!(&**item, Item::Text(_)) {
                    self.start_text_edit(id);
                    return;
                }
            }
        }
        self.start_new_text(world);
    }

    fn start_new_text(&mut self, world: Pos2) {
        self.cancel_drag();
        self.selected.clear();
        let mut draft = TextBox::new(world);
        draft.color = self.settings.primary_color;
        self.editing = Some(TextEditState {
            pos: draft.pos,
            width: draft.width,
            font_size: draft.font_size,
            font_family: draft.font_family,
            text: draft.text,
            color: draft.color,
            id: None,
            created: false,
            recorded: false,
            request_focus: true,
        });
    }

    fn start_text_edit(&mut self, id: uuid::Uuid) {
        let Some(item) = self.doc.items.iter().find(|item| item.id() == id) else {
            return;
        };
        let Item::Text(text) = &**item else {
            return;
        };
        // Copy what we need before borrowing `self` again.
        let pos = text.pos;
        let width = text.width;
        let font_size = text.font_size;
        let font_family = text.font_family;
        let content = text.text.clone();
        let color = text.color;

        self.cancel_drag();
        self.selected.clear();
        self.editing = Some(TextEditState {
            pos,
            width,
            font_size,
            font_family,
            text: content,
            color,
            id: Some(id),
            created: false,
            recorded: false,
            request_focus: true,
        });
    }

    /// Copy the typing buffer into the document, recording undo the first
    /// time something actually changes.
    fn apply_edit_text(&mut self) {
        let Some(edit) = &mut self.editing else {
            return;
        };
        let text = edit.text.clone();

        if let Some(index) = edit.id {
            let unchanged = match self.doc.items.iter().find(|item| item.id() == index).map(|item| &**item) {
                Some(Item::Text(existing)) => existing.text == text,
                _ => true,
            };
            if unchanged {
                return;
            }
            if !edit.recorded {
                self.history.record(self.doc.clone());
                edit.recorded = true;
            }
            if let Some(item) = self.doc.items.iter_mut().find(|item| item.id() == index) {
                if let Item::Text(existing) = Arc::make_mut(item) {
                    existing.text = text;
                }
            }
        } else if !text.trim().is_empty() {
            // First real character of a new box: remember the page before it
            // existed, then add it.
            self.history.record(self.doc.clone());
            let new_id = Uuid::new_v4();
            self.doc.items.push(Arc::new(Item::Text(TextBox {
                pos: edit.pos,
                width: edit.width,
                text: text.clone(),
                font_size: edit.font_size,
                font_family: edit.font_family,
                color: edit.color,
                id: new_id,
            })));
            edit.id = Some(new_id);
            edit.created = true;
            edit.recorded = true;
        }
    }

    /// Close the typing box, keeping it only if it has text.
    fn finish_text_edit(&mut self) {
        let Some(edit) = self.editing.take() else {
            return;
        };
        self.editor_rect = None;

        let Some(id) = edit.id else {
            // Nothing was ever typed, so nothing was added.
            return;
        };

        if edit.text.trim().is_empty() {
            // An emptied box disappears. If this edit created it, the undo
            // step would restore an empty box, so drop that step too.
            if edit.created && edit.recorded {
                self.history.discard_last();
            }
            if let Some(pos) = self.doc.items.iter().position(|item| item.id() == id) {
                self.doc.items.remove(pos);
            }
            self.selected.clear();
            return;
        }

        if let Some(pos) = self.doc.items.iter().position(|item| item.id() == id) {
            self.selected.insert(self.doc.items[pos].id());
        }
    }

    /// The floating text editor, drawn over the canvas while typing.
    fn text_editor(&mut self, ui: &mut egui::Ui, viewport: Rect) {
        let mut changed = false;
        let mut new_rect = None;

        if let Some(edit) = &mut self.editing {
            let zoom = self.camera.zoom;
            let origin = self
                .camera
                .world_to_screen(edit.pos + egui::vec2(PADDING, PADDING), viewport);
            let wrap = (edit.width - 2.0 * PADDING).max(16.0) * zoom;
            let font = edit.font_family.font_id_safe((edit.font_size * zoom).max(1.0));

            let area = egui::Area::new(egui::Id::unique("emerald_text_editor"))
                .order(egui::Order::Foreground)
                .fixed_pos(origin)
                .movable(false)
                .show(ui.ctx(), |ui| {
                    ui.set_width(wrap);
                    let output = egui::TextEdit::multiline(&mut edit.text)
                        .id_salt("emerald_text_edit")
                        .font(font)
                        .text_color(edit.color)
                        .desired_width(wrap)
                        .desired_rows(1)
                        .frame(egui::Frame::NONE)
                        .margin(egui::Margin::ZERO)
                        .show(ui);

                    if edit.request_focus {
                        output.response.request_focus();
                        edit.request_focus = false;
                    }
                    changed = output.response.changed();
                });

            new_rect = Some(area.response.rect);
        }

        self.editor_rect = new_rect;
        if changed {
            self.apply_edit_text();
        }
    }

    // ------------------------------------------------------------------ ink

    /// Add one pen sample to the stroke that is being drawn.
    fn add_ink(&mut self, screen_pos: egui::Pos2, viewport: egui::Rect, pen: &pen::PenState) {
        let Some(stroke) = &mut self.current else {
            return;
        };

        let world = self.camera.screen_to_world(screen_pos, viewport);

        // Skip samples that are almost on top of the previous one, so holding
        // the pen still does not build up thousands of points.
        if let Some(last) = stroke.points.last() {
            if last.pos.distance(world) * self.camera.zoom < 0.7 {
                return;
            }
        }

        // A mouse has no pressure, so treat it as a full press. That makes the
        // size slider exact for mouse drawing.
        let pressure = if self.using_pen {
            pen.pressure.clamp(0.0, 1.0)
        } else {
            1.0
        };

        // Tilt: nothing happens below 35 degrees. Past that the line widens,
        // like shading with the side of a pencil. A mouse has no tilt.
        let tilt = if self.using_pen {
            ((pen.angle_degrees() - 35.0) / 45.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let half_width = self.settings.brush_half_width(pressure, tilt);

        stroke.points.push(InkPoint {
            pos: world,
            half_width,
        });
    }

    fn finish_stroke(&mut self, ctx: &egui::Context) {
        if let Some(stroke) = self.current.take() {
            if stroke.is_empty() {
                return;
            }
            // Remember the document as it was, then add the new stroke.
            self.history.record(self.doc.clone());
            self.doc.items.push(Arc::new(Item::Stroke(stroke)));
            // Request repaint so the new stroke is immediately visible to selection/eraser.
            ctx.request_repaint();
        }
    }

    /// The drag ended: put the finished shape on the page.
    fn finish_shape(&mut self) {
        let Some(shape) = self.shape_preview.take() else {
            return;
        };
        self.shape_start = None;

        // A click that never moved should not leave a tiny dot behind.
        let size = shape.size();
        if size.x * self.camera.zoom < 3.0 && size.y * self.camera.zoom < 3.0 {
            return;
        }

        self.history.record(self.doc.clone());
        self.doc.items.push(Arc::new(Item::Shape(shape)));
    }

    /// The lasso drag ended: select items inside the loop.
    fn finish_lasso(&mut self, ctx: &egui::Context) {
        // Need at least 3 points for a loop
        if self.lasso_points.len() < 3 {
            // A tap on empty space clears selection
            self.selected.clear();
            self.lasso_points.clear();
            return;
        }

        // Close the loop by adding the first point at the end
        let mut loop_points = self.lasso_points.clone();
        loop_points.push(self.lasso_points[0]);

        // For each item, test if more than half of its sample points are inside the loop
        let mut newly_selected = std::collections::HashSet::new();
        let shift_held = ctx.input(|i| i.modifiers.shift);

        for item in &self.doc.items {
            let count_inside = self.count_points_inside_loop(ctx, item.as_ref(), &loop_points);
            let total_samples = self.count_total_samples(ctx, item.as_ref());

            if total_samples > 0 && count_inside * 2 > total_samples {
                // More than half inside -> select
                newly_selected.insert(item.id());
            }
        }

        if shift_held {
            // Shift+lasso: add to selection
            self.selected.extend(newly_selected);
        } else {
            // Plain lasso: replace selection
            self.selected = newly_selected;
        }

        self.lasso_points.clear();
    }

    /// Count how many sample points of an item are inside the lasso loop.
    fn count_points_inside_loop(&self, ctx: &egui::Context, item: &Item, loop_points: &[Pos2]) -> usize {
        match item {
            Item::Stroke(stroke) => {
                // Count stroke points inside
                stroke.points.iter().filter(|p| point_in_polygon(p.pos, loop_points)).count()
            }
            Item::Shape(shape) => {
                // Sample points along the shape outline
                self.sample_shape_outline(shape)
                    .iter()
                    .filter(|p| point_in_polygon(**p, loop_points))
                    .count()
            }
            Item::Text(text) => {
                // Sample points along the text box rectangle
                let bounds = text.bounds(ctx);
                self.sample_rect_outline(bounds)
                    .iter()
                    .filter(|p| point_in_polygon(**p, loop_points))
                    .count()
            }
            Item::Image(image) => {
                // Sample points along the image bounds
                let bounds = image.bounds();
                self.sample_rect_outline(bounds)
                    .iter()
                    .filter(|p| point_in_polygon(**p, loop_points))
                    .count()
            }
        }
    }

    /// Count total sample points for an item (for the "more than half" test).
    fn count_total_samples(&self, ctx: &egui::Context, item: &Item) -> usize {
        match item {
            Item::Stroke(stroke) => stroke.points.len().max(1),
            Item::Shape(shape) => self.sample_shape_outline(shape).len().max(1),
            Item::Text(text) => {
                let bounds = text.bounds(ctx);
                self.sample_rect_outline(bounds).len().max(1)
            }
            Item::Image(image) => {
                let bounds = image.bounds();
                self.sample_rect_outline(bounds).len().max(1)
            }
        }
    }

    /// Sample points along a shape's outline.
    fn sample_shape_outline(&self, shape: &Shape) -> Vec<Pos2> {
        let mut points = Vec::new();
        match &shape.body {
            crate::shape::Body::Points(pts) => {
                match shape.kind {
                    crate::shape::ShapeKind::Axes => {
                        // Two separate segments
                        if pts.len() >= 4 {
                            points.extend(sample_segment(pts[0], pts[1], 8));
                            points.extend(sample_segment(pts[2], pts[3], 8));
                        }
                    }
                    crate::shape::ShapeKind::Rectangle => {
                        if pts.len() >= 4 {
                            for i in 0..4 {
                                points.extend(sample_segment(pts[i], pts[(i + 1) % 4], 8));
                            }
                        }
                    }
                    _ => {
                        // Open lines: sample each segment
                        for pair in pts.windows(2) {
                            points.extend(sample_segment(pair[0], pair[1], 8));
                        }
                    }
                }
            }
            crate::shape::Body::Ellipse { center, u, v } => {
                // Sample ellipse at 32 points
                for i in 0..32 {
                    let angle = i as f32 / 32.0 * std::f32::consts::TAU;
                    let point = *center + *u * angle.cos() + *v * angle.sin();
                    points.push(point);
                }
            }
        }
        points
    }

    /// Sample points along a rectangle outline.
    fn sample_rect_outline(&self, rect: Rect) -> Vec<Pos2> {
        let mut points = Vec::new();
        let corners = [
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
        ];
        for i in 0..4 {
            points.extend(sample_segment(corners[i], corners[(i + 1) % 4], 8));
        }
        points
    }

    /// Handle an action from the sidebar.
    fn handle_sidebar_action(&mut self, action: SidebarAction) {
        match action {
            SidebarAction::LoadPage { folder_id, page_id } => {
                // Save current page first if we have one.
                self.save_current_page();

                // Close color picker if open (with Cancel behavior - restore snapshot)
                if self.color_picker_open {
                    if let Some(snapshot) = self.color_picker_snapshot {
                        self.apply_live_color(snapshot);
                    }
                    self.color_picker_open = false;
                    self.color_picker_snapshot = None;
                    self.color_picker_target = if self.settings.selected_color_index == 0 { ColorPickerTarget::Primary } else { ColorPickerTarget::Secondary };
                    self.color_picker_hex_focus = false;
                }

                // Load the new page.
                if let Some(page_file) = load_page(&folder_id, &page_id) {
                    self.paper = page_file.paper.clone();
                    self.camera = page_file.camera;
                    self.doc = Document::from_serializable(page_file.document);
                    self.history = History::new(HISTORY_LIMIT); // Reset history on page load.
                    self.selected.clear();
                    self.transform = None;

                    self.sidebar.current_paper = page_file.paper;
                    self.sidebar.current_folder_id = Some(folder_id.clone());
                    self.sidebar.current_page_id = Some(page_id.clone());
                    self.sidebar.current_page_title = page_file.meta.title;
                    self.sidebar.selected_page = Some((folder_id.clone(), page_id.clone()));
                    self.sidebar.dirty = false;
                    self.sidebar.last_auto_save = std::time::Instant::now();

                    self.current_folder_id = Some(folder_id);
                    self.current_page_id = Some(page_id);
                }
            }
            SidebarAction::NewPage { folder_id } => {
                let title = if self.sidebar.new_page_title.trim().is_empty() {
                    "Untitled"
                } else {
                    self.sidebar.new_page_title.trim()
                };
                let paper = folder_default_paper(&folder_id);
                if let Ok(meta) = create_page(&folder_id, title, paper.clone()) {
                    // Save current page first.
                    self.save_current_page();

                    // Close color picker if open (with Cancel behavior - restore snapshot)
                    if self.color_picker_open {
                        if let Some(snapshot) = self.color_picker_snapshot {
                            self.apply_live_color(snapshot);
                        }
                        self.color_picker_open = false;
                        self.color_picker_snapshot = None;
                        self.color_picker_target = if self.settings.selected_color_index == 0 { ColorPickerTarget::Primary } else { ColorPickerTarget::Secondary };
                        self.color_picker_hex_focus = false;
                    }

                    // Load the new page.
                    self.paper = paper.clone();
                    self.camera = Camera::default();
                    self.doc = Document::default();
                    self.history = History::new(HISTORY_LIMIT);
                    self.selected.clear();
                    self.transform = None;

                    self.sidebar.current_paper = paper;
                    self.sidebar.current_folder_id = Some(folder_id.clone());
                    self.sidebar.current_page_id = Some(meta.id.clone());
                    self.sidebar.current_page_title = meta.title;
                    self.sidebar.selected_page = Some((folder_id.clone(), meta.id.clone()));
                    self.sidebar.dirty = false;
                    self.sidebar.last_auto_save = std::time::Instant::now();

                    self.current_folder_id = Some(folder_id);
                    self.current_page_id = Some(meta.id);
                    self.sidebar.new_page_title.clear();
                    self.sidebar.refresh(); // Reload to show new page in sidebar.
                }
            }
            SidebarAction::DeletePage { folder_id, page_id } => {
                let _ = delete_page(&folder_id, &page_id);
                // If we deleted the current page, clear it.
                if self.current_page_id.as_ref() == Some(&page_id)
                    && self.current_folder_id.as_ref() == Some(&folder_id)
                {
                    self.current_page_id = None;
                    self.current_folder_id = Some(folder_id);
                    self.doc = Document::default();
                    self.sidebar.current_page_id = None;
                    self.sidebar.current_page_title = "Untitled".to_string();
                    self.sidebar.selected_page = None;
                }
                self.sidebar.refresh();
            }
            SidebarAction::RenamePage {
                folder_id,
                page_id,
                new_title,
            } => {
                let _ = rename_page(&folder_id, &page_id, &new_title);
                if self.current_page_id.as_ref() == Some(&page_id)
                    && self.current_folder_id.as_ref() == Some(&folder_id)
                {
                    self.sidebar.current_page_title = new_title;
                }
                self.sidebar.refresh();
            }
            SidebarAction::NewFolder {
                name,
                default_paper,
            } => {
                if let Ok(meta) = create_folder(&name, default_paper) {
                    self.sidebar.refresh();
                    // Optionally auto-create a page in the new folder.
                    let _ = create_page(&meta.id, "Untitled", folder_default_paper(&meta.id));
                    self.sidebar.refresh();
                }
                self.sidebar.show_new_folder_dialog = false;
            }
            SidebarAction::DeleteFolder { folder_id } => {
                let _ = delete_folder(&folder_id);
                if self.current_folder_id.as_ref() == Some(&folder_id) {
                    self.current_folder_id = None;
                    self.current_page_id = None;
                    self.doc = Document::default();
                    self.sidebar.current_folder_id = None;
                    self.sidebar.current_page_id = None;
                    self.sidebar.current_page_title = "Untitled".to_string();
                    self.sidebar.selected_page = None;
                }
                self.sidebar.refresh();
            }
            SidebarAction::RenameFolder {
                folder_id,
                new_name,
            } => {
                // For now, we don't have a rename_folder in storage, but we can
                // update the .folder.json name field.
                // This would require reading and rewriting the folder meta.
                // Skip for now - would need to add to storage.rs.
                let _ = folder_id; // silence warning
                let _ = new_name;
                self.sidebar.refresh();
            }
            SidebarAction::UpdatePaper(paper) => {
                self.paper = paper.clone();
                self.sidebar.current_paper = paper;
                self.sidebar.dirty = true;
            }
            SidebarAction::UpdateFolderDefaultPaper { folder_id, paper } => {
                let _ = set_folder_default_paper(&folder_id, paper);
            }
            SidebarAction::ShowNewFolderDialog => {
                self.sidebar.show_new_folder_dialog = true;
                self.sidebar.new_folder_name.clear();
            }
            SidebarAction::ShowNewPageDialog { folder_id } => {
                self.sidebar.show_new_page_dialog = Some(folder_id);
                self.sidebar.new_page_title.clear();
            }
            SidebarAction::ShowSettingsDialog => {
                self.sidebar.show_settings_dialog = true;
            }
            SidebarAction::UpdateShortcut { action, shortcut } => {
                self.settings.set_shortcut(action, shortcut);
                let _ = self.settings.save();
                // If we were editing this shortcut, clear the editing state.
                if self.sidebar.editing_shortcut == Some(action) {
                    self.sidebar.editing_shortcut = None;
                }
            }
            SidebarAction::ResetAllShortcuts => {
                self.settings.reset_all_shortcuts();
                let _ = self.settings.save();
            }
            SidebarAction::OpenColorPicker { target } => {
                // Convert sidebar's ColorPickerTarget to app's ColorPickerTarget
                let app_target = match target {
                    crate::sidebar::ColorPickerTarget::PageColour => ColorPickerTarget::PageColour,
                    crate::sidebar::ColorPickerTarget::LineColour => ColorPickerTarget::LineColour,
                };
                self.open_color_picker_for_target(app_target);
            }
        }
    }

    /// Save the current page to disk.
    fn save_current_page(&mut self) {
        if let (Some(folder_id), Some(page_id)) = (&self.current_folder_id, &self.current_page_id) {
            let title = &self.sidebar.current_page_title;
            if let Err(e) = save_page(
                folder_id,
                page_id,
                title,
                &self.paper,
                self.camera,
                &self.doc,
            ) {
                eprintln!("Save failed: {}", e);
            } else {
                self.sidebar.dirty = false;
            }
        }
    }

    /// Auto-save the current page periodically (every 2 seconds).
    fn maybe_auto_save(&mut self) {
        if self.sidebar.dirty {
            if self.sidebar.last_auto_save.elapsed().as_secs_f32() >= 2.0 {
                self.save_current_page();
                self.sidebar.last_auto_save = std::time::Instant::now();
            }
        }
    }

    /// Write brush settings to disk after a short pause, so holding [ or ]
    /// does not write the file on every key repeat.
    fn maybe_save_settings(&mut self) {
        if self.settings_dirty && self.last_settings_save.elapsed().as_secs_f32() >= 0.5 {
            let _ = self.settings.save();
            self.settings_dirty = false;
            self.last_settings_save = std::time::Instant::now();
        }
    }

    /// Paste an image from clipboard at the given world position.
    fn paste_image(&mut self, image: arboard::ImageData<'_>, world: Pos2) {
        // Save to assets folder.
        let (folder_id, _page_id) = match (&self.current_folder_id, &self.current_page_id) {
            (Some(f), Some(p)) => (f, p),
            _ => return, // No page to save to
        };

        let assets_dir = crate::storage::notes_root().join(folder_id).join("assets");
        if let Err(e) = std::fs::create_dir_all(&assets_dir) {
            eprintln!("Failed to create assets directory: {}", e);
            return;
        }

        let filename = format!("image-{}.png", uuid::Uuid::new_v4());
        let image_path = assets_dir.join(&filename);

        // Convert clipboard image data to RGBA format.
        // arboard returns bytes in platform-specific format (RGBA on macOS since arboard 3.x).
        let width = image.width as u32;
        let height = image.height as u32;

        // arboard::ImageData::bytes is documented as straight RGBA (unmultiplied alpha).
        // Just use the bytes directly - no channel swap needed.
        let rgba_bytes: Vec<u8> = image.bytes.into_owned();

        // Save image.
        let rgba = match image::RgbaImage::from_raw(width, height, rgba_bytes) {
            Some(img) => img,
            None => return,
        };

        if let Err(e) = rgba.save(&image_path) {
            eprintln!("Failed to save image: {}", e);
            return;
        }

        // Create image item.
        let relative_path = image_asset_relative_path(folder_id, &filename);
        let image_item = Image::new(
            relative_path,
            world,
            image.width as f32,
            image.height as f32,
        );

        self.history.record(self.doc.clone());
        self.doc.items.push(Arc::new(Item::Image(image_item)));
        self.sidebar.dirty = true;
    }

    /// Paste an egui ColorImage (from Event::PasteImage) at the given world position.
    fn paste_egui_image(&mut self, image: Arc<egui::ColorImage>, world: Pos2) {
        // Save to assets folder.
        let (folder_id, _page_id) = match (&self.current_folder_id, &self.current_page_id) {
            (Some(f), Some(p)) => (f, p),
            _ => return, // No page to save to
        };

        let assets_dir = crate::storage::notes_root().join(folder_id).join("assets");
        if let Err(e) = std::fs::create_dir_all(&assets_dir) {
            eprintln!("Failed to create assets directory: {}", e);
            return;
        }

        let filename = format!("image-{}.png", uuid::Uuid::new_v4());
        let image_path = assets_dir.join(&filename);

        // Convert egui ColorImage to RGBA bytes.
        let [width, height] = image.size;
        let mut rgba_bytes = Vec::with_capacity(width * height * 4);
        for pixel in &image.pixels {
            let [r, g, b, a] = pixel.to_array();
            rgba_bytes.extend_from_slice(&[r, g, b, a]);
        }

        // Save image.
        let rgba = match image::RgbaImage::from_raw(width as u32, height as u32, rgba_bytes) {
            Some(img) => img,
            None => return,
        };

        if let Err(e) = rgba.save(&image_path) {
            eprintln!("Failed to save image: {}", e);
            return;
        }

        // Create image item.
        let relative_path = image_asset_relative_path(folder_id, &filename);
        let image_item = Image::new(relative_path, world, width as f32, height as f32);

        self.history.record(self.doc.clone());
        self.doc.items.push(Arc::new(Item::Image(image_item)));
        self.sidebar.dirty = true;
    }

    /// Copy an image to the clipboard.
    fn copy_image_to_clipboard(&self, image: &Image) {
        let image_path = crate::storage::notes_root().join(&image.path);
        let img = match image::ImageReader::open(&image_path) {
            Ok(reader) => match reader.decode() {
                Ok(img) => img,
                Err(e) => {
                    eprintln!("Failed to decode image for copy: {}", e);
                    return;
                }
            },
            Err(e) => {
                eprintln!("Failed to open image for copy: {}", e);
                return;
            }
        };

        let rgba_image = img.to_rgba8();
        let width = rgba_image.width();
        let height = rgba_image.height();
        let bytes: Vec<u8> = rgba_image.into_raw();

        let image_data = arboard::ImageData {
            width: width as usize,
            height: height as usize,
            bytes: bytes.into(),
        };

        if let Ok(mut clipboard) = arboard::Clipboard::new() {
            if let Err(e) = clipboard.set_image(image_data) {
                eprintln!("Failed to copy image to clipboard: {}", e);
            }
        }
    }

    /// Show a context menu for an image with Copy/Paste options.
    #[allow(dead_code)]
    fn show_image_context_menu(&mut self, _ui: &mut egui::Ui, _index: usize) {
        // Deprecated - use context_menu field instead
    }

    fn drop_image_file(&mut self, path: &std::path::Path, viewport: egui::Rect) {
        let center = self.camera.screen_to_world(viewport.center(), viewport);

        // Copy to assets folder.
        let (folder_id, _page_id) = match (&self.current_folder_id, &self.current_page_id) {
            (Some(f), Some(p)) => (f, p),
            _ => return,
        };

        let assets_dir = crate::storage::notes_root().join(folder_id).join("assets");
        std::fs::create_dir_all(&assets_dir).ok();

        let filename = format!("image-{}.png", uuid::Uuid::new_v4());
        let dest_path = assets_dir.join(&filename);

        if std::fs::copy(path, &dest_path).is_err() {
            return;
        }

        // Load dimensions.
        let (w, h) = crate::image_item::load_image_dimensions(path).unwrap_or((800, 600));

        let relative_path = image_asset_relative_path(folder_id, &filename);
        let image_item = Image::new(relative_path, center, w as f32, h as f32);

        self.history.record(self.doc.clone());
        self.doc.items.push(Arc::new(Item::Image(image_item)));
        self.sidebar.dirty = true;
    }

    /// Check if a file is an image by extension.
    fn is_image_file(path: &std::path::Path) -> bool {
        matches!(
            path.extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_lowercase())
                .as_deref(),
            Some("png") | Some("jpg") | Some("jpeg") | Some("gif") | Some("bmp") | Some("webp")
        )
    }

/// Page-space rectangle -> screen-space rectangle.
fn to_screen(world: Rect, camera: &Camera, viewport: Rect) -> Rect {
    Rect::from_min_max(
        camera.world_to_screen(world.min, viewport),
        camera.world_to_screen(world.max, viewport),
    )
}

/// Are the eight handles spread out enough to be clickable one by one?
fn handles_usable(box_on_screen: Rect) -> bool {
    box_on_screen.width() >= MIN_HANDLE_BOX || box_on_screen.height() >= MIN_HANDLE_BOX
}

/// Work out how far a resize handle has been dragged.
///
/// Returns the fixed point (the opposite side of the box) and the stretch
/// factor for each axis: 1.0 means "unchanged", 2.0 "twice as wide".
fn resize_factors(rect: Rect, handle: Handle, pointer: Pos2) -> (Pos2, f32, f32) {
    let anchor = handle.anchor(rect);
    let moving = handle.position(rect);
    let (scale_x, scale_y) = handle.scales();

    let sx = if scale_x && (moving.x - anchor.x).abs() > 1e-4 {
        // Allow negative scaling (flipping) but clamp magnitude to prevent extreme values
        let raw_sx = (pointer.x - anchor.x) / (moving.x - anchor.x);
        raw_sx.clamp(-20.0, 20.0)
    } else {
        1.0
    };
    let sy = if scale_y && (moving.y - anchor.y).abs() > 1e-4 {
        let raw_sy = (pointer.y - anchor.y) / (moving.y - anchor.y);
        raw_sy.clamp(-20.0, 20.0)
    } else {
        1.0
    };
    (anchor, sx, sy)
}

/// Photoshop-style resize factors for images, computed in the image's LOCAL frame.
///
/// This ensures that scaling a rotated image works correctly: the cursor movement
/// is interpreted in the image's unrotated coordinate system.
///
/// `rect` is the rotated bounding box in world space (for handle hit-testing).
/// `local_rect` is the unrotated image rect in world space (centered at visual_center, size = width x height).
///
/// Modifiers:
/// - Default (corner): maintain aspect ratio, opposite corner fixed
/// - Shift (corner): free stretch (independent width/height)
/// - Alt/Option (corner): scale from center, maintain aspect ratio
/// - Shift+Alt (corner): free stretch from center
/// - Edge handles: stretch only that direction (Shift has no effect)
/// - Alt/Option (edge): scale from center (opposite edge fixed)
/// - Shift+Alt (edge): scale from center
fn resize_factors_image(
    rect: Rect,
    handle: Handle,
    pointer: Pos2,
    mods: egui::Modifiers,
    rotation: f32,
    center: Pos2,
    local_rect: Rect,
) -> (Pos2, f32, f32) {
    // Transform pointer to local (unrotated) space
    let (sin, cos) = (-rotation).sin_cos();
    let local_pointer = center + Vec2::new(
        (pointer.x - center.x) * cos - (pointer.y - center.y) * sin,
        (pointer.x - center.x) * sin + (pointer.y - center.y) * cos,
    );
    
    // Use the provided local_rect (unrotated image in world space)
    let unrotated_rect = local_rect;
    
    let shift = mods.shift;
    let alt = mods.alt;
    let is_corner = handle.scales() == (true, true);

    if is_corner {
        // Corner handle: can scale both axes
        let anchor = if alt {
            // Alt: scale from center
            unrotated_rect.center()
        } else {
            // Default: opposite corner fixed
            handle.anchor(unrotated_rect)
        };
        let moving = handle.position(unrotated_rect);

        // Convert anchor and moving to LOCAL space
        let local_anchor = center + Vec2::new(
            (anchor.x - center.x) * cos - (anchor.y - center.y) * sin,
            (anchor.x - center.x) * sin + (anchor.y - center.y) * cos,
        );
        let local_moving = center + Vec2::new(
            (moving.x - center.x) * cos - (moving.y - center.y) * sin,
            (moving.x - center.x) * sin + (moving.y - center.y) * cos,
        );

        let sx = if (local_moving.x - local_anchor.x).abs() > 1e-4 {
            let raw_sx = (local_pointer.x - local_anchor.x) / (local_moving.x - local_anchor.x);
            raw_sx.clamp(-20.0, 20.0)
        } else {
            1.0
        };
        let sy = if (local_moving.y - local_anchor.y).abs() > 1e-4 {
            let raw_sy = (local_pointer.y - local_anchor.y) / (local_moving.y - local_anchor.y);
            raw_sy.clamp(-20.0, 20.0)
        } else {
            1.0
        };

        if shift {
            // Shift: free stretch (independent)
            // Return anchor in WORLD coordinates for scale_local
            let world_anchor = center + Vec2::new(
                (anchor.x - center.x) * cos - (anchor.y - center.y) * sin,
                (anchor.x - center.x) * sin + (anchor.y - center.y) * cos,
            );
            let (cos, sin) = rotation.sin_cos();
            (world_anchor, sx, sy)
        } else {
            // Default: maintain aspect ratio
            let scale = (sx.abs() * sy.abs()).sqrt() * (if sx * sy >= 0.0 { 1.0 } else { -1.0 });
            let world_anchor = center + Vec2::new(
                (anchor.x - center.x) * cos - (anchor.y - center.y) * sin,
                (anchor.x - center.x) * sin + (anchor.y - center.y) * cos,
            );
            let (cos, sin) = rotation.sin_cos();
            (world_anchor, scale, scale)
        }
    } else {
        // Edge handle: only one axis scales
        let (scale_x, scale_y) = handle.scales();
        let anchor = if alt {
            // Alt: scale from center (opposite edge fixed)
            unrotated_rect.center()
        } else {
            // Default: opposite edge fixed
            handle.anchor(unrotated_rect)
        };
        let moving = handle.position(unrotated_rect);

        // Convert anchor and moving to LOCAL space
        let local_anchor = center + Vec2::new(
            (anchor.x - center.x) * cos - (anchor.y - center.y) * sin,
            (anchor.x - center.x) * sin + (anchor.y - center.y) * cos,
        );
        let local_moving = center + Vec2::new(
            (moving.x - center.x) * cos - (moving.y - center.y) * sin,
            (moving.x - center.x) * sin + (moving.y - center.y) * cos,
        );

        let sx = if scale_x && (local_moving.x - local_anchor.x).abs() > 1e-4 {
            let raw_sx = (local_pointer.x - local_anchor.x) / (local_moving.x - local_anchor.x);
            raw_sx.clamp(-20.0, 20.0)
        } else {
            1.0
        };
        let sy = if scale_y && (local_moving.y - local_anchor.y).abs() > 1e-4 {
            let raw_sy = (local_pointer.y - local_anchor.y) / (local_moving.y - local_anchor.y);
            raw_sy.clamp(-20.0, 20.0)
        } else {
            1.0
        };
        
        let world_anchor = center + Vec2::new(
            (anchor.x - center.x) * cos - (anchor.y - center.y) * sin,
            (anchor.x - center.x) * sin + (anchor.y - center.y) * cos,
        );
        let (cos, sin) = rotation.sin_cos();
        (world_anchor, sx, sy)
    }
}

/// Photoshop-style resize factors for shapes, computed in the shape's LOCAL frame.
///
/// This ensures that scaling a rotated shape works correctly: the cursor movement
/// is interpreted in the shape's unrotated coordinate system.
///
/// `rect` is the rotated bounding box in world space (for handle hit-testing).
/// `local_rect` is the unrotated shape rect in world space (centered at shape center, size = local width x height).
///
/// Modifiers:
/// - Default (corner): maintain aspect ratio, opposite corner fixed
/// - Shift (corner): free stretch (independent width/height)
/// - Alt/Option (corner): scale from center, maintain aspect ratio
/// - Shift+Alt (corner): free stretch from center
/// - Edge handles: stretch only that direction (Shift has no effect)
/// - Alt/Option (edge): scale from center (opposite edge fixed)
/// - Shift+Alt (edge): scale from center
fn resize_factors_shape(
    rect: Rect,
    handle: Handle,
    pointer: Pos2,
    rotation: f32,
    center: Pos2,
    local_rect: Rect,
) -> (Pos2, f32, f32) {
    // Transform pointer to local (unrotated) space
    let (sin, cos) = (-rotation).sin_cos();
    let local_pointer = center + Vec2::new(
        (pointer.x - center.x) * cos - (pointer.y - center.y) * sin,
        (pointer.x - center.x) * sin + (pointer.y - center.y) * cos,
    );
    
    // Use the provided local_rect (unrotated shape in world space)
    let unrotated_rect = local_rect;
    
    let shift = false; // Shapes don't have Shift modifier for free stretch (handled differently)
    let alt = false;   // Alt is handled by the caller via anchor selection
    let is_corner = handle.scales() == (true, true);

    if is_corner {
        // Corner handle: can scale both axes
        let anchor = unrotated_rect.center(); // For shapes, Alt is handled by caller
        let moving = handle.position(unrotated_rect);

        // Convert anchor and moving to LOCAL space
        let local_anchor = center + Vec2::new(
            (anchor.x - center.x) * cos - (anchor.y - center.y) * sin,
            (anchor.x - center.x) * sin + (anchor.y - center.y) * cos,
        );
        let local_moving = center + Vec2::new(
            (moving.x - center.x) * cos - (moving.y - center.y) * sin,
            (moving.x - center.x) * sin + (moving.y - center.y) * cos,
        );

        let sx = if (local_moving.x - local_anchor.x).abs() > 1e-4 {
            let raw_sx = (local_pointer.x - local_anchor.x) / (local_moving.x - local_anchor.x);
            raw_sx.clamp(-20.0, 20.0)
        } else {
            1.0
        };
        let sy = if (local_moving.y - local_anchor.y).abs() > 1e-4 {
            let raw_sy = (local_pointer.y - local_anchor.y) / (local_moving.y - local_anchor.y);
            raw_sy.clamp(-20.0, 20.0)
        } else {
            1.0
        };

        // Return anchor in WORLD coordinates for scale_local
        let world_anchor = center + Vec2::new(
            (anchor.x - center.x) * cos - (anchor.y - center.y) * sin,
            (anchor.x - center.x) * sin + (anchor.y - center.y) * cos,
        );
        (world_anchor, sx, sy)
    } else {
        // Edge handle: only one axis scales
        let (scale_x, scale_y) = handle.scales();
        let anchor = handle.anchor(unrotated_rect); // Opposite edge fixed
        let moving = handle.position(unrotated_rect);

        // Convert anchor and moving to LOCAL space
        let local_anchor = center + Vec2::new(
            (anchor.x - center.x) * cos - (anchor.y - center.y) * sin,
            (anchor.x - center.x) * sin + (anchor.y - center.y) * cos,
        );
        let local_moving = center + Vec2::new(
            (moving.x - center.x) * cos - (moving.y - center.y) * sin,
            (moving.x - center.x) * sin + (moving.y - center.y) * cos,
        );

        let sx = if scale_x && (local_moving.x - local_anchor.x).abs() > 1e-4 {
            let raw_sx = (local_pointer.x - local_anchor.x) / (local_moving.x - local_anchor.x);
            raw_sx.clamp(-20.0, 20.0)
        } else {
            1.0
        };
        let sy = if scale_y && (local_moving.y - local_anchor.y).abs() > 1e-4 {
            let raw_sy = (local_pointer.y - local_anchor.y) / (local_moving.y - local_anchor.y);
            raw_sy.clamp(-20.0, 20.0)
        } else {
            1.0
        };
        
        let world_anchor = center + Vec2::new(
            (anchor.x - center.x) * cos - (anchor.y - center.y) * sin,
            (anchor.x - center.x) * sin + (anchor.y - center.y) * cos,
        );
        (world_anchor, sx, sy)
    }
}

/// Transform a point from world to local space around a center with rotation.
fn world_to_local(point: Pos2, center: Pos2, rotation: f32) -> Pos2 {
    let (sin, cos) = (-rotation).sin_cos();
    center + Vec2::new(
        (point.x - center.x) * cos - (point.y - center.y) * sin,
        (point.x - center.x) * sin + (point.y - center.y) * cos,
    )
}

/// Transform a point from local to world space around a center with rotation.
fn local_to_world(point: Pos2, center: Pos2, rotation: f32) -> Pos2 {
    let (sin, cos) = rotation.sin_cos();
    center + Vec2::new(
        (point.x - center.x) * cos - (point.y - center.y) * sin,
        (point.x - center.x) * sin + (point.y - center.y) * cos,
    )
}
    /// Draw a thin dashed line for the lasso preview while drawing.
    fn draw_lasso_preview(&self, painter: &egui::Painter, viewport: Rect) {
        if self.lasso_points.len() < 2 {
            return;
        }
        let screen_points: Vec<Pos2> = self.lasso_points
            .iter()
            .map(|p| self.camera.world_to_screen(*p, viewport))
            .collect();
        
        let dash_length = 6.0;
        let gap_length = 4.0;
        let stroke = egui::Stroke::new(1.5, egui::Color32::from_rgb(120, 190, 255));
        
        for i in 0..screen_points.len() - 1 {
            let a = screen_points[i];
            let b = screen_points[i + 1];
            let dir = b - a;
            let len = dir.length();
            if len < 1.0 {
                continue;
            }
            let dir = dir / len;
            let mut pos = 0.0;
            let mut draw = true;
            while pos < len {
                let segment_len = if draw { dash_length } else { gap_length };
                let end = (pos + segment_len).min(len);
                if draw {
                    painter.line_segment([a + dir * pos, a + dir * end], stroke);
                }
                pos = end;
                draw = !draw;
            }
        }
    }

    /// Draw group selection box with handles.
    fn draw_group_selection(&self, painter: &egui::Painter, viewport: Rect, ctx: &egui::Context) {
        // Compute bounding box of all selected items in page coordinates
        let mut bounds = Rect::NOTHING;
        for id in &self.selected {
            if let Some(item) = self.doc.items.iter().find(|item| item.id() == *id) {
                let item_bounds = match item.as_ref() {
                    Item::Image(img) => img.aabb(),
                    _ => item.bounds(ctx),
                };
                bounds = bounds.union(item_bounds);
            }
        }
        if bounds == Rect::NOTHING {
            return;
        }

        let screen_rect = Self::to_screen(bounds, &self.camera, viewport);
        
        // Draw thin outline around each selected item
        for id in &self.selected {
            if let Some(item) = self.doc.items.iter().find(|item| item.id() == *id) {
                let item_bounds = match item.as_ref() {
                    Item::Image(img) => img.aabb(),
                    _ => item.bounds(ctx),
                };
                let item_screen = Self::to_screen(item_bounds, &self.camera, viewport);
                painter.rect_stroke(
                    item_screen,
                    2.0,
                    egui::Stroke::new(1.0, egui::Color32::from_rgb(120, 190, 255)),
                    egui::StrokeKind::Outside,
                );
            }
        }

        // Draw group box with handles
        select::paint(painter, screen_rect, true);
    }
}

impl eframe::App for EmeraldNote {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Count frames for FPS debug printing.
        self.debug_frame_count += 1;
        let now = std::time::Instant::now();
        if now.duration_since(self.debug_frame_last_print).as_secs_f32() >= 1.0 {
            println!("FPS: {}", self.debug_frame_count);
            self.debug_frame_count = 0;
            self.debug_frame_last_print = now;
        }

        // Check for async file picker results.
        self.check_file_picker(ui.ctx());

        let pen = pen::read();

        // A click outside the typing box, or Escape, means "I am done".
        // This runs before the toolbar so a click on a button still works.
        let mut closed_editor = false;
        if self.editing.is_some() {
            let (escape, clicked_away) = ui.input(|i| {
                let escape = i.key_pressed(Key::Escape);
                let clicked_away = i.pointer.any_pressed()
                    && i.pointer.interact_pos().map_or(false, |pos| {
                        self.editor_rect.map_or(true, |rect| !rect.contains(pos))
                    });
                (escape, clicked_away)
            });
            if escape || clicked_away {
                self.finish_text_edit();
                closed_editor = true;
            }
        }

        // Narrow icon rail, full height.
        egui::Panel::left("rail")
            .exact_size(theme::RAIL_WIDTH)
            .resizable(false)
            .frame(egui::Frame::NONE.fill(theme::CHROME))
            .show(ui, |ui| {
                self.rail_ui(ui);
            });

        // Side panel, full height, directly right of the rail.
        if self.side_panel_open {
            let mut sidebar_action = None;
            let ctx = ui.ctx().clone();
            let section = self.active_panel;
            egui::Panel::left("side_panel")
                .exact_size(theme::PANEL_WIDTH)
                .resizable(false)
                .frame(
                    egui::Frame::NONE.fill(theme::CHROME).inner_margin(egui::Margin {
                        left: 10,
                        right: 8,
                        top: 19,
                        bottom: 8,
                    }),
                )
                .show(ui, |ui| {
                    sidebar_action = self.sidebar.ui(ui, &ctx, &self.settings, section);
                });

            if let Some(action) = sidebar_action {
                self.handle_sidebar_action(action);
            }
        }

        // Handle shortcut editing: if a shortcut is being edited, listen for key press.
        if let Some(action) = self.sidebar.editing_shortcut {
            // The keyboard belongs to the shortcut editor while it is open.
            // Do not let the same key press also reach the canvas.
            self.shortcut_capture_frame = true;
            let input = ui.input(|i| i.clone());
            if input.key_pressed(Key::Escape) {
                self.sidebar.editing_shortcut = None;
            } else {
                // Look for any key press with modifiers.
                for event in &input.events {
                    if let egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } = event
                    {
                        // Skip modifier-only keys (Shift, Control, Alt, Meta are in modifiers, not Key).
                        // Arrow keys are also not great for shortcuts.
                        let is_modifier = matches!(
                            key,
                            Key::ArrowUp
                                | Key::ArrowDown
                                | Key::ArrowLeft
                                | Key::ArrowRight
                                | Key::Tab
                                | Key::Enter
                        );
                        if is_modifier {
                            continue;
                        }
                        let shortcut = crate::settings::Shortcut {
                            // `key.name()` is the form `Key::from_name` understands
                            // (e.g. "OpenBracket"), unlike the Debug form.
                            key: key.name().to_string(),
                            ctrl: modifiers.ctrl,
                            shift: modifiers.shift,
                            alt: modifiers.alt,
                            meta: modifiers.mac_cmd || modifiers.command,
                        };
                        if let Some(other) = self.settings.conflict_for(action, &shortcut) {
                            self.toast = Some(format!(
                                "{} is already used by {}",
                                shortcut.display(),
                                other.label()
                            ));
                            self.toast_timer = Some(std::time::Instant::now());
                        }
                        self.settings.set_shortcut(action, Some(shortcut));
                        let _ = self.settings.save();
                        self.sidebar.editing_shortcut = None;
                        break;
                    }
                }
            }
        }

        self.top_bar(ui);
        self.toast_overlay(ui.ctx());
        self.brush_panel(ui.ctx());
        self.color_picker_panel(ui.ctx());

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
            let (response, painter) =
                ui.allocate_painter(ui.available_size(), egui::Sense::click_and_drag());
            let viewport = response.rect;

            // Handle dropped files.
            let input = ui.input(|i| i.clone());
            let dropped_files = &input.raw.dropped_files;
            if !dropped_files.is_empty() {
                for file in dropped_files {
                    let path = file.path();
                    if Self::is_image_file(&path) {
                        self.drop_image_file(&path, viewport);
                    }
                }
            }

            // Handle right-click context menu anywhere on the canvas.
            if response.secondary_clicked() {
                if let Some(pos) = response.interact_pointer_pos() {
                    let world = self.camera.screen_to_world(pos, viewport);
                    // Check items in reverse order (topmost first) for hit test.
                    let clicked_item_id = (0..self.doc.items.len()).rev().find_map(|i| {
                        let item = &self.doc.items[i];
                        if item.hit(ui.ctx(), world, PICK_SLOP / self.camera.zoom) {
                            Some(item.id())
                        } else {
                            None
                        }
                    });
                    // Open menu at click position; index is None if clicking empty space.
                    self.context_menu = Some(ContextMenuState { pos, index: clicked_item_id });
                }
            }

            // Show context menu if open — persists until an action is taken.
            if let Some(menu) = self.context_menu.clone() {
                let mut close_menu = false;
                let has_selection = menu.index.is_some();
                let is_image = menu.index.is_some_and(|idx| {
                    matches!(
                        self.doc.items.iter().find(|item| item.id() == idx),
                        Some(item) if matches!(&**item, Item::Image(_))
                    )
                });
                let world_pos = self.camera.screen_to_world(menu.pos, viewport);

                egui::Window::new("Canvas Menu")
                    .fixed_pos(menu.pos)
                    .auto_sized()
                    .show(ui.ctx(), |ui| {
                        // Copy: only enabled when an image is right-clicked.
                        if is_image {
                            if ui.button("Copy Image").clicked() {
                                if let Some(id) = menu.index {
                                    let image_clone = self.doc.items.iter().find(|item| item.id() == id).and_then(|item| {
                                        if let Item::Image(img) = &**item {
                                            Some(img.clone())
                                        } else {
                                            None
                                        }
                                    });
                                    if let Some(img) = image_clone {
                                        self.copy_image_to_clipboard(&img);
                                    }
                                }
                                close_menu = true;
                            }
                        } else {
                            ui.add_enabled(false, egui::Button::new("Copy Image"));
                        }

                        // Paste: always available if clipboard has an image.
                        if ui.button("Paste Image").clicked() {
                            if let Some(mut clipboard) = arboard::Clipboard::new().ok() {
                                if let Ok(clip_img) = clipboard.get_image() {
                                    self.paste_image(clip_img, world_pos);
                                }
                            }
                            close_menu = true;
                        }

                        // Delete: only enabled when an item is right-clicked.
                        if has_selection {
                            if ui.button("Delete").clicked() {
                                if let Some(id) = menu.index {
                                    if let Some(pos) = self.doc.items.iter().position(|item| item.id() == id) {
                                        self.history.record(self.doc.clone());
                                        self.doc.items.remove(pos);
                                        self.sidebar.dirty = true;
                                    }
                                    if self.selected.contains(&id) {
                                        self.selected.remove(&id);
                                    }
                                }
                                close_menu = true;
                            }
                        } else {
                            ui.add_enabled(false, egui::Button::new("Delete"));
                        }
                    });
                if close_menu {
                    self.context_menu = None;
                }
            }

            // The editor is a separate layer above the canvas.
            self.text_editor(ui, viewport);

            // The click that closed the editor is not also a canvas action.
            if !closed_editor {
                self.handle_input(ui, &response, viewport, &pen);
            }

            paper::paint(&painter, viewport, &self.camera, &self.paper);

            // Soft shadow falling from the toolbar onto the top of the page.
            let bands = 12;
            for i in 0..bands {
                let t = i as f32 / bands as f32;
                let alpha = (72.0 * (1.0 - t)) as u8;
                let y = viewport.top() + i as f32 * 1.2;
                painter.rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(viewport.left(), y),
                        egui::pos2(viewport.right(), y + 1.3),
                    ),
                    0.0,
                    egui::Color32::from_black_alpha(alpha),
                );
            }

            let edited_id = self.editing.as_ref().and_then(|edit| edit.id);
            for item in self.doc.items.iter() {
                // The live editor shows this one instead.
                if edited_id.is_some_and(|id| item.id() == id) {
                    continue;
                }
                match &**item {
                    Item::Stroke(stroke) => {
                        stroke.paint_smooth(&painter, &self.camera, viewport, stroke.color);
                    }
                    Item::Text(text) => {
                        text.paint(&painter, &self.camera, viewport, text.color);
                    }
                    Item::Shape(shape) => {
                        shape.paint(&painter, &self.camera, viewport, shape.color);
                    }
                    Item::Image(image) => {
                        image.paint(&painter, &self.camera, viewport, ui.ctx(), &crate::storage::notes_root(), &mut self.image_textures);
                    }
                }
            }
            if let Some(stroke) = &self.current {
                stroke.paint_smooth(&painter, &self.camera, viewport, stroke.color);
            }
            // Live preview of mouse stroke while button held.
            if let Some(stroke) = &self.mouse_stroke {
                stroke.paint_smooth(&painter, &self.camera, viewport, stroke.color);
            }
            // The shape being dragged out right now.
            if let Some(shape) = &self.shape_preview {
                shape.paint(&painter, &self.camera, viewport, shape.color);
            }

            // Debug: draw raw pen samples as dots.
            if self.debug_pen {
                let samples = crate::pen::debug_take_samples();
                if !samples.is_empty() {
                    self.debug_pen_count += samples.len() as u32;
                    let now = std::time::Instant::now();
                    if now.duration_since(self.debug_pen_last_print).as_secs_f32() >= 1.0 {
                        println!("Pen samples/sec: {}", self.debug_pen_count);
                        self.debug_pen_count = 0;
                        self.debug_pen_last_print = now;
                    }
                    // Draw a small red dot at each raw sample position.
                    // sample.pos is already in egui coordinates (converted in pen.rs).
                    for sample in &samples {
                        painter.circle_filled(
                            sample.pos,
                            3.0,
                            egui::Color32::from_rgb(255, 80, 80),
                        );
                        // Also draw pressure as circle size.
                        let pressure_radius = 3.0 + sample.pressure * 8.0;
                        painter.circle_stroke(
                            sample.pos,
                            pressure_radius,
                            egui::Stroke::new(1.0, egui::Color32::from_rgb(255, 150, 150)),
                        );
                    }

                    // Draw corner and center markers of the CANVAS area for alignment check.
                    // These are in egui viewport coordinates.
                    let canvas_center = viewport.center();
                    let corners = [
                        viewport.min,
                        viewport.max,
                        egui::Pos2::new(viewport.min.x, viewport.max.y),
                        egui::Pos2::new(viewport.max.x, viewport.min.y),
                    ];
                    for corner in &corners {
                        painter.circle_stroke(
                            *corner,
                            8.0,
                            egui::Stroke::new(2.0, egui::Color32::from_rgb(0, 255, 100)),
                        );
                    }
                    painter.circle_stroke(
                        canvas_center,
                        8.0,
                        egui::Stroke::new(2.0, egui::Color32::from_rgb(0, 255, 100)),
                    );
                }
            }

            // A thin outline around the box being typed in.
            if let Some(edit) = &self.editing {
                let probe = TextBox {
                    pos: edit.pos,
                    width: edit.width,
                    text: edit.text.clone(),
                    font_size: edit.font_size,
                    font_family: edit.font_family,
                    color: eframe::egui::Color32::PLACEHOLDER,
                    id: Uuid::new_v4(),
                };
                let outline = Self::to_screen(probe.bounds(ui.ctx()), &self.camera, viewport);
                painter.rect_stroke(
                    outline,
                    2.0,
                    egui::Stroke::new(1.0, ACCENT),
                    egui::StrokeKind::Outside,
                );
            }

            // The selection box sits on top of the items.
            // Single item selection (Select tool)
            if self.tool == Tool::Select && self.editing.is_none() && self.selected.len() == 1 {
                if let Some(id) = self.selected.iter().next() {
                    if let Some(item) = self.doc.items.iter().find(|item| item.id() == *id) {
                        // Use axis-aligned bounds for rotated items (visual bounds)
                        let bounds = match item.as_ref() {
                            Item::Image(img) => img.aabb(),
                            _ => item.bounds(ui.ctx()),
                        };
                        let box_on_screen =
                            Self::to_screen(bounds, &self.camera, viewport);
                        select::paint(&painter, box_on_screen, item.can_rotate());
                    }
                }
            }
            // Group selection box (Lasso tool or multiple items selected)
            if (self.tool == Tool::Select && self.drag_mode == DragMode::Lasso && self.lasso_points.len() >= 2) {
                self.draw_lasso_preview(&painter, viewport);
            }
            if (self.tool == Tool::Select && self.selected.len() > 1) && !self.selected.is_empty() && self.editing.is_none() {
                self.draw_group_selection(&painter, viewport, ui.ctx());
            }

            // Brush cursor: only show when hovering over canvas.
            if self.tool == Tool::Pen {
                if let Some(pos) = response.hover_pos() {
                    // Only draw brush preview and hide system cursor when over canvas.
                    ui.ctx().set_cursor_icon(egui::CursorIcon::None);
                    let radius = (self.settings.brush_size * 0.5 * self.camera.zoom).max(0.5);
                    let color = self.settings.primary_color;
                    // Outer ring in primary color.
                    painter.circle_stroke(
                        pos,
                        radius,
                        egui::Stroke::new(2.0, color),
                    );
                    // Inner ring for contrast.
                    painter.circle_stroke(
                        pos,
                        radius * 0.8,
                        egui::Stroke::new(1.0, egui::Color32::from_gray(220)),
                    );
                } else {
                    // Not over canvas: show normal cursor.
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
                }
            }

            // A ring showing how much the eraser will take away.
            if self.tool == Tool::Eraser {
                let pointer = response
                    .hover_pos()
                    .or_else(|| response.interact_pointer_pos());
                if let Some(pos) = pointer {
                    painter.circle_stroke(
                        pos,
                        self.settings.eraser_size * 0.5,
                        egui::Stroke::new(1.5, egui::Color32::from_gray(200)),
                    );
                }
            }

            // Eyedropper: a small filled circle showing the colour it would pick.
            if self.tool == Tool::Eyedropper {
                // The colour under the pointer changes without any input event,
                // so keep redrawing while this tool is active.
                ui.ctx().request_repaint();
                let pointer = response
                    .hover_pos()
                    .or_else(|| response.interact_pointer_pos());
                if let Some(pos) = pointer {
                    if response.contains_pointer() && viewport.contains(pos) {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::None);
                        let world = self.camera.screen_to_world(pos, viewport);
                        let color = self.color_at(ui.ctx(), world);
                        painter.circle_filled(pos, 8.0, color);
                        painter.circle_stroke(
                            pos,
                            8.0,
                            egui::Stroke::new(2.0, egui::Color32::WHITE),
                        );
                        painter.circle_stroke(
                            pos,
                            9.5,
                            egui::Stroke::new(1.0, egui::Color32::from_gray(40)),
                        );
                    }
                }
            }

            // Show the calculator panel (it renders as a floating window).
            if let Some(insert_text) = self.calculator.show(ui.ctx(), viewport) {
                // Insert the result as a text box at the center of the viewport.
                let center = self.camera.screen_to_world(viewport.center(), viewport);
                let text_box = crate::text::TextBox::new(center);
                self.history.record(self.doc.clone());
                self.doc.items.push(std::sync::Arc::new(crate::document::Item::Text(crate::text::TextBox {
                    pos: text_box.pos,
                    width: text_box.width,
                    text: insert_text,
                    font_size: text_box.font_size,
                    font_family: text_box.font_family,
                    color: self.settings.primary_color,
                    id: Uuid::new_v4(),
                })));
            }
        });

        // Auto-save the current page periodically.
        self.maybe_auto_save();
        self.maybe_save_settings();
    }

    /// Background color for the canvas.
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }
}
