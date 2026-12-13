//! Оформление интерфейса и системные шрифты.

use egui::{
    Color32, FontData, FontDefinitions, FontFamily, FontId, TextStyle, Theme, ThemePreference,
};
use std::{fs, path::PathBuf};

#[derive(Clone)]
pub struct Appearance {
    pub builtin: bool,
    pub mode: ThemePreference,
    pub font_size: f32,
    pub light: [Color32; 2],
    pub dark: [Color32; 2],
}

pub fn configure(ctx: &egui::Context, appearance: &Appearance) {
    ctx.set_theme(appearance.mode);
    for (theme, [background, foreground]) in [
        (Theme::Light, appearance.light),
        (Theme::Dark, appearance.dark),
    ] {
        ctx.style_mut_of(theme, |style| {
            style.visuals.panel_fill = background;
            style.visuals.widgets.noninteractive.fg_stroke.color = foreground;
            style.text_styles.insert(
                TextStyle::Monospace,
                FontId::monospace(appearance.font_size),
            );
        });
    }

    let mut fonts = FontDefinitions::default();
    for (family, name, paths) in system_fonts() {
        if appearance.builtin && family == FontFamily::Monospace {
            continue;
        }
        if let Some(data) = paths.iter().find_map(|path| fs::read(path).ok()) {
            fonts
                .font_data
                .insert(name.into(), FontData::from_owned(data).into());
            // Встроенные шрифты остаются в конце списка для недостающих символов.
            fonts
                .families
                .entry(family)
                .or_default()
                .insert(0, name.into());
        }
    }
    ctx.set_fonts(fonts);
}

type SystemFont = (FontFamily, &'static str, Vec<PathBuf>);

#[cfg(target_os = "macos")]
fn system_fonts() -> [SystemFont; 2] {
    let dir = PathBuf::from("/System/Library/Fonts");
    [
        (
            FontFamily::Proportional,
            "SF Pro",
            vec![dir.join("SFNS.ttf")],
        ),
        (
            FontFamily::Monospace,
            "SF Mono",
            vec![dir.join("SFNSMono.ttf")],
        ),
    ]
}

#[cfg(target_os = "windows")]
fn system_fonts() -> [SystemFont; 2] {
    let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into()))
        .join("Fonts");
    [
        (
            FontFamily::Proportional,
            "Segoe UI",
            vec![dir.join("segoeui.ttf")],
        ),
        (
            FontFamily::Monospace,
            "Consolas",
            vec![dir.join("consola.ttf")],
        ),
    ]
}

#[cfg(target_os = "linux")]
fn system_fonts() -> [SystemFont; 2] {
    let dir = PathBuf::from("/usr/share/fonts");
    [
        (
            FontFamily::Proportional,
            "Noto Sans",
            vec![
                dir.join("truetype/noto/NotoSans-Regular.ttf"),
                dir.join("noto/NotoSans-Regular.ttf"),
                dir.join("google-noto-vf/NotoSans[wght].ttf"),
            ],
        ),
        (
            FontFamily::Monospace,
            "DejaVu Sans Mono",
            vec![
                dir.join("truetype/dejavu/DejaVuSansMono.ttf"),
                dir.join("TTF/DejaVuSansMono.ttf"),
                dir.join("dejavu-sans-mono-fonts/DejaVuSansMono.ttf"),
            ],
        ),
    ]
}
