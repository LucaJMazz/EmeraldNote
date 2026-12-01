//! Bundled fonts for the text system.
//!
//! Fonts are compiled into the binary using `include_bytes!` and registered
//! with egui at startup. All fonts are SIL OFL licensed.
//!
//! Every font is parsed with the same library egui uses (`skrifa`) before it is
//! handed to egui. egui panics when it cannot parse a font, so a broken file is
//! skipped here and the caller falls back to egui's built-in default font.

use std::sync::{Arc, OnceLock};

use eframe::egui::{FontData, FontDefinitions, FontFamily, FontId};
use skrifa::MetadataProvider as _;

/// The three font families available for note text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextFontFamily {
    /// Inter - a modern sans-serif font.
    Sans,
    /// Source Serif 4 - a readable serif font.
    Serif,
    /// JetBrains Mono - a clean monospace font.
    Mono,
}

impl Default for TextFontFamily {
    fn default() -> Self {
        TextFontFamily::Sans
    }
}

/// The name of the interface-only font family (Nunito).
pub const UI_FAMILY_NAME: &str = "emerald_ui";

const SANS_BYTES: &[u8] = include_bytes!("../fonts/Inter-Regular.ttf");
const SERIF_BYTES: &[u8] = include_bytes!("../fonts/SourceSerif4-Regular.ttf");
const MONO_BYTES: &[u8] = include_bytes!("../fonts/JetBrainsMono-Regular.ttf");
const UI_BYTES: &[u8] = include_bytes!("../fonts/Nunito-Regular.ttf");

impl TextFontFamily {
    /// All available font families.
    pub const ALL: [TextFontFamily; 3] = [
        TextFontFamily::Sans,
        TextFontFamily::Serif,
        TextFontFamily::Mono,
    ];

    /// Human-readable name.
    pub fn name(&self) -> &'static str {
        match self {
            TextFontFamily::Sans => "Sans (Inter)",
            TextFontFamily::Serif => "Serif (Source Serif)",
            TextFontFamily::Mono => "Mono (JetBrains Mono)",
        }
    }

    /// The egui FontFamily name for this font.
    pub fn egui_name(&self) -> &'static str {
        match self {
            TextFontFamily::Sans => "emerald_sans",
            TextFontFamily::Serif => "emerald_serif",
            TextFontFamily::Mono => "emerald_mono",
        }
    }

    /// The bundled bytes for this family.
    fn bytes(&self) -> &'static [u8] {
        match self {
            TextFontFamily::Sans => SANS_BYTES,
            TextFontFamily::Serif => SERIF_BYTES,
            TextFontFamily::Mono => MONO_BYTES,
        }
    }

    /// Create a FontId for this family at the given size.
    ///
    /// Prefer [`Self::font_id_safe`] when drawing text: it checks that the font
    /// really loaded and otherwise returns egui's default font.
    pub fn font_id(&self, size: f32) -> FontId {
        FontId::new(
            size.max(1.0),
            FontFamily::Name(self.egui_name().into()),
        )
    }

    /// Create a FontId for this family, falling back to egui's default
    /// proportional font if the bundled file could not be parsed.
    pub fn font_id_safe(&self, size: f32) -> FontId {
        let family = family_for(*self, availability());
        FontId::new(size.max(1.0), family)
    }

    /// True if this family's bundled file parsed correctly.
    pub fn is_available(&self) -> bool {
        let available = availability();
        match self {
            TextFontFamily::Sans => available.sans,
            TextFontFamily::Serif => available.serif,
            TextFontFamily::Mono => available.mono,
        }
    }
}

/// Which of the bundled text fonts are usable.
#[derive(Clone, Copy, Debug)]
struct FontAvailability {
    sans: bool,
    serif: bool,
    mono: bool,
}

/// Parsing a font is cheap, but this is queried for every text box, so cache it.
fn availability() -> FontAvailability {
    static CACHE: OnceLock<FontAvailability> = OnceLock::new();
    *CACHE.get_or_init(|| FontAvailability {
        sans: validate_font(SANS_BYTES).is_ok(),
        serif: validate_font(SERIF_BYTES).is_ok(),
        mono: validate_font(MONO_BYTES).is_ok(),
    })
}

/// Pick the egui family for `family`, falling back to the default font when the
/// bundled file is missing or broken.
fn family_for(family: TextFontFamily, available: FontAvailability) -> FontFamily {
    match family {
        TextFontFamily::Sans if available.sans => {
            FontFamily::Name(TextFontFamily::Sans.egui_name().into())
        }
        TextFontFamily::Serif if available.serif => {
            FontFamily::Name(TextFontFamily::Serif.egui_name().into())
        }
        TextFontFamily::Mono if available.mono => {
            FontFamily::Name(TextFontFamily::Mono.egui_name().into())
        }
        _ => FontFamily::Proportional,
    }
}

/// Check that a font file is a real font that egui can parse.
///
/// This uses `skrifa`, the parser inside egui/epaint. Reading the tables that
/// epaint reads during font installation makes sure a corrupt file is rejected
/// here instead of panicking later inside egui.
pub fn validate_font(bytes: &[u8]) -> Result<(), String> {
    if bytes.is_empty() {
        return Err("file is empty".to_owned());
    }

    let font =
        skrifa::FontRef::from_index(bytes, 0).map_err(|err| format!("invalid font: {err}"))?;

    // Read the tables epaint needs to install and draw a font. `from_index`
    // alone can succeed on a truncated file because table reads are lazy, so
    // these explicit reads catch files that would fail later while drawing.
    use skrifa::raw::TableProvider as _;
    for (name, table) in [
        ("cmap", font.cmap().map(|_| ())),
        ("head", font.head().map(|_| ())),
        ("hhea", font.hhea().map(|_| ())),
        ("hmtx", font.hmtx().map(|_| ())),
        ("maxp", font.maxp().map(|_| ())),
        ("name", font.name().map(|_| ())),
        ("post", font.post().map(|_| ())),
    ] {
        table.map_err(|err| format!("missing or unreadable {name} table: {err}"))?;
    }

    if font.glyf().is_err() && font.cff().is_err() && font.cff2().is_err() {
        return Err("font has no glyph outlines (no glyf or CFF table)".to_owned());
    }

    let _charmap = font.charmap();
    let _glyphs = font.outline_glyphs();
    let _metrics = font.metrics(
        skrifa::instance::Size::unscaled(),
        skrifa::instance::LocationRef::default(),
    );

    Ok(())
}

/// Verify a bundled text font can be loaded by egui.
pub fn verify_font_loadable(font_key: &str) -> bool {
    TextFontFamily::ALL
        .iter()
        .find(|family| family.egui_name() == font_key)
        .is_some_and(|family| validate_font(family.bytes()).is_ok())
}

/// Load bundled fonts and return FontDefinitions for egui.
///
/// A family whose file fails to parse is simply not registered, so egui never
/// sees invalid data. [`TextFontFamily::font_id_safe`] then uses egui's default
/// font for that family.
pub fn load_fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();

    for family in TextFontFamily::ALL {
        if insert_font(&mut fonts, family.egui_name(), family.bytes()) {
            fonts
                .families
                .entry(FontFamily::Name(family.egui_name().into()))
                .or_default()
                .push(family.egui_name().to_owned());
        } else {
            eprintln!(
                "Warning: bundled font {} failed to parse; using the default font instead",
                family.name()
            );
        }
    }

    add_ui_font(&mut fonts);

    fonts
}

/// Add the interface-only font (Nunito).
///
/// It is registered now so the same validation applies to it, but note text
/// never uses it.
fn add_ui_font(fonts: &mut FontDefinitions) {
    if !insert_font(fonts, UI_FAMILY_NAME, UI_BYTES) {
        eprintln!("Warning: interface font Nunito failed to parse; using the default font");
        return;
    }

    // Nunito first, then egui's built-in fonts for symbols and missing glyphs.
    let mut chain = vec![UI_FAMILY_NAME.to_owned()];
    for name in [
        "Ubuntu-Light",
        "egui-icons",
        "NotoEmoji-Regular",
        "emoji-icon-font",
    ] {
        if fonts.font_data.contains_key(name) {
            chain.push(name.to_owned());
        }
    }

    fonts
        .families
        .insert(FontFamily::Name(UI_FAMILY_NAME.into()), chain);
}

/// Parse `bytes` and, only if it is a valid font, add it to `fonts`.
/// Returns false (and leaves `fonts` untouched) when the file is invalid.
fn insert_font(fonts: &mut FontDefinitions, key: &str, bytes: &'static [u8]) -> bool {
    if let Err(err) = validate_font(bytes) {
        eprintln!("Warning: bundled font {key} is not usable: {err}");
        return false;
    }

    fonts
        .font_data
        .insert(key.to_owned(), Arc::new(FontData::from_static(bytes)));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_fonts_loadable() {
        assert!(
            verify_font_loadable("emerald_sans"),
            "Inter font should be loadable"
        );
        assert!(
            verify_font_loadable("emerald_serif"),
            "Source Serif 4 font should be loadable"
        );
        assert!(
            verify_font_loadable("emerald_mono"),
            "JetBrains Mono font should be loadable"
        );
    }

    /// Every font shipped in `fonts/` must be a real font, not only the regular
    /// weights that the app currently uses.
    #[test]
    fn test_every_bundled_font_parses() {
        let fonts_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts");
        let mut checked = 0;

        for entry in std::fs::read_dir(&fonts_dir).expect("fonts directory should exist") {
            let path = entry.expect("readable directory entry").path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("ttf") {
                continue;
            }

            let bytes = std::fs::read(&path).expect("font file should be readable");
            assert!(
                validate_font(&bytes).is_ok(),
                "{} should be a real, loadable font",
                path.display()
            );
            checked += 1;
        }

        assert!(checked >= 13, "expected at least 13 bundled font files");
    }

    #[test]
    fn test_html_is_not_accepted_as_a_font() {
        let html = b"<!doctype html><html><body>404: Not Found</body></html>";
        assert!(validate_font(html).is_err());
    }

    #[test]
    fn test_empty_and_truncated_fonts_are_rejected() {
        assert!(validate_font(&[]).is_err());

        // A real font cut off after its header must not be accepted.
        let truncated = &SANS_BYTES[..64.min(SANS_BYTES.len())];
        assert!(validate_font(truncated).is_err());
    }

    #[test]
    fn test_font_families_exist() {
        let fonts_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts");
        let required_fonts = [
            "Inter-Regular.ttf",
            "SourceSerif4-Regular.ttf",
            "JetBrainsMono-Regular.ttf",
            "Nunito-Regular.ttf",
        ];

        for font in required_fonts {
            let path = fonts_dir.join(font);
            assert!(path.exists(), "Font file {} should exist", font);
            let metadata = std::fs::metadata(&path).expect("Should be able to read font metadata");
            assert!(metadata.len() > 0, "Font file {} should not be empty", font);
        }
    }

    #[test]
    fn test_licence_files_exist() {
        let fonts_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts");
        let licences = [
            "OFL-Inter.txt",
            "OFL-SourceSerif4.txt",
            "OFL-JetBrainsMono.txt",
            "OFL-Nunito.txt",
        ];

        for licence in licences {
            let path = fonts_dir.join(licence);
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|_| panic!("{} should exist and be readable", licence));
            assert!(
                text.contains("SIL OPEN FONT LICENSE"),
                "{} should contain the SIL OFL licence text",
                licence
            );
        }
    }

    #[test]
    fn test_invalid_font_is_not_added_to_egui() {
        let mut fonts = FontDefinitions::default();

        assert!(!insert_font(&mut fonts, "broken", b"this is not a font"));
        assert!(!fonts.font_data.contains_key("broken"));
        assert!(!fonts
            .families
            .contains_key(&FontFamily::Name("broken".into())));
    }

    #[test]
    fn test_font_definitions_load() {
        let fonts = load_fonts();

        for family in TextFontFamily::ALL {
            let key = FontFamily::Name(family.egui_name().into());
            assert!(fonts.families.contains_key(&key));
            assert!(!fonts.families[&key].is_empty());
        }

        let ui_key = FontFamily::Name(UI_FAMILY_NAME.into());
        assert!(fonts.families.contains_key(&ui_key));
        assert!(!fonts.families[&ui_key].is_empty());
        assert_eq!(fonts.families[&ui_key][0], UI_FAMILY_NAME);
    }

    #[test]
    fn test_font_id_safe_uses_bundled_fonts() {
        assert_eq!(
            TextFontFamily::Sans.font_id_safe(22.0).family,
            FontFamily::Name("emerald_sans".into())
        );
        assert_eq!(
            TextFontFamily::Serif.font_id_safe(22.0).family,
            FontFamily::Name("emerald_serif".into())
        );
        assert_eq!(
            TextFontFamily::Mono.font_id_safe(22.0).family,
            FontFamily::Name("emerald_mono".into())
        );
        assert_eq!(TextFontFamily::Serif.font_id_safe(22.0).size, 22.0);
    }

    #[test]
    fn test_font_id_safe_falls_back_to_default() {
        let none = FontAvailability {
            sans: false,
            serif: false,
            mono: false,
        };

        for family in TextFontFamily::ALL {
            assert_eq!(family_for(family, none), FontFamily::Proportional);
        }

        let only_serif = FontAvailability {
            sans: false,
            serif: true,
            mono: false,
        };
        assert_eq!(
            family_for(TextFontFamily::Serif, only_serif),
            FontFamily::Name("emerald_serif".into())
        );
        assert_eq!(
            family_for(TextFontFamily::Sans, only_serif),
            FontFamily::Proportional
        );
    }

    #[test]
    fn test_font_family_serialization() {
        for family in TextFontFamily::ALL {
            let json = serde_json::to_string(&family).unwrap();
            let deserialized: TextFontFamily = serde_json::from_str(&json).unwrap();
            assert_eq!(family, deserialized);
        }
    }
}
