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
