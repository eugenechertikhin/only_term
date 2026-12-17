use super::*;

#[test]
fn uses_available_system_locale() {
    assert_eq!(utf8_locale("ru", Some("RU")), "ru_RU.UTF-8");
    assert_eq!(utf8_locale("de", Some("DE")), "de_DE.UTF-8");
}

#[test]
fn missing_or_unsupported_locale_uses_utf8_fallback() {
    assert_eq!(utf8_locale("de", None), FALLBACK);
    assert_eq!(utf8_locale("zz", Some("ZZ")), FALLBACK);
}
