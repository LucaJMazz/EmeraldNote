//! Settings: keyboard shortcuts and app preferences.
//!
//! Stored in ~/Notes/.settings.json as JSON. Users can edit this file directly.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use eframe::egui::Color32;
use crate::serde_helpers::{deserialize_color32, serialize_color32, deserialize_color_vec, serialize_color_vec};

/// The settings file path.
fn settings_path() -> PathBuf {
    crate::storage::notes_root().join(".settings.json")
}

/// A keyboard shortcut: key + optional modifiers.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Shortcut {
    pub key: String, // e.g. "P", "1", "Space", "Z"
    pub ctrl: bool,  // Control / Cmd
    pub shift: bool,
    pub alt: bool,  // Option
    pub meta: bool, // Cmd on Mac (same as ctrl in egui)
}

impl Shortcut {
    /// Create a shortcut from a key string and modifier flags.
    /// The key should be in the format that `egui::Key::from_name` understands
    /// (e.g. "Space", "Backspace", "Delete", "A", "F1").
    pub fn new(key: &str, ctrl: bool, shift: bool, alt: bool, meta: bool) -> Self {
        Self {
            key: key.to_string(),
            ctrl,
            shift,
            alt,
            meta,
        }
    }

    /// Parse a human-readable string like "Cmd+P" or "Shift+Delete".
    #[allow(dead_code)]
    pub fn parse(s: &str) -> Option<Self> {
        let ctrl = false;
        let mut shift = false;
        let mut alt = false;
        let mut meta = false;
        let mut key = String::new();

        for part in s.split('+') {
            let part = part.trim().to_lowercase();
            match part.as_str() {
                "ctrl" | "control" | "cmd" | "command" | "meta" => meta = true,
                "shift" => shift = true,
                "alt" | "option" => alt = true,
                _ => key = part.to_uppercase(),
            }
        }

        if key.is_empty() {
            return None;
        }

        Some(Self {
            key,
            ctrl,
            shift,
            alt,
            meta,
        })
    }

    /// Format as a human-readable string.
    pub fn display(&self) -> String {
        let mut parts = Vec::new();
        if self.meta {
            parts.push("Cmd".to_string());
        }
        if self.ctrl {
            parts.push("Ctrl".to_string());
        }
        if self.shift {
            parts.push("Shift".to_string());
        }
        if self.alt {
            parts.push("Alt".to_string());
        }
        // Show "[" rather than "OpenBracket" when the key has a printable symbol.
        let key = eframe::egui::Key::from_name(&self.key)
            .map(|key| key.symbol_or_name().to_string())
            .unwrap_or_else(|| self.key.clone());
        parts.push(key);
        parts.join("+")
    }

    /// Check if this shortcut matches the current input state.
    ///
    /// All modifiers must match exactly: a shortcut with no Shift must not
    /// fire when Shift is held. That matters for pairs like Cmd+Z / Cmd+Shift+Z
    /// (undo / redo) and, more importantly, for bare tool keys such as V,
    /// which must not steal Cmd+V from the clipboard.
    pub fn matches(&self, input: &eframe::egui::InputState) -> bool {
        let key = eframe::egui::Key::from_name(&self.key);
        if key.is_none() {
            return false;
        }
        let key = key.unwrap();

        if !input.key_pressed(key) {
            return false;
        }

        modifiers_match(self, input.modifiers)
    }
}

/// Do the pressed modifiers match a shortcut exactly?
///
/// On macOS the Cmd key is `mac_cmd` (and also sets egui's cross-platform
/// `command` flag); Control is a separate modifier. Treating them separately
/// is what lets Cmd+C be Copy while a bare C stays a tool shortcut.
pub fn modifiers_match(shortcut: &Shortcut, mods: eframe::egui::Modifiers) -> bool {
    #[cfg(target_os = "macos")]
    let (cmd, ctrl) = (mods.mac_cmd, mods.ctrl);
    #[cfg(not(target_os = "macos"))]
    let (cmd, ctrl) = (mods.ctrl, false);

    shortcut.meta == cmd
        && shortcut.ctrl == ctrl
        && shortcut.shift == mods.shift
        && shortcut.alt == mods.alt
}

/// All available actions that can have shortcuts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    // Tools
    ToolPen,
    ToolSelect,
    ToolText,
    ToolEraser,
    ToolEyedropper,
    ToolZoom,
    ToolLasso,
    // Brush
    BrushSmaller,
    BrushBigger,
    // Shape tools
    ShapeLine,
    ShapeDashedLine,
    ShapeDottedLine,
    ShapeArrow,
    ShapeDoubleArrow,
    ShapeRectangle,
    ShapeEllipse,
    ShapeAxes,
    // Other
    Calculator,
    Copy,
    Paste,
    Undo,
    Redo,
    ResetZoom,
    Delete,
    Pan,
    Zoom,
}

impl Action {
    /// All actions, in a logical order for the settings UI.
    pub const ALL: [Self; 25] = [
        Self::ToolPen,
        Self::ToolSelect,
        Self::ToolText,
        Self::ToolEraser,
        Self::ToolEyedropper,
        Self::ToolZoom,
        Self::BrushSmaller,
        Self::BrushBigger,
        Self::ShapeLine,
        Self::ShapeDashedLine,
        Self::ShapeDottedLine,
        Self::ShapeArrow,
        Self::ShapeDoubleArrow,
        Self::ShapeRectangle,
        Self::ShapeEllipse,
        Self::ShapeAxes,
        Self::Calculator,
        Self::Copy,
        Self::Paste,
        Self::Undo,
        Self::Redo,
        Self::ResetZoom,
        Self::Delete,
        Self::Pan,
        Self::Zoom,
    ];

    /// Human-readable label.
    pub fn label(&self) -> &'static str {
        match self {
            Self::ToolPen => "Pen tool",
            Self::ToolSelect => "Select tool",
            Self::ToolText => "Text tool",
            Self::ToolEraser => "Eraser tool",
            Self::ToolEyedropper => "Eyedropper tool (hold)",
            Self::ToolZoom => "Zoom tool (click+drag)",
            Self::ToolLasso => "Lasso tool",
            Self::BrushSmaller => "Brush size down",
            Self::BrushBigger => "Brush size up",
            Self::ShapeLine => "Line shape",
            Self::ShapeDashedLine => "Dashed line shape",
            Self::ShapeDottedLine => "Dotted line shape",
            Self::ShapeArrow => "Arrow shape",
            Self::ShapeDoubleArrow => "Double arrow shape",
            Self::ShapeRectangle => "Rectangle shape",
            Self::ShapeEllipse => "Ellipse/Circle shape",
            Self::ShapeAxes => "X/Y axes shape",
            Self::Calculator => "Calculator",
            Self::Copy => "Copy",
            Self::Paste => "Paste",
            Self::Undo => "Undo",
            Self::Redo => "Redo",
            Self::ResetZoom => "Reset zoom (100%)",
            Self::Delete => "Delete selection",
            Self::Pan => "Pan (hold)",
            Self::Zoom => "Zoom (hold + drag)",
        }
    }

    /// Default shortcut for this action.
    pub fn default_shortcut(&self) -> Option<Shortcut> {
        match self {
            Self::ToolPen => Some(Shortcut::new("P", false, false, false, true)), // Cmd+P
            Self::ToolSelect => Some(Shortcut::new("V", false, false, false, false)), // V
            Self::ToolText => Some(Shortcut::new("T", false, false, false, true)), // Cmd+T
            Self::ToolEraser => Some(Shortcut::new("E", false, false, false, true)), // Cmd+E
            Self::ToolEyedropper => Some(Shortcut::new("I", false, false, false, false)), // I (hold)
            Self::ToolZoom => Some(Shortcut::new("Z", false, false, false, false)), // Z (bare)
            Self::ToolLasso => Some(Shortcut::new("L", false, false, false, true)), // Cmd+L
            Self::BrushSmaller => Some(Shortcut::new("[", false, false, false, false)), // [
            Self::BrushBigger => Some(Shortcut::new("]", false, false, false, false)), // ]
            Self::ShapeLine => Some(Shortcut::new("1", false, false, false, true)), // Cmd+1
            Self::ShapeDashedLine => Some(Shortcut::new("2", false, false, false, true)),
            Self::ShapeDottedLine => Some(Shortcut::new("3", false, false, false, true)),
            Self::ShapeArrow => Some(Shortcut::new("4", false, false, false, true)),
            Self::ShapeDoubleArrow => Some(Shortcut::new("5", false, false, false, true)),
            Self::ShapeRectangle => Some(Shortcut::new("R", false, false, false, true)),
            // Cmd+C is reserved for Copy, so the ellipse tool uses Cmd+O.
            Self::ShapeEllipse => Some(Shortcut::new("O", false, false, false, true)),
            Self::ShapeAxes => Some(Shortcut::new("X", false, false, false, true)),
            Self::Calculator => Some(Shortcut::new("C", false, false, false, false)), // C (bare)
            Self::Copy => Some(Shortcut::new("C", false, false, false, true)),       // Cmd+C
            Self::Paste => Some(Shortcut::new("V", false, false, false, true)),      // Cmd+V
            Self::Undo => Some(Shortcut::new("Z", false, false, false, true)),       // Cmd+Z
            Self::Redo => Some(Shortcut::new("Z", false, true, false, true)),        // Cmd+Shift+Z
            Self::ResetZoom => Some(Shortcut::new("0", false, false, false, true)),  // Cmd+0
            Self::Delete => {
                #[cfg(target_os = "macos")]
                {
                    Some(Shortcut::new("Backspace", false, false, false, false))
                }
                #[cfg(not(target_os = "macos"))]
                {
                    Some(Shortcut::new("Delete", false, false, false, false))
                }
            } // Delete/Backspace key
            Self::Pan => Some(Shortcut::new("Space", false, false, false, false)),   // Space (hold)
            Self::Zoom => Some(Shortcut::new("Z", false, false, false, false)),      // Z (hold)
        }
    }

    /// The tool this action activates (if any).
    pub fn tool(&self) -> Option<crate::app::Tool> {
        use crate::app::Tool;
        use crate::shape::ShapeKind;
        match self {
            Self::ToolPen => Some(Tool::Pen),
            Self::ToolSelect => Some(Tool::Select),
            Self::ToolText => Some(Tool::Text),
            Self::ToolEraser => Some(Tool::Eraser),
            Self::ToolEyedropper => Some(Tool::Eyedropper),
            Self::ToolZoom => Some(Tool::Zoom),
            Self::ToolLasso => None, // Removed: Lasso is now part of Select tool
            Self::ShapeLine => Some(Tool::Shape(ShapeKind::Line)),
            Self::ShapeDashedLine => Some(Tool::Shape(ShapeKind::DashedLine)),
            Self::ShapeDottedLine => Some(Tool::Shape(ShapeKind::DottedLine)),
            Self::ShapeArrow => Some(Tool::Shape(ShapeKind::Arrow)),
            Self::ShapeDoubleArrow => Some(Tool::Shape(ShapeKind::DoubleArrow)),
            Self::ShapeRectangle => Some(Tool::Shape(ShapeKind::Rectangle)),
            Self::ShapeEllipse => Some(Tool::Shape(ShapeKind::Ellipse)),
            Self::ShapeAxes => Some(Tool::Shape(ShapeKind::Axes)),
            _ => None,
        }
    }
}

/// All application settings.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    /// Keyboard shortcuts: action -> shortcut.
    #[serde(default = "default_shortcuts")]
    pub shortcuts: HashMap<Action, Shortcut>,

    /// Whether to show the shortcut hints in tooltips.
    #[serde(default = "default_true")]
    pub show_shortcut_hints: bool,

    /// Auto-save interval in seconds.
    #[serde(default = "default_autosave_interval")]
    pub autosave_interval_secs: f32,

    /// Brush diameter in page units (1 page unit = 1 screen point at 100% zoom).
    #[serde(default = "default_brush_size")]
    pub brush_size: f32,

    /// How strongly pen pressure changes the line width.
    /// 0.0 = pressure barely matters, 1.0 = light touches are thin.
    #[serde(default = "default_brush_pressure")]
    pub brush_pressure: f32,

    /// Alias for brush_pressure (used in toolbar).
    #[serde(skip)]
    pub brush_sensitivity: f32,

    /// Default text size for new text boxes (pt).
    #[serde(default = "default_text_size")]
    pub text_size_for_new: f32,

    /// Default font family for new text boxes.
    #[serde(default = "default_text_font")]
    pub text_font_for_new: crate::fonts::TextFontFamily,

    /// Default text colour for new text boxes.
    #[serde(default = "default_text_colour", serialize_with = "serialize_color32", deserialize_with = "deserialize_color32")]
    pub text_colour_for_new: Color32,

    /// Primary (foreground) brush colour.
    #[serde(default = "default_primary_color", serialize_with = "serialize_color32", deserialize_with = "deserialize_color32")]
    pub primary_color: Color32,

    /// Secondary (background) brush colour.
    #[serde(default = "default_secondary_color", serialize_with = "serialize_color32", deserialize_with = "deserialize_color32")]
    pub secondary_color: Color32,

    /// Which colour is currently selected for editing: 0 = primary, 1 = secondary.
    #[serde(default)]
    pub selected_color_index: usize,

    /// Recently used colours (max 10).
    #[serde(default, serialize_with = "serialize_color_vec", deserialize_with = "deserialize_color_vec")]
    pub recent_colors: Vec<Color32>,

    /// Custom swatches saved by the user.
    #[serde(default, serialize_with = "serialize_color_vec", deserialize_with = "deserialize_color_vec")]
    pub custom_swatches: Vec<Color32>,
}

fn default_true() -> bool {
    true
}

fn default_autosave_interval() -> f32 {
    2.0
}

fn default_brush_size() -> f32 {
    6.0
}

fn default_brush_pressure() -> f32 {
    0.7
}

fn default_primary_color() -> Color32 {
    // Light emerald green - visible on dark page
    Color32::from_rgb(90, 220, 170)
}

fn default_secondary_color() -> Color32 {
    // Dark charcoal - visible on light page
    Color32::from_rgb(40, 40, 40)
}

fn default_text_size() -> f32 {
    22.0
}

fn default_text_font() -> crate::fonts::TextFontFamily {
    crate::fonts::TextFontFamily::Sans
}

fn default_text_colour() -> Color32 {
    // Light grey for new text
    Color32::from_gray(232)
}

fn default_shortcuts() -> HashMap<Action, Shortcut> {
    let mut map = HashMap::new();
    for action in Action::ALL {
        if let Some(sc) = action.default_shortcut() {
            map.insert(action, sc);
        }
    }
    map
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            shortcuts: default_shortcuts(),
            show_shortcut_hints: true,
            autosave_interval_secs: 2.0,
            brush_size: default_brush_size(),
            brush_pressure: default_brush_pressure(),
            brush_sensitivity: default_brush_pressure(),
            text_size_for_new: default_text_size(),
            text_font_for_new: default_text_font(),
            text_colour_for_new: default_text_colour(),
            primary_color: default_primary_color(),
            secondary_color: default_secondary_color(),
            selected_color_index: 0,
            recent_colors: Vec::new(),
            custom_swatches: Vec::new(),
        }
    }
}

impl Settings {
    /// Load settings from disk, or return defaults.
    pub fn load() -> Self {
        let path = settings_path();
        if let Ok(data) = fs::read_to_string(&path) {
            if let Ok(settings) = serde_json::from_str::<Settings>(&data) {
                // Merge with defaults to pick up any new actions.
                let mut defaults = Settings::default();
                for (action, shortcut) in settings.shortcuts {
                    defaults.shortcuts.insert(action, shortcut);
                }
                defaults.show_shortcut_hints = settings.show_shortcut_hints;
                defaults.autosave_interval_secs = settings.autosave_interval_secs;
                defaults.brush_size = settings.brush_size.clamp(1.0, 200.0);
                defaults.brush_pressure = settings.brush_pressure.clamp(0.0, 1.0);
                defaults.brush_sensitivity = settings.brush_pressure.clamp(0.0, 1.0);
                defaults.text_size_for_new = settings.text_size_for_new.clamp(8.0, 144.0);
                defaults.text_font_for_new = settings.text_font_for_new;
                defaults.text_colour_for_new = settings.text_colour_for_new;
                defaults.primary_color = settings.primary_color;
                defaults.secondary_color = settings.secondary_color;
                defaults.selected_color_index = settings.selected_color_index.min(1);
                defaults.recent_colors = settings.recent_colors;
                defaults.custom_swatches = settings.custom_swatches;
                return defaults;
            }
        }
        Settings::default()
    }

    /// Save settings to disk (atomic write).
    pub fn save(&self) -> std::io::Result<()> {
        let path = settings_path();
        let json = serde_json::to_string_pretty(self)?;
        crate::storage::atomic_write(&path, json.as_bytes())
    }

    /// Get the shortcut for an action, or the default.
    pub fn get_shortcut(&self, action: Action) -> Option<Shortcut> {
        self.shortcuts.get(&action).cloned()
    }

    /// Turn the brush size, pressure and tilt into half the line width.
    ///
    /// With zero sensitivity the pressure value is ignored. With full
    /// sensitivity a light touch is nearly invisible and a hard press is the
    /// full brush size.
    pub fn brush_half_width(&self, pressure: f32, tilt: f32) -> f32 {
        let size = self.brush_size.clamp(1.0, 200.0);
        let sensitivity = self.brush_pressure.clamp(0.0, 1.0);
        let pressure = pressure.clamp(0.0, 1.0);
        let pressure_factor = 1.0 - sensitivity * (1.0 - pressure);
        (size * 0.5 * pressure_factor * (1.0 + 0.8 * tilt)).max(0.15)
    }

    /// Get the current line width for shapes (based on brush size).
    /// This is the full line width, matching the brush diameter.
    pub fn shape_line_width(&self) -> f32 {
        self.brush_size.clamp(1.0, 200.0)
    }

    /// Set a shortcut for an action.
    pub fn set_shortcut(&mut self, action: Action, shortcut: Option<Shortcut>) {
        if let Some(sc) = shortcut {
            self.shortcuts.insert(action, sc);
        } else {
            self.shortcuts.remove(&action);
        }
    }

    /// Reset an action to its default shortcut.
    #[allow(dead_code)]
    pub fn reset_shortcut(&mut self, action: Action) {
        self.shortcuts.remove(&action);
        if let Some(def) = action.default_shortcut() {
            self.shortcuts.insert(action, def);
        }
    }

    /// Reset all shortcuts to defaults.
    pub fn reset_all_shortcuts(&mut self) {
        self.shortcuts = default_shortcuts();
    }

    /// Get the currently selected color (primary or secondary).
    pub fn current_color(&self) -> Color32 {
        if self.selected_color_index == 0 {
            self.primary_color
        } else {
            self.secondary_color
        }
    }

    /// Set the currently selected color (primary or secondary).
    pub fn set_current_color(&mut self, color: Color32) {
        if self.selected_color_index == 0 {
            self.primary_color = color;
        } else {
            self.secondary_color = color;
        }
        // Add to recent colors
        self.add_recent_color(color);
    }

    /// Add a color to recent colors (max 10).
    pub fn add_recent_color(&mut self, color: Color32) {
        // Remove if already exists
        self.recent_colors.retain(|c| *c != color);
        self.recent_colors.insert(0, color);
        if self.recent_colors.len() > 10 {
            self.recent_colors.truncate(10);
        }
    }

    /// Add current color to custom swatches.
    pub fn add_custom_swatch(&mut self, color: Color32) {
        if !self.custom_swatches.contains(&color) {
            self.custom_swatches.push(color);
        }
    }

    /// Remove a custom swatch.
    pub fn remove_custom_swatch(&mut self, index: usize) {
        if index < self.custom_swatches.len() {
            self.custom_swatches.remove(index);
        }
    }
}

/// Check if a shortcut is currently pressed for an action.
/// Falls back to the action's default shortcut if no custom shortcut is set.
pub fn shortcut_pressed(
    input: &eframe::egui::InputState,
    settings: &Settings,
    action: Action,
) -> bool {
    let sc = settings
        .get_shortcut(action)
        .or_else(|| action.default_shortcut());
    if let Some(sc) = sc {
        sc.matches(input)
    } else {
        false
    }
}

/// Check if a key is currently held down (for pan/zoom hold shortcuts).
/// Falls back to the action's default shortcut if no custom shortcut is set.
pub fn shortcut_held(
    input: &eframe::egui::InputState,
    settings: &Settings,
    action: Action,
) -> bool {
    let sc = settings
        .get_shortcut(action)
        .or_else(|| action.default_shortcut());
    if let Some(sc) = sc {
        let key = eframe::egui::Key::from_name(&sc.key);
        if key.is_none() {
            return false;
        }
        let key = key.unwrap();

        if !input.key_down(key) {
            return false;
        }

        modifiers_match(&sc, input.modifiers)
    } else {
        false
    }
}

/// Like [`shortcut_held`], but Shift does not have to match. The eyedropper
/// uses Shift+click for the secondary colour, so pressing Shift must not end
/// the held tool.
pub fn shortcut_held_allow_shift(
    input: &eframe::egui::InputState,
    settings: &Settings,
    action: Action,
) -> bool {
    let sc = settings
        .get_shortcut(action)
        .or_else(|| action.default_shortcut());
    if let Some(sc) = sc {
        let Some(key) = eframe::egui::Key::from_name(&sc.key) else {
            return false;
        };
        if !input.key_down(key) {
            return false;
        }
        #[cfg(target_os = "macos")]
        let (cmd, ctrl) = (input.modifiers.mac_cmd, input.modifiers.ctrl);
        #[cfg(not(target_os = "macos"))]
        let (cmd, ctrl) = (input.modifiers.ctrl, false);
        sc.meta == cmd && sc.ctrl == ctrl && sc.alt == input.modifiers.alt
    } else {
        false
    }
}
