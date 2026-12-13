//! Сессии и локальные диалоги одного окна.
use eframe::egui::{self, ViewportId};
use tabs::{Id, Tabs};
use terminal::{Session, Shell, Size};
use ui::tab_bar::{Bar, Command};

struct Tab {
    session: Session,
    viewport: ui::viewport::Viewport,
}

#[derive(Clone, Copy)]
enum Closing {
    Tab(Id),
    Window,
}

#[derive(Default)]
pub struct Window {
    tabs: Tabs<Tab>,
    bar: Bar,
    closing: Option<Closing>,
    error: Option<String>,
    id: ViewportId,
}

impl Window {
    pub fn new(ctx: &egui::Context, id: ViewportId) -> std::io::Result<Self> {
        let mut window = Self {
            id,
            ..Self::default()
        };
        window.open(ctx)?;
        Ok(window)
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
            .and_then(|tab| tab.session.directory())
            .or_else(std::env::home_dir);
        let id = self.id;
        let repaint = ctx.clone();
        let session = Session::start(
            Shell::default(),
            directory,
            Size::new(80, 24, 8, 16),
            move || repaint.request_repaint_of(id),
        )?;
        if id != ViewportId::ROOT {
            let ctx = ctx.clone();
            session.on_exit(move || ctx.request_repaint_of(ViewportId::ROOT));
        }
        self.tabs.open(Tab {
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
                    Closing::Tab(id) => {
                        self.tabs.close(id);
                    }
                    Closing::Window => self.tabs = Tabs::default(),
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
        for id in exited {
            if matches!(self.closing,Some(Closing::Tab(target)) if target==id) {
                self.closing = None;
            }
            self.tabs.close(id);
        }
    }
    pub fn empty(&self) -> bool {
        self.tabs.active().is_none()
    }

    pub fn show(&mut self, ui: &mut egui::Ui, ru: bool, blocked: bool) {
        let ctx = ui.ctx().clone();
        let Some(active) = self.tabs.active() else {
            return;
        };
        if !blocked && !self.busy() {
            for command in ui::tab_bar::shortcuts(ui, active) {
                self.command(&ctx, command);
                if self.closing.is_some() {
                    break;
                }
            }
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(ui.visuals().panel_fill))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let current = self.tabs.active().unwrap();
                let titles: Vec<_> = self
                    .tabs
                    .iter_mut()
                    .map(|(id, tab)| (id, tab.session.title()))
                    .collect();
                if let Some(command) = self.bar.show(ui, &titles, current, ru)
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
                    ui.scope_builder(
                        egui::UiBuilder::new().max_rect(ui.available_rect_before_wrap()),
                        |ui| {
                            if let Err(error) = tab.viewport.show(ui, &mut tab.session, interactive)
                            {
                                ui.label(format!("Ошибка PTY / PTY error: {error}"));
                            }
                        },
                    );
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
        let mut first = Window::new(&ctx, ViewportId::ROOT).unwrap();
        let session = &mut first.tabs.current_mut().unwrap().session;
        session.resize(Size::new(96, 20, 8, 16)).unwrap();
        session.write(b"unset HISTFILE; cd /; stty size\r").unwrap();
        wait_for(session, "20 96");
        first.open(&ctx).unwrap();
        assert_eq!(first.tabs.iter().count(), 2);

        let mut second = Window::new(&ctx, ViewportId::from_hash_of(1)).unwrap();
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
