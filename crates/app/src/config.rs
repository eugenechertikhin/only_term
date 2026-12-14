//! Конфигурация приложения и раскладка последнего окна.
use eframe::egui::{Color32, ThemePreference};
use settings::Preferences;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use terminal::{Shell, screen::CursorShape};
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, value};
use ui::menu::Chord;
use ui::platform::Appearance;

#[derive(Default, Clone, Debug, PartialEq)]
pub struct SavedTab {
    pub directory: Option<PathBuf>,
    pub title: Option<String>,
}

#[derive(Default, Debug, PartialEq)]
pub struct Layout {
    pub active: usize,
    pub tabs: Vec<SavedTab>,
}

pub struct Config {
    pub ru: bool,
    pub prefs: Preferences,
    pub size: [f32; 2],
    pub layout: Layout,
    path: PathBuf,
}

fn defaults() -> String {
    format!(
        r##"[settings]
language = "auto"
shell = "{}"
tabs_position = "top"
restore_tabs = true

[settings.theme]
mode = "auto"
font_size = 14

[settings.theme.light]
background = "#FFFFFF"
foreground = "#202020"

[settings.theme.dark]
background = "#1E1E1E"
foreground = "#D4D4D4"

[settings.mouse]
copy_on_select = true

[window]
width = 1080
height = 720

[tabs]
active = 0
"##,
        Shell::default().program()
    )
}

fn number(item: Option<&Item>, min: f32, max: f32, default: f32) -> f32 {
    item.and_then(|v| v.as_float().or_else(|| v.as_integer().map(|n| n as f64)))
        .map(|n| n as f32)
        .filter(|n| (min..=max).contains(n))
        .unwrap_or(default)
}

fn color(item: Option<&Item>, default: u8) -> Color32 {
    item.and_then(Item::as_str)
        .and_then(|s| s.strip_prefix('#'))
        .filter(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        .and_then(|hex| u32::from_str_radix(hex, 16).ok())
        .map(|rgb| Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8))
        .unwrap_or(Color32::from_gray(default))
}

fn read(path: &Path) -> io::Result<DocumentMut> {
    let source = match fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let source = defaults();
            atomic_write(path, &source)?;
            source
        }
        other => other?,
    };
    source.parse().map_err(|_: toml_edit::TomlError| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "Ошибка синтаксиса config.toml / Invalid config.toml",
        )
    })
}

impl Config {
    pub fn load(path: PathBuf) -> io::Result<Self> {
        let doc = match read(&path) {
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                eprintln!("{e}");
                DocumentMut::new()
            }
            other => other?,
        };
        Ok(Self::parse(path, &doc))
    }

    pub(crate) fn parse(path: PathBuf, doc: &DocumentMut) -> Self {
        let setting = |key: &str| doc.get("settings").and_then(|s| s.get(key));
        let theme = |key: &str| setting("theme").and_then(|t| t.get(key));
        let palette = |key: &str, bg, fg| {
            [
                color(theme(key).and_then(|p| p.get("background")), bg),
                color(theme(key).and_then(|p| p.get("foreground")), fg),
            ]
        };
        let window = |key: &str| doc.get("window").and_then(|s| s.get(key));
        let mut layout = Layout::default();
        if setting("restore_tabs").and_then(Item::as_bool) != Some(false)
            && let Some(tabs) = doc.get("tabs")
            && let Some(items) = tabs.get("items").and_then(Item::as_array_of_tables)
        {
            for item in items {
                layout.tabs.push(SavedTab {
                    directory: item
                        .get("directory")
                        .and_then(Item::as_str)
                        .map(PathBuf::from)
                        .filter(|p| p.is_absolute() && p.is_dir()),
                    title: item
                        .get("title")
                        .and_then(Item::as_str)
                        .filter(|s| !s.trim().is_empty())
                        .map(String::from),
                });
            }
            layout.active = tabs
                .get("active")
                .and_then(Item::as_integer)
                .and_then(|n| usize::try_from(n).ok())
                .filter(|i| *i < layout.tabs.len())
                .unwrap_or(0);
        }
        Self {
            path,
            layout,
            ru: match setting("language").and_then(Item::as_str) {
                Some("ru") => true,
                Some("en") => false,
                _ => crate::russian(),
            },
            size: [
                number(window("width"), 100., 32768., 1080.),
                number(window("height"), 100., 32768., 720.),
            ],
            prefs: Preferences {
                language: setting("language")
                    .and_then(Item::as_str)
                    .filter(|x| matches!(*x, "ru" | "en"))
                    .unwrap_or("auto")
                    .into(),
                restore: setting("restore_tabs")
                    .and_then(Item::as_bool)
                    .unwrap_or(true),
                options: options(doc),
                shell: match setting("shell").and_then(Item::as_str) {
                    #[cfg(unix)]
                    Some("zsh") => Shell::Zsh,
                    #[cfg(windows)]
                    Some("powershell.exe") => Shell::PowerShell,
                    _ => Shell::default(),
                },
                bottom: setting("tabs_position").and_then(Item::as_str) == Some("bottom"),
                appearance: Appearance {
                    builtin: theme("font").and_then(Item::as_str) == Some("builtin"),
                    mode: match theme("mode").and_then(Item::as_str) {
                        Some("light") => ThemePreference::Light,
                        Some("dark") => ThemePreference::Dark,
                        _ => ThemePreference::System,
                    },
                    font_size: number(theme("font_size"), 6., 96., 14.),
                    light: palette("light", 255, 0x20),
                    dark: palette("dark", 0x1e, 0xd4),
                },
            },
        }
    }

    pub fn save(&self, size: [f32; 2], layout: Layout) -> io::Result<()> {
        // Сохраняем комментарии и правки настроек, сделанные во время работы.
        let mut doc = read(&self.path)?;
        for key in ["window", "tabs"] {
            if !doc.get(key).is_some_and(Item::is_table) {
                doc[key] = Item::Table(Table::new());
            }
        }
        doc["window"]["width"] = value(size[0] as f64);
        doc["window"]["height"] = value(size[1] as f64);
        doc["tabs"]["active"] = value(layout.active as i64);
        let mut items = ArrayOfTables::new();
        for tab in layout.tabs {
            let mut item = Table::new();
            if let Some(dir) = tab
                .directory
                .and_then(|p| p.into_os_string().into_string().ok())
            {
                item["directory"] = value(dir);
            }
            if let Some(title) = tab.title {
                item["title"] = value(title);
            }
            items.push(item);
        }
        doc["tabs"]["items"] = Item::ArrayOfTables(items);
        atomic_write(&self.path, &doc.to_string())
    }
}

fn atomic_write(path: &Path, source: &str) -> io::Result<()> {
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.write(true).create_new(true).open(&tmp)?;
    let result = (|| {
        file.write_all(source.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

fn options(doc: &DocumentMut) -> ui::Options {
    let mut o = ui::Options::default();
    let get = |section: &str, key: &str| doc.get("settings")?.get(section)?.get(key);
    let flag = |section, key| get(section, key).and_then(Item::as_bool).unwrap_or(true);
    let int = |section, key, max, default| {
        get(section, key)
            .and_then(Item::as_integer)
            .filter(|n| (0..=max).contains(n))
            .unwrap_or(default)
    };
    let t = &mut o.terminal;
    t.cursor = match get("theme", "cursor").and_then(Item::as_str) {
        Some("beam") => CursorShape::Beam,
        Some("underline") => CursorShape::Underline,
        _ => CursorShape::Block,
    };
    t.blink = get("theme", "blink")
        .and_then(Item::as_bool)
        .unwrap_or(false);
    t.history = int("terminal", "history", 1000000, 10000) as usize;
    t.follow = flag("terminal", "follow_input");
    t.bracketed = flag("terminal", "bracketed_paste");
    for (key, v) in [("TERM", &mut t.term), ("COLORTERM", &mut t.colorterm)] {
        if let Some(text) = get("terminal", key)
            .and_then(Item::as_str)
            .filter(|s| valid_env(key, s))
        {
            *v = text.into();
        }
    }
    o.colors = match get("terminal", "colors").and_then(Item::as_integer) {
        Some(16) => 16,
        Some(256) => 256,
        _ => 16777216,
    };
    o.wheel = int("mouse", "wheel_lines", 20, 3) as u32;
    o.copy_on_select = flag("mouse", "copy_on_select");
    o.word = flag("mouse", "word");
    o.line = flag("mouse", "line");
    o.mouse = flag("mouse", "report");
    for b in &mut o.keys.0 {
        if let Some(s) = get("keyboard", b.id).and_then(Item::as_str) {
            if s.is_empty() {
                b.chord = None;
            } else if let Some(c) = Chord::parse(s) {
                b.chord = Some(c);
            }
        }
    }
    // Раньше редактор записывал весь набор, включая стандартные сочетания.
    #[cfg(target_os = "macos")]
    if o.keys.0.iter().all(|b| get("keyboard", b.id).is_some()) {
        migrate_tab_shortcuts(&mut o.keys);
    }
    for (i, b) in o.keys.0.iter().enumerate() {
        if b.chord.is_some() && o.keys.0[..i].iter().any(|other| b.chord == other.chord) {
            o.keys = Default::default();
            break;
        }
    }
    o
}

#[cfg(target_os = "macos")]
fn migrate_tab_shortcuts(keys: &mut ui::menu::Keys) {
    use ui::menu::{Action, Keys};
    let defaults = Keys::default();
    for (action, old) in [
        (Action::Next, "Ctrl+Tab"),
        (Action::Previous, "Ctrl+Shift+Tab"),
    ] {
        if keys.get(action) == Chord::parse(old)
            && let Some(chord) = defaults.get(action)
            && let Some(index) = keys.0.iter().position(|b| b.action == action)
        {
            // При конфликте сохраняем пользовательское назначение и прежнюю клавишу.
            let _ = keys.assign(index, chord);
        }
    }
}

fn valid_env(key: &str, s: &str) -> bool {
    (key != "TERM" || !s.trim().is_empty()) && s.len() <= 128 && !s.chars().any(char::is_control)
}

fn section<'a>(parent: &'a mut Table, key: &str) -> &'a mut Table {
    if !parent.get(key).is_some_and(Item::is_table) {
        parent[key] = Item::Table(Table::new());
    }
    parent[key].as_table_mut().unwrap()
}

impl Config {
    pub fn update(&mut self, p: &Preferences) -> io::Result<()> {
        let mut doc = read(&self.path)?;
        let s = section(doc.as_table_mut(), "settings");
        let a = &p.appearance;
        let o = &p.options;
        let t = &o.terminal;
        if !valid_env("TERM", &t.term) || !valid_env("COLORTERM", &t.colorterm) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                if self.ru {
                    "Проверьте TERM и COLORTERM"
                } else {
                    "Check TERM and COLORTERM"
                },
            ));
        }
        s["language"] = value(&p.language);
        s["shell"] = value(p.shell.program());
        s["restore_tabs"] = value(p.restore);
        s["tabs_position"] = value(if p.bottom { "bottom" } else { "top" });
        let theme = section(s, "theme");
        theme["font"] = value(if a.builtin { "builtin" } else { "system" });
        theme["font_size"] = value(a.font_size as f64);
        theme["mode"] = value(match a.mode {
            ThemePreference::Light => "light",
            ThemePreference::Dark => "dark",
            _ => "auto",
        });
        theme["cursor"] = value(match t.cursor {
            CursorShape::Beam => "beam",
            CursorShape::Underline => "underline",
            _ => "block",
        });
        theme["blink"] = value(t.blink);
        for (name, colors) in [("light", a.light), ("dark", a.dark)] {
            let palette = section(theme, name);
            for (key, c) in ["background", "foreground"].into_iter().zip(colors) {
                palette[key] = value(format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b()));
            }
        }
        let terminal = section(s, "terminal");
        terminal["history"] = value(t.history as i64);
        terminal["follow_input"] = value(t.follow);
        terminal["bracketed_paste"] = value(t.bracketed);
        terminal["colors"] = value(o.colors as i64);
        terminal["TERM"] = value(&t.term);
        terminal["COLORTERM"] = value(&t.colorterm);
        let mouse = section(s, "mouse");
        mouse["wheel_lines"] = value(o.wheel as i64);
        mouse["copy_on_select"] = value(o.copy_on_select);
        mouse["word"] = value(o.word);
        mouse["line"] = value(o.line);
        mouse["report"] = value(o.mouse);
        let keys = section(s, "keyboard");
        let defaults = ui::menu::Keys::default();
        for b in &o.keys.0 {
            if b.chord == defaults.get(b.action) {
                keys.remove(b.id);
            } else {
                keys[b.id] = value(b.chord.map(Chord::text).unwrap_or_default());
            }
        }
        atomic_write(&self.path, &doc.to_string())?;
        self.ru = match p.language.as_str() {
            "ru" => true,
            "en" => false,
            _ => crate::russian(),
        };
        self.prefs = p.clone();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Config {
        Config::parse(PathBuf::new(), &text.parse().unwrap())
    }

    #[test]
    fn copy_on_select_defaults_to_enabled() {
        for text in [
            "",
            &defaults(),
            "[settings.mouse]\ncopy_on_select = 'invalid'",
        ] {
            assert!(parse(text).prefs.options.copy_on_select);
        }
        assert!(
            !parse("[settings.mouse]\ncopy_on_select = false")
                .prefs
                .options
                .copy_on_select
        );
    }

    #[test]
    fn valid_preferences_survive_invalid_neighbors() {
        let c = parse(
            r##"
[settings]
language="ru"
shell="/bin/sh"
tabs_position="bottom"
[settings.theme]
mode="dark"
font_size=nan
[settings.theme.dark]
foreground="#abc123"
background="wrong"
[window]
width=-1
height=800
[tabs]
active=22
[[tabs.items]]
directory="relative"
"##,
        );
        assert!(c.ru && c.prefs.bottom);
        assert_eq!(c.prefs.shell.program(), Shell::default().program());
        assert_eq!(c.size, [1080., 800.]);
        assert_eq!(c.prefs.appearance.mode, ThemePreference::Dark);
        assert_eq!(c.prefs.appearance.font_size, 14.);
        assert_eq!(
            c.prefs.appearance.dark,
            [
                Color32::from_gray(0x1e),
                Color32::from_rgb(0xab, 0xc1, 0x23)
            ]
        );
        assert_eq!(c.layout.active, 0);
        assert_eq!(c.layout.tabs, [SavedTab::default()]);
    }

    #[test]
    fn invalid_bindings_do_not_shadow_ctrl_c_or_other_commands() {
        let c = parse(
            "[settings.keyboard]\nnew_tab='Ctrl+C'\nclose_tab='Ctrl+Alt+X'\nquit='Ctrl+Alt+X'",
        );
        let keys = &c.prefs.options.keys;
        assert_eq!(
            keys.find(eframe::egui::Key::C, eframe::egui::Modifiers::CTRL),
            None
        );
        assert_eq!(
            keys.get(ui::menu::Action::Close),
            ui::menu::Keys::default().get(ui::menu::Action::Close)
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn migrate_previous_editor_defaults_only() {
        use ui::menu::{Action, Keys};
        let mut text = String::from("[settings.keyboard]\n");
        for b in Keys::default().0 {
            let shortcut = match b.action {
                Action::Next => "Ctrl+Tab".into(),
                Action::Previous => "Ctrl+Shift+Tab".into(),
                _ => b.chord.map(Chord::text).unwrap_or_default(),
            };
            text.push_str(&format!("{} = '{shortcut}'\n", b.id));
        }
        let keys = parse(&text).prefs.options.keys;
        assert_eq!(keys.get(Action::Next), Chord::parse("Cmd+Shift+]"));
        assert_eq!(keys.get(Action::Previous), Chord::parse("Cmd+Shift+["));
        let custom = parse(&text.replace("Ctrl+Tab", "Ctrl+Alt+Y"))
            .prefs
            .options
            .keys;
        assert_eq!(custom.get(Action::Next), Chord::parse("Ctrl+Alt+Y"));
        let explicit = parse("[settings.keyboard]\nnext_tab='Ctrl+Tab'")
            .prefs
            .options
            .keys;
        assert_eq!(explicit.get(Action::Next), Chord::parse("Ctrl+Tab"));
    }

    #[test]
    fn can_disable_restore() {
        let c = parse(
            "[settings]\nrestore_tabs=false\ntabs_position='left'\n[[tabs.items]]\ntitle='abc'",
        );
        assert!(!c.prefs.bottom);
        assert!(c.layout.tabs.is_empty());
    }

    #[test]
    fn create_save_reload_and_protect_broken_file() {
        let dir = std::env::temp_dir().join(format!(
            "oterm-config-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("config.toml");
        let c = Config::load(path.clone()).unwrap();
        assert!(!c.prefs.bottom);
        assert_eq!(c.size, [1080., 720.]);
        let edited = fs::read_to_string(&path)
            .unwrap()
            .replace("\"top\"", "\"bottom\" # keep");
        fs::write(&path, edited).unwrap();
        let size = [976.5, 684.];
        let tabs = vec![
            SavedTab {
                directory: Some(dir.clone()),
                title: Some("Работа".into()),
            },
            SavedTab {
                directory: Some(dir.join("missing")),
                title: None,
            },
        ];
        c.save(
            size,
            Layout {
                active: 1,
                tabs: tabs.clone(),
            },
        )
        .unwrap();
        let loaded = Config::load(path.clone()).unwrap();
        assert!(loaded.prefs.bottom);
        assert!(fs::read_to_string(&path).unwrap().contains("# keep"));
        assert_eq!(loaded.size, size);
        assert_eq!(loaded.layout.active, 1);
        assert_eq!(loaded.layout.tabs, [tabs[0].clone(), SavedTab::default()]);
        let mut loaded = loaded;
        let mut draft = loaded.prefs.clone();
        draft.language = "ru".into();
        draft.appearance.builtin = true;
        draft.options.terminal.term = "vt100".into();
        draft.options.terminal.blink = true;
        draft.options.terminal.cursor = CursorShape::Beam;
        draft.options.terminal.history = 1234;
        draft.options.terminal.bracketed = false;
        draft.options.colors = 256;
        draft.options.copy_on_select = false;
        draft.options.mouse = false;
        draft.options.wheel = 7;
        draft.options.keys.0[0].chord = Chord::parse("Ctrl+Alt+Y");
        draft.options.keys.0[1].chord = None;
        loaded.update(&draft).unwrap();
        let saved = Config::load(path.clone()).unwrap();
        assert_eq!(saved.layout, loaded.layout);
        assert!(saved.ru && saved.prefs.appearance.builtin);
        let o = saved.prefs.options;
        assert_eq!(o.terminal.term, "vt100");
        assert!(o.terminal.blink && !o.terminal.bracketed);
        assert_eq!(o.terminal.cursor, CursorShape::Beam);
        assert_eq!(o.terminal.history, 1234);
        assert_eq!(o.colors, 256);
        assert!(!o.copy_on_select);
        assert!(!o.mouse);
        assert_eq!(o.wheel, 7);
        assert_eq!(o.keys.0[0].chord, Chord::parse("Ctrl+Alt+Y"));
        assert_eq!(o.keys.0[1].chord, None);
        let source = fs::read_to_string(&path).unwrap();
        draft.options.terminal.term.clear();
        assert!(loaded.update(&draft).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
        fs::write(&path, "[").unwrap();
        let fallback = Config::load(path.clone()).unwrap();
        assert!(!fallback.prefs.bottom);
        assert!(fallback.save(size, loaded.layout).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "[");
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
