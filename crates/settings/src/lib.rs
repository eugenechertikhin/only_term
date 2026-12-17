//! Черновик настроек. Только приложение записывает изменения на диск.
use egui::{Key, ThemePreference, Ui};
use terminal::{Shell, screen::CursorShape};
use ui::{menu::Chord, platform::Appearance};

#[derive(Clone)]
pub struct Preferences {
    pub language: String,
    pub shell: Shell,
    pub restore: bool,
    pub bottom: bool,
    pub appearance: Appearance,
    pub options: ui::Options,
}

pub enum Response {
    Save,
    Cancel,
    Editing,
}
pub struct Editor {
    pub draft: Preferences,
    page: usize,
    capture: Option<usize>,
    pub error: String,
}

fn choices<T: PartialEq, const N: usize>(
    ui: &mut Ui,
    label: &str,
    v: &mut T,
    choices: [(T, &str); N],
) {
    ui.horizontal_wrapped(|ui| {
        ui.label(label);
        for (value, name) in choices {
            ui.selectable_value(v, value, name);
        }
    });
}
impl Editor {
    pub fn new(draft: Preferences) -> Self {
        Self {
            draft,
            page: 0,
            capture: None,
            error: String::new(),
        }
    }
    pub fn show(&mut self, ui: &mut Ui, ru: bool) -> Response {
        let t = |en, rus| if ru { rus } else { en };
        let pages = [
            t("General", "Основные"),
            t("Appearance", "Оформление"),
            t("Terminal", "Терминал"),
            t("Keyboard", "Клавиатура"),
            t("Mouse", "Мышь"),
        ];
        let mut result = Response::Editing;
        egui::Panel::bottom("buttons").show(ui, |ui| {
            ui.add_space(6.);
            if !self.error.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, &self.error);
            }
            ui.horizontal(|ui| {
                if ui.button(t("Cancel", "Отмена")).clicked() {
                    result = Response::Cancel;
                }
                if ui
                    .add_enabled(
                        self.capture.is_none(),
                        egui::Button::new(t("Save", "Сохранить")),
                    )
                    .clicked()
                {
                    result = Response::Save;
                }
            });
            ui.add_space(6.);
        });
        egui::Panel::left("categories")
            .resizable(false)
            .default_size(145.)
            .show(ui, |ui| {
                ui.add_space(10.);
                for (i, name) in pages.iter().enumerate() {
                    if ui.selectable_value(&mut self.page, i, *name).changed() {
                        self.capture = None;
                        self.error.clear();
                    }
                    ui.add_space(5.);
                }
            });
        egui::CentralPanel::default().show(ui, |ui| {
            ui.add_space(8.);
            ui.heading(pages[self.page]);
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.;
                let p = &mut self.draft;
                let a = &mut p.appearance;
                let o = &mut p.options;
                let term = &mut o.terminal;
                match self.page {
                    0 => {
                        choices(
                            ui,
                            t("Language", "Язык"),
                            &mut p.language,
                            [
                                ("auto".into(), t("System", "Системный")),
                                ("en".into(), "English"),
                                ("ru".into(), "Русский"),
                            ],
                        );
                        #[cfg(unix)]
                        let shells = [Shell::Bash, Shell::Zsh];
                        #[cfg(windows)]
                        let shells = [Shell::Cmd, Shell::PowerShell];
                        choices(
                            ui,
                            t("New sessions", "Новые сессии"),
                            &mut p.shell,
                            shells.map(|s| (s, s.program())),
                        );
                        ui.checkbox(
                            &mut p.restore,
                            t(
                                "Restore tabs on startup",
                                "Восстанавливать табы при запуске",
                            ),
                        );
                    }
                    1 => {
                        choices(
                            ui,
                            t("Theme", "Тема"),
                            &mut a.mode,
                            [
                                (ThemePreference::System, t("System", "Системная")),
                                (ThemePreference::Light, t("Light", "Светлая")),
                                (ThemePreference::Dark, t("Dark", "Тёмная")),
                            ],
                        );
                        choices(
                            ui,
                            t("Tabs", "Табы"),
                            &mut p.bottom,
                            [(false, t("Top", "Сверху")), (true, t("Bottom", "Снизу"))],
                        );
                        let fonts = ui::platform::fonts();
                        let selected = fonts.resolve(&a.font);
                        egui::ComboBox::from_id_salt("terminal_font")
                            .selected_text(selected)
                            .width(ui.available_width())
                            .show_ui(ui, |ui| {
                                for name in fonts.names() {
                                    if ui.selectable_label(name == selected, name).clicked() {
                                        a.font = name.to_owned();
                                    }
                                }
                            });
                        ui.add(
                            egui::Slider::new(&mut a.font_size, 6.0..=96.0)
                                .text(t("Size", "Размер")),
                        );
                        for (label, palette) in [
                            (t("Light", "Светлая"), &mut a.light),
                            (t("Dark", "Тёмная"), &mut a.dark),
                        ] {
                            ui.push_id(label, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(label);
                                    for (c, name) in palette
                                        .iter_mut()
                                        .zip([t("Background", "Фон"), t("Text", "Текст")])
                                    {
                                        let mut rgb = [c.r(), c.g(), c.b()];
                                        if ui.color_edit_button_srgb(&mut rgb).changed() {
                                            *c = egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                                        }
                                        ui.label(name);
                                    }
                                })
                            });
                        }
                        choices(
                            ui,
                            t("Cursor", "Курсор"),
                            &mut term.cursor,
                            [
                                (CursorShape::Block, t("Block", "Блок")),
                                (CursorShape::Beam, t("Bar", "Черта")),
                                (CursorShape::Underline, t("Underline", "Подчёркивание")),
                            ],
                        );
                        ui.checkbox(&mut term.blink, t("Blink cursor", "Мигание курсора"));
                    }
                    2 => {
                        ui.horizontal(|ui| {
                            ui.label(t("History lines", "Строк истории"));
                            ui.add(
                                egui::DragValue::new(&mut term.history)
                                    .range(0..=1000000)
                                    .speed(100),
                            );
                        });
                        ui.checkbox(
                            &mut term.follow,
                            t("Scroll to bottom on input", "Прокручивать вниз при вводе"),
                        );
                        ui.checkbox(
                            &mut term.bracketed,
                            t("Allow bracketed paste", "Разрешить вставку bracketed paste"),
                        );
                        choices(
                            ui,
                            t("Colors", "Цвета"),
                            &mut o.colors,
                            [(16, "16"), (256, "256"), (16777216, "True Color")],
                        );
                        ui.separator();
                        ui.label(t("Environment for new sessions", "Окружение новых сессий"));
                        for (name, v) in
                            [("TERM", &mut term.term), ("COLORTERM", &mut term.colorterm)]
                        {
                            ui.horizontal(|ui| {
                                ui.label(name);
                                ui.add(egui::TextEdit::singleline(v).char_limit(128));
                            });
                        }
                    }
                    3 => self.keyboard(ui, ru),
                    _ => {
                        ui.add(
                            egui::Slider::new(&mut o.wheel, 0..=20)
                                .text(t("Lines per wheel step", "Строк за шаг колеса")),
                        );
                        ui.checkbox(
                            &mut o.copy_on_select,
                            t("Copy on selection", "Копировать при выделении"),
                        );
                        ui.checkbox(
                            &mut o.word,
                            t(
                                "Double-click selects a word",
                                "Двойной щелчок выделяет слово",
                            ),
                        );
                        ui.checkbox(
                            &mut o.line,
                            t(
                                "Triple-click selects a line",
                                "Тройной щелчок выделяет строку",
                            ),
                        );
                        ui.checkbox(
                            &mut o.mouse,
                            t(
                                "Send mouse events to applications",
                                "Передавать события мыши программам",
                            ),
                        );
                        ui.label(t(
                            "Hold Shift to select text locally.",
                            "Удерживайте Shift для выделения текста в терминале.",
                        ));
                    }
                }
            });
        });
        result
    }

    fn keyboard(&mut self, ui: &mut Ui, ru: bool) {
        let t = |en, rus| if ru { rus } else { en };
        let keys = &mut self.draft.options.keys;
        if ui
            .button(t("Restore defaults", "Вернуть стандартные сочетания"))
            .clicked()
        {
            *keys = Default::default();
            self.capture = None;
            self.error.clear();
        }
        if let Some(i) = self.capture {
            ui.label(t(
                "Press a shortcut with Ctrl or Cmd. Esc cancels.",
                "Нажмите сочетание с Ctrl или Cmd. Esc отменяет ввод.",
            ));
            let key = ui.input(|input| {
                input.events.iter().find_map(|event| match event {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        repeat: false,
                        modifiers,
                        ..
                    } if !matches!(
                        key,
                        Key::ShiftLeft
                            | Key::ShiftRight
                            | Key::ControlLeft
                            | Key::ControlRight
                            | Key::AltLeft
                            | Key::AltRight
                            | Key::SuperLeft
                            | Key::SuperRight
                    ) =>
                    {
                        Some((*key, *modifiers))
                    }
                    _ => None,
                })
            });
            if let Some((k, m)) = key {
                self.error.clear();
                if k == Key::Escape {
                    self.capture = None;
                } else if let Some(c) = Chord::new(k, m) {
                    if let Err(other) = keys.assign(i, c) {
                        self.error = format!(
                            "{} «{}»",
                            t("Already assigned to", "Уже назначено команде"),
                            other.label(ru)
                        );
                    } else {
                        self.capture = None;
                    }
                } else {
                    self.error = t(
                        "Use Ctrl or Cmd. Ctrl+C is reserved.",
                        "Используйте Ctrl или Cmd. Ctrl+C передаётся в терминал.",
                    )
                    .into();
                }
            }
        }
        egui::Grid::new("bindings").striped(true).show(ui, |ui| {
            for (i, b) in keys.0.iter_mut().enumerate() {
                ui.label(b.action.label(ru));
                let text = if self.capture == Some(i) {
                    "…".into()
                } else {
                    b.chord.map_or_else(|| "—".into(), Chord::text)
                };
                if ui.button(text).clicked() {
                    self.capture = Some(i);
                    self.error.clear();
                }
                if ui.small_button(t("Remove", "Убрать")).clicked() {
                    b.chord = None;
                    self.capture = None;
                    self.error.clear();
                }
                ui.end_row();
            }
        });
    }
}
impl Editor {
    pub fn capturing(&self) -> bool {
        self.capture.is_some()
    }
}
