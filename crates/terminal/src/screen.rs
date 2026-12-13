//! Снимок видимой сетки. Один потребитель на сессию.
use super::Session;
use alacritty_terminal::{
    grid::Dimensions,
    index::Point,
    index::{Column, Line},
    selection::SelectionRange,
    term::{RenderableCursor, TermDamage, TermMode},
};
pub use alacritty_terminal::{
    term::{
        cell::{Cell, Flags},
        color::Colors,
    },
    vte::ansi::{Color, CursorShape, NamedColor},
};

#[derive(Default)]
pub struct Screen {
    pub rows: Vec<Vec<Cell>>,
    pub cursor: Option<RenderableCursor>,
    pub colors: Colors,
    pub application_cursor: bool,
    pub offset: usize,
    pub history: usize,
    selection: Option<SelectionRange>,
}

impl Screen {
    pub fn selected(&self, x: usize, y: usize) -> bool {
        self.selection.is_some_and(|range| {
            range.contains(Point::new(Line(y as i32 - self.offset as i32), Column(x)))
        })
    }

    pub fn update(&mut self, session: &Session) {
        let mut term = session.term.lock();
        let width = term.columns();
        let height = term.screen_lines();
        let offset = term.grid().display_offset();
        let resized =
            self.rows.len() != height || self.rows.first().is_none_or(|r| r.len() != width);
        let changes = if resized || self.offset != offset {
            None
        } else {
            match term.damage() {
                TermDamage::Full => None,
                TermDamage::Partial(lines) => Some(lines.collect::<Vec<_>>()),
            }
        };
        let grid = term.grid();
        let line = |y: usize| &grid[Line(y as i32 - offset as i32)];
        if let Some(changes) = changes {
            for change in changes {
                let start = change.left;
                let end = (change.right + 1).min(width);
                if start < end {
                    self.rows[change.line][start..end]
                        .clone_from_slice(&line(change.line)[Column(start)..Column(end)]);
                }
            }
        } else {
            self.rows.resize_with(height, Vec::new);
            for (y, row) in self.rows.iter_mut().enumerate() {
                row.clear();
                row.extend_from_slice(&line(y)[..]);
            }
        }
        let content = term.renderable_content();
        self.selection = content.selection;
        self.offset = offset;
        self.history = term.history_size();
        self.colors = *content.colors;
        self.application_cursor = content.mode.contains(TermMode::APP_CURSOR);
        let mut cursor = content.cursor;
        cursor.point.line.0 += offset as i32;
        self.cursor = Some(cursor);
        term.reset_damage();
    }
}
