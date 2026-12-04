//! Storage: saving and loading pages, folders, and the notes root.
//!
//! The file layout on disk:
//!   ~/Notes/
//!     ├── .settings.json          (app settings, keyboard shortcuts)
//!     ├── Math/
//!     │   ├── .folder.json        (folder metadata: default paper, etc.)
//!     │   ├── page-abc123.json    (page data)
//!     │   ├── page-def456.json
//!     │   └── assets/
//!     │       ├── image1.png
//!     │       └── doc.pdf
//!     └── Physics/
//!         ├── .folder.json
//!         ├── page-789.json
//!         └── assets/
//!
//! Each page JSON contains:
//!   - version: u32 (format version, for future migrations)
//!   - id: String (unique page ID)
//!   - title: String (user-visible name)
//!   - paper: Paper (kind, spacing, colors)
//!   - camera: Camera (center, zoom) - so you return to where you were
//!   - items: Vec<Item> (strokes, text boxes, shapes)
//!   - created: timestamp
//!   - modified: timestamp

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::canvas::Camera;
use crate::document::{Document, SerializableDocument};
use crate::paper::Paper;

/// The root folder for all notes. Defaults to ~/Notes.
pub fn notes_root() -> PathBuf {
    dirs::home_dir().expect("home directory").join("Notes")
}

/// Ensure the notes root exists.
pub fn ensure_root() {
    let root = notes_root();
    fs::create_dir_all(&root).ok();
}

/// A page's metadata (without the full document content).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PageMeta {
    pub id: String,
    pub title: String,
    pub folder_id: String,
    pub created: u64,
    pub modified: u64,
}

/// A folder's metadata.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FolderMeta {
    pub id: String,
    pub name: String,
    /// Default paper settings for new pages in this folder.
    pub default_paper: Option<Paper>,
    pub created: u64,
}

/// The full page file on disk.
#[derive(Clone, Serialize, Deserialize)]
pub struct PageFile {
    pub version: u32,
    pub meta: PageMeta,
    pub paper: Paper,
    pub camera: Camera,
    pub document: SerializableDocument,
}

/// Current format version. Increment when changing the file format.
///
/// Version 2 adds the optional `transform` field to images.  It is absent for
/// ordinary rotated rectangles, so version 1 pages still load unchanged.
const PAGE_VERSION: u32 = 2;

/// List all folders in the notes root.
pub fn list_folders() -> Vec<FolderMeta> {
    let root = notes_root();
    let mut folders = Vec::new();

    if let Ok(entries) = fs::read_dir(&root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                // Look for .folder.json
                let meta_path = path.join(".folder.json");
                if let Ok(data) = fs::read_to_string(&meta_path) {
                    if let Ok(meta) = serde_json::from_str::<FolderMeta>(&data) {
                        folders.push(meta);
                        continue;
                    }
                }
                // No meta file: create one from the directory name.
                let name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Unnamed")
                    .to_string();
                let meta = FolderMeta {
                    id: Uuid::new_v4().to_string(),
                    name: name.clone(),
                    default_paper: None,
                    created: now_timestamp(),
                };
                save_folder_meta(&path, &meta).ok();
                folders.push(meta);
            }
        }
    }

    // Sort by name.
    folders.sort_by(|a, b| a.name.cmp(&b.name));
    folders
}

/// Save folder metadata.
fn save_folder_meta(folder_path: &Path, meta: &FolderMeta) -> std::io::Result<()> {
    let meta_path = folder_path.join(".folder.json");
    let json = serde_json::to_string_pretty(meta)?;
    atomic_write(&meta_path, json.as_bytes())
}

/// Create a new folder.
pub fn create_folder(name: &str, default_paper: Option<Paper>) -> std::io::Result<FolderMeta> {
    let root = notes_root();
    fs::create_dir_all(&root)?;

    let folder_id = Uuid::new_v4().to_string();
    let folder_path = root.join(&folder_id);
    fs::create_dir_all(&folder_path)?;
    fs::create_dir_all(folder_path.join("assets"))?;

    let meta = FolderMeta {
        id: folder_id.clone(),
        name: name.to_string(),
        default_paper,
        created: now_timestamp(),
    };
    save_folder_meta(&folder_path, &meta)?;

    Ok(meta)
}

/// Delete a folder and all its pages.
pub fn delete_folder(folder_id: &str) -> std::io::Result<()> {
    let root = notes_root();
    let folder_path = root.join(folder_id);
    if folder_path.exists() {
        fs::remove_dir_all(folder_path)?;
    }
    Ok(())
}

/// List all pages in a folder.
pub fn list_pages(folder_id: &str) -> Vec<PageMeta> {
    let root = notes_root();
    let folder_path = root.join(folder_id);
    let mut pages = Vec::new();

    if let Ok(entries) = fs::read_dir(&folder_path) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("json") {
                if path.file_name().and_then(|s| s.to_str()) == Some(".folder.json") {
                    continue;
                }
                if let Ok(data) = fs::read_to_string(&path) {
                    if let Ok(page_file) = serde_json::from_str::<PageFile>(&data) {
                        pages.push(page_file.meta);
                    }
                }
            }
        }
    }

    // Sort by modified time, newest first.
    pages.sort_by(|a, b| b.modified.cmp(&a.modified));
    pages
}

/// Load a page from disk.
pub fn load_page(folder_id: &str, page_id: &str) -> Option<PageFile> {
    let root = notes_root();
    let page_path = root.join(folder_id).join(format!("{}.json", page_id));
    let data = fs::read_to_string(page_path).ok()?;
    serde_json::from_str(&data).ok()
}

/// Save a page to disk (atomic write: temp file + rename).
pub fn save_page(
    folder_id: &str,
    page_id: &str,
    title: &str,
    paper: &Paper,
    camera: Camera,
    document: &Document,
) -> std::io::Result<()> {
    let root = notes_root();
    let folder_path = root.join(folder_id);
    let page_path = folder_path.join(format!("{}.json", page_id));

    let meta = PageMeta {
        id: page_id.to_string(),
        title: title.to_string(),
        folder_id: folder_id.to_string(),
        created: now_timestamp(), // Will be overwritten if page exists
        modified: now_timestamp(),
    };

    // Preserve creation time if page exists.
    let created = if let Ok(existing) = fs::read_to_string(&page_path) {
        serde_json::from_str::<PageFile>(&existing)
            .map(|p| p.meta.created)
            .unwrap_or_else(|_| now_timestamp())
    } else {
        now_timestamp()
    };

    let page_file = PageFile {
        version: PAGE_VERSION,
        meta: PageMeta { created, ..meta },
        paper: paper.clone(),
        camera,
        document: document.to_serializable(),
    };

    let json = serde_json::to_string_pretty(&page_file)?;
    atomic_write(&page_path, json.as_bytes())
}

/// Create a new page in a folder.
pub fn create_page(folder_id: &str, title: &str, paper: Paper) -> std::io::Result<PageMeta> {
    let page_id = Uuid::new_v4().to_string();
    let camera = Camera::default();
    let document = Document::default();

    save_page(folder_id, &page_id, title, &paper, camera, &document)?;

    Ok(PageMeta {
        id: page_id,
        title: title.to_string(),
        folder_id: folder_id.to_string(),
        created: now_timestamp(),
        modified: now_timestamp(),
    })
}

/// Delete a page.
pub fn delete_page(folder_id: &str, page_id: &str) -> std::io::Result<()> {
    let root = notes_root();
    let page_path = root.join(folder_id).join(format!("{}.json", page_id));
    if page_path.exists() {
        fs::remove_file(page_path)?;
    }
    Ok(())
}

/// Rename a page.
pub fn rename_page(folder_id: &str, page_id: &str, new_title: &str) -> std::io::Result<()> {
    if let Some(mut page) = load_page(folder_id, page_id) {
        page.meta.title = new_title.to_string();
        page.meta.modified = now_timestamp();
        let json = serde_json::to_string_pretty(&page)?;
        let root = notes_root();
        let page_path = root.join(folder_id).join(format!("{}.json", page_id));
        atomic_write(&page_path, json.as_bytes())
    } else {
        Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "page not found",
        ))
    }
}

/// Get the folder's default paper, or the global default (lined).
pub fn folder_default_paper(folder_id: &str) -> Paper {
    let root = notes_root();
    let meta_path = root.join(folder_id).join(".folder.json");
    if let Ok(data) = fs::read_to_string(&meta_path) {
        if let Ok(meta) = serde_json::from_str::<FolderMeta>(&data) {
            if let Some(paper) = meta.default_paper {
                return paper;
            }
        }
    }
    Paper::default()
}

/// Update a folder's default paper.
pub fn set_folder_default_paper(folder_id: &str, paper: Paper) -> std::io::Result<()> {
    let root = notes_root();
    let folder_path = root.join(folder_id);
    let meta_path = folder_path.join(".folder.json");
    if let Ok(data) = fs::read_to_string(&meta_path) {
        if let Ok(mut meta) = serde_json::from_str::<FolderMeta>(&data) {
            meta.default_paper = Some(paper);
            save_folder_meta(&folder_path, &meta)?;
            return Ok(());
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        "folder not found",
    ))
}

/// Atomic write: write to a temp file, then rename.
/// This prevents corruption if the app crashes mid-write.
pub fn atomic_write(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let temp_path = path.with_extension("tmp");
    fs::write(&temp_path, data)?;
    fs::rename(temp_path, path)?;
    Ok(())
}

/// Current Unix timestamp in seconds.
fn now_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Auto-save a page periodically. Call this from the app's update loop.
/// Returns true if a save happened.
#[allow(dead_code)]
pub fn maybe_auto_save(
    folder_id: &str,
    page_id: &str,
    title: &str,
    paper: &Paper,
    camera: Camera,
    document: &Document,
    last_save: &mut std::time::Instant,
    interval_secs: f32,
) -> bool {
    if last_save.elapsed().as_secs_f32() >= interval_secs {
        if let Err(e) = save_page(folder_id, page_id, title, paper, camera, document) {
            eprintln!("Auto-save failed: {}", e);
        } else {
            *last_save = std::time::Instant::now();
            return true;
        }
    }
    false
}
