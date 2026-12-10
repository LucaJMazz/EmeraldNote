//! Sidebar: folders and pages on the left, with page customization on the right.
//!
//! The sidebar shows a tree: folders (subjects) containing pages. You can create,
//! rename, delete folders and pages. Clicking a page loads it. The bottom of the
//! sidebar has page settings (paper type, spacing, colors) that apply to the
//! currently loaded page.

use std::collections::HashSet;

use eframe::egui::{self, Context, Id, ScrollArea, TextEdit, Ui, Vec2};

use crate::paper::{Paper, PaperKind};
use crate::settings::{Action, Settings};
use crate::storage::{list_folders, list_pages};
use crate::updater::{self, UpdateStatus};

/// Messages the sidebar can send to the main app.
#[derive(Clone, PartialEq)]
#[allow(dead_code)]
pub enum SidebarAction {
    /// Load a specific page.
    LoadPage { folder_id: String, page_id: String },
    /// Create a new page in a folder.
    NewPage { folder_id: String },
    /// Delete a page.
    DeletePage { folder_id: String, page_id: String },
    /// Rename a page.
    RenamePage {
        folder_id: String,
        page_id: String,
        new_title: String,
    },
    /// Create a new folder.
    NewFolder {
        name: String,
        default_paper: Option<Paper>,
    },
    /// Delete a folder.
    DeleteFolder { folder_id: String },
    /// Rename a folder.
    RenameFolder { folder_id: String, new_name: String },
    /// Update the current page's paper settings.
    UpdatePaper(Paper),
    /// Update a folder's default paper.
    UpdateFolderDefaultPaper { folder_id: String, paper: Paper },
    /// Request to show the "new folder" dialog.
    ShowNewFolderDialog,
    /// Request to show the "new page" dialog.
    ShowNewPageDialog { folder_id: String },
    /// Request to show the settings dialog.
    ShowSettingsDialog,
    /// Update a shortcut for an action.
    UpdateShortcut {
        action: Action,
        shortcut: Option<crate::settings::Shortcut>,
    },
    /// Reset all shortcuts to defaults.
    ResetAllShortcuts,
    /// Run Sparkle's own user-initiated update check.
    CheckForUpdates,
    /// Open the colour picker for a specific target (page colour or line colour).
    OpenColorPicker { target: ColorPickerTarget },
}

/// Which colour the colour picker should edit when opened from sidebar.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ColorPickerTarget {
    PageColour,
    LineColour,
}

/// Which group of controls the side panel is showing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PanelSection {
    /// Folder and page tree.
    #[default]
    Folders,
    /// Paper settings for the open page.
    PageSettings,
    /// App settings.
    Settings,
}

impl PanelSection {
    /// Title shown at the top of the panel.
    pub fn title(self) -> &'static str {
        match self {
            PanelSection::Folders => "Folders",
            PanelSection::PageSettings => "Page Settings",
            PanelSection::Settings => "Settings",
        }
    }
}

/// What we're renaming (if any).
#[derive(Clone, PartialEq)]
pub enum RenameTarget {
    Folder(String),       // folder_id
    Page(String, String), // folder_id, page_id
}

/// A folder with its pages, for UI display.
#[derive(Clone)]
pub struct FolderUi {
    pub meta: crate::storage::FolderMeta,
    pub pages: Vec<crate::storage::PageMeta>,
    pub expanded: bool,
}

/// State for the sidebar UI.
pub struct SidebarState {
    /// All folders loaded from disk.
    pub folders: Vec<FolderUi>,
    /// Currently selected page (folder_id, page_id).
    pub selected_page: Option<(String, String)>,
    /// Currently expanded folder IDs.
    pub expanded_folders: HashSet<String>,
    /// Paper settings for the currently loaded page.
    pub current_paper: Paper,
    /// The folder ID of the currently loaded page (for saving paper changes).
    pub current_folder_id: Option<String>,
    /// The page ID of the currently loaded page.
    pub current_page_id: Option<String>,
    /// The title of the currently loaded page.
    pub current_page_title: String,
    /// Dialog state: showing "new folder" dialog?
    pub show_new_folder_dialog: bool,
    /// Dialog state: showing "new page" dialog for a folder?
    pub show_new_page_dialog: Option<String>,
    /// Dialog state: showing settings dialog?
    pub show_settings_dialog: bool,
    /// The action whose shortcut is being edited (if any).
    pub editing_shortcut: Option<Action>,
    /// Text buffer for new folder name.
    pub new_folder_name: String,
    /// Text buffer for new page title.
    pub new_page_title: String,
    /// Text buffer for rename.
    pub rename_buffer: String,
    /// What we're renaming (if any).
    pub renaming: Option<RenameTarget>,
    /// Auto-save timer for the current page.
    pub last_auto_save: std::time::Instant,
    /// Whether there are unsaved changes on the current page.
    pub dirty: bool,
}

impl Default for SidebarState {
    fn default() -> Self {
        Self {
            folders: Vec::new(),
            selected_page: None,
            expanded_folders: HashSet::new(),
            current_paper: Paper::default(),
            current_folder_id: None,
            current_page_id: None,
            current_page_title: "Untitled".to_string(),
            show_new_folder_dialog: false,
            show_new_page_dialog: None,
            show_settings_dialog: false,
            editing_shortcut: None,
            new_folder_name: String::new(),
            new_page_title: String::new(),
            rename_buffer: String::new(),
            renaming: None,
            last_auto_save: std::time::Instant::now(),
            dirty: false,
        }
    }
}

impl SidebarState {
    /// Reload folders and pages from disk.
    pub fn refresh(&mut self) {
        self.folders = list_folders()
            .into_iter()
            .map(|meta| {
                let expanded = self.expanded_folders.contains(&meta.id);
                let pages = list_pages(&meta.id);
                FolderUi {
                    meta,
                    pages,
                    expanded,
                }
            })
            .collect();
    }

    /// Show the sidebar UI. Returns any action the app should take.
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        ctx: &Context,
        settings: &Settings,
        section: PanelSection,
    ) -> Option<SidebarAction> {
        let mut action = None;

        // The panel scrolls; its background is painted by the app shell.
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(4.0);
                match section {
                    PanelSection::Folders => self.folders_panel(ui, &mut action),
                    PanelSection::PageSettings => self.page_settings_panel(ui, &mut action),
                    PanelSection::Settings => self.settings_panel(ui, &mut action),
                }
            });

        // Dialogs (render on top).
        if self.show_new_folder_dialog {
            if let Some(a) = self.new_folder_dialog(ctx) {
                action = Some(a);
            }
        }
        if let Some(folder_id) = &self.show_new_page_dialog.clone() {
            if let Some(a) = self.new_page_dialog(ctx, folder_id) {
                action = Some(a);
            }
        }
        if let Some(target) = &self.renaming.clone() {
            if let Some(a) = self.rename_dialog(ctx, target) {
                action = Some(a);
            }
        }
        if self.show_settings_dialog {
            if let Some(a) = self.settings_dialog(ctx, settings) {
                action = Some(a);
            }
        }

        action
    }

    /// The folder and page tree.
    fn folders_panel(&mut self, ui: &mut Ui, action: &mut Option<SidebarAction>) {
        ui.heading("Folders");
        ui.add_space(8.0);

        // Kept for now; the right-click menu replaces this in the Folders stage.
        if ui.button("+ New Folder").clicked() {
            self.show_new_folder_dialog = true;
            self.new_folder_name = String::new();
        }
        ui.add_space(8.0);

        // We need to handle the folder list without borrowing self mutably
        // while also mutating individual folders. We'll collect the indices
        // of folders that need expansion changes, then apply them after.
        let mut expand_changes = Vec::new();
        let mut rename_requests = Vec::new();
        let mut action_from_loop = None;

        for i in 0..self.folders.len() {
            let folder_id = self.folders[i].meta.id.clone();
            let is_selected = self
                .selected_page
                .as_ref()
                .map(|(f, _)| f == &folder_id)
                .unwrap_or(false);
            let expanded = self.folders[i].expanded;

            // Folder header with expand/collapse.
            let _header_response = ui.horizontal(|ui| {
                // Chevron icon: no button outline, just the icon.
                // Drawn slightly wider, in ICON color, brighter on hover.
                let chevron_size = 14.0;
                let (chevron_rect, chevron_response) = ui.allocate_exact_size(
                    egui::Vec2::new(chevron_size, chevron_size),
                    egui::Sense::click(),
                );
                let is_hovered = chevron_response.hovered();
                let color = if is_hovered {
                    egui::Color32::from_rgb(0xC0, 0xC0, 0xC0) // brighter on hover
                } else {
                    crate::theme::ICON // #9C9C9C
                };
                let center = chevron_rect.center();
                let half_w = chevron_size * 0.35;
                let half_h = chevron_size * 0.25;
                if expanded {
                    // Down chevron (v)
                    ui.painter().add(egui::Shape::convex_polygon(
                        vec![
                            center + egui::Vec2::new(-half_w, -half_h),
                            center + egui::Vec2::new(half_w, -half_h),
                            center + egui::Vec2::new(0.0, half_h),
                        ],
                        color,
                        egui::Stroke::NONE,
                    ));
                } else {
                    // Right chevron (>)
                    ui.painter().add(egui::Shape::convex_polygon(
                        vec![
                            center + egui::Vec2::new(-half_w, -half_h),
                            center + egui::Vec2::new(half_w, 0.0),
                            center + egui::Vec2::new(-half_w, half_h),
                        ],
                        color,
                        egui::Stroke::NONE,
                    ));
                }
                if chevron_response.clicked() {
                    expand_changes.push((i, !expanded));
                }

                let name_response = ui.selectable_label(is_selected, &self.folders[i].meta.name);

                // Context menu on the folder name.
                name_response.context_menu(|ui| {
                    if ui.button("Rename").clicked() {
                        rename_requests.push(RenameTarget::Folder(folder_id.clone()));
                        ui.close();
                    }
                    if ui.button("Delete").clicked() {
                        action_from_loop = Some(SidebarAction::DeleteFolder {
                            folder_id: folder_id.clone(),
                        });
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Set as default paper").clicked() {
                        action_from_loop = Some(SidebarAction::UpdateFolderDefaultPaper {
                            folder_id: folder_id.clone(),
                            paper: self.current_paper.clone(),
                        });
                        ui.close();
                    }
                });

                // Double-click to rename.
                if name_response.double_clicked() {
                    rename_requests.push(RenameTarget::Folder(folder_id.clone()));
                }
            });

            // Pages inside the folder.
            if expanded {
                ui.indent("folder_pages", |ui| {
                    for page in &self.folders[i].pages {
                        let is_this_page = self
                            .selected_page
                            .as_ref()
                            .map(|(f, p)| f == &folder_id && p == &page.id)
                            .unwrap_or(false);

                        let page_label = if page.title.is_empty() {
                            "Untitled"
                        } else {
                            &page.title
                        };
                        let response = ui.selectable_label(is_this_page, page_label);

                        // Context menu on the page name.
                        response.context_menu(|ui| {
                            if ui.button("Rename").clicked() {
                                rename_requests.push(RenameTarget::Page(
                                    folder_id.clone(),
                                    page.id.clone(),
                                ));
                                ui.close();
                            }
                            if ui.button("Delete").clicked() {
                                action_from_loop = Some(SidebarAction::DeletePage {
                                    folder_id: folder_id.clone(),
                                    page_id: page.id.clone(),
                                });
                                ui.close();
                            }
                        });

                        // Single click to open (load) the page.
                        if response.clicked() && !is_this_page {
                            action_from_loop = Some(SidebarAction::LoadPage {
                                folder_id: folder_id.clone(),
                                page_id: page.id.clone(),
                            });
                        }
                        // Double click to rename (same as folders).
                        if response.double_clicked() {
                            rename_requests.push(RenameTarget::Page(
                                folder_id.clone(),
                                page.id.clone(),
                            ));
                        }
                    }

                    // "New page" button at bottom of folder (kept for now).
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        if ui.small_button("+ New Page").clicked() {
                            action_from_loop = Some(SidebarAction::ShowNewPageDialog {
                                folder_id: folder_id.clone(),
                            });
                        }
                    });
                });
            }
        }

        // Apply expand changes.
        for (i, expanded) in expand_changes {
            if i < self.folders.len() {
                self.folders[i].expanded = expanded;
                let folder_id = self.folders[i].meta.id.clone();
                if expanded {
                    self.expanded_folders.insert(folder_id);
                } else {
                    self.expanded_folders.remove(&folder_id);
                }
            }
        }

        // Apply rename requests (only one at a time).
        if let Some(target) = rename_requests.first() {
            self.start_rename(target.clone());
        }

        if let Some(a) = action_from_loop {
            *action = Some(a);
        }
    }

    /// Paper settings for the page that is currently open.
    fn page_settings_panel(&mut self, ui: &mut Ui, action: &mut Option<SidebarAction>) {
        ui.heading("Page Settings");
        ui.add_space(8.0);

        if self.current_page_id.is_some() {
            // Paper texture dropdown.
            ui.label("Paper Texture");
            egui::ComboBox::from_id_salt("sidebar_paper_kind")
                .selected_text(self.current_paper.kind.label())
                .show_ui(ui, |ui| {
                    for kind in PaperKind::ALL {
                        if ui
                            .selectable_value(&mut self.current_paper.kind, kind, kind.label())
                            .clicked()
                        {
                            *action = Some(SidebarAction::UpdatePaper(self.current_paper.clone()));
                        }
                    }
                });
            ui.add_space(6.0);

            // Line spacing slider.
            ui.label("Line Spacing");
            let mut spacing = self.current_paper.spacing;
            // The side panel is narrow, so keep the slider track short enough
            // that its value box is not clipped on the right.
            ui.spacing_mut().slider_width = 84.0;
            ui.spacing_mut().slider_rail_height = 3.0;
            let spacing_changed = ui
                .scope(|ui| {
                    // The global inactive fill is the panel colour, which would
                    // make the rail invisible. Brighten it only around this slider.
                    ui.visuals_mut().widgets.inactive.bg_fill = crate::theme::FIELD_BORDER;
                    ui.add(egui::Slider::new(&mut spacing, 16.0..=64.0))
                        .changed()
                })
                .inner;
            if spacing_changed {
                self.current_paper.spacing = spacing;
                *action = Some(SidebarAction::UpdatePaper(self.current_paper.clone()));
            }
            ui.add_space(6.0);

            // Line thickness slider.
            ui.label("Line Thickness");
            let mut thickness = self.current_paper.line_thickness;
            let thickness_changed = ui
                .scope(|ui| {
                    ui.visuals_mut().widgets.inactive.bg_fill = crate::theme::FIELD_BORDER;
                    ui.add(egui::Slider::new(&mut thickness, 0.5..=4.0).suffix("pt"))
                        .changed()
                })
                .inner;
            if thickness_changed {
                self.current_paper.line_thickness = thickness;
                *action = Some(SidebarAction::UpdatePaper(self.current_paper.clone()));
            }
            ui.add_space(6.0);

            // Line colour picker.
            ui.label("Line Colour");
            let line_rect = ui
                .allocate_response(egui::vec2(24.0, 24.0), egui::Sense::click())
                .rect;
            ui.painter()
                .rect_filled(line_rect, 4.0, self.current_paper.line_color);
            ui.painter().rect_stroke(
                line_rect,
                4.0,
                egui::Stroke::new(1.0, crate::theme::FIELD_BORDER),
                egui::StrokeKind::Middle,
            );
            if ui
                .interact(line_rect, ui.scope_id().with("line_color_box"), egui::Sense::click())
                .clicked()
            {
                *action = Some(SidebarAction::OpenColorPicker {
                    target: ColorPickerTarget::LineColour,
                });
            }
            ui.add_space(6.0);

            // Page background colour picker.
            ui.label("Page Colour");
            let bg_rect = ui
                .allocate_response(egui::vec2(24.0, 24.0), egui::Sense::click())
                .rect;
            ui.painter()
                .rect_filled(bg_rect, 4.0, self.current_paper.background);
            ui.painter().rect_stroke(
                bg_rect,
                4.0,
                egui::Stroke::new(1.0, crate::theme::FIELD_BORDER),
                egui::StrokeKind::Middle,
            );
            if ui
                .interact(bg_rect, ui.scope_id().with("bg_color_box"), egui::Sense::click())
                .clicked()
            {
                *action = Some(SidebarAction::OpenColorPicker {
                    target: ColorPickerTarget::PageColour,
                });
            }

            ui.add_space(10.0);
            if ui.button("Reset to Defaults").clicked() {
                self.current_paper = Paper::default();
                *action = Some(SidebarAction::UpdatePaper(self.current_paper.clone()));
            }
            ui.add_space(4.0);

            if let Some(folder_id) = &self.current_folder_id {
                if ui.button("Set as Page Default").clicked() {
                    *action = Some(SidebarAction::UpdateFolderDefaultPaper {
                        folder_id: folder_id.clone(),
                        paper: self.current_paper.clone(),
                    });
                }
            }
        }
    }

    /// App-wide settings. The shortcut editor itself opens as a window.
    fn settings_panel(&mut self, ui: &mut Ui, action: &mut Option<SidebarAction>) {
        ui.heading("Settings");
        ui.add_space(8.0);

        if ui.button("Keyboard Shortcuts").clicked() {
            *action = Some(SidebarAction::ShowSettingsDialog);
        }
        ui.add_space(4.0);

        if ui.button("Reset All Shortcuts").clicked() {
            *action = Some(SidebarAction::ResetAllShortcuts);
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        if ui.button("Check for Updates").clicked() {
            *action = Some(SidebarAction::CheckForUpdates);
        }
        // The result of the last check stays visible so the user does not have
        // to guess what happened. Sparkle still shows its own window for
        // checking, up-to-date, and update-available states.
        match updater::status() {
            UpdateStatus::Idle => {}
            UpdateStatus::Checking => {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Checking...");
                });
            }
            UpdateStatus::UpToDate { version } => {
                ui.add_space(4.0);
                ui.label(format!("You're up to date (version {version})"));
            }
            UpdateStatus::UpdateAvailable { version } => {
                ui.add_space(4.0);
                ui.label(format!(
                    "Version {version} is available. Use the update window to download it."
                ));
            }
            UpdateStatus::Failed { message } => {
                ui.add_space(4.0);
                ui.label(message);
            }
        }
    }

    fn start_rename(&mut self, target: RenameTarget) {
        self.rename_buffer = match &target {
            RenameTarget::Folder(id) => self
                .folders
                .iter()
                .find(|f| &f.meta.id == id)
                .map(|f| f.meta.name.clone())
                .unwrap_or_default(),
            RenameTarget::Page(fid, pid) => self
                .folders
                .iter()
                .find(|f| &f.meta.id == fid)
                .and_then(|f| f.pages.iter().find(|p| &p.id == pid))
                .map(|p| p.title.clone())
                .unwrap_or_default(),
        };
        self.renaming = Some(target);
    }

    fn rename_dialog(&mut self, ctx: &Context, target: &RenameTarget) -> Option<SidebarAction> {
        let mut action = None;
        let mut close = false;

        egui::Window::new("Rename")
            .id(Id::unique("rename_dialog"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.add_space(8.0);
                ui.label(match target {
                    RenameTarget::Folder(_) => "Folder name:",
                    RenameTarget::Page(_, _) => "Page title:",
                });
                let response =
                    ui.add(TextEdit::singleline(&mut self.rename_buffer).desired_width(200.0));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("OK").clicked()
                        || response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    {
                        match target {
                            RenameTarget::Folder(folder_id) => {
                                action = Some(SidebarAction::RenameFolder {
                                    folder_id: folder_id.clone(),
                                    new_name: self.rename_buffer.clone(),
                                });
                            }
                            RenameTarget::Page(folder_id, page_id) => {
                                action = Some(SidebarAction::RenamePage {
                                    folder_id: folder_id.clone(),
                                    page_id: page_id.clone(),
                                    new_title: self.rename_buffer.clone(),
                                });
                            }
                        }
                        close = true;
                    }
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                });
                ui.add_space(8.0);
            });

        if close {
            self.renaming = None;
        }

        action
    }

    fn new_folder_dialog(&mut self, ctx: &Context) -> Option<SidebarAction> {
        let mut action = None;
        let mut close = false;

        egui::Window::new("New Folder")
            .id(Id::unique("new_folder_dialog"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.add_space(8.0);
                ui.label("Folder name (subject):");
                let response =
                    ui.add(TextEdit::singleline(&mut self.new_folder_name).desired_width(200.0));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Create").clicked()
                        || response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    {
                        if !self.new_folder_name.trim().is_empty() {
                            action = Some(SidebarAction::NewFolder {
                                name: self.new_folder_name.trim().to_string(),
                                default_paper: None,
                            });
                        }
                        close = true;
                    }
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                });
                ui.add_space(8.0);
            });

        if close {
            self.show_new_folder_dialog = false;
        }

        action
    }

    fn new_page_dialog(&mut self, ctx: &Context, folder_id: &str) -> Option<SidebarAction> {
        let mut action = None;
        let mut close = false;

        egui::Window::new("New Page")
            .id(Id::unique("new_page_dialog"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.add_space(8.0);
                ui.label("Page title:");
                let response =
                    ui.add(TextEdit::singleline(&mut self.new_page_title).desired_width(200.0));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Create").clicked()
                        || response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    {
                        // The title is handled in the app after creation
                        action = Some(SidebarAction::NewPage {
                            folder_id: folder_id.to_string(),
                        });
                        close = true;
                    }
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                });
                ui.add_space(8.0);
            });

        if close {
            self.show_new_page_dialog = None;
        }

        action
    }

    /// Settings dialog with keyboard shortcut editor.
    fn settings_dialog(&mut self, ctx: &Context, settings: &Settings) -> Option<SidebarAction> {
        let mut action = None;
        let mut close = false;

        // Compute the height from the current app window every frame.  A new
        // id plus a fixed size means egui cannot restore an old remembered
        // height from an earlier run.  Keep a sensible minimum but allow the
        // dialog to grow with large windows (and never exceed the viewport by
        // more than the title bar/margins need).
        let viewport_rect = ctx.input(|i| i.viewport_rect());
        let max_height = (viewport_rect.height() - 80.0).max(320.0);
        let window_height = (viewport_rect.height() * 0.6).clamp(320.0, max_height);

        egui::Window::new("Settings")
            .id(Id::unique("settings_dialog_v3"))
            .collapsible(false)
            .resizable(false)
            .fixed_size(Vec2::new(520.0, window_height))
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                // Reserve space for the bottom buttons
                let button_height = 36.0;
                let spacing = 16.0;
                let reserved_height = button_height + spacing + 24.0;

                ui.add_space(8.0);
                ui.heading("Keyboard Shortcuts");
                ui.add_space(4.0);
                ui.label("Click a shortcut, then press a key or combination (e.g. Shift+L, Cmd+Alt+1). Escape cancels.");
                ui.add_space(8.0);

                // Use the remaining space for the scroll area
                let available_height = ui.available_height().max(100.0) - reserved_height;

                egui::ScrollArea::vertical()
                    .max_height(available_height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        // Tool shortcuts
                        ui.strong("Tools");
                        ui.add_space(4.0);
                        for act in [
                            Action::ToolPen,
                            Action::ToolSelect,
                            Action::ToolText,
                            Action::ToolEraser,
                            Action::ToolEyedropper,
                            Action::ToolZoom,
                            Action::ToolShape,
                        ] {
                            self.shortcut_row(ui, act, &mut action, settings);
                        }

                        ui.add_space(12.0);
                        // Brush shortcuts
                        ui.strong("Brush");
                        ui.add_space(4.0);
                        for act in [Action::BrushSmaller, Action::BrushBigger] {
                            self.shortcut_row(ui, act, &mut action, settings);
                        }

                        ui.add_space(12.0);
                        // Shape shortcuts
                        ui.strong("Shapes");
                        ui.add_space(4.0);
                        for act in [
                            Action::ShapeLine,
                            Action::ShapeDashedLine,
                            Action::ShapeDottedLine,
                            Action::ShapeArrow,
                            Action::ShapeDoubleArrow,
                            Action::ShapeRectangle,
                            Action::ShapeEllipse,
                            Action::ShapeAxes,
                        ] {
                            self.shortcut_row(ui, act, &mut action, settings);
                        }

                        ui.add_space(12.0);
                        // Import shortcuts
                        ui.strong("Import");
                        ui.add_space(4.0);
                        for act in [Action::ImportPdf, Action::ImportImage] {
                            self.shortcut_row(ui, act, &mut action, settings);
                        }

                        ui.add_space(12.0);
                        // Page/Folder navigation
                        ui.strong("Pages & Folders");
                        ui.add_space(4.0);
                        for act in [
                            Action::OpenPage1,
                            Action::OpenPage2,
                            Action::OpenPage3,
                            Action::OpenPage4,
                            Action::OpenPage5,
                            Action::OpenPage6,
                            Action::OpenPage7,
                            Action::OpenPage8,
                            Action::OpenPage9,
                            Action::OpenFolder1,
                            Action::OpenFolder2,
                            Action::OpenFolder3,
                            Action::OpenFolder4,
                            Action::OpenFolder5,
                            Action::OpenFolder6,
                            Action::OpenFolder7,
                            Action::OpenFolder8,
                            Action::OpenFolder9,
                        ] {
                            self.shortcut_row(ui, act, &mut action, settings);
                        }

                        ui.add_space(12.0);
                        // Other shortcuts
                        ui.strong("Other");
                        ui.add_space(4.0);
                        for act in [
                            Action::Calculator,
                            Action::Undo,
                            Action::Redo,
                            Action::ResetZoom,
                            Action::Delete,
                            Action::Pan,
                            Action::Zoom,
                        ] {
                            self.shortcut_row(ui, act, &mut action, settings);
                        }
                    });

                // Bottom buttons - always visible
                ui.add_space(spacing);
                ui.separator();
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Reset All to Defaults").clicked() {
                        action = Some(SidebarAction::ResetAllShortcuts);
                    }
                    if ui.button("Close").clicked() {
                        close = true;
                    }
                });
                ui.add_space(8.0);
            });

        if close {
            self.show_settings_dialog = false;
            self.editing_shortcut = None;
        }

        action
    }

    /// Render one row in the shortcut editor.
    fn shortcut_row(
        &mut self,
        ui: &mut Ui,
        action: Action,
        action_out: &mut Option<SidebarAction>,
        settings: &Settings,
    ) {
        // Show the effective shortcut (custom or default).
        let current = settings
            .get_shortcut(action)
            .or_else(|| action.default_shortcut());
        let display = current
            .as_ref()
            .map(|s| s.display())
            .unwrap_or_else(|| "unset".to_string());
        let is_custom = settings.get_shortcut(action).is_some();

        // Check for conflicts: does any other action use the same shortcut?
        let conflict_action = if let Some(sc) = current.as_ref() {
            Action::ALL.iter().find(|&&other| {
                other != action
                    && settings
                        .get_shortcut(other)
                        .or_else(|| other.default_shortcut())
                        .map(|other_sc| other_sc == *sc)
                        .unwrap_or(false)
            })
        } else {
            None
        };

        ui.horizontal(|ui| {
            ui.label(action.label());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Button to reset to default (only shown if custom shortcut exists).
                if is_custom {
                    if ui
                        .small_button("↺")
                        .on_hover_text("Reset to default")
                        .clicked()
                    {
                        *action_out = Some(SidebarAction::UpdateShortcut {
                            action,
                            shortcut: action.default_shortcut(),
                        });
                    }
                }

                // Button to clear shortcut (always available).
                if ui
                    .small_button("×")
                    .on_hover_text("Clear shortcut (uses default)")
                    .clicked()
                {
                    *action_out = Some(SidebarAction::UpdateShortcut {
                        action,
                        shortcut: None,
                    });
                }

                // Button showing current shortcut; click to edit.
                let btn = ui.button(display);
                if btn.clicked() {
                    self.editing_shortcut = Some(action);
                }
                if btn.secondary_clicked() {
                    *action_out = Some(SidebarAction::UpdateShortcut {
                        action,
                        shortcut: None,
                    });
                }

                // Conflict warning icon.
                if let Some(conflict) = conflict_action {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new("⚠").color(egui::Color32::from_rgb(255, 100, 100)))
                        .on_hover_text(format!("Also used by: {}", conflict.label()));
                }
            });
        });

        // If we're editing this shortcut, show a hint and any modifiers held now.
        if self.editing_shortcut == Some(action) {
            let mods = ui.input(|i| i.modifiers);
            let mut held = Vec::new();
            if mods.mac_cmd || mods.command {
                held.push("Cmd");
            }
            if mods.ctrl {
                held.push("Ctrl");
            }
            if mods.shift {
                held.push("Shift");
            }
            if mods.alt {
                held.push("Alt");
            }
            let hint = if held.is_empty() {
                "Press the new key combination... (Escape to cancel)".to_string()
            } else {
                format!("Holding {} — press a key (Escape to cancel)", held.join("+"))
            };
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.weak(hint);
            });
            ui.add_space(4.0);
        }
    }
}
