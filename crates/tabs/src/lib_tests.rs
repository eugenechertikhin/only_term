use super::*;
#[test]
fn stable_ids_and_neighbor_after_close() {
    let mut tabs = Tabs::default();
    let a = tabs.open("a", Placement::End);
    let b = tabs.open("b", Placement::End);
    let c = tabs.open("c", Placement::End);
    tabs.move_to(c, a);
    assert_eq!(tabs.active(), Some(c));
    assert_eq!(tabs.close(b), Some("b"));
    assert_eq!(tabs.active(), Some(c));
    tabs.close(c);
    assert_eq!(tabs.active(), Some(a));
    tabs.close(a);
    assert_eq!(tabs.active(), None);
    assert_ne!(tabs.open("d", Placement::End), a);
}
#[test]
fn numbered_tabs_and_wrap() {
    let mut tabs = Tabs::default();
    for i in 1..=10 {
        tabs.open(i, Placement::End);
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

#[test]
fn new_tab_opens_immediately_after_active_tab() {
    let mut tabs = Tabs::default();
    let a = tabs.open("a", Placement::End);
    let b = tabs.open("b", Placement::End);
    let c = tabs.open("c", Placement::End);
    tabs.select(b);

    let new = tabs.open("new", Placement::AfterActive);

    assert_eq!(tabs.active(), Some(new));
    assert_eq!(
        tabs.iter().map(|(id, _)| id).collect::<Vec<_>>(),
        [a, b, new, c]
    );
}

#[test]
fn append_activates_last_tab_even_when_middle_tab_selected() {
    let mut tabs = Tabs::default();
    let a = tabs.open("a", Placement::End);
    let b = tabs.open("b", Placement::End);
    let c = tabs.open("c", Placement::End);
    tabs.select(b);

    let new = tabs.open("new", Placement::End);

    assert_eq!(tabs.active(), Some(new));
    assert_eq!(
        tabs.iter().map(|(id, _)| id).collect::<Vec<_>>(),
        [a, b, c, new]
    );
}
