use emerald_note::settings::{Action, Settings};

#[test]
fn brush_defaults_are_sane() {
    let settings = Settings::default();
    assert!((settings.brush_size - 6.0).abs() < 1e-6);
    assert!((settings.brush_pressure - 0.7).abs() < 1e-6);
}

#[test]
fn zero_sensitivity_ignores_pressure() {
    let mut settings = Settings::default();
    settings.brush_size = 20.0;
    settings.brush_pressure = 0.0;

    let light = settings.brush_half_width(0.1, 0.0);
    let hard = settings.brush_half_width(1.0, 0.0);

    assert!((light - hard).abs() < 1e-6);
    assert!((light - 10.0).abs() < 1e-6);
}

#[test]
fn full_sensitivity_makes_light_touches_thin() {
    let mut settings = Settings::default();
    settings.brush_size = 20.0;
    settings.brush_pressure = 1.0;

    let light = settings.brush_half_width(0.1, 0.0);
    let hard = settings.brush_half_width(1.0, 0.0);

    assert!(light < hard);
    assert!((light - 1.0).abs() < 1e-6);
    assert!((hard - 10.0).abs() < 1e-6);
}

#[test]
fn bracket_keys_are_default_brush_size_shortcuts() {
    let smaller = Action::BrushSmaller.default_shortcut().unwrap();
    let bigger = Action::BrushBigger.default_shortcut().unwrap();

    assert_eq!(smaller.key, "[");
    assert_eq!(bigger.key, "]");
    assert_eq!(smaller.display(), "[");
    assert_eq!(bigger.display(), "]");
}
