#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use eframe::egui;
use terminal::{Session, Shell, Size};

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1080.0, 720.0])
            .with_decorations(true),
        // Ctrl+C и Ctrl+X должны доходить до PTY.
        clipboard_shortcuts: false,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    eframe::run_native(
        "Only Terminal",
        options,
        Box::new(|cc| {
            ui::platform::configure(&cc.egui_ctx);
            let ctx = cc.egui_ctx.clone();
            let session = Session::start(
                Shell::default(),
                std::env::home_dir(),
                Size::new(80, 24, 8, 16),
                move || ctx.request_repaint(),
            )?;
            Ok(Box::new(OnlyTerminal {
                session,
                viewport: Default::default(),
            }))
        }),
    )
}

struct OnlyTerminal {
    session: Session,
    viewport: ui::viewport::Viewport,
}

impl eframe::App for OnlyTerminal {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        if self.session.exited() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(ui.visuals().panel_fill))
            .show(ui, |ui| {
                if let Err(error) = self.viewport.show(ui, &mut self.session) {
                    ui.label(format!("Ошибка PTY / PTY error: {error}"));
                }
            });
    }
}
