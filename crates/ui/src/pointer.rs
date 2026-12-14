use egui::{Event, MouseWheelUnit, PointerButton, Rect, Sense, Ui, Vec2, vec2};
use terminal::screen::TermMode;
use terminal::{SelectionAction, Session, screen::Screen};

#[derive(Default)]
pub struct Pointer {
    fraction: f32,
    grab: Option<f32>,
}

fn selection_complete(action: SelectionAction, drag_stopped: bool) -> bool {
    match action {
        SelectionAction::Start => false,
        SelectionAction::Extend => drag_stopped,
        SelectionAction::Word | SelectionAction::Line => true,
    }
}

impl Pointer {
    pub fn handle(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        cell: Vec2,
        session: &Session,
        screen: &Screen,
        prefs: &crate::Options,
    ) -> std::io::Result<bool> {
        let report = prefs.mouse
            && screen.mode.intersects(TermMode::MOUSE_MODE)
            && !ui.input(|i| i.modifiers.shift);
        if report && ui.rect_contains_pointer(area) {
            ui.input(|i| -> std::io::Result<()> {
                for event in &i.events {
                    let (pos, button, release) = match event {
                        Event::PointerButton {
                            pos,
                            button,
                            pressed,
                            ..
                        } => (
                            *pos,
                            match button {
                                PointerButton::Primary => 0,
                                PointerButton::Middle => 1,
                                PointerButton::Secondary => 2,
                                _ => continue,
                            },
                            !*pressed,
                        ),
                        Event::PointerMoved(pos)
                            if screen.mode.contains(TermMode::MOUSE_MOTION)
                                || (screen.mode.contains(TermMode::MOUSE_DRAG)
                                    && i.pointer.any_down()) =>
                        {
                            let b = if i.pointer.primary_down() {
                                0
                            } else if i.pointer.secondary_down() {
                                2
                            } else if i.pointer.middle_down() {
                                1
                            } else {
                                3
                            };
                            (*pos, b + 32, false)
                        }
                        _ => continue,
                    };
                    if area.contains(pos) {
                        send(
                            session,
                            screen.mode,
                            (pos - area.min) / cell,
                            button,
                            release,
                            i.modifiers,
                        )?;
                    }
                }
                Ok(())
            })?;
        }
        let mut changed = false;
        if prefs.wheel != 0 && ui.rect_contains_pointer(if report { area } else { ui.max_rect() }) {
            self.fraction += ui.input(|i| {
                i.events
                    .iter()
                    .map(|e| match e {
                        Event::MouseWheel { delta, unit, .. } => {
                            delta.y
                                * match unit {
                                    MouseWheelUnit::Point => prefs.wheel as f32 / (3.0 * cell.y),
                                    MouseWheelUnit::Line => prefs.wheel as f32,
                                    MouseWheelUnit::Page => screen.rows.len() as f32,
                                }
                        }
                        _ => 0.0,
                    })
                    .sum::<f32>()
            });
            let lines = self.fraction.trunc() as i32;
            self.fraction -= lines as f32;
            if report {
                if let Some(pos) = ui.input(|i| i.pointer.hover_pos()) {
                    let m = ui.input(|i| i.modifiers);
                    for _ in 0..lines.unsigned_abs().min(100) {
                        send(
                            session,
                            screen.mode,
                            (pos - area.min) / cell,
                            if lines > 0 { 64 } else { 65 },
                            false,
                            m,
                        )?;
                    }
                }
            } else if lines != 0 && screen.history > 0 {
                session.scroll(lines);
                changed = true;
            }
        }

        if report {
            return Ok(false);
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
            let finished = response.drag_stopped_by(PointerButton::Primary);
            let action = if prefs.line && response.triple_clicked() {
                SelectionAction::Line
            } else if prefs.word && response.double_clicked() {
                SelectionAction::Word
            } else if response.clicked() {
                SelectionAction::Start
            } else if response.dragged_by(PointerButton::Primary) || finished {
                if response.drag_started()
                    && let Some(origin) = ui.input(|i| i.pointer.press_origin())
                {
                    select(SelectionAction::Start, origin);
                }
                SelectionAction::Extend
            } else {
                return Ok(changed);
            };
            select(action, pos);
            changed = true;
            if prefs.copy_on_select && selection_complete(action, finished) {
                crate::input::copy_selection(ui, session);
            }
        }
        Ok(changed)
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

fn send(
    session: &Session,
    mode: TermMode,
    cell: Vec2,
    button: u8,
    release: bool,
    m: egui::Modifiers,
) -> std::io::Result<()> {
    if let Some(bytes) = encode_report(mode, cell, button, release, m) {
        session.mouse_report(bytes)?;
    }
    Ok(())
}

fn encode_report(
    mode: TermMode,
    cell: Vec2,
    button: u8,
    release: bool,
    m: egui::Modifiers,
) -> Option<Vec<u8>> {
    let (x, y) = (cell.x as usize + 1, cell.y as usize + 1);
    let flags = 8 * u8::from(m.alt) + 16 * u8::from(m.ctrl);
    if mode.contains(TermMode::SGR_MOUSE) {
        let suffix = if release { 'm' } else { 'M' };
        Some(format!("\x1b[<{};{x};{y}{suffix}", button + flags).into_bytes())
    } else {
        let mut bytes = vec![27, 91, 77, 32 + flags + if release { 3 } else { button }];
        for n in [x, y] {
            if mode.contains(TermMode::UTF8_MOUSE) && n <= 2015 {
                bytes.extend_from_slice(
                    char::from_u32((32 + n) as u32)
                        .unwrap()
                        .encode_utf8(&mut [0; 4])
                        .as_bytes(),
                );
            } else if n <= 223 {
                bytes.push(32 + n as u8);
            } else {
                return None;
            }
        }
        Some(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_finishes_on_release_or_word_and_line_clicks() {
        use SelectionAction::*;
        assert!(!selection_complete(Start, false));
        assert!(!selection_complete(Extend, false));
        assert!(selection_complete(Extend, true));
        assert!(selection_complete(Word, false));
        assert!(selection_complete(Line, false));
    }

    #[test]
    fn mouse_protocols_use_one_based_cells() {
        let cell = vec2(1.5, 3.2);
        let plain = egui::Modifiers::NONE;
        assert_eq!(
            encode_report(TermMode::SGR_MOUSE, cell, 0, false, plain).unwrap(),
            b"\x1b[<0;2;4M"
        );
        assert_eq!(
            encode_report(TermMode::SGR_MOUSE, cell, 2, true, egui::Modifiers::CTRL).unwrap(),
            b"\x1b[<18;2;4m"
        );
        assert_eq!(
            encode_report(TermMode::empty(), cell, 0, true, plain).unwrap(),
            [27, 91, 77, 35, 34, 36]
        );
        assert!(encode_report(TermMode::empty(), vec2(224., 0.), 0, false, plain).is_none());
    }
}
