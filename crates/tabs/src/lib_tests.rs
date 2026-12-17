use super::*;
#[test]
fn stable_ids_and_neighbor_after_close() {
    let mut tabs = Tabs::default();
    let a = tabs.open("a");
    let b = tabs.open("b");
    let c = tabs.open("c");
    tabs.move_to(c, a);
    assert_eq!(tabs.active(), Some(c));
    assert_eq!(tabs.close(b), Some("b"));
    assert_eq!(tabs.active(), Some(c));
    tabs.close(c);
    assert_eq!(tabs.active(), Some(a));
    tabs.close(a);
    assert_eq!(tabs.active(), None);
    assert_ne!(tabs.open("d"), a);
}
#[test]
fn numbered_tabs_and_wrap() {
    let mut tabs = Tabs::default();
    for i in 1..=10 {
        tabs.open(i);
    }
    tabs.cycle(false);
    assert_eq!(tabs.current_mut(), Some(&mut 1));
    tabs.cycle(true);
    tabs.select_index(99);
    assert_eq!(tabs.current_mut(), Some(&mut 10));
    tabs.select_index(0);
    tabs.select_index(9);
    assert_eq!(tabs.current_mut(), Some(&mut 10));
}
