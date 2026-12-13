//! Работа с историей и выделением в координатах видимой сетки.
use super::Session;
use alacritty_terminal::{
    grid::{Dimensions, Scroll},
    index::{Column, Point, Side},
    selection::{Selection, SelectionType},
    term::{TermMode, viewport_to_point},
    vte::ansi::{ClearMode, Handler},
};
use std::io;

#[derive(Clone, Copy)]
pub enum SelectionAction {
    Start,
    Extend,
    Word,
    Line,
}

impl Session {
    pub fn clear_scrollback(&self) {
        let mut term = self.term.lock();
        term.scroll_display(Scroll::Bottom);
        term.clear_screen(ClearMode::Saved);
    }

    pub fn scroll(&self, lines: i32) {
        self.term.lock().scroll_display(Scroll::Delta(lines));
    }

    pub fn scroll_to(&self, offset: usize) {
        let mut term = self.term.lock();
        let delta = offset.min(term.history_size()) as i32 - term.grid().display_offset() as i32;
        term.scroll_display(Scroll::Delta(delta));
    }

    pub fn select(&self, action: SelectionAction, x: usize, y: usize, right: bool) {
        let mut term = self.term.lock();
        let point = viewport_to_point(
            term.grid().display_offset(),
            Point::new(
                y.min(term.screen_lines() - 1),
                Column(x.min(term.columns() - 1)),
            ),
        );
        let side = if right { Side::Right } else { Side::Left };
        let kind = match action {
            SelectionAction::Start => SelectionType::Simple,
            SelectionAction::Word => SelectionType::Semantic,
            SelectionAction::Line => SelectionType::Lines,
            SelectionAction::Extend => {
                if let Some(selection) = term.selection.as_mut() {
                    selection.update(point, side);
                }
                return;
            }
        };
        term.selection = Some(Selection::new(kind, point, side));
    }

    pub fn select_all(&self) {
        let mut term = self.term.lock();
        let mut selection = Selection::new(
            SelectionType::Simple,
            Point::new(term.topmost_line(), Column(0)),
            Side::Left,
        );
        selection.update(
            Point::new(term.bottommost_line(), term.last_column()),
            Side::Right,
        );
        term.selection = Some(selection);
    }

    pub fn selected_text(&self) -> Option<String> {
        self.term.lock().selection_to_string()
    }

    pub(crate) fn follow_input(&self) {
        let mut term = self.term.lock();
        term.selection = None;
        if term.grid().display_offset() != 0 {
            term.scroll_display(Scroll::Bottom);
        }
    }

    pub fn paste(&self, text: &str) -> io::Result<()> {
        if text.is_empty() {
            return Ok(());
        }
        let bracketed = self.term.lock().mode().contains(TermMode::BRACKETED_PASTE);
        self.write(paste_bytes(text, bracketed).as_bytes())
    }
}

fn paste_bytes(text: &str, bracketed: bool) -> String {
    let text = text.replace("\r\n", "\n");
    if bracketed {
        // Содержимое буфера не должно досрочно закрывать режим вставки.
        let text = text.replace(['\x1b', '\u{009b}', '\x03'], "");
        format!("\x1b[200~{text}\x1b[201~")
    } else {
        text.replace('\n', "\r")
    }
}

#[cfg(test)]
mod tests {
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
}
