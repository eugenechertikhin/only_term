#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod instance;
#[cfg(target_os = "macos")]
mod macos;
mod window;

use eframe::egui::{self, Key, ViewportCommand as Cmd, ViewportId};
use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, Ordering},
};
use window::Window;

fn viewport() -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_title("Only Terminal")
        .with_inner_size([1080.0, 720.0])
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
    let options = eframe::NativeOptions {
        viewport: viewport(),
        // Ctrl+C и Ctrl+X должны доходить до PTY.
        clipboard_shortcuts: false,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Only Terminal",
        options,
        Box::new(move |cc| {
            let ctx = &cc.egui_ctx;
            show.gui.get_or_init(|| ctx.clone());
            ui::platform::configure(ctx);
            // Выход обрабатываем сами, включая подтверждение из дочернего окна.
            ctx.options_mut(|options| options.quit_shortcuts.clear());
            let root = Window::new(ctx, ViewportId::ROOT)?;
            Ok(Box::new(OnlyTerminal {
                show,
                desktop: Arc::new(Mutex::new(Desktop {
                    windows: Windows::new(root),
                    next_id: 1,
                    ru: russian(),
                })),
                #[cfg(target_os = "macos")]
                quit_target: macos::OtermQuitTarget::install(ctx),
            }))
        }),
    )?;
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
    windows: Windows<Window>,
    next_id: u64,
    ru: bool,
}

fn window_shortcut(ctx: &egui::Context) -> Option<Key> {
    if ctx.current_pass_index() != 0 {
        return None;
    }
    ctx.input_mut(|input| {
        let mut command = None;
        input.events.retain(|event| {
            if let egui::Event::Key {
                key: key @ (Key::N | Key::Q),
                pressed: true,
                modifiers: m,
                repeat,
                ..
            } = event
                && m.command
                && !m.alt
                && !m.shift
                && !(m.mac_cmd && m.ctrl)
            {
                if !repeat {
                    command = Some(*key);
                }
                return false;
            }
            true
        });
        command
    })
}

impl Desktop {
    fn open(&mut self, ctx: &egui::Context, source: ViewportId) {
        let id = ViewportId::from_hash_of(("oterm", self.next_id));
        self.next_id += 1;
        match Window::new(ctx, id) {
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
            self.windows.resolve_quit(confirmed);
            if confirmed {
                ctx.send_viewport_cmd_to(ViewportId::ROOT, Cmd::Close);
            } else {
                for (id, _) in &self.windows.items {
                    ctx.request_repaint_of(*id);
                }
            }
        }
    }

    fn remove(&mut self, ctx: &egui::Context, id: ViewportId) {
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
        let key = window_shortcut(&ctx);
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(Cmd::CancelClose);
            if self.windows.quit.is_none() {
                self.windows.get(id).unwrap().request_close();
            } else {
                self.quit(&ctx);
            }
        } else if key == Some(Key::Q) {
            self.windows.focus(id);
            self.quit(&ctx);
        } else if key == Some(Key::N) && !busy && self.windows.quit.is_none() {
            self.open(&ctx, id);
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
    quit_target: Option<objc2::rc::Retained<macos::OtermQuitTarget>>,
}

impl eframe::App for OnlyTerminal {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let mut desktop = self.desktop.lock().unwrap();
        #[cfg(target_os = "macos")]
        if self.quit_target.as_ref().is_some_and(|t| t.take_request()) {
            desktop.quit(ctx);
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
        drop(desktop);
        for id in children {
            // Не создаём цикл Context → callback → Session → Context.
            let weak = Arc::downgrade(&self.desktop);
            ui.ctx()
                .show_viewport_deferred(id, viewport(), move |ui, _| {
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
