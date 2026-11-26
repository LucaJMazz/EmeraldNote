//! PDF import: open PDF files and render their pages onto the endless page.
//!
//! Each PDF page is rendered to a PNG image using the `pdftoppm` command-line
//! tool, and saved in the page's assets folder. The pages appear as image items
//! stacked vertically on the page, ready for drawing on top of.

use std::path::PathBuf;

use eframe::egui::Pos2;

use crate::document::Item;
use crate::image_item::Image;
use crate::storage::notes_root;

/// Open a PDF file using a native file dialog (AppleScript on macOS),
/// render each page to an image using `pdftoppm`, and return them as Item::Image
/// instances stacked vertically starting at `start_pos`.
pub fn open_pdf_items(folder_id: &str, start_pos: Pos2) -> Result<Vec<Item>, String> {
    // Pick a PDF file using AppleScript.
    let file_path = match pick_file_with_applescript() {
        Some(path) => path,
        None => return Err("No file selected".to_string()),
    };

    // Create a temporary directory for rendered pages.
    let tmp_dir = std::env::temp_dir().join(format!("emerald_note_pdf_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp_dir).map_err(|e| format!("Failed to create temp dir: {}", e))?;

    // Render PDF pages using pdftoppm.
    let output_prefix = tmp_dir.join("page");
    let output = std::process::Command::new("pdftoppm")
        .arg("-png")
        .arg("-r")
        .arg("150") // 150 DPI for good quality
        .arg(&file_path)
        .arg(output_prefix.to_str().unwrap())
        .output()
        .map_err(|e| format!("pdftoppm not found: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("pdftoppm failed: {}", stderr));
    }

    // Create assets folder.
    let assets_dir = notes_root().join(folder_id).join("assets");
    std::fs::create_dir_all(&assets_dir)
        .map_err(|e| format!("Failed to create assets dir: {}", e))?;

    let mut items = Vec::new();
    let mut y_offset = 0.0f32;
    let mut page_idx = 0;

    // Collect rendered page images in order.
    loop {
        let page_filename = format!("page-{:03}.png", page_idx + 1);
        let page_path = tmp_dir.join(&page_filename);

        if !page_path.exists() {
            // Try alternative naming (pdftoppm may use different numbering)
            break;
        }

        // Copy to assets folder with unique name.
        let filename = format!("pdf_p{}_{}.png", page_idx, uuid::Uuid::new_v4());
        let dest_path = assets_dir.join(&filename);
        std::fs::copy(&page_path, &dest_path)
            .map_err(|e| format!("Failed to copy page image: {}", e))?;

        // Load image dimensions.
        let image = image::ImageReader::open(&dest_path)
            .map_err(|e| format!("Failed to open saved image: {}", e))?
            .decode()
            .map_err(|e| format!("Failed to decode saved image: {}", e))?;
        let width = rgba_image_width(&image);
        let height = rgba_image_height(&image);

        // Create image item.
        let relative_path = format!("{}/assets/{}", folder_id, filename);
        let pos = Pos2::new(start_pos.x, start_pos.y + y_offset);
        let image_item = Image::new(relative_path, pos, width as f32, height as f32);

        items.push(Item::Image(image_item));
        y_offset += height as f32 + 20.0; // Add 20pt gap between pages
        page_idx += 1;
    }

    // Clean up temp directory.
    let _ = std::fs::remove_dir_all(&tmp_dir);

    if items.is_empty() {
        return Err("No pages were rendered from PDF".to_string());
    }

    Ok(items)
}

/// Open a file picker dialog using AppleScript on macOS.
fn pick_file_with_applescript() -> Option<PathBuf> {
    let script = r#"tell application "System Events"
        set filePath to choose file with prompt "Select a PDF file" of type {"pdf"}
        return POSIX path of filePath
    end tell"#;

    let output = std::process::Command::new("osascript")
        .arg("-e")
        .arg(script)
        .output()
        .ok()?;

    if !output.status.success() {
        return None;
    }

    let path_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if path_str.is_empty() {
        return None;
    }

    Some(PathBuf::from(path_str))
}

/// Get width of an image (works with any image type).
fn rgba_image_width(img: &image::DynamicImage) -> u32 {
    img.width()
}

/// Get height of an image (works with any image type).
fn rgba_image_height(img: &image::DynamicImage) -> u32 {
    img.height()
}
