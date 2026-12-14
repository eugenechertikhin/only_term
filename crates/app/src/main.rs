#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod about;
mod config;
mod instance;
#[cfg(target_os = "macos")]
mod macos;
mod window;

use eframe::egui::{self, ViewportCommand as Cmd, ViewportId};
use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use ui::menu::Action;
use window::Window;

fn viewport(size: [f32; 2], icon: &Arc<egui::IconData>) -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_icon(icon.clone())
        .with_title("Only Terminal")
        .with_inner_size(size)
        .with_decorations(true)
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            let message = if russian() {
                format!("Не удалось запустить Only Terminal. {error}")
            } else {
                format!("Could not start Only Terminal. {error}")
            };
            #[cfg(not(windows))]
            eprintln!("{message}");
            #[cfg(windows)]
            {
                use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
                let text: Vec<_> = message.encode_utf16().chain([0]).collect();
                // SAFETY: обе строки UTF-16 завершены нулём и живут до возврата из MessageBoxW.
                unsafe {
                    MessageBoxW(
                        std::ptr::null_mut(),
                        text.as_ptr(),
                        windows_sys::core::w!("Only Terminal"),
                        MB_ICONERROR,
                    );
                }
            }
            std::process::ExitCode::FAILURE
        }
    }
}

fn russian() -> bool {
    sys_locale::get_locale().is_some_and(|l| l.split(['-', '_']).next() == Some("ru"))
}

#[derive(Default)]
struct Activation {
    pending: AtomicBool,
    gui: OnceLock<egui::Context>,
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let show = Arc::new(Activation::default());
    let signal = show.clone();
    let Some(_instance) = instance::Instance::start(&instance::directory()?, move || {
        // До создания окна запрос подхватит первый вызов App::logic.
        signal.pending.store(true, Ordering::Release);
        if let Some(ctx) = signal.gui.get() {
            ctx.request_repaint_of(ViewportId::ROOT);
        }
    })?
    else {
        return Ok(());
    };
    let config = config::Config::load(instance::directory()?.join("config.toml"))?;
    #[cfg(target_os = "macos")]
    macos::disable_window_tabbing();
    let icon = Arc::new(eframe::icon_data::from_png_bytes(include_bytes!(
        "../../../resources/icon.png"
    ))?);
    let options = eframe::NativeOptions {
        viewport: viewport(config.size, &icon),
        // Ctrl+C и Ctrl+X должны доходить до PTY.
        clipboard_shortcuts: false,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    // Каждая PTY удерживает копию отправителя до освобождения обработчика событий.
    let (lifetime, finished) = mpsc::channel::<()>();
    eframe::run_native(
        "Only Terminal",
        options,
        Box::new(move |cc| {
            let ctx = &cc.egui_ctx;
            show.gui.get_or_init(|| ctx.clone());
            ui::platform::configure(ctx, &config.prefs.appearance);
            // Выход обрабатываем сами, включая подтверждение из дочернего окна.
            ctx.options_mut(|options| options.quit_shortcuts.clear());
            let root = Window::new(ctx, ViewportId::ROOT, &config, lifetime.clone())?;
            Ok(Box::new(OnlyTerminal {
                show,
                desktop: Arc::new(Mutex::new(Desktop {
                    icon,
                    lifetime,
                    windows: Windows::new(root),
                    next_id: 1,
                    editor: None,
                    #[cfg(not(target_os = "macos"))]
                    about: None,
                    #[cfg(target_os = "macos")]
                    menu_dirty: true,
                    ru: config.ru,
                    config,
                })),
                #[cfg(target_os = "macos")]
                menu: macos::MenuTarget::install(ctx),
            }))
        }),
    )?;
    // Окна уже закрыты. Даём всем сессиям общий срок, пока удерживаем блокировку экземпляра.
    let _ = finished.recv_timeout(std::time::Duration::from_secs(1));
    Ok(())
}

/// Последним хранится окно, которое последним получило фокус.
struct Windows<T> {
    items: Vec<(ViewportId, T)>,
    quit: Option<ViewportId>,
}

impl<T> Windows<T> {
    fn new(root: T) -> Self {
        Self {
            items: vec![(ViewportId::ROOT, root)],
            quit: None,
        }
    }
    fn active(&self) -> Option<ViewportId> {
        self.items.last().map(|item| item.0)
    }
    fn get(&mut self, id: ViewportId) -> Option<&mut T> {
        self.items
            .iter_mut()
            .find(|item| item.0 == id)
            .map(|item| &mut item.1)
    }
    fn focus(&mut self, id: ViewportId) {
        if let Some(index) = self.items.iter().position(|item| item.0 == id) {
            self.items[index..].rotate_left(1);
        }
    }
    fn request_quit(&mut self) -> Option<ViewportId> {
        self.quit = self.quit.or_else(|| self.active());
        self.quit
    }
    fn resolve_quit(&mut self, confirmed: bool) {
        if self.quit.take().is_some() && confirmed {
            self.items.clear();
        }
    }
    fn remove(&mut self, id: ViewportId) {
        self.items.retain(|item| item.0 != id);
        if self.quit == Some(id) {
            self.quit = self.active();
        }
    }
}

struct Desktop {
    icon: Arc<egui::IconData>,
    lifetime: mpsc::Sender<()>,
    editor: Option<settings::Editor>,
    #[cfg(not(target_os = "macos"))]
    about: Option<egui::TextureHandle>,
    #[cfg(target_os = "macos")]
    menu_dirty: bool,
    config: config::Config,
    windows: Windows<Window>,
    next_id: u64,
    ru: bool,
}

fn editor_id() -> ViewportId {
    ViewportId::from_hash_of("settings")
}

impl Desktop {
    fn action(&mut self, ctx: &egui::Context, id: ViewportId, a: Action) {
        if a == Action::Quit {
            self.quit(ctx);
            return;
        }
        if self.windows.quit.is_some() || self.windows.get(id).is_none_or(|w| w.busy()) {
            return;
        }
        match a {
            Action::Settings => {
                if self.editor.is_none() {
                    self.editor = Some(settings::Editor::new(self.config.prefs.clone()));
                    ctx.send_viewport_cmd_to(ViewportId::ROOT, Cmd::RequestPaintWhileHidden);
                } else {
                    ctx.send_viewport_cmd_to(editor_id(), Cmd::Minimized(false));
                    ctx.send_viewport_cmd_to(editor_id(), Cmd::Focus);
                }
            }
            Action::Window => self.open(ctx, id),
            #[cfg(target_os = "macos")]
            Action::About => macos::show_about(),
            #[cfg(not(target_os = "macos"))]
            Action::About => about::open(ctx, &self.icon, &mut self.about),
            _ => {
                if let Some(w) = self.windows.get(id) {
                    w.action(ctx, a);
                }
            }
        }
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        #[cfg(target_os = "macos")]
        let capture = editor.capturing();
        let result = if ctx.input(|i| i.viewport().close_requested()) {
            settings::Response::Cancel
        } else {
            editor.show(ui, self.ru)
        };
        #[cfg(target_os = "macos")]
        if capture != editor.capturing() {
            self.menu_dirty = true;
            ctx.send_viewport_cmd_to(ViewportId::ROOT, Cmd::RequestPaintWhileHidden);
        }
        match result {
            settings::Response::Editing => return,
            settings::Response::Cancel => {}
            settings::Response::Save => {
                if let Err(e) = self.config.update(&editor.draft) {
                    editor.error = e.to_string();
                    ctx.request_repaint();
                    return;
                }
                self.ru = self.config.ru;
                ui::platform::configure(&ctx, &editor.draft.appearance);
                for (id, window) in &mut self.windows.items {
                    window.apply(&editor.draft);
                    ctx.request_repaint_of(*id);
                }
            }
        }
        self.editor = None;
        #[cfg(target_os = "macos")]
        {
            self.menu_dirty = true;
        }
        ctx.send_viewport_cmd_to(ViewportId::ROOT, Cmd::RequestPaintWhileHidden);
    }

    fn open(&mut self, ctx: &egui::Context, source: ViewportId) {
        let id = ViewportId::from_hash_of(("oterm", self.next_id));
        self.next_id += 1;
        match Window::new(ctx, id, &self.config, self.lifetime.clone()) {
            Ok(window) => {
                self.windows.items.push((id, window));
                // Родитель регистрирует все окна, даже если он свёрнут.
                ctx.send_viewport_cmd_to(ViewportId::ROOT, Cmd::RequestPaintWhileHidden);
            }
            Err(error) => {
                if let Some(window) = self.windows.get(source) {
                    window.show_error(error);
                }
            }
        }
    }

    fn quit(&mut self, ctx: &egui::Context) {
        if let Some(owner) = self.windows.request_quit() {
            ctx.send_viewport_cmd_to(owner, Cmd::Minimized(false));
            ctx.send_viewport_cmd_to(owner, Cmd::Focus);
        }
    }

    fn quit_dialog(&mut self, ctx: &egui::Context) {
        let ru = self.ru;
        let modal = egui::Modal::new(ctx.viewport_id().0.with("quit")).show(ctx, |ui| {
            ui.heading(if ru {
                "Закрыть все окна и завершить все сессии?"
            } else {
                "Close all windows and end all sessions?"
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button(if ru { "Отмена" } else { "Cancel" }).clicked() {
                    Some(false)
                } else if ui.button(if ru { "Выйти" } else { "Quit" }).clicked() {
                    Some(true)
                } else {
                    None
                }
            })
            .inner
        });
        if let Some(confirmed) = modal
            .inner
            .or_else(|| modal.should_close().then_some(false))
        {
            if confirmed && let Some(owner) = self.windows.quit {
                self.save(owner);
            }
            self.windows.resolve_quit(confirmed);
            if confirmed {
                self.editor = None;
                #[cfg(not(target_os = "macos"))]
                self.about.take();
                // Подтверждение может прийти из дочернего окна при скрытом корневом.
                ctx.send_viewport_cmd_to(ViewportId::ROOT, Cmd::RequestPaintWhileHidden);
                ctx.send_viewport_cmd_to(ViewportId::ROOT, Cmd::Close);
            } else {
                for (id, _) in &self.windows.items {
                    ctx.request_repaint_of(*id);
                }
            }
        }
    }

    fn save(&mut self, id: ViewportId) {
        if let Some(window) = self.windows.get(id)
            && let Err(error) = self.config.save(window.size, window.snapshot())
        {
            if self.ru {
                eprintln!("Не удалось сохранить config.toml. {error}");
            } else {
                eprintln!("Could not save config.toml. {error}");
            }
        }
    }

    fn remove(&mut self, ctx: &egui::Context, id: ViewportId) {
        self.save(id);
        self.windows.remove(id);
        if self.windows.items.is_empty() {
            ctx.send_viewport_cmd_to(ViewportId::ROOT, Cmd::Close);
        } else {
            // Закрытие корневого viewport завершило бы и все остальные окна.
            if id == ViewportId::ROOT {
                ctx.send_viewport_cmd_to(id, Cmd::Visible(false));
            } else {
                ctx.send_viewport_cmd_to(ViewportId::ROOT, Cmd::RequestPaintWhileHidden);
            }
            if let Some(owner) = self.windows.quit {
                ctx.request_repaint_of(owner);
            }
        }
    }

    fn show(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let id = ctx.viewport_id();
        let Some(window) = self.windows.get(id) else {
            return;
        };
        window.reap();
        if window.empty() {
            self.remove(&ctx, id);
            return;
        }
        let busy = window.busy();
        if ctx.input(|i| i.focused) {
            self.windows.focus(id);
        }
        let keys = &self.config.prefs.options.keys;
        #[cfg(not(target_os = "macos"))]
        let menu = keys.bar(ui, self.ru);
        #[cfg(target_os = "macos")]
        let menu = None;
        let actions = keys.shortcuts(&ctx);
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(Cmd::CancelClose);
            if self.windows.quit.is_none() {
                self.windows.get(id).unwrap().request_close();
            } else {
                self.quit(&ctx);
            }
        } else if !busy {
            for a in actions.into_iter().chain(menu) {
                self.action(&ctx, id, a);
            }
        }
        let blocked = self.windows.quit.is_some();
        let window = self.windows.get(id).unwrap();
        window.show(ui, self.ru, blocked);
        if window.empty() {
            self.remove(&ctx, id);
        } else if self.windows.quit == Some(id) {
            self.quit_dialog(&ctx);
        }
    }
}

struct OnlyTerminal {
    show: Arc<Activation>,
    desktop: Arc<Mutex<Desktop>>,
    #[cfg(target_os = "macos")]
    menu: Option<objc2::rc::Retained<macos::MenuTarget>>,
}

impl eframe::App for OnlyTerminal {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let mut desktop = self.desktop.lock().unwrap();
        #[cfg(target_os = "macos")]
        if let Some(menu) = &self.menu {
            if desktop.menu_dirty {
                menu.refresh(
                    desktop.ru,
                    &desktop.config.prefs.options.keys,
                    desktop
                        .editor
                        .as_ref()
                        .is_some_and(settings::Editor::capturing),
                );
                desktop.menu_dirty = false;
            }
            for action in menu.take() {
                if let Some(id) = desktop.windows.active() {
                    desktop.action(ctx, id, action);
                }
            }
        }
        // Свёрнутые окна не получают вызов ui при завершении shell.
        let mut closed = Vec::new();
        for (id, window) in &mut desktop.windows.items {
            window.reap();
            if window.empty() {
                closed.push(*id);
            }
        }
        for id in closed {
            desktop.remove(ctx, id);
        }
        if self.show.pending.swap(false, Ordering::AcqRel)
            && let Some(id) = desktop.windows.quit.or_else(|| desktop.windows.active())
        {
            ctx.send_viewport_cmd_to(id, Cmd::Visible(true));
            ctx.send_viewport_cmd_to(id, Cmd::Minimized(false));
            ctx.send_viewport_cmd_to(id, Cmd::Focus);
        }
        if ctx.input(|i| i.viewport().close_requested()) && !desktop.windows.items.is_empty() {
            ctx.send_viewport_cmd(Cmd::CancelClose);
            if desktop.windows.quit.is_none()
                && let Some(root) = desktop.windows.get(ViewportId::ROOT)
            {
                root.request_close();
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let mut desktop = self.desktop.lock().unwrap();
        desktop.show(ui);
        let children: Vec<_> = desktop
            .windows
            .items
            .iter()
            .map(|item| item.0)
            .filter(|id| *id != ViewportId::ROOT)
            .collect();
        let size = desktop.config.size;
        let settings = desktop.editor.is_some();
        let ru = desktop.ru;
        let icon = desktop.icon.clone();
        #[cfg(not(target_os = "macos"))]
        let about = desktop.about.clone();
        drop(desktop);
        #[cfg(not(target_os = "macos"))]
        if let Some(texture) = about {
            let weak = Arc::downgrade(&self.desktop);
            about::show(ui.ctx(), icon.clone(), texture, ru, move || {
                if let Some(desktop) = weak.upgrade() {
                    desktop.lock().unwrap().about = None;
                }
            });
        }
        if settings {
            let weak = Arc::downgrade(&self.desktop);
            let builder = egui::ViewportBuilder::default()
                .with_icon(icon.clone())
                .with_title(Action::Settings.label(ru))
                .with_inner_size([710., 490.])
                .with_min_inner_size([600., 370.]);
            ui.ctx()
                .show_viewport_deferred(editor_id(), builder, move |ui, _| {
                    if let Some(desktop) = weak.upgrade() {
                        desktop.lock().unwrap().settings(ui);
                    }
                });
        }
        for id in children {
            // Не создаём цикл Context → callback → Session → Context.
            let weak = Arc::downgrade(&self.desktop);
            ui.ctx()
                .show_viewport_deferred(id, viewport(size, &icon), move |ui, _| {
                    if let Some(desktop) = weak.upgrade() {
                        desktop.lock().unwrap().show(ui);
                    }
                });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_root_keeps_child_tabs_and_focus() {
        let mut windows = Windows::new(vec!["root"]);
        let first = ViewportId::from_hash_of(1);
        let second = ViewportId::from_hash_of(2);
        windows.items.push((first, vec!["a", "b"]));
        windows.items.push((second, vec!["c"]));
        windows.focus(first);
        windows.remove(ViewportId::ROOT);
        assert_eq!(windows.active(), Some(first));
        assert_eq!(windows.get(first).unwrap(), &["a", "b"]);
        windows.remove(first);
        assert_eq!(windows.active(), Some(second));
        assert_eq!(windows.get(second).unwrap(), &["c"]);
        windows.remove(second);
        assert_eq!(windows.active(), None);
    }

    #[test]
    fn one_quit_owner_until_cancel_or_confirm() {
        let mut windows = Windows::new(1);
        let child = ViewportId::from_hash_of(1);
        windows.items.push((child, 2));
        assert_eq!(windows.request_quit(), Some(child));
        windows.focus(ViewportId::ROOT);
        assert_eq!(windows.request_quit(), Some(child));
        windows.resolve_quit(false);
        assert_eq!(windows.items.len(), 2);
        assert_eq!(windows.quit, None);
        assert_eq!(windows.request_quit(), Some(ViewportId::ROOT));
        windows.remove(ViewportId::ROOT);
        assert_eq!(windows.quit, Some(child));
        windows.resolve_quit(true);
        assert!(windows.items.is_empty());
    }
}
