use std::path::{Path, PathBuf};

use emerald_note::app::{
    image_asset_relative_path, import_image_asset, pick_and_import_image,
};
use emerald_note::image_item::Image;

fn temp_test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "emerald_import_test_{}_{}",
        name,
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn imported_images_use_the_same_relative_path_as_paste() {
    // The old import bug saved "assets/file.png" without the folder, so the
    // image could not be found after reload and drew as a grey block.
    let path = image_asset_relative_path("folder-123", "photo.png");
    assert_eq!(path, "folder-123/assets/photo.png");
}

#[test]
fn imported_images_keep_their_proportions() {
    let image = Image::new(
        image_asset_relative_path("folder-123", "photo.jpg"),
        eframe::egui::pos2(10.0, 20.0),
        1600.0,
        1200.0,
    );
    assert!((image.width - 800.0).abs() < 1e-6);
    assert!((image.height - 600.0).abs() < 1e-6);
    assert!((image.width / image.height - 4.0 / 3.0).abs() < 1e-6);

    // Small images are not upscaled.
    let small = Image::new("f/assets/s.png".to_string(), eframe::egui::pos2(0.0, 0.0), 64.0, 32.0);
    assert!((small.width - 64.0).abs() < 1e-6);
    assert!((small.height - 32.0).abs() < 1e-6);
}

#[test]
fn cancelling_the_image_picker_is_a_silent_no_op() {
    let imported = std::cell::Cell::new(false);

    let result = pick_and_import_image(
        || None,
        |_path: &Path| -> Result<(), String> {
            imported.set(true);
            panic!("import must not run when the picker is cancelled");
        },
    );

    assert_eq!(result, Ok(()), "cancel should be Ok, not an error");
    assert!(!imported.get(), "cancel must not touch the page");
}

#[test]
fn picking_an_image_runs_the_import_once() {
    let calls = std::cell::Cell::new(0);
    let expected = PathBuf::from("/tmp/photo.png");

    let result = pick_and_import_image(
        || Some(PathBuf::from("/tmp/photo.png")),
        |path: &Path| -> Result<(), String> {
            calls.set(calls.get() + 1);
            assert_eq!(path, expected);
            Ok(())
        },
    );

    assert_eq!(result, Ok(()));
    assert_eq!(calls.get(), 1);
}

#[test]
fn import_errors_are_returned_to_the_caller() {
    let result = pick_and_import_image(
        || Some(PathBuf::from("/tmp/broken.png")),
        |_path: &Path| -> Result<(), String> { Err("decode failed".to_string()) },
    );

    assert_eq!(result, Err("decode failed".to_string()));
}

#[test]
fn png_jpeg_and_large_photo_import_and_reload() {
    let root = temp_test_dir("formats");
    let sources = root.join("sources");
    std::fs::create_dir_all(&sources).unwrap();

    // Small PNG.
    let png = sources.join("small.png");
    image::RgbaImage::from_pixel(320, 200, image::Rgba([40, 200, 120, 255]))
        .save(&png)
        .unwrap();

    // Small JPEG.
    let jpeg = sources.join("photo.jpg");
    image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        640,
        480,
        image::Rgb([200, 60, 40]),
    ))
    .save(&jpeg)
    .unwrap();

    // Large photo.
    let large = sources.join("large.jpg");
    image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(2400, 1600, |x, y| {
        image::Rgb([(x % 256) as u8, (y % 256) as u8, 100])
    }))
    .save(&large)
    .unwrap();

    for (source, expected_w, expected_h) in [
        (&png, 320.0, 200.0),
        (&jpeg, 640.0, 480.0),
        (&large, 2400.0, 1600.0),
    ] {
        let item = import_image_asset(
            &root,
            "folder-1",
            source,
            eframe::egui::pos2(0.0, 0.0),
        )
        .unwrap();

        // Saved page points inside the folder's assets directory.
        assert!(
            item.path.starts_with("folder-1/assets/"),
            "bad asset path {}",
            item.path
        );

        // The copied file exists and decodes again (reload path).
        let on_disk = root.join(&item.path);
        assert!(on_disk.exists(), "asset was not copied: {:?}", on_disk);
        let reloaded = image::ImageReader::open(&on_disk)
            .unwrap()
            .decode()
            .unwrap();
        assert_eq!(reloaded.width() as f32, expected_w);
        assert_eq!(reloaded.height() as f32, expected_h);

        // Display size keeps the original proportions (large ones are capped).
        let ratio = expected_w / expected_h;
        assert!(
            (item.width / item.height - ratio).abs() < 1e-4,
            "proportions changed: {}x{}",
            item.width,
            item.height
        );
    }

    let _ = std::fs::remove_dir_all(&root);
}
