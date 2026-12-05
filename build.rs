use std::env;
use std::fs;
use std::path::Path;
use usvg::{TreeParsing, TreePostProc};

fn main() {
    // Re-run whenever an icon source changes.
    println!("cargo:rerun-if-changed=design/icons/");

    // Write generated assets into Cargo's OUT_DIR. Unlike the old
    // `target/emerald_icons` location, OUT_DIR belongs to this build and its
    // path is available to the crate, so the PNGs can be embedded with
    // `include_bytes!`. That makes the shipped .app self-contained: it no
    // longer reads icons from a path on the build machine.
    let out_dir = env::var("OUT_DIR").unwrap();
    let out_icons_dir = Path::new(&out_dir).join("icons");
    let icons_dir = Path::new("design/icons");
    fs::create_dir_all(&out_icons_dir).unwrap();

    // (icon name, generated PNG path) for every asset we embed.
    let mut embedded: Vec<(String, std::path::PathBuf)> = Vec::new();

    for entry in fs::read_dir(icons_dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let Some(extension) = path.extension().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some(name) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };

        match extension {
            // Convert SVG icons to recoloured PNGs.
            "svg" => {
                let out_path = out_icons_dir.join(format!("{name}.png"));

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

                // Recolor all non-transparent pixels to #9C9C9C (the theme ICON color).
                const ICON_R: u8 = 0x9C;
                const ICON_G: u8 = 0x9C;
                const ICON_B: u8 = 0x9C;
                let mut data = pixmap.take();
                for pixel in data.chunks_exact_mut(4) {
                    if pixel[3] > 0 {
                        pixel[0] = ICON_R;
                        pixel[1] = ICON_G;
                        pixel[2] = ICON_B;
                        // keep alpha
                    }
                }
                let recolored = resvg::tiny_skia::Pixmap::from_vec(data, size).unwrap();
                recolored.save_png(&out_path).unwrap();

                embedded.push((name.to_owned(), out_path));
            }
            // Copy plain PNG assets (e.g. the logo) unchanged.
            "png" => {
                let out_path = out_icons_dir.join(format!("{name}.png"));
                fs::copy(&path, &out_path).unwrap();
                embedded.push((name.to_owned(), out_path));
            }
            _ => continue,
        }

        println!("cargo:rerun-if-changed={}", path.display());
    }

    // Generate a Rust module that embeds every PNG as bytes. `include_bytes!`
    // is resolved relative to this generated file, and the OUT_DIR paths are
    // absolute, so the build works from any working directory.
    let generated = Path::new(&out_dir).join("icons_generated.rs");
    let mut code = String::new();
    code.push_str("/// PNG bytes for every icon, embedded at compile time.\n");
    code.push_str("pub static ICON_BYTES: &[(&str, &[u8])] = &[\n");
    for (name, path) in &embedded {
        code.push_str(&format!(
            "    ({:?}, include_bytes!({:?})),\n",
            name,
            path.display().to_string()
        ));
    }
    code.push_str("];\n");
    fs::write(&generated, code).unwrap();
}
