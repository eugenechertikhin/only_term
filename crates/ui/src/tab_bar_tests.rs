use super::*;

#[test]
fn visible_tabs_fill_the_row() {
    for tabs in [1, 2, 5, 30] {
        let layout = Layout::new(1080.0, tabs);
        assert_eq!(layout.arrows, tabs == 30);
        assert_eq!(layout.count, tabs.min(8));
        assert!(layout.width >= MIN_WIDTH);
        let buttons = if layout.arrows { 3.0 } else { 1.0 };
        let total = GAP + layout.count as f32 * (layout.width + GAP) + buttons * HEIGHT;
        assert!((total - 1080.0).abs() < 0.001);
    }
}

#[test]
fn arrows_appear_only_when_tabs_stop_fitting() {
    let exact = HEIGHT + GAP + 4.0 * (MIN_WIDTH + GAP);
    assert!(!Layout::new(exact, 4).arrows);
    assert!(Layout::new(exact - 1.0, 4).arrows);
    assert_eq!(Layout::new(120.0, 4).count, 1);
}
