//! Общие команды для AppKit, egui и редактора сочетаний.
use egui::{Key, Modifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Window,
    Tab,
    Settings,
    Quit,
    Close,
    Next,
    Previous,
    About,
    Copy,
    Paste,
    Select,
    Clear,
    Number(usize),
}
use Action::*;

pub const MENUS: [(&str, &str, &[Action]); 3] = [
    ("Shell", "Оболочка", &[Window, Tab, Settings, Quit]),
    ("Window", "Окно", &[Close, Next, Previous]),
    ("Help", "Справка", &[About]),
];

impl Action {
    pub fn label(self, ru: bool) -> String {
        let (en, rus) = match self {
            Window => ("New Window", "Новое окно"),
            Tab => ("New Tab", "Новый таб"),
            Settings => ("Settings…", "Настройки…"),
            Quit => ("Quit", "Выйти"),
            Close => ("Close Tab", "Закрыть таб"),
            Next => ("Next Tab", "Следующий таб"),
            Previous => ("Previous Tab", "Предыдущий таб"),
            About => ("About Only Terminal", "Об Only Terminal"),
            Copy => ("Copy", "Копировать"),
            Paste => ("Paste", "Вставить"),
            Select => ("Select All", "Выделить всё"),
            Clear => ("Clear Screen and History", "Очистить экран и историю"),
            Number(n) => return format!("{} {}", if ru { "Таб" } else { "Tab" }, n + 1),
        };
        (if ru { rus } else { en }).into()
    }
    pub fn separator(self) -> bool {
        matches!(self, Settings | Quit)
    }
    pub fn terminal(self) -> bool {
        matches!(self, Copy | Paste | Select | Clear)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    pub key: Key,
    pub ctrl: bool,
    pub cmd: bool,
    pub shift: bool,
    pub alt: bool,
}
impl Chord {
    pub fn new(key: Key, m: Modifiers) -> Option<Self> {
        if !(m.ctrl || m.mac_cmd) || (key == Key::C && m.ctrl && !m.mac_cmd && !m.shift && !m.alt) {
            return None;
        }
        let key = match (key, m.shift) {
            (Key::OpenCurlyBracket, true) => Key::OpenBracket,
            (Key::CloseCurlyBracket, true) => Key::CloseBracket,
            _ => key,
        };
        Some(Self {
            key,
            ctrl: m.ctrl,
            cmd: m.mac_cmd,
            shift: m.shift,
            alt: m.alt,
        })
    }
    pub fn parse(text: &str) -> Option<Self> {
        let mut m = Modifiers::NONE;
        let mut parts = text.split('+');
        let key = Key::from_name(parts.next_back()?)?;
        for p in parts {
            match p {
                "Cmd" if cfg!(target_os = "macos") => m.mac_cmd = true,
                "Ctrl" => m.ctrl = true,
                "Shift" => m.shift = true,
                "Alt" => m.alt = true,
                _ => return None,
            }
        }
        Self::new(key, m)
    }
    pub fn text(self) -> String {
        let mut s = String::new();
        for (enabled, name) in [
            (self.ctrl, "Ctrl+"),
            (self.alt, "Alt+"),
            (self.shift, "Shift+"),
            (self.cmd, "Cmd+"),
        ] {
            if enabled {
                s.push_str(name);
            }
        }
        s.push_str(
            if matches!(self.key, Key::Comma | Key::OpenBracket | Key::CloseBracket) {
                self.key.symbol_or_name()
            } else {
                self.key.name()
            },
        );
        s
    }
}

#[derive(Clone)]
pub struct Binding {
    pub id: &'static str,
    pub action: Action,
    pub chord: Option<Chord>,
}
#[derive(Clone)]
pub struct Keys(pub Vec<Binding>);
impl Default for Keys {
    fn default() -> Self {
        let mac = cfg!(target_os = "macos");
        let primary = if mac { "Cmd" } else { "Ctrl" };
        let edit = if mac { "Cmd" } else { "Ctrl+Shift" };
        let mut entries = Vec::new();
        let mut add = |id, action, mods: &str, key: &str| {
            entries.push(Binding {
                id,
                action,
                chord: Chord::parse(&format!("{mods}+{key}")),
            })
        };
        for (id, a, k) in [
            ("new_window", Window, "N"),
            ("new_tab", Tab, "T"),
            ("settings", Settings, "Comma"),
            ("quit", Quit, "Q"),
            ("close_tab", Close, "W"),
        ] {
            add(id, a, primary, k);
        }
        if mac {
            add("next_tab", Next, "Cmd+Shift", "]");
            add("previous_tab", Previous, "Cmd+Shift", "[");
        } else {
            add("next_tab", Next, "Ctrl", "Tab");
            add("previous_tab", Previous, "Ctrl+Shift", "Tab");
        }
        for (id, a, k) in [
            ("copy", Copy, "C"),
            ("paste", Paste, "V"),
            ("select_all", Select, "A"),
            ("clear", Clear, "K"),
        ] {
            add(id, a, edit, k);
        }
        for (i, id) in [
            "tab1", "tab2", "tab3", "tab4", "tab5", "tab6", "tab7", "tab8", "tab9", "tab10",
        ]
        .into_iter()
        .enumerate()
        {
            add(
                id,
                Number(i),
                primary,
                if i == 9 && !mac {
                    ""
                } else {
                    ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"][i]
                },
            );
        }
        add("about", About, "", "");
        Self(entries)
    }
}
impl Keys {
    pub fn find(&self, key: Key, m: Modifiers) -> Option<Action> {
        let chord = Chord::new(key, m)?;
        self.0
            .iter()
            .find(|b| b.chord == Some(chord))
            .map(|b| b.action)
    }
    pub fn assign(&mut self, index: usize, chord: Chord) -> Result<(), Action> {
        if let Some(other) = self
            .0
            .iter()
            .find(|b| b.chord == Some(chord) && b.action != self.0[index].action)
        {
            return Err(other.action);
        }
        self.0[index].chord = Some(chord);
        Ok(())
    }
    pub fn get(&self, a: Action) -> Option<Chord> {
        self.0.iter().find(|b| b.action == a)?.chord
    }
    pub fn shortcuts(&self, ctx: &egui::Context) -> Vec<Action> {
        let mut list = Vec::new();
        if ctx.current_pass_index() == 0 {
            ctx.input_mut(|i| {
                i.events.retain(|e| {
                    if let egui::Event::Key {
                        key,
                        modifiers,
                        pressed: true,
                        repeat,
                        ..
                    } = e
                        && let Some(a) = self.find(*key, *modifiers)
                        && !a.terminal()
                    {
                        if !repeat || matches!(a, Next | Previous) {
                            list.push(a);
                        }
                        return false;
                    }
                    true
                })
            });
        }
        list
    }
    pub fn bar(&self, ui: &mut egui::Ui, ru: bool) -> Option<Action> {
        let mut result = None;
        egui::Panel::top("menu").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                for (en, rus, actions) in MENUS {
                    ui.menu_button(if ru { rus } else { en }, |ui| {
                        for &action in actions {
                            if action.separator() {
                                ui.separator();
                            }
                            let mut button = egui::Button::new(action.label(ru));
                            if let Some(c) = self.get(action) {
                                button = button.shortcut_text(c.text());
                            }
                            if ui.add(button).clicked() {
                                result = Some(action);
                                ui.close();
                            }
                        }
                    });
                }
            });
        });
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conflicting_binding_leaves_original_shortcut_intact() {
        let mut keys = Keys::default();
        let i = keys.0.iter().position(|b| b.action == Tab).unwrap();
        let old = keys.get(Tab);
        assert_eq!(keys.assign(i, keys.get(Window).unwrap()), Err(Window));
        assert_eq!(keys.get(Tab), old);
        let chord = Chord::parse("Ctrl+Shift+Y").unwrap();
        keys.assign(i, chord).unwrap();
        assert_eq!(keys.get(Tab), Some(chord));
    }
    #[test]
    fn defaults_round_trip() {
        let keys = Keys::default();
        for b in &keys.0 {
            if let Some(c) = b.chord {
                assert_eq!(Chord::parse(&c.text()), Some(c));
                assert_eq!(
                    keys.0.iter().filter(|other| other.chord == Some(c)).count(),
                    1
                );
            } else {
                assert!(b.action == About || (!cfg!(target_os = "macos") && b.action == Number(9)));
            }
        }
        assert_eq!(keys.get(Settings).unwrap().key, Key::Comma);
        assert_eq!(keys.get(Number(0)).unwrap().key, Key::Num1);
        if cfg!(target_os = "macos") {
            let m = Modifiers {
                mac_cmd: true,
                command: true,
                shift: true,
                ..Default::default()
            };
            assert_eq!(keys.find(Key::OpenBracket, m), Some(Previous));
            assert_eq!(keys.find(Key::CloseBracket, m), Some(Next));
            assert_eq!(keys.find(Key::OpenCurlyBracket, m), Some(Previous));
            assert_eq!(keys.find(Key::CloseCurlyBracket, m), Some(Next));
            assert_eq!(keys.find(Key::Tab, Modifiers::CTRL), None);
            assert_eq!(
                keys.find(Key::Tab, Modifiers::CTRL | Modifiers::SHIFT),
                None
            );
        } else {
            assert_eq!(keys.find(Key::Tab, Modifiers::CTRL), Some(Next));
            assert_eq!(
                keys.find(Key::Tab, Modifiers::CTRL | Modifiers::SHIFT),
                Some(Previous)
            );
        }
        assert_eq!(keys.find(Key::C, Modifiers::CTRL), None);
    }
}
