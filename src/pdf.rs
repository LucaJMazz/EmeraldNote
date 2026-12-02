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
///
/// `Ok(None)` means the user cancelled the file picker. It is not an error.
pub fn open_pdf_items(folder_id: &str, start_pos: Pos2) -> Result<Option<Vec<Item>>, String> {
    // Pick a PDF file using AppleScript.
    let file_path = match pick_file_with_applescript() {
        Some(path) => path,
        None => return Ok(None),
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
        .arg(output_prefix.to_string_lossy().as_ref())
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
    // pdftoppm uses different naming patterns: page-1.png, page-001.png, etc.
    // PDF is rendered at 150 DPI. Page coordinates are in points (72 DPI).
    // Convert: pixel * (72/150) = pixel * 0.48
    const PX_TO_PT: f32 = 72.0 / 150.0;

    loop {
        // Try multiple naming patterns (pdftoppm varies by version)
        let patterns = [
            format!("page-{}.png", page_idx + 1),      // page-1.png (most common)
            format!("page-{:03}.png", page_idx + 1),   // page-001.png
            format!("page-{:04}.png", page_idx + 1),   // page-0001.png
        ];

        let mut page_path = None;
        for pattern in &patterns {
            let p = tmp_dir.join(pattern);
            if p.exists() {
                page_path = Some(p);
                break;
            }
        }

        let page_path = match page_path {
            Some(p) => p,
            None => break, // No more pages
        };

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

        // Convert pixel dimensions to page points (72 DPI).
        let width_pt = width as f32 * PX_TO_PT;
        let height_pt = height as f32 * PX_TO_PT;

        // Create image item.
        let relative_path = format!("{}/assets/{}", folder_id, filename);
        let pos = Pos2::new(start_pos.x, start_pos.y + y_offset);
        let image_item = Image::new(relative_path, pos, width_pt, height_pt);

        items.push(Item::Image(image_item));
        // No gap: next page starts exactly where this one ends.
        y_offset += height_pt;
        page_idx += 1;
    }

    // Clean up temp directory.
    let _ = std::fs::remove_dir_all(&tmp_dir);

    if items.is_empty() {
        return Err("No pages were rendered from PDF".to_string());
    }

    Ok(Some(items))
}

/// Open a file picker dialog using AppleScript on macOS.
fn pick_file_with_applescript() -> Option<PathBuf> {
    // Use Finder instead of System Events - more reliable on macOS
    let script = r#"tell application "Finder"
        activate
        set filePath to choose file with prompt "Select a PDF file" of type {"pdf"}
        return POSIX path of filePath
    end tell"#;

    let output = std::process::Command::new("osascript")
        .arg("-e")
        .arg(script)
        .output();

    let output = match output {
        Ok(o) => o,
        Err(_) => return None,
    };

    parse_picker_output(output.status.success(), &output.stdout)
}

/// Turn the AppleScript picker's result into a path, or `None` for cancel.
fn parse_picker_output(success: bool, stdout: &[u8]) -> Option<PathBuf> {
    if !success {
        return None;
    }
    let path_str = String::from_utf8_lossy(stdout).trim().to_string();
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
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_cancel_is_none() {
        // osascript exits non-zero when the user cancels.
        assert_eq!(parse_picker_output(false, b""), None);
        // A successful run with no path is also a cancel.
        assert_eq!(parse_picker_output(true, b""), None);
        assert_eq!(parse_picker_output(true, b"   \n"), None);
    }

    #[test]
    fn picker_returns_trimmed_path() {
        let path = parse_picker_output(true, b"/Users/me/Documents/a.pdf\n");
        assert_eq!(path, Some(PathBuf::from("/Users/me/Documents/a.pdf")));
    }
}
