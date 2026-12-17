use super::*;

#[test]
fn paste_respects_shell_mode() {
    assert_eq!(paste_bytes("Я\r\n2\n3", false), "Я\r2\r3");
    assert_eq!(paste_bytes("Я\r\n2\n3", true), "\x1b[200~Я\n2\n3\x1b[201~");
}

#[test]
fn pasted_text_cannot_end_brackets_early() {
    assert_eq!(
        paste_bytes("a\x1b[201~\x03b", true),
        "\x1b[200~a[201~b\x1b[201~"
    );
}
