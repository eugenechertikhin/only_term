//! Панель табов и её команды. Индексы используются только для горячих клавиш.
use egui::{Align2, Color32, FontId, Rect, Sense, Ui, vec2};
use tabs::Id;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    New,
    Close(Id),
    Activate(Id),
    Number(usize),
    Cycle(bool),
    Move(Id, Id),
}

#[derive(Default)]
pub struct Bar {
    first: usize,
    previous: Option<Id>,
    visible_count: usize,
    dragging: Option<Id>,
}

pub const HEIGHT: f32 = 34.0;
const GAP: f32 = 4.0;
const RADIUS: f32 = 6.0;
const MIN_WIDTH: f32 = 110.0;

struct Layout {
    arrows: bool,
    count: usize,
    width: f32,
}

impl Layout {
    fn new(bar_width: f32, tabs: usize) -> Self {
        // В каждом слоте есть один промежуток. Последний отделяет таб от кнопок.
        let available = bar_width - HEIGHT - GAP;
        let slot = MIN_WIDTH + GAP;
        let arrows = available < tabs as f32 * slot && bar_width > 160.0;
        let space = if arrows {
            available - 2.0 * HEIGHT
        } else {
            available
        };
        let count = ((space / slot) as usize).max(1).min(tabs);
        let width = (space / count.max(1) as f32 - GAP).max(0.0);
        Self {
            arrows,
            count,
            width,
        }
    }
}

// Enter и пробел принадлежат PTY, даже сразу после щелчка по панели.
fn button(ui: &Ui, rect: Rect, label: &str, tip: &str) -> bool {
    let response = ui.interact(rect, ui.scope_id().with(label), Sense::CLICK);
    let fg = ui.visuals().text_color();
    if label == "+" {
        let center = rect.center();
        let fill = if response.hovered() {
            fg.gamma_multiply(0.14)
        } else {
            Color32::TRANSPARENT
        };
        ui.painter()
            .circle(center, 12.0, fill, (1.0, fg.gamma_multiply(0.5)));
        for axis in [vec2(5.0, 0.0), vec2(0.0, 5.0)] {
            ui.painter()
                .line_segment([center - axis, center + axis], (1.5, fg));
        }
    } else {
        if response.hovered() {
            ui.painter()
                .rect_filled(rect.shrink(3.0), RADIUS, fg.gamma_multiply(0.1));
        }
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(18.0),
            fg,
        );
    }
    response
        .on_hover_text(tip)
        .clicked_by(egui::PointerButton::Primary)
}

impl Bar {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        titles: &[(Id, &str)],
        active: Id,
        ru: bool,
    ) -> Option<Command> {
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
        let visuals = ui.visuals();
        let subtle = if visuals.dark_mode {
            Color32::from_white_alpha(18)
        } else {
            Color32::from_black_alpha(15)
        };
        ui.painter().rect_filled(bar, 0, subtle);
        let index = titles.iter().position(|(id, _)| *id == active)?;
        let Layout {
            arrows,
            count,
            width,
        } = Layout::new(bar.width(), titles.len());
        let mut action = None;
        let mut right = bar.right();
        let mut control = || {
            right -= HEIGHT;
            Rect::from_min_size(egui::pos2(right, bar.top()), vec2(HEIGHT, HEIGHT))
        };
        if button(ui, control(), "+", if ru { "Новый таб" } else { "New tab" }) {
            action = Some(Command::New);
        }
        if arrows {
            if button(
                ui,
                control(),
                "›",
                if ru { "Правее" } else { "Scroll right" },
            ) {
                self.first += 1;
            }
            if button(ui, control(), "‹", if ru { "Левее" } else { "Scroll left" }) {
                self.first = self.first.saturating_sub(1);
            }
        }
        if self.previous != Some(active) || count < self.visible_count {
            self.first = self.first.min(index).max((index + 1).saturating_sub(count));
            self.previous = Some(active);
        }
        self.visible_count = count;
        self.first = self.first.min(titles.len() - count);
        let mut target = None;
        for (slot, &(id, title)) in titles.iter().skip(self.first).take(count).enumerate() {
            let rect = Rect::from_min_size(
                bar.min + vec2(GAP + slot as f32 * (width + GAP), GAP),
                vec2(width, HEIGHT - 2.0 * GAP),
            );
            let mut body = rect;
            body.max.x = (rect.right() - 26.0).max(rect.left());
            let response = ui.interact(body, ui.scope_id().with(id), Sense::CLICK | Sense::DRAG);
            if response.clicked_by(egui::PointerButton::Primary) {
                action = Some(Command::Activate(id));
            }
            if response.drag_started() {
                self.dragging = Some(id);
            }
            let fill = if id == active {
                Color32::from_white_alpha(if visuals.dark_mode { 32 } else { 255 })
            } else if response.hovered() {
                Color32::from_black_alpha(9)
            } else {
                Color32::from_black_alpha(if visuals.dark_mode { 38 } else { 17 })
            };
            ui.painter().rect_filled(rect, RADIUS, fill);
            ui.painter().rect_stroke(
                rect,
                RADIUS,
                (1.0, visuals.text_color().gamma_multiply(0.14)),
                egui::StrokeKind::Inside,
            );
            if self.dragging.is_some()
                && ui.input(|i| i.pointer.interact_pos().is_some_and(|p| rect.contains(p)))
            {
                target = Some(id);
                ui.painter()
                    .rect_filled(rect, RADIUS, visuals.text_color().gamma_multiply(0.12));
            }
            let fg = if id == active {
                visuals.text_color()
            } else {
                visuals.weak_text_color()
            };
            let font = FontId::proportional(13.0);
            let painter = ui.painter_at(body.shrink2(vec2(6.0, 0.0)));
            let galley = painter.layout_no_wrap(title.into(), font, fg);
            let x = (body.right() - 6.0 - galley.size().x).min(body.left() + 10.0);
            painter.galley(
                egui::pos2(x, body.center().y - galley.size().y / 2.0),
                galley,
                fg,
            );
            response.on_hover_text(title);
            let close_rect =
                Rect::from_center_size(rect.right_center() - vec2(14.0, 0.0), vec2(20.0, 20.0));
            let close = ui.interact(close_rect, ui.scope_id().with((id, "close")), Sense::CLICK);
            if close.hovered() {
                ui.painter().rect_filled(close_rect, 5.0, subtle);
            }
            ui.painter().text(
                close_rect.center(),
                Align2::CENTER_CENTER,
                "×",
                FontId::proportional(16.0),
                fg,
            );
            if close
                .on_hover_text(if ru {
                    "Закрыть таб"
                } else {
                    "Close tab"
                })
                .clicked_by(egui::PointerButton::Primary)
            {
                action = Some(Command::Close(id));
            }
        }
        if !ui.input(|i| i.pointer.primary_down())
            && let Some(source) = self.dragging.take()
            && let Some(to) = target
            && source != to
        {
            self.previous = None;
            action = Some(Command::Move(source, to));
        }
        action
    }
}

#[cfg(test)]
mod tests {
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
}
