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
    let c =
        parse("[settings.keyboard]\nnew_tab='Ctrl+C'\nclose_tab='Ctrl+Alt+X'\nquit='Ctrl+Alt+X'");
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
    let c =
        parse("[settings]\nrestore_tabs=false\ntabs_position='left'\n[[tabs.items]]\ntitle='abc'");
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
    draft.appearance.font = "JetBrains Mono".into();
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
    assert!(saved.ru);
    assert_eq!(saved.prefs.appearance.font, "JetBrains Mono");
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

#[test]
fn legacy_fonts_use_platform_default() {
    for value in ["system", "builtin", ""] {
        let config = parse(&format!("[settings.theme]\nfont='{value}'"));
        assert_eq!(config.prefs.appearance.font, ui::platform::DEFAULT_FONT);
    }
    assert_eq!(parse("").prefs.appearance.font, ui::platform::DEFAULT_FONT);
}
