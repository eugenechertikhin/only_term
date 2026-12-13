use egui::{Event, MouseWheelUnit, PointerButton, Rect, Sense, Ui, Vec2, vec2};
use terminal::{SelectionAction, Session, screen::Screen};

#[derive(Default)]
pub struct Pointer {
    fraction: f32,
    grab: Option<f32>,
}

impl Pointer {
    pub fn handle(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        cell: Vec2,
        session: &Session,
        screen: &Screen,
    ) -> bool {
        let mut changed = false;
        if ui.rect_contains_pointer(ui.max_rect()) {
            self.fraction += ui.input(|i| {
                i.events
                    .iter()
                    .map(|e| match e {
                        Event::MouseWheel { delta, unit, .. } => {
                            delta.y
                                * match unit {
                                    MouseWheelUnit::Point => 1.0 / cell.y,
                                    MouseWheelUnit::Line => 3.0,
                                    MouseWheelUnit::Page => screen.rows.len() as f32,
                                }
                        }
                        _ => 0.0,
                    })
                    .sum::<f32>()
            });
            let lines = self.fraction.trunc() as i32;
            self.fraction -= lines as f32;
            if lines != 0 && screen.history > 0 {
                session.scroll(lines);
                changed = true;
            }
        }

        let response = ui
            .interact(area, ui.scope_id().with("text"), Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::Text);
        let select = |action, pos: egui::Pos2| {
            let x = (pos.x - area.left()) / cell.x;
            let y = (pos.y - area.top()) / cell.y;
            session.select(
                action,
                x as usize,
                y as usize,
                x.fract() >= 0.5 || x >= screen.rows[0].len() as f32,
            );
        };
        if let Some(pos) = response.interact_pointer_pos() {
            if response.triple_clicked() {
                select(SelectionAction::Line, pos);
                changed = true;
            } else if response.double_clicked() {
                select(SelectionAction::Word, pos);
                changed = true;
            } else if response.clicked() {
                select(SelectionAction::Start, pos);
                changed = true;
            } else if response.dragged_by(PointerButton::Primary)
                || response.drag_stopped_by(PointerButton::Primary)
            {
                if response.drag_started()
                    && let Some(origin) = ui.input(|i| i.pointer.press_origin())
                {
                    select(SelectionAction::Start, origin);
                }
                select(SelectionAction::Extend, pos);
                changed = true;
            }
        }
        changed
    }

    pub fn scrollbar(&mut self, ui: &mut Ui, area: Rect, session: &Session, screen: &Screen) {
        if screen.history == 0 || area.height() <= 24.0 {
            self.grab = None;
            return;
        }
        let track = Rect::from_min_size(area.right_top(), vec2(12.0, area.height()));
        let history = screen.history as f32;
        let rows = screen.rows.len() as f32;
        let height = (track.height() * rows / (rows + history)).max(24.0);
        let travel = track.height() - height;
        let top = track.top() + travel * (1.0 - screen.offset as f32 / history);
        let response = ui.interact(track, ui.scope_id().with("scroll"), Sense::drag());
        if ui.ctx().current_pass_index() == 0 {
            if let Some(pos) = response.interact_pointer_pos()
                && response.dragged_by(PointerButton::Primary)
            {
                let grab = *self.grab.get_or_insert_with(|| {
                    let offset = pos.y - top;
                    if (0.0..height).contains(&offset) {
                        offset
                    } else {
                        height * 0.5
                    }
                });
                let fraction = ((pos.y - track.top() - grab) / travel).clamp(0.0, 1.0);
                let offset = ((1.0 - fraction) * history).round() as usize;
                if offset != screen.offset {
                    session.scroll_to(offset);
                    ui.ctx().request_repaint();
                }
            } else {
                self.grab = None;
            }
        }
        let color =
            ui.visuals()
                .text_color()
                .gamma_multiply(if response.hovered() || response.dragged() {
                    0.65
                } else {
                    0.32
                });
        let thumb = Rect::from_min_size(egui::pos2(track.left() + 3.0, top), vec2(6.0, height));
        ui.painter().rect_filled(thumb, 3.0, color);
    }
}
