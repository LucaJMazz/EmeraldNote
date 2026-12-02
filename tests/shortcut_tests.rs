use eframe::egui::{Event, InputState, Key, Modifiers};
use emerald_note::settings;

fn make_input(mods: Modifiers, key: Key) -> InputState {
    let mut input = InputState::default();
    input.modifiers = mods;
    input.events.push(Event::Key {
        key,
        pressed: true,
        repeat: false,
        modifiers: mods,
        physical_key: None,
    });
    input.focused = true;
    input
}

#[test]
fn cmd_c_matches_copy_shortcut() {
    let shortcut = settings::Shortcut::new("C", false, false, false, true); // Cmd+C
    #[cfg(target_os = "macos")]
    let mods = Modifiers {
        mac_cmd: true,
        ctrl: false,
        shift: false,
        alt: false,
        command: true,
    };
    #[cfg(not(target_os = "macos"))]
    let mods = Modifiers {
        ctrl: true,
        shift: false,
        alt: false,
        command: true,
        mac_cmd: false,
    };
    let input = make_input(mods, Key::C);
    assert!(shortcut.matches(&input), "Cmd+C should match Copy shortcut");
}

#[test]
fn bare_c_does_not_match_cmd_c() {
    let shortcut = settings::Shortcut::new("C", false, false, false, true); // Cmd+C
    let mods = Modifiers::NONE;
    let input = make_input(mods, Key::C);
    assert!(
        !shortcut.matches(&input),
        "Bare C should NOT match Cmd+C shortcut"
    );
}

#[test]
fn cmd_shift_z_matches_redo() {
    let shortcut = settings::Shortcut::new("Z", false, true, false, true); // Cmd+Shift+Z
    #[cfg(target_os = "macos")]
    let mods = Modifiers {
        mac_cmd: true,
        ctrl: false,
        shift: true,
        alt: false,
        command: true,
    };
    #[cfg(not(target_os = "macos"))]
    let mods = Modifiers {
        ctrl: true,
        shift: true,
        alt: false,
        command: true,
        mac_cmd: false,
    };
    let input = make_input(mods, Key::Z);
    assert!(
        shortcut.matches(&input),
        "Cmd+Shift+Z should match Redo shortcut"
    );
}

#[test]
fn cmd_z_does_not_match_redo() {
    let shortcut = settings::Shortcut::new("Z", false, true, false, true); // Cmd+Shift+Z
    #[cfg(target_os = "macos")]
    let mods = Modifiers {
        mac_cmd: true,
        ctrl: false,
        shift: false,
        alt: false,
        command: true,
    };
    #[cfg(not(target_os = "macos"))]
    let mods = Modifiers {
        ctrl: true,
        shift: false,
        alt: false,
        command: true,
        mac_cmd: false,
    };
    let input = make_input(mods, Key::Z);
    assert!(
        !shortcut.matches(&input),
        "Cmd+Z should NOT match Cmd+Shift+Z"
    );
}

#[test]
fn cmd_v_matches_paste_shortcut() {
    let shortcut = settings::Shortcut::new("V", false, false, false, true); // Cmd+V
    #[cfg(target_os = "macos")]
    let mods = Modifiers {
        mac_cmd: true,
        ctrl: false,
        shift: false,
        alt: false,
        command: true,
    };
    #[cfg(not(target_os = "macos"))]
    let mods = Modifiers {
        ctrl: true,
        shift: false,
        alt: false,
        command: true,
        mac_cmd: false,
    };
    let input = make_input(mods, Key::V);
    assert!(
        shortcut.matches(&input),
        "Cmd+V should match Paste shortcut"
    );
}

#[test]
fn bare_v_does_not_match_cmd_v() {
    let shortcut = settings::Shortcut::new("V", false, false, false, true); // Cmd+V
    let mods = Modifiers::NONE;
    let input = make_input(mods, Key::V);
    assert!(
        !shortcut.matches(&input),
        "Bare V should NOT match Cmd+V shortcut"
    );
}

#[test]
#[cfg(not(target_os = "macos"))]
fn ctrl_c_on_linux_matches_copy() {
    let shortcut = settings::Shortcut::new("C", false, false, false, true); // Cmd+C (treated as Ctrl+C on Linux)
    let mods = Modifiers {
        ctrl: true,
        shift: false,
        alt: false,
        command: true,
        mac_cmd: false,
    };
    let input = make_input(mods, Key::C);
    assert!(
        shortcut.matches(&input),
        "Ctrl+C on Linux should match Copy shortcut"
    );
}

#[test]
#[cfg(target_os = "macos")]
fn modifiers_match_exact_mac_cmd() {
    let sc = settings::Shortcut::new("C", false, false, false, true);
    let mods = Modifiers {
        mac_cmd: true,
        ctrl: false,
        shift: false,
        alt: false,
        command: true,
    };
    assert!(settings::modifiers_match(&sc, mods));

    // With Ctrl also pressed should NOT match (exact match)
    let mods_ctrl = Modifiers {
        mac_cmd: true,
        ctrl: true,
        shift: false,
        alt: false,
        command: true,
    };
    assert!(!settings::modifiers_match(&sc, mods_ctrl));
}

#[test]
fn parse_simple_and_combination_shortcuts() {
    let b = settings::Shortcut::parse("B").expect("B should parse");
    assert_eq!(b, settings::Shortcut::new("B", false, false, false, false));

    let shift_l = settings::Shortcut::parse("Shift+L").expect("Shift+L should parse");
    assert_eq!(
        shift_l,
        settings::Shortcut::new("L", false, true, false, false)
    );

    let cmd_l = settings::Shortcut::parse("Cmd+L").expect("Cmd+L should parse");
    assert_eq!(
        cmd_l,
        settings::Shortcut::new("L", false, false, false, true)
    );

    let cmd_shift_1 =
        settings::Shortcut::parse("Cmd+Shift+1").expect("Cmd+Shift+1 should parse");
    assert_eq!(
        cmd_shift_1,
        settings::Shortcut::new("1", false, true, false, true)
    );
    assert_eq!(cmd_shift_1.display(), "Cmd+Shift+1", "display must round-trip");

    let cmd_ctrl_x = settings::Shortcut::parse("Ctrl+Cmd+X").expect("combo should parse");
    assert!(cmd_ctrl_x.ctrl && cmd_ctrl_x.meta);
    assert_eq!(cmd_ctrl_x.key, "X");
}

#[test]
fn settings_round_trip_preserves_combination_shortcuts() {
    let mut original = settings::Settings::default();
    let custom = settings::Shortcut::new("1", false, true, false, true); // Cmd+Shift+1
    original.set_shortcut(settings::Action::OpenFolder1, Some(custom.clone()));

    let json = serde_json::to_string(&original).expect("settings should serialise");
    let loaded: settings::Settings =
        serde_json::from_str(&json).expect("settings should deserialise");

    let restored = loaded
        .effective_shortcut(settings::Action::OpenFolder1)
        .expect("OpenFolder1 should keep its shortcut");
    assert_eq!(restored, custom);
    assert_eq!(restored.display(), "Cmd+Shift+1");
    assert_eq!(
        loaded.shortcut_scheme_version,
        settings::SHORTCUT_SCHEME_VERSION
    );
}

#[test]
fn conflict_detection_finds_duplicates_but_not_modifier_variants() {
    let s = settings::Settings::default();

    // A bare C is Calculator; Cmd+C is Copy, so they are not a conflict.
    let calculator = s
        .effective_shortcut(settings::Action::Calculator)
        .expect("Calculator has a default");
    assert_eq!(
        s.conflict_for(settings::Action::Calculator, &calculator),
        None,
        "bare C must not conflict with Cmd+C"
    );

    // Force a real duplicate.
    let mut s = settings::Settings::default();
    let pen_key = s
        .effective_shortcut(settings::Action::ToolPen)
        .expect("Pen has a default");
    s.set_shortcut(settings::Action::ToolEraser, Some(pen_key.clone()));
    assert_eq!(
        s.conflict_for(settings::Action::ToolEraser, &pen_key),
        Some(settings::Action::ToolPen),
        "duplicate keys must be reported"
    );
}

#[test]
fn tooltip_text_uses_live_shortcut_or_name_only() {
    let sc = settings::Shortcut::new("B", false, false, false, false);
    assert_eq!(
        settings::shortcut_tooltip_text("Pen tool", Some(&sc)),
        "Pen tool (B)"
    );
    assert_eq!(
        settings::shortcut_tooltip_text("Pen tool", None),
        "Pen tool"
    );
}

#[test]
fn new_keybind_defaults_are_in_place() {
    use settings::Action;
    let s = settings::Settings::default();

    let key = |action: Action| {
        s.effective_shortcut(action)
            .map(|sc| sc.display())
            .unwrap_or_else(|| "unset".to_string())
    };

    assert_eq!(key(Action::ToolPen), "B");
    assert_eq!(key(Action::ToolEraser), "E");
    assert_eq!(key(Action::ToolSelect), "L");
    assert_eq!(key(Action::ToolText), "T");
    assert_eq!(key(Action::ToolShape), "S");
    assert_eq!(key(Action::ToolZoom), "Z");
    assert_eq!(key(Action::Calculator), "C");
    assert_eq!(key(Action::ImportPdf), "Cmd+P");
    assert_eq!(key(Action::ImportImage), "Cmd+I");

    assert_eq!(key(Action::ShapeLine), "Shift+L");
    assert_eq!(key(Action::ShapeRectangle), "Shift+R");
    assert_eq!(key(Action::ShapeEllipse), "Shift+O");
    assert_eq!(key(Action::ShapeDashedLine), "Shift+D");
    assert_eq!(key(Action::ShapeDottedLine), "Shift+E");
    assert_eq!(key(Action::ShapeArrow), "Shift+T");
    assert_eq!(key(Action::ShapeDoubleArrow), "Shift+G");
    assert_eq!(key(Action::ShapeAxes), "Shift+X");

    assert_eq!(key(Action::OpenPage1), "Cmd+1");
    assert_eq!(key(Action::OpenPage9), "Cmd+9");
    assert_eq!(key(Action::OpenFolder1), "Cmd+Shift+1");
    assert_eq!(key(Action::OpenFolder9), "Cmd+Shift+9");

    // Z must select the Zoom tool, with no separate hold-to-zoom binding.
    assert_eq!(key(Action::Zoom), "unset");
    // Old lasso default is gone.
    assert_eq!(key(Action::ToolLasso), "unset");
}

#[test]
fn migration_resets_listed_actions_only_once() {
    let mut old = settings::Settings::default();
    old.shortcut_scheme_version = 0;
    // Simulate the old saved file: Cmd+P was Pen and Cmd+L opened a lasso.
    old.set_shortcut(
        settings::Action::ToolPen,
        Some(settings::Shortcut::new("P", false, false, false, true)),
    );
    old.set_shortcut(
        settings::Action::ToolLasso,
        Some(settings::Shortcut::new("L", false, false, false, true)),
    );
    // A user edit on an action outside the new scheme must survive.
    old.set_shortcut(
        settings::Action::Undo,
        Some(settings::Shortcut::new("U", false, false, false, true)),
    );

    // Mimic what Settings::load does on a version bump.
    let needs_migration = old.shortcut_scheme_version < settings::SHORTCUT_SCHEME_VERSION;
    assert!(needs_migration);
    let mut merged = settings::Settings::default();
    for (action, sc) in old.shortcuts.clone() {
        merged.shortcuts.insert(action, sc);
    }
    merged.shortcut_scheme_version = settings::SHORTCUT_SCHEME_VERSION;
    for action in settings::Action::ALL {
        if !action.is_group1_keybind() {
            continue;
        }
        match action.default_shortcut() {
            Some(sc) => {
                merged.shortcuts.insert(action, sc);
            }
            None => {
                merged.shortcuts.remove(&action);
            }
        }
    }

    assert_eq!(
        merged.effective_shortcut(settings::Action::ToolPen).unwrap().key,
        "B",
        "new Pen default must win over the old saved Cmd+P"
    );
    assert_eq!(
        merged.effective_shortcut(settings::Action::ToolLasso),
        None,
        "removed lasso binding must stay removed"
    );
    assert_eq!(
        merged.effective_shortcut(settings::Action::Undo).unwrap().key,
        "U",
        "user binds outside the new scheme are preserved"
    );
}

