//! Сессии и локальные диалоги одного окна.
use crate::config::{Config, Layout, SavedTab};
use eframe::egui::{self, ViewportId};
use tabs::{Id, Tabs};
use terminal::{Session, Shell, Size};
use ui::tab_bar::{Bar, Command};

struct Tab {
    title: Option<String>,
    session: Session,
    viewport: ui::viewport::Viewport,
}

#[derive(Clone, Copy)]
enum Closing {
    Tab(Id),
    Window,
}

pub struct Window {
    lifetime: std::sync::mpsc::Sender<()>,
    pub size: [f32; 2],
    shell: Shell,
    options: ui::Options,
    bottom: bool,
    closed: bool,
    tabs: Tabs<Tab>,
    bar: Bar,
    closing: Option<Closing>,
    error: Option<String>,
    id: ViewportId,
}

impl Window {
    pub fn new(
        ctx: &egui::Context,
        id: ViewportId,
        config: &Config,
        lifetime: std::sync::mpsc::Sender<()>,
    ) -> std::io::Result<Self> {
        let mut window = Self {
            id,
            lifetime,
            size: config.size,
            shell: config.prefs.shell,
            options: config.prefs.options.clone(),
            bottom: config.prefs.bottom,
            tabs: Tabs::default(),
            bar: Bar::default(),
            closing: None,
            error: None,
            closed: false,
        };
        if id == ViewportId::ROOT && !config.layout.tabs.is_empty() {
            for saved in &config.layout.tabs {
                window.start(ctx, saved.clone())?;
            }
            window.tabs.select_index(config.layout.active);
        } else {
            window.open(ctx)?;
        }
        Ok(window)
    }

    pub fn snapshot(&self) -> Layout {
        Layout {
            active: self
                .tabs
                .iter()
                .position(|(id, _)| Some(id) == self.tabs.active())
                .unwrap_or(0),
            tabs: self
                .tabs
                .iter()
                .map(|(_, tab)| SavedTab {
                    directory: tab.session.directory(),
                    title: tab.title.clone(),
                })
                .collect(),
        }
    }

    pub fn apply(&mut self, p: &settings::Preferences) {
        self.bottom = p.bottom;
        self.shell = p.shell;
        self.options = p.options.clone();
        for (_, tab) in self.tabs.iter_mut() {
            tab.session.apply(&self.options.terminal);
        }
    }
    pub fn action(&mut self, ctx: &egui::Context, a: ui::menu::Action) {
        use ui::menu::Action::*;
        let Some(active) = self.tabs.active() else {
            return;
        };
        let cmd = match a {
            Tab => Command::New,
            Close => Command::Close(active),
            Next => Command::Cycle(false),
            Previous => Command::Cycle(true),
            Number(i) => Command::Number(i),
            _ => return,
        };
        self.command(ctx, cmd);
        ctx.request_repaint_of(self.id);
    }

    pub fn busy(&self) -> bool {
        self.closing.is_some() || self.error.is_some()
    }

    pub fn show_error(&mut self, error: std::io::Error) {
        self.error = Some(error.to_string());
    }

    pub fn request_close(&mut self) {
        self.closing = Some(Closing::Window);
    }

    fn open(&mut self, ctx: &egui::Context) -> std::io::Result<()> {
        let directory = self
            .tabs
            .current_mut()
            .and_then(|tab| tab.session.directory());
        self.start(
            ctx,
            SavedTab {
                directory,
                title: None,
            },
        )
    }

    fn start(&mut self, ctx: &egui::Context, saved: SavedTab) -> std::io::Result<()> {
        let directory = saved.directory.or_else(std::env::home_dir);
        let id = self.id;
        let repaint = ctx.clone();
        let lifetime = self.lifetime.clone();
        let session = Session::configured(
            self.shell,
            directory,
            Size::new(80, 24, 8, 16),
            &self.options.terminal,
            move || {
                let _keep_alive = &lifetime;
                repaint.request_repaint_of(id);
            },
        )?;
        if id != ViewportId::ROOT {
            let ctx = ctx.clone();
            session.on_exit(move || ctx.request_repaint_of(ViewportId::ROOT));
        }
        self.tabs.open(Tab {
            title: saved.title,
            session,
            viewport: Default::default(),
        });
        Ok(())
    }

    fn command(&mut self, ctx: &egui::Context, cmd: Command) {
        match cmd {
            Command::New => {
                if let Err(error) = self.open(ctx) {
                    self.error = Some(error.to_string());
                }
            }
            Command::Close(id) => self.closing = Some(Closing::Tab(id)),
            Command::Activate(id) => self.tabs.select(id),
            Command::Number(index) => self.tabs.select_index(index),
            Command::Cycle(backwards) => self.tabs.cycle(backwards),
            Command::Move(id, to) => self.tabs.move_to(id, to),
        }
        ctx.request_repaint();
    }

    fn dialogs(&mut self, ctx: &egui::Context, ru: bool) {
        if let Some(closing) = self.closing {
            let question = match (closing, ru) {
                (Closing::Tab(_), true) => "Закрыть таб и завершить сессию?",
                (Closing::Tab(_), false) => "Close this tab and end its session?",
                (Closing::Window, true) => "Закрыть окно и завершить все его сессии?",
                (Closing::Window, false) => "Close this window and end all its sessions?",
            };
            let modal = egui::Modal::new(self.id.0.with("close")).show(ctx, |ui| {
                ui.heading(question);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button(if ru { "Отмена" } else { "Cancel" }).clicked() {
                        self.closing = None;
                    }
                    ui.button(if ru { "Закрыть" } else { "Close" }).clicked()
                })
                .inner
            });
            if modal.inner {
                self.closing = None;
                match closing {
                    Closing::Tab(id) if self.tabs.iter().count() > 1 => {
                        self.tabs.close(id);
                    }
                    _ => self.closed = true,
                }
                ctx.request_repaint();
            } else if modal.should_close() {
                self.closing = None;
            }
        } else if let Some(message) = &self.error {
            let modal = egui::Modal::new(self.id.0.with("error")).show(ctx, |ui| {
                ui.heading(if ru {
                    "Ошибка запуска сессии"
                } else {
                    "Could not start session"
                });
                ui.label(message);
                ui.button("OK").clicked()
            });
            if modal.inner || modal.should_close() {
                self.error = None;
            }
        }
    }
}

impl Window {
    pub fn reap(&mut self) {
        let exited: Vec<_> = self
            .tabs
            .iter()
            .filter(|(_, t)| t.session.exited())
            .map(|(id, _)| id)
            .collect();
        // Последние сессии нужны до сохранения раскладки в Desktop::remove.
        if self.closed || (!exited.is_empty() && exited.len() == self.tabs.iter().count()) {
            self.closed = true;
            return;
        }
        for id in exited {
            if matches!(self.closing,Some(Closing::Tab(target)) if target==id) {
                self.closing = None;
            }
            self.tabs.close(id);
        }
    }
    pub fn empty(&self) -> bool {
        self.closed || self.tabs.active().is_none()
    }

    pub fn show(&mut self, ui: &mut egui::Ui, ru: bool, blocked: bool) {
        let fallback = ui.max_rect();
        ui.input(|input| {
            let v = input.viewport();
            let rect = v.inner_rect.unwrap_or(fallback);
            if ![v.maximized, v.minimized, v.fullscreen].contains(&Some(true))
                && rect.width() >= 100.
                && rect.height() >= 100.
            {
                self.size = rect.size().into();
            }
        });
        let ctx = ui.ctx().clone();
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(ui.visuals().panel_fill))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let current = self.tabs.active().unwrap();
                let titles: Vec<_> = self
                    .tabs
                    .iter_mut()
                    .map(|(id, tab)| {
                        (
                            id,
                            tab.title.as_deref().unwrap_or_else(|| tab.session.title()),
                        )
                    })
                    .collect();
                let mut terminal = ui.available_rect_before_wrap();
                let mut bar = terminal;
                let height = ui::tab_bar::HEIGHT.min(terminal.height());
                if self.bottom {
                    bar.min.y = terminal.bottom() - height;
                    terminal.max.y = bar.min.y;
                } else {
                    bar.max.y = terminal.top() + height;
                    terminal.min.y = bar.max.y;
                }
                let action = ui
                    .scope_builder(egui::UiBuilder::new().max_rect(bar), |ui| {
                        self.bar.show(ui, &titles, current, ru)
                    })
                    .inner;
                if let Some(command) = action
                    && !blocked
                    && !self.busy()
                {
                    self.command(&ctx, command);
                }
                let active = self.tabs.active();
                for (id, tab) in self.tabs.iter() {
                    tab.session.set_visible(Some(id) == active);
                }
                let interactive = !blocked && !self.busy();
                if let Some(tab) = self.tabs.current_mut() {
                    ui.scope_builder(egui::UiBuilder::new().max_rect(terminal), |ui| {
                        if let Err(error) =
                            tab.viewport
                                .show(ui, &mut tab.session, interactive, &self.options)
                        {
                            ui.label(format!("Ошибка PTY / PTY error: {error}"));
                        }
                    });
                }
            });
        if !blocked {
            self.dialogs(&ctx, ru);
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn wait_for(session: &Session, text: &str) {
        let deadline = Instant::now() + Duration::from_secs(8);
        while !session.screen_text().contains(text) {
            assert!(Instant::now() < deadline, "Таймаут ожидания {text}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn window_sessions_have_independent_directories_sizes_and_lifetimes() {
        let ctx = egui::Context::default();
        let config = Config::parse(Default::default(), &toml_edit::DocumentMut::new());
        let (lifetime, _finished) = std::sync::mpsc::channel();
        let mut first = Window::new(&ctx, ViewportId::ROOT, &config, lifetime.clone()).unwrap();
        let session = &mut first.tabs.current_mut().unwrap().session;
        session.resize(Size::new(96, 20, 8, 16)).unwrap();
        session.write(b"unset HISTFILE; cd /; stty size\r").unwrap();
        wait_for(session, "20 96");
        first.open(&ctx).unwrap();
        assert_eq!(first.tabs.iter().count(), 2);

        let mut config = config;
        config.layout = first.snapshot();
        config.layout.active = 0;
        config.layout.tabs[0].title = Some("Проект".into());
        assert_eq!(
            config.layout.tabs[1].directory.as_deref(),
            Some(std::path::Path::new("/"))
        );
        assert!(config.layout.tabs[1].title.is_none());
        let restored = Window::new(&ctx, ViewportId::ROOT, &config, lifetime.clone()).unwrap();
        assert_eq!(restored.snapshot(), config.layout);
        drop(restored);
        let mut second = Window::new(&ctx, ViewportId::from_hash_of(1), &config, lifetime).unwrap();
        assert_eq!(second.tabs.iter().count(), 1);
        let other = &mut second.tabs.current_mut().unwrap().session;
        assert_eq!(
            other.directory().unwrap().canonicalize().unwrap(),
            std::env::home_dir().unwrap().canonicalize().unwrap()
        );
        other.resize(Size::new(85, 17, 8, 16)).unwrap();
        other.write(b"unset HISTFILE; stty size\r").unwrap();
        wait_for(other, "17 85");
        drop(first);
        other.write(b"echo alive-$((2+3))\r").unwrap();
        wait_for(other, "alive-5");
        other.write(b"exit\r").unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        while !second.empty() {
            assert!(Instant::now() < deadline);
            second.reap();
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
