use emerald_note::settings::{Action, Settings};

#[test]
fn brush_defaults_are_sane() {
    let settings = Settings::default();
    assert!((settings.brush_size - 6.0).abs() < 1e-6);
    assert!((settings.brush_pressure - 0.7).abs() < 1e-6);
    assert!((settings.eraser_size - 20.0).abs() < 1e-6);
}

#[test]
fn half_sensitivity_scales_pressure_between_zero_and_full() {
    let mut settings = Settings::default();
    settings.brush_size = 20.0;
    settings.brush_pressure = 0.5;

    let light = settings.brush_half_width(0.1, 0.0);
    let hard = settings.brush_half_width(1.0, 0.0);

    // factor = 1 - 0.5*(1 - 0.1) = 0.55, so 10 * 0.55 = 5.5
    assert!((light - 5.5).abs() < 1e-6);
    assert!((hard - 10.0).abs() < 1e-6);
    assert!(light < hard);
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
fn broken_pen_values_never_produce_a_broken_width() {
    let mut settings = Settings::default();
    settings.brush_size = 20.0;
    settings.brush_pressure = 0.7;

    for (pressure, tilt) in [
        (f32::NAN, 0.0),
        (f32::INFINITY, 0.0),
        (f32::NEG_INFINITY, 0.0),
        (0.0, f32::NAN),
        (0.0, f32::INFINITY),
        (f32::NAN, f32::NAN),
        (-5.0, -5.0),
        (5.0, 5.0),
    ] {
        let width = settings.brush_half_width(pressure, tilt);
        assert!(
            width.is_finite() && width >= 0.15,
            "pressure={pressure:?} tilt={tilt:?} gave {width:?}"
        );
    }
}

#[test]
fn broken_settings_never_produce_a_broken_width() {
    let mut settings = Settings::default();
    settings.brush_size = f32::NAN;
    settings.brush_pressure = f32::NAN;

    let width = settings.brush_half_width(f32::NAN, f32::NAN);
    assert!(width.is_finite() && width >= 0.15, "got {width:?}");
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
