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

#[test]
fn modified_down_uses_csi_in_both_cursor_modes() {
    use Modifiers as M;
    for (mods, expected) in [
        (M::SHIFT, b"\x1b[1;2B"),
        (M::ALT, b"\x1b[1;3B"),
        (M::SHIFT | M::ALT, b"\x1b[1;4B"),
        (M::CTRL, b"\x1b[1;5B"),
        (M::CTRL | M::SHIFT, b"\x1b[1;6B"),
        (M::CTRL | M::ALT, b"\x1b[1;7B"),
        (M::CTRL | M::ALT | M::SHIFT, b"\x1b[1;8B"),
    ] {
        for mode in [false, true] {
            assert_eq!(encode(&[press(Key::ArrowDown, mods)], mode), expected);
        }
    }
}

#[test]
fn special_keys_preserve_modifiers_and_plain_sequences() {
    for (key, plain, shifted) in [
        (Key::Home, "[H", "[1;2H"),
        (Key::End, "[F", "[1;2F"),
        (Key::Insert, "[2~", "[2;2~"),
        (Key::Delete, "[3~", "[3;2~"),
        (Key::PageUp, "[5~", "[5;2~"),
        (Key::PageDown, "[6~", "[6;2~"),
        (Key::F1, "OP", "[1;2P"),
        (Key::F2, "OQ", "[1;2Q"),
        (Key::F3, "OR", "[1;2R"),
        (Key::F4, "OS", "[1;2S"),
        (Key::F5, "[15~", "[15;2~"),
        (Key::F6, "[17~", "[17;2~"),
        (Key::F7, "[18~", "[18;2~"),
        (Key::F8, "[19~", "[19;2~"),
        (Key::F9, "[20~", "[20;2~"),
        (Key::F10, "[21~", "[21;2~"),
        (Key::F11, "[23~", "[23;2~"),
        (Key::F12, "[24~", "[24;2~"),
    ] {
        for (mods, expected) in [(Modifiers::NONE, plain), (Modifiers::SHIFT, shifted)] {
            assert_eq!(
                encode(&[press(key, mods)], false),
                format!("\x1b{expected}").as_bytes(),
                "{key:?}"
            );
        }
    }
    assert_eq!(
        encode(&[press(Key::Tab, Modifiers::SHIFT)], false),
        b"\x1b[Z"
    );
}

#[test]
fn ctrl_close_bracket_sends_group_separator() {
    let events = [press(Key::CloseBracket, Modifiers::CTRL)];
    for mode in [false, true] {
        assert!(matches!(
            actions(&Default::default(), &events, mode).as_slice(),
            [Action::Write(bytes)] if bytes == b"\x1d"
        ));
    }
}

#[test]
fn ctrl_punctuation_encodes_ascii_controls() {
    let ctrl = Modifiers::CTRL;
    let shifted = ctrl | Modifiers::SHIFT;
    for (key, mods, byte) in [
        (Key::OpenBracket, ctrl, 0x1b),
        (Key::Backslash, ctrl, 0x1c),
        (Key::CloseBracket, ctrl, 0x1d),
        (Key::Num6, shifted, 0x1e),
        (Key::Minus, shifted, 0x1f),
        (Key::Num2, shifted, 0x00),
        (Key::Questionmark, shifted, 0x7f),
        (Key::Slash, shifted, 0x7f),
        (Key::Space, ctrl, 0x00),
    ] {
        assert_eq!(encode(&[press(key, mods)], false), [byte], "{key:?}");
    }
}

#[test]
fn bracket_text_and_application_shortcuts_are_unchanged() {
    let events = [
        press(Key::CloseBracket, Modifiers::NONE),
        Event::Text("]".into()),
        press(Key::CloseBracket, Modifiers::CTRL | Modifiers::ALT),
        press(Key::CloseBracket, Modifiers::MAC_CMD | Modifiers::SHIFT),
    ];
    assert_eq!(encode(&events, false), b"]");
}
