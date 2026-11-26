use eframe::egui::{Color32, ColorImage, Event, Key, Modifiers};
use emerald_note::app;
use std::sync::Arc;

#[test]
fn event_copy_returns_copy_command() {
    let events = vec![Event::Copy];
    let cmd = app::clipboard_command(&events);
    assert!(matches!(cmd, Some(app::ClipboardCommand::Copy)));
}

#[test]
fn event_cut_returns_copy_command() {
    let events = vec![Event::Cut];
    let cmd = app::clipboard_command(&events);
    assert!(matches!(cmd, Some(app::ClipboardCommand::Copy)));
}

#[test]
fn event_paste_text_returns_paste_text() {
    let events = vec![Event::Paste("hello".to_string())];
    let cmd = app::clipboard_command(&events);
    assert!(matches!(cmd, Some(app::ClipboardCommand::PasteText(s)) if s == "hello"));
}

#[test]
fn event_paste_image_returns_paste_image() {
    let image = Arc::new(ColorImage::new([2, 2], vec![Color32::WHITE; 4]));
    let events = vec![Event::PasteImage(image)];
    let cmd = app::clipboard_command(&events);
    assert!(matches!(cmd, Some(app::ClipboardCommand::PasteImage(_))));
}

#[test]
fn key_cmd_c_returns_copy() {
    let events = vec![Event::Key {
        key: Key::C,
        pressed: true,
        repeat: false,
        modifiers: Modifiers {
            mac_cmd: true,
            command: true,
            ..Modifiers::NONE
        },
        physical_key: None,
    }];
    let cmd = app::clipboard_command(&events);
    assert!(matches!(cmd, Some(app::ClipboardCommand::Copy)));
}

#[test]
fn key_cmd_v_returns_paste_text() {
    let events = vec![Event::Key {
        key: Key::V,
        pressed: true,
        repeat: false,
        modifiers: Modifiers {
            mac_cmd: true,
            command: true,
            ..Modifiers::NONE
        },
        physical_key: None,
    }];
    let cmd = app::clipboard_command(&events);
    assert!(matches!(cmd, Some(app::ClipboardCommand::PasteText(_))));
}

#[test]
fn key_bare_c_no_command_does_not_return_copy() {
    let events = vec![Event::Key {
        key: Key::C,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
        physical_key: None,
    }];
    let cmd = app::clipboard_command(&events);
    assert!(
        cmd.is_none(),
        "Bare C without Cmd should not trigger clipboard"
    );
}

#[test]
fn key_cmd_x_returns_copy() {
    let events = vec![Event::Key {
        key: Key::X,
        pressed: true,
        repeat: false,
        modifiers: Modifiers {
            mac_cmd: true,
            command: true,
            ..Modifiers::NONE
        },
        physical_key: None,
    }];
    let cmd = app::clipboard_command(&events);
    assert!(matches!(cmd, Some(app::ClipboardCommand::Copy)));
}

#[test]
fn first_event_wins() {
    let events = vec![Event::Copy, Event::Paste("later".to_string())];
    let cmd = app::clipboard_command(&events);
    assert!(matches!(cmd, Some(app::ClipboardCommand::Copy)));
}
