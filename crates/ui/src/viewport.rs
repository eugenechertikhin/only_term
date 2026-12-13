//! Сетка использует общий атлас глифов egui и пакетную отрисовку через Glow.
use egui::{Color32, FontId, Rect, Shape, Stroke, StrokeKind, Ui, Vec2, vec2};
use terminal::{
    Session, Size,
    screen::{Color, Colors, CursorShape, Flags, NamedColor, Screen},
};

struct Palette<'a> {
    limit: u32,
    colors: &'a Colors,
    fg: Color32,
    bg: Color32,
}

impl Palette<'_> {
    fn resolve(&self, color: Color) -> Color32 {
        let rgb = self.raw(color);
        if self.limit > 256
            || match color {
                Color::Spec(_) => false,
                Color::Named(n) => n as u32 >= 256 || (n as u32) < self.limit,
                Color::Indexed(i) => (i as u32) < self.limit,
            }
        {
            return rgb;
        }
        if self.limit == 256 {
            let level = |v: u8| {
                if v < 48 {
                    0
                } else {
                    1 + (v.saturating_sub(75) / 40).min(4)
                }
            };
            let i = 16 + 36 * level(rgb.r()) + 6 * level(rgb.g()) + level(rgb.b());
            return self.raw(Color::Indexed(i));
        }
        (0..16)
            .map(|i| self.raw(Color::Indexed(i)))
            .min_by_key(|c| {
                let d = |a: u8, b: u8| (a as i32 - b as i32).pow(2);
                d(c.r(), rgb.r()) + d(c.g(), rgb.g()) + d(c.b(), rgb.b())
            })
            .unwrap_or(rgb)
    }
    fn raw(&self, color: Color) -> Color32 {
        let index = match color {
            Color::Spec(rgb) => return Color32::from_rgb(rgb.r, rgb.g, rgb.b),
            Color::Named(name) => name as usize,
            Color::Indexed(i) => i as usize,
        };
        if let Some(rgb) = self.colors[index] {
            return Color32::from_rgb(rgb.r, rgb.g, rgb.b);
        }
        const ANSI: [u32; 16] = [
            0x000000, 0xcd3131, 0x0dbc79, 0xe5c07b, 0x2472c8, 0xbc3fbc, 0x11a8cd, 0xe5e5e5,
            0x666666, 0xf14c4c, 0x23d18b, 0xf5f543, 0x3b8eea, 0xd670d6, 0x29b8db, 0xffffff,
        ];
        match index {
            0..16 => {
                let [_, r, g, b] = ANSI[index].to_be_bytes();
                Color32::from_rgb(r, g, b)
            }
            16..232 => {
                let n = index - 16;
                let channel = |i: usize| [0, 95, 135, 175, 215, 255][i % 6];
                Color32::from_rgb(channel(n / 36), channel(n / 6), channel(n))
            }
            232..256 => Color32::from_gray(8 + 10 * (index - 232) as u8),
            i if i == NamedColor::Background as usize => self.bg,
            _ => self.fg,
        }
    }
}

#[derive(Default)]
pub struct Viewport {
    screen: Screen,
    pointer: crate::pointer::Pointer,
}

impl Viewport {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        session: &mut Session,
        interactive: bool,
        prefs: &crate::Options,
    ) -> std::io::Result<()> {
        let font = egui::TextStyle::Monospace.resolve(ui.style());
        let scale = ui.ctx().pixels_per_point();
        let pixels = ui
            .fonts_mut(|fonts| vec2(fonts.glyph_width(&font, 'M'), fonts.row_height(&font)) * scale)
            .round()
            .max(Vec2::splat(1.0));
        let cell = pixels / scale;
        let mut area = ui.max_rect().shrink(6.0);
        area.max.x -= 8.0;
        session.resize(Size::new(
            (area.width() / cell.x) as u16,
            (area.height() / cell.y) as u16,
            pixels.x as u16,
            pixels.y as u16,
        ))?;
        self.screen.update(session);
        if interactive && ui.ctx().current_pass_index() == 0 {
            let pointer_changed =
                self.pointer
                    .handle(ui, area, cell, session, &self.screen, prefs)?;
            let input_changed =
                crate::input::handle(&prefs.keys, ui, session, self.screen.application_cursor)?;
            if pointer_changed || input_changed {
                self.screen.update(session);
            }
        }
        if interactive {
            self.pointer.scrollbar(ui, area, session, &self.screen);
        }
        self.paint(ui, area, cell, font, prefs.colors);
        Ok(())
    }

    fn paint(&self, ui: &Ui, area: Rect, cell: Vec2, font: FontId, limit: u32) {
        let painter = ui.painter_at(area);
        let blink = self.screen.blink
            && ui.input(|i| i.focused)
            && self.screen.cursor.as_ref().is_some_and(|c| {
                c.shape != CursorShape::Hidden
                    && (0..self.screen.rows.len() as i32).contains(&c.point.line.0)
            });
        let hidden = blink && {
            let t = ui.input(|i| i.time);
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(0.5 - t % 0.5));
            t % 1.0 >= 0.5
        };
        let palette = Palette {
            limit,
            colors: &self.screen.colors,
            fg: ui.visuals().widgets.noninteractive.fg_stroke.color,
            bg: ui.visuals().panel_fill,
        };
        let mut backgrounds = Vec::new();
        let mut glyphs = Vec::new();
        let mut cache = std::collections::HashMap::new();
        for (y, row) in self.screen.rows.iter().enumerate() {
            for (x, c) in row.iter().enumerate() {
                let flags = c.flags;
                let cursor = self
                    .screen
                    .cursor
                    .as_ref()
                    .filter(|cur| {
                        !hidden && cur.point.line.0 == y as i32 && cur.point.column.0 == x
                    })
                    .map_or(CursorShape::Hidden, |cur| cur.shape);
                if flags.contains(Flags::WIDE_CHAR_SPACER) {
                    continue;
                }
                let pos = area.min + vec2(x as f32 * cell.x, y as f32 * cell.y);
                let width = if flags.contains(Flags::WIDE_CHAR) {
                    2.0
                } else {
                    1.0
                };
                let rect = Rect::from_min_size(pos, vec2(width * cell.x, cell.y));
                let mut fg = palette.resolve(c.fg);
                let mut bg = palette.resolve(c.bg);
                if flags.contains(Flags::INVERSE) {
                    std::mem::swap(&mut fg, &mut bg);
                }
                if flags.contains(Flags::DIM) {
                    fg = fg.gamma_multiply(0.65);
                }
                if cursor == CursorShape::Block {
                    fg = bg;
                    bg = palette.resolve(Color::Named(NamedColor::Cursor));
                }
                if self.screen.selected(x, y) || (width > 1.0 && self.screen.selected(x + 1, y)) {
                    bg = ui.visuals().selection.bg_fill;
                    fg = ui.visuals().selection.stroke.color;
                }
                if bg != palette.bg {
                    backgrounds.push(Shape::rect_filled(rect, 0, bg));
                }
                let stroke = Stroke::new(1.5, fg);
                match cursor {
                    CursorShape::Beam => glyphs.push(Shape::line_segment(
                        [rect.left_top(), rect.left_bottom()],
                        stroke,
                    )),
                    CursorShape::HollowBlock => {
                        glyphs.push(Shape::rect_stroke(rect, 0, stroke, StrokeKind::Inside))
                    }
                    _ => {}
                }
                if cursor == CursorShape::Underline || flags.intersects(Flags::ALL_UNDERLINES) {
                    glyphs.push(Shape::line_segment(
                        [rect.left_bottom(), rect.right_bottom()],
                        stroke,
                    ));
                }
                if flags.contains(Flags::STRIKEOUT) {
                    glyphs.push(Shape::line_segment(
                        [rect.left_center(), rect.right_center()],
                        stroke,
                    ));
                }
                if flags.contains(Flags::HIDDEN) || (c.c == ' ' && c.zerowidth().is_none()) {
                    continue;
                }
                let galley = cache.entry((c.c, c.zerowidth())).or_insert_with(|| {
                    let mut text = c.c.to_string();
                    if let Some(marks) = c.zerowidth() {
                        text.extend(marks);
                    }
                    painter.layout_no_wrap(text, font.clone(), Color32::WHITE)
                });
                let origin = rect.center() - galley.size() * 0.5;
                glyphs.push(Shape::galley_with_override_text_color(
                    origin,
                    galley.clone(),
                    fg,
                ));
            }
        }
        painter.extend(backgrounds);
        painter.extend(glyphs);
    }
}
