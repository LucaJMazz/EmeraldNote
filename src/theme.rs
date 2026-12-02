//! Visual theme for the redesigned interface.
//!
//! All sizes are expressed in "mockup pixels" and multiplied by [`UI_SCALE`].
//! The design mockups are 702 x 375; at 2x one mockup pixel becomes two egui
//! points. Keeping the factor in one place means the whole interface can be
//! scaled without touching every widget.

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle, Vec2,
};

use crate::fonts::UI_FAMILY_NAME;

/// egui points per mockup pixel.
pub const UI_SCALE: f32 = 2.0;

const fn px(value: f32) -> f32 {
    value * UI_SCALE
}

/// Width of the narrow icon rail on the far left.
pub const RAIL_WIDTH: f32 = px(25.0);
/// Width of the side panel next to the rail.
pub const PANEL_WIDTH: f32 = px(83.0);
/// Height of the top toolbar.
pub const TOOLBAR_HEIGHT: f32 = px(27.0);
/// Size of the app logo at the left of the toolbar.
pub const LOGO_SIZE: f32 = px(19.0);
/// Size of the big square tool buttons (used from the toolbar stage onwards).
pub const TOOL_BUTTON: f32 = px(22.0);
/// Size of a colour swatch.
pub const COLOR_SWATCH: f32 = px(16.0);
/// Size of one rail button (the green highlight behind the active icon).
pub const RAIL_BUTTON: f32 = px(20.0);
/// Distance between the centres of two rail buttons.
pub const RAIL_ROW_HEIGHT: f32 = px(25.0);

/// Main interface background (rail, panel and toolbar).
pub const CHROME: Color32 = Color32::from_rgb(0x1F, 0x21, 0x20);
/// Selected rail icon and selected folder row.
pub const HIGHLIGHT: Color32 = Color32::from_rgb(0x40, 0x59, 0x40);
/// Fill of a selected tool button.
pub const TOOL_SELECTED: Color32 = Color32::from_rgb(0x33, 0x37, 0x35);
/// Bright green accent used for the selected tool border.
pub const ACCENT: Color32 = Color32::from_rgb(0x69, 0xD6, 0x85);
/// Thin, dim green border around unselected tool buttons.
pub const TOOL_BORDER: Color32 = Color32::from_rgb(0x34, 0x3D, 0x34);
/// Border around a selected tool button.
pub const TOOL_BORDER_SELECTED: Color32 = Color32::from_rgb(0x62, 0x94, 0x62);
/// Colour of the icons in the rail and toolbar.
pub const ICON: Color32 = Color32::from_rgb(0x9C, 0x9C, 0x9C);
/// Normal interface text.
pub const TEXT: Color32 = Color32::from_rgb(0xD9, 0xD9, 0xD9);
/// Dimmed interface text (labels, page names).
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x9C, 0x9C, 0x9C);
/// Background of a value field or dropdown.
pub const FIELD_FILL: Color32 = Color32::from_rgb(0x32, 0x36, 0x34);
/// Border of a value field or dropdown.
pub const FIELD_BORDER: Color32 = Color32::from_rgb(0x65, 0x65, 0x65);
/// Thin green divider between the rail/panel and the next area.
pub const DIVIDER: Color32 = Color32::from_rgb(0x37, 0x41, 0x37);
/// Error text (red).
pub const ERROR: Color32 = Color32::from_rgb(0xFF, 0x64, 0x64);

/// Background of a window (brush panel, colour picker, dialogs).
pub const WINDOW_FILL: Color32 = Color32::from_rgb(0x24, 0x27, 0x25);
/// Hover fill for toolbar/rail buttons.
pub const HOVER: Color32 = Color32::from_rgb(0x2A, 0x2E, 0x2C);

/// Interface font size for normal text.
pub const BODY_SIZE: f32 = 14.0;
/// Interface font size for small text.
pub const SMALL_SIZE: f32 = 12.0;
/// Interface font size for panel titles and headings.
pub const HEADING_SIZE: f32 = 16.0;

/// The interface font (Nunito, with the built-in fonts as fallback).
pub fn ui_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(UI_FAMILY_NAME.into()))
}

/// Install the colours, rounding, spacing and interface font.
pub fn apply(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();

    visuals.panel_fill = CHROME;
    visuals.window_fill = WINDOW_FILL;
    visuals.extreme_bg_color = FIELD_FILL;
    visuals.text_edit_bg_color = Some(FIELD_FILL);
    visuals.faint_bg_color = Color32::from_rgb(0x26, 0x29, 0x27);
    visuals.code_bg_color = FIELD_FILL;
    visuals.override_text_color = Some(TEXT);
    visuals.weak_text_color = Some(TEXT_DIM);
    visuals.hyperlink_color = ACCENT;
    visuals.warn_fg_color = Color32::from_rgb(0xF0, 0xBE, 0x5A);
    visuals.error_fg_color = ERROR;

    visuals.window_stroke = Stroke::new(1.0, DIVIDER);
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.window_shadow = Shadow {
        offset: [0, 6],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(160),
    };
    visuals.popup_shadow = visuals.window_shadow;
    visuals.selection = egui::style::Selection {
        bg_fill: HIGHLIGHT,
        stroke: Stroke::new(1.0, ACCENT),
    };
    visuals.text_cursor = egui::style::TextCursorStyle {
        stroke: Stroke::new(1.0, TEXT),
        ..Default::default()
    };
    visuals.button_frame = true;
    visuals.slider_trailing_fill = true;

    let idle = egui::style::WidgetVisuals {
        bg_fill: CHROME,
        weak_bg_fill: CHROME,
        bg_stroke: Stroke::new(1.0, TOOL_BORDER),
        fg_stroke: Stroke::new(1.0, TEXT),
        corner_radius: CornerRadius::same(6),
        expansion: 0.0,
    };
    visuals.widgets.noninteractive = egui::style::WidgetVisuals {
        bg_fill: CHROME,
        weak_bg_fill: CHROME,
        bg_stroke: Stroke::new(1.0, DIVIDER),
        fg_stroke: Stroke::new(1.0, TEXT),
        corner_radius: CornerRadius::same(6),
        expansion: 0.0,
    };
    visuals.widgets.inactive = idle;
    visuals.widgets.hovered = egui::style::WidgetVisuals {
        bg_fill: HOVER,
        weak_bg_fill: HOVER,
        bg_stroke: Stroke::new(1.0, TOOL_BORDER_SELECTED),
        fg_stroke: Stroke::new(1.0, TEXT),
        corner_radius: CornerRadius::same(6),
        expansion: 0.0,
    };
    visuals.widgets.active = egui::style::WidgetVisuals {
        bg_fill: TOOL_SELECTED,
        weak_bg_fill: TOOL_SELECTED,
        bg_stroke: Stroke::new(1.0, ACCENT),
        fg_stroke: Stroke::new(1.0, TEXT),
        corner_radius: CornerRadius::same(6),
        expansion: 0.0,
    };
    visuals.widgets.open = egui::style::WidgetVisuals {
        bg_fill: TOOL_SELECTED,
        weak_bg_fill: TOOL_SELECTED,
        bg_stroke: Stroke::new(1.0, TOOL_BORDER_SELECTED),
        fg_stroke: Stroke::new(1.0, TEXT),
        corner_radius: CornerRadius::same(6),
        expansion: 0.0,
    };

    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.visuals = visuals;

    style.text_styles.insert(TextStyle::Body, ui_font(BODY_SIZE));
    style.text_styles
        .insert(TextStyle::Button, ui_font(BODY_SIZE));
    style.text_styles.insert(TextStyle::Small, ui_font(SMALL_SIZE));
    style.text_styles
        .insert(TextStyle::Heading, ui_font(HEADING_SIZE));

    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(9.0, 4.0);
    style.spacing.interact_size = Vec2::new(28.0, 24.0);
    style.spacing.slider_width = 110.0;
    style.spacing.combo_width = 100.0;
    style.spacing.indent = 14.0;
    style.spacing.window_margin = Margin::same(12);
    style.spacing.menu_margin = Margin::same(8);

    ctx.set_style_of(egui::Theme::Dark, style);
    ctx.set_theme(egui::Theme::Dark);
}
