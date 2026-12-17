use super::*;
use egui::Modifiers;

fn press(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[test]
fn terminal_shortcuts_preserve_ctrl_c_and_ctrl_k() {
    let shortcut = Modifiers {
        mac_cmd: cfg!(target_os = "macos"),
        ctrl: !cfg!(target_os = "macos"),
        shift: !cfg!(target_os = "macos"),
        command: true,
        ..Default::default()
    };
    assert!(matches!(
        actions(&Default::default(),&[press(Key::K, shortcut), press(Key::K, Modifiers::CTRL)],false).as_slice(),
        [Action::ClearScreen, Action::Write(bytes)] if bytes == b"\x0b"
    ));
    let events = [
        press(Key::A, shortcut),
        press(Key::C, shortcut),
        press(Key::V, shortcut),
        Event::Paste("текст".into()),
        press(Key::C, Modifiers::CTRL),
    ];
    assert!(
        matches!(actions(&Default::default(),&events,false).as_slice(),
            [Action::SelectAll,Action::Copy,Action::RequestPaste,Action::Paste(s),Action::Write(bytes)]
            if s=="текст" && bytes==b"\x03")
    );
}

#[test]
fn keyboard_bytes() {
    let events = [
        Event::Text("Привет".into()),
        press(Key::Enter, Modifiers::NONE),
        press(Key::Backspace, Modifiers::NONE),
        press(Key::Tab, Modifiers::NONE),
        press(Key::C, Modifiers::CTRL),
    ];
    assert_eq!(encode(&events, false), "Привет\r\x7f\t\x03".as_bytes());
}

#[test]
fn cursor_keys_follow_terminal_mode() {
    let events = [
        press(Key::ArrowUp, Modifiers::NONE),
        press(Key::ArrowLeft, Modifiers::NONE),
    ];
    assert_eq!(encode(&events, false), b"\x1b[A\x1b[D");
    assert_eq!(encode(&events, true), b"\x1bOA\x1bOD");
}
