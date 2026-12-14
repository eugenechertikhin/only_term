//! Общие сведения о приложении для AppKit и egui.
pub const TITLE: &str = "Only Terminal. Nothing more.";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const LICENSE: &str = "Licensed under the GNU GPL v3.0.";
pub const AUTHOR: &str = "Author: Eugene Chertikhin";

#[cfg(not(target_os = "macos"))]
pub use panel::{open, show};

#[cfg(not(target_os = "macos"))]
mod panel {
    use super::*;
    use eframe::egui::{self, ViewportCommand as Cmd, ViewportId};
    use std::sync::Arc;

    fn id() -> ViewportId {
        ViewportId::from_hash_of("about")
    }

    pub fn open(
        ctx: &egui::Context,
        icon: &egui::IconData,
        texture: &mut Option<egui::TextureHandle>,
    ) {
        if texture.is_some() {
            ctx.send_viewport_cmd_to(id(), Cmd::Minimized(false));
            ctx.send_viewport_cmd_to(id(), Cmd::Focus);
            return;
        }
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [icon.width as usize, icon.height as usize],
            &icon.rgba,
        );
        *texture = Some(ctx.load_texture("about-icon", image, egui::TextureOptions::LINEAR));
        ctx.send_viewport_cmd_to(ViewportId::ROOT, Cmd::RequestPaintWhileHidden);
    }

    pub fn show(
        ctx: &egui::Context,
        icon: Arc<egui::IconData>,
        texture: egui::TextureHandle,
        ru: bool,
        close: impl Fn() + Send + Sync + 'static,
    ) {
        let builder = egui::ViewportBuilder::default()
            .with_icon(icon)
            .with_title(ui::menu::Action::About.label(ru))
            .with_inner_size([360., 265.])
            .with_resizable(false)
            .with_maximize_button(false);
        ctx.show_viewport_deferred(id(), builder, move |ui, _| {
            if ui.input(|i| i.viewport().close_requested() || i.key_pressed(egui::Key::Escape)) {
                close();
                ui.ctx()
                    .send_viewport_cmd_to(ViewportId::ROOT, Cmd::RequestPaintWhileHidden);
                return;
            }
            egui::CentralPanel::default().show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(8.);
                    ui.image((texture.id(), egui::Vec2::splat(112.)));
                    ui.heading(TITLE);
                    ui.label(format!(
                        "{} {VERSION}",
                        if ru { "Версия" } else { "Version" }
                    ));
                    ui.add_space(18.);
                    ui.label(LICENSE);
                    ui.label(AUTHOR);
                });
            });
        });
    }
}
