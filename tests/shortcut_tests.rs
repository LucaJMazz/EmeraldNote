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
    assert_eq!(key(Action::OpenFolder1), "Cmd+Alt+1");
    assert_eq!(key(Action::OpenFolder9), "Cmd+Alt+9");

    // Z must select the Zoom tool, with no separate hold-to-zoom binding.
    assert_eq!(key(Action::Zoom), "unset");
    // Old lasso default is gone.
    assert_eq!(key(Action::ToolLassoDeprecated), "unset");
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
        settings::Action::ToolLassoDeprecated,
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
    // Also remove the deprecated ToolLasso action if present.
    merged.shortcuts.remove(&settings::Action::ToolLassoDeprecated);

    assert_eq!(
        merged.effective_shortcut(settings::Action::ToolPen).unwrap().key,
        "B",
        "new Pen default must win over the old saved Cmd+P"
    );
    assert_eq!(
        merged.effective_shortcut(settings::Action::ToolLassoDeprecated),
        None,
        "removed lasso binding must stay removed"
    );
    assert_eq!(
        merged.effective_shortcut(settings::Action::Undo).unwrap().key,
        "U",
        "user binds outside the new scheme are preserved"
    );
}

#[test]
fn swap_colors_bare_x_works_shift_x_does_not() {
    let s = settings::Settings::default();
    // Bare X should trigger SwapColors
    let bare_x_sc = s
        .effective_shortcut(settings::Action::SwapColors)
        .expect("SwapColors has default");
    let bare_x_input = make_input(Modifiers::NONE, Key::X);
    assert!(
        bare_x_sc.matches(&bare_x_input),
        "Bare X should match SwapColors"
    );
    // Shift+X should NOT trigger SwapColors
    let shift_x_input = make_input(
        Modifiers {
            shift: true,
            ..Modifiers::NONE
        },
        Key::X,
    );
    assert!(
        !bare_x_sc.matches(&shift_x_input),
        "Shift+X should NOT match bare X SwapColors"
    );
    // Shift+X SHOULD trigger ShapeAxes
    let shape_axes_sc = s
        .effective_shortcut(settings::Action::ShapeAxes)
        .expect("ShapeAxes has default");
    assert!(
        shape_axes_sc.matches(&shift_x_input),
        "Shift+X should match ShapeAxes"
    );
    // Bare X should NOT trigger ShapeAxes
    assert!(
        !shape_axes_sc.matches(&bare_x_input),
        "Bare X should NOT match ShapeAxes"
    );
}

#[test]
fn bare_letter_shortcuts_reject_extra_modifiers() {
    let s = settings::Settings::default();
    // Test all bare-letter tool shortcuts: B, E, L, T, S, Z, C, X, [, ]
    let bare_actions = [
        settings::Action::ToolPen,      // B
        settings::Action::ToolEraser,   // E
        settings::Action::ToolSelect,   // L
        settings::Action::ToolText,     // T
        settings::Action::ToolShape,    // S
        settings::Action::ToolZoom,     // Z
        settings::Action::Calculator,   // C
        settings::Action::SwapColors,   // X
        settings::Action::BrushSmaller, // [
        settings::Action::BrushBigger,  // ]
    ];

    for action in bare_actions {
        let sc = s
            .effective_shortcut(action)
            .expect(&format!("{:?} should have a default", action));
        // Test with no modifiers (should match)
        let bare_input = make_input(Modifiers::NONE, Key::from_name(&sc.key).unwrap());
        assert!(
            sc.matches(&bare_input),
            "{:?} bare key should match with no modifiers",
            action
        );

        // Test with Shift (should NOT match)
        let shift_mods = Modifiers {
            shift: true,
            ..Modifiers::NONE
        };
        let shift_input = make_input(shift_mods, Key::from_name(&sc.key).unwrap());
        assert!(
            !sc.matches(&shift_input),
            "{:?} should NOT match with Shift held",
            action
        );

        // Test with Cmd (should NOT match)
        #[cfg(target_os = "macos")]
        let cmd_mods = Modifiers {
            mac_cmd: true,
            command: true,
            ..Modifiers::NONE
        };
        #[cfg(not(target_os = "macos"))]
        let cmd_mods = Modifiers {
            ctrl: true,
            command: true,
            mac_cmd: false,
            ..Modifiers::NONE
        };
        let cmd_input = make_input(cmd_mods, Key::from_name(&sc.key).unwrap());
        assert!(
            !sc.matches(&cmd_input),
            "{:?} should NOT match with Cmd held",
            action
        );

        // Test with Alt (should NOT match)
        let alt_mods = Modifiers {
            alt: true,
            ..Modifiers::NONE
        };
        let alt_input = make_input(alt_mods, Key::from_name(&sc.key).unwrap());
        assert!(
            !sc.matches(&alt_input),
            "{:?} should NOT match with Alt held",
            action
        );
    }
}

#[test]
fn modifier_shortcuts_reject_extra_modifiers() {
    let s = settings::Settings::default();
    // Test modifier shortcuts: Shift+L/R/O/D/E/T/G/X, Cmd+P/I/1-9/Shift+1-9, Cmd+C/V/Z/Shift+Z/0
    let mod_actions = [
        settings::Action::ShapeLine,       // Shift+L
        settings::Action::ShapeRectangle,  // Shift+R
        settings::Action::ShapeEllipse,    // Shift+O
        settings::Action::ShapeDashedLine, // Shift+D
        settings::Action::ShapeDottedLine, // Shift+E
        settings::Action::ShapeArrow,      // Shift+T
        settings::Action::ShapeDoubleArrow, // Shift+G
        settings::Action::ShapeAxes,       // Shift+X
        settings::Action::ImportPdf,       // Cmd+P
        settings::Action::ImportImage,     // Cmd+I
        settings::Action::OpenPage1,       // Cmd+1
        settings::Action::OpenFolder1,     // Cmd+Alt+1
        settings::Action::Copy,            // Cmd+C
        settings::Action::Paste,           // Cmd+V
        settings::Action::Undo,            // Cmd+Z
        settings::Action::Redo,            // Cmd+Shift+Z
        settings::Action::ResetZoom,       // Cmd+0
    ];

    for action in mod_actions {
        let sc = s
            .effective_shortcut(action)
            .expect(&format!("{:?} should have a default", action));
        let key = Key::from_name(&sc.key).unwrap();
        let required_mods = Modifiers {
            shift: sc.shift,
            alt: sc.alt,
            ctrl: sc.ctrl,
            #[cfg(target_os = "macos")]
            mac_cmd: sc.meta,
            #[cfg(target_os = "macos")]
            command: sc.meta,
            #[cfg(not(target_os = "macos"))]
            ctrl: sc.meta, // On non-macOS, ctrl field holds Cmd
            #[cfg(not(target_os = "macos"))]
            command: sc.meta,
        };
        // Exact match should work
        let exact_input = make_input(required_mods, key);
        assert!(
            sc.matches(&exact_input),
            "{:?} should match with exact modifiers",
            action
        );

        // Extra Shift should NOT match (unless already required)
        if !sc.shift {
            let extra_shift = Modifiers {
                shift: true,
                ..required_mods
            };
            let extra_shift_input = make_input(extra_shift, key);
            assert!(
                !sc.matches(&extra_shift_input),
                "{:?} should NOT match with extra Shift",
                action
            );
        }

        // Extra Cmd should NOT match (unless already required)
        if !sc.meta {
            #[cfg(target_os = "macos")]
            let extra_cmd = Modifiers {
                mac_cmd: true,
                command: true,
                ..required_mods
            };
            #[cfg(not(target_os = "macos"))]
            let extra_cmd = Modifiers {
                ctrl: true,
                command: true,
                mac_cmd: false,
                ..required_mods
            };
            let extra_cmd_input = make_input(extra_cmd, key);
            assert!(
                !sc.matches(&extra_cmd_input),
                "{:?} should NOT match with extra Cmd",
                action
            );
        }

        // Extra Alt should NOT match (unless already required)
        if !sc.alt {
            let extra_alt = Modifiers {
                alt: true,
                ..required_mods
            };
            let extra_alt_input = make_input(extra_alt, key);
            assert!(
                !sc.matches(&extra_alt_input),
                "{:?} should NOT match with extra Alt",
                action
            );
        }
    }
}

