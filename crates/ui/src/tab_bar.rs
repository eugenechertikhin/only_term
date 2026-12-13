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
    dragging: Option<Id>,
}

pub const HEIGHT: f32 = 34.0;

// Enter и пробел принадлежат PTY, даже сразу после щелчка по панели.
fn button(ui: &Ui, rect: Rect, label: &str, tip: &str) -> bool {
    let response = ui.interact(rect, ui.scope_id().with(label), Sense::CLICK);
    if response.hovered() {
        ui.painter()
            .rect_filled(rect.shrink(3.0), 5.0, ui.visuals().widgets.hovered.bg_fill);
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(18.0),
        ui.visuals().text_color(),
    );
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
        let mut action = None;
        let mut right = bar.right();
        let mut control = || {
            right -= HEIGHT;
            Rect::from_min_size(egui::pos2(right, bar.top()), vec2(HEIGHT, HEIGHT))
        };
        if button(ui, control(), "+", if ru { "Новый таб" } else { "New tab" }) {
            action = Some(Command::New);
        }
        if bar.width() - HEIGHT < titles.len() as f32 * 110.0 && bar.width() > 160.0 {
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
        let available = (right - bar.left()).max(1.0);
        let count = ((available / 110.0) as usize).max(1).min(titles.len());
        let width = (available / count as f32).min(228.0);
        let index = titles.iter().position(|(id, _)| *id == active)?;
        if self.previous != Some(active) {
            self.first = self.first.min(index).max((index + 1).saturating_sub(count));
            self.previous = Some(active);
        }
        self.first = self.first.min(titles.len() - count);
        let mut target = None;
        for (slot, &(id, title)) in titles.iter().skip(self.first).take(count).enumerate() {
            let rect = Rect::from_min_size(
                bar.min + vec2(slot as f32 * width, 0.0),
                vec2(width, HEIGHT),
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
            if id == active {
                ui.painter().rect_filled(rect, 0, visuals.panel_fill);
                ui.painter().rect_filled(
                    Rect::from_min_size(rect.min, vec2(width, 2.0)),
                    0,
                    visuals.hyperlink_color,
                );
            } else if response.hovered() {
                ui.painter().rect_filled(rect, 0, subtle);
            }
            if self.dragging.is_some()
                && ui.input(|i| i.pointer.interact_pos().is_some_and(|p| rect.contains(p)))
            {
                target = Some(id);
                ui.painter()
                    .rect_filled(rect, 0, visuals.selection.bg_fill.gamma_multiply(0.4));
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
