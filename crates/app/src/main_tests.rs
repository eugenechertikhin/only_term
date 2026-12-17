use super::*;

#[test]
fn closing_root_keeps_child_tabs_and_focus() {
    let mut windows = Windows::new(vec!["root"]);
    let first = ViewportId::from_hash_of(1);
    let second = ViewportId::from_hash_of(2);
    windows.items.push((first, vec!["a", "b"]));
    windows.items.push((second, vec!["c"]));
    windows.focus(first);
    windows.remove(ViewportId::ROOT);
    assert_eq!(windows.active(), Some(first));
    assert_eq!(windows.get(first).unwrap(), &["a", "b"]);
    windows.remove(first);
    assert_eq!(windows.active(), Some(second));
    assert_eq!(windows.get(second).unwrap(), &["c"]);
    windows.remove(second);
    assert_eq!(windows.active(), None);
}

#[test]
fn one_quit_owner_until_cancel_or_confirm() {
    let mut windows = Windows::new(1);
    let child = ViewportId::from_hash_of(1);
    windows.items.push((child, 2));
    assert_eq!(windows.request_quit(), Some(child));
    windows.focus(ViewportId::ROOT);
    assert_eq!(windows.request_quit(), Some(child));
    windows.resolve_quit(false);
    assert_eq!(windows.items.len(), 2);
    assert_eq!(windows.quit, None);
    assert_eq!(windows.request_quit(), Some(ViewportId::ROOT));
    windows.remove(ViewportId::ROOT);
    assert_eq!(windows.quit, Some(child));
    windows.resolve_quit(true);
    assert!(windows.items.is_empty());
}
