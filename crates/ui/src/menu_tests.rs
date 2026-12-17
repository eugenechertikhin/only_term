use super::*;
#[test]
fn conflicting_binding_leaves_original_shortcut_intact() {
    let mut keys = Keys::default();
    let i = keys.0.iter().position(|b| b.action == Tab).unwrap();
    let old = keys.get(Tab);
    assert_eq!(keys.assign(i, keys.get(Window).unwrap()), Err(Window));
    assert_eq!(keys.get(Tab), old);
    let chord = Chord::parse("Ctrl+Shift+Y").unwrap();
    keys.assign(i, chord).unwrap();
    assert_eq!(keys.get(Tab), Some(chord));
}
#[test]
fn defaults_round_trip() {
    let keys = Keys::default();
    for b in &keys.0 {
        if let Some(c) = b.chord {
            assert_eq!(Chord::parse(&c.text()), Some(c));
            assert_eq!(
                keys.0.iter().filter(|other| other.chord == Some(c)).count(),
                1
            );
        } else {
            assert!(b.action == About || (!cfg!(target_os = "macos") && b.action == Number(9)));
        }
    }
    assert_eq!(keys.get(Settings).unwrap().key, Key::Comma);
    assert_eq!(keys.get(Number(0)).unwrap().key, Key::Num1);
    if cfg!(target_os = "macos") {
        let m = Modifiers {
            mac_cmd: true,
            command: true,
            shift: true,
            ..Default::default()
        };
        assert_eq!(keys.find(Key::OpenBracket, m), Some(Previous));
        assert_eq!(keys.find(Key::CloseBracket, m), Some(Next));
        assert_eq!(keys.find(Key::OpenCurlyBracket, m), Some(Previous));
        assert_eq!(keys.find(Key::CloseCurlyBracket, m), Some(Next));
        assert_eq!(keys.find(Key::Tab, Modifiers::CTRL), None);
        assert_eq!(
            keys.find(Key::Tab, Modifiers::CTRL | Modifiers::SHIFT),
            None
        );
    } else {
        assert_eq!(keys.find(Key::Tab, Modifiers::CTRL), Some(Next));
        assert_eq!(
            keys.find(Key::Tab, Modifiers::CTRL | Modifiers::SHIFT),
            Some(Previous)
        );
    }
    assert_eq!(keys.find(Key::C, Modifiers::CTRL), None);
}
