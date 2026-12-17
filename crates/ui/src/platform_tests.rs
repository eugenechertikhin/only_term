use super::*;

#[test]
fn unavailable_family_uses_platform_default_or_first_available() {
    let fonts = fonts();
    let expected = if fonts.mono.contains_key(DEFAULT_FONT) {
        DEFAULT_FONT
    } else {
        fonts.names().next().unwrap_or(DEFAULT_FONT)
    };
    assert_eq!(fonts.resolve("Missing Font for oterm test"), expected);
    assert_eq!(
        fonts.definitions("Missing Font for oterm test"),
        fonts.definitions(expected)
    );
}

#[test]
fn selected_family_loads_the_correct_face_including_collection_index() {
    let fonts = fonts();
    for name in fonts.names() {
        assert_eq!(fonts.resolve(name), name);
        let definitions = fonts.definitions(name);
        let primary = &definitions.families[&FontFamily::Monospace][0];
        let actual = &definitions.font_data[primary];
        let expected = &fonts.mono[name];
        assert_eq!(actual.index, expected.index());
        assert!(
            actual.bytes() == expected.load(None).unwrap().as_ref(),
            "{name}"
        );
    }
}

#[cfg(target_os = "macos")]
#[test]
fn macos_system_fonts_are_available() {
    let fonts = fonts();
    assert!(fonts.mono.contains_key("SF Mono"));
    assert!(!fonts.mono.contains_key("Helvetica"));
    assert!(
        fonts
            .definitions(DEFAULT_FONT)
            .font_data
            .contains_key("interface")
    );
}
