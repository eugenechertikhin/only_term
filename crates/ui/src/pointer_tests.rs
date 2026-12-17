use super::*;
#[test]
fn selection_finishes_on_release_or_word_and_line_clicks() {
    use SelectionAction::*;
    assert!(!selection_complete(Start, false));
    assert!(!selection_complete(Extend, false));
    assert!(selection_complete(Extend, true));
    assert!(selection_complete(Word, false));
    assert!(selection_complete(Line, false));
}

#[test]
fn mouse_protocols_use_one_based_cells() {
    let cell = vec2(1.5, 3.2);
    let plain = egui::Modifiers::NONE;
    assert_eq!(
        encode_report(TermMode::SGR_MOUSE, cell, 0, false, plain).unwrap(),
        b"\x1b[<0;2;4M"
    );
    assert_eq!(
        encode_report(TermMode::SGR_MOUSE, cell, 2, true, egui::Modifiers::CTRL).unwrap(),
        b"\x1b[<18;2;4m"
    );
    assert_eq!(
        encode_report(TermMode::empty(), cell, 0, true, plain).unwrap(),
        [27, 91, 77, 35, 34, 36]
    );
    assert!(encode_report(TermMode::empty(), vec2(224., 0.), 0, false, plain).is_none());
}
