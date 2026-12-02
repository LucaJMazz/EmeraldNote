use std::env;
use std::fs;
use std::path::Path;
use usvg::{TreeParsing, TreePostProc};

fn main() {
    // Tell cargo to rerun if the icons directory changes
    println!("cargo:rerun-if-changed=design/icons/");

    // Output to a fixed location under the manifest directory
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").unwrap();
    let out_icons_dir = Path::new(&manifest_dir).join("target").join("emerald_icons");

    let icons_dir = Path::new("design/icons");
    fs::create_dir_all(&out_icons_dir).unwrap();

    // Convert all SVGs to PNGs using resvg
    for entry in fs::read_dir(icons_dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) == Some("svg") {
            let name = path.file_stem().unwrap().to_str().unwrap();
            let out_path = out_icons_dir.join(format!("{}.png", name));

            // Use resvg to convert
            let svg_data = fs::read(&path).unwrap();
            let opt = usvg::Options::default();
            let mut tree = usvg::Tree::from_data(&svg_data, &opt).unwrap();

            let mut fontdb = usvg::fontdb::Database::new();
            fontdb.load_system_fonts();
            let steps = usvg::PostProcessingSteps {
                convert_text_into_paths: true,
            };
            tree.postprocess(steps, &fontdb);

            let size = tree.size.to_int_size();
            let mut pixmap = resvg::tiny_skia::Pixmap::new(size.width(), size.height()).unwrap();
            resvg::render(&tree, resvg::usvg::Transform::default(), &mut pixmap.as_mut());
            
            // Recolor all non-transparent pixels to #9C9C9C (the theme ICON color)
            const ICON_R: u8 = 0x9C;
            const ICON_G: u8 = 0x9C;
            const ICON_B: u8 = 0x9C;
            let mut data = pixmap.take();
            for pixel in data.chunks_exact_mut(4) {
                if pixel[3] > 0 { // non-transparent
                    pixel[0] = ICON_R;
                    pixel[1] = ICON_G;
                    pixel[2] = ICON_B;
                    // keep alpha
                }
            }
            let recolored = resvg::tiny_skia::Pixmap::from_vec(data, size).unwrap();
            recolored.save_png(&out_path).unwrap();

            println!("cargo:rerun-if-changed={}", path.display());
        }
    }

    // Also copy the PNG logo
    let logo_src = icons_dir.join("emeraldNote_LQ.png");
    let logo_dst = out_icons_dir.join("emeraldNote_LQ.png");
    fs::copy(&logo_src, &logo_dst).unwrap();

    // Tell the main crate where to find the icons
    println!("cargo:rustc-env=EMERALD_ICONS_DIR={}", out_icons_dir.display());
}