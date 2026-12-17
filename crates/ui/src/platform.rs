//! Оформление интерфейса и системные шрифты.

use egui::{
    Color32, FontData, FontDefinitions, FontFamily, FontId, TextStyle, Theme, ThemePreference,
};
use fontique::{Collection, FontInfo, GenericFamily};
use skrifa::prelude::{FontRef, LocationRef, MetadataProvider, Size};
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

#[derive(Clone)]
pub struct Appearance {
    pub font: String,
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

    ctx.set_fonts(fonts().definitions(&appearance.font));
}

#[cfg(target_os = "macos")]
pub const DEFAULT_FONT: &str = "SF Mono";
#[cfg(windows)]
pub const DEFAULT_FONT: &str = "Consolas";
#[cfg(target_os = "linux")]
pub const DEFAULT_FONT: &str = "DejaVu Sans Mono";

pub fn font_name(value: Option<&str>) -> &str {
    match value.map(str::trim) {
        None | Some("" | "system" | "builtin") => DEFAULT_FONT,
        Some(name) => name,
    }
}

pub struct Fonts {
    mono: BTreeMap<String, FontInfo>,
    interface: Option<FontInfo>,
}

pub fn fonts() -> &'static Fonts {
    static FONTS: OnceLock<Fonts> = OnceLock::new();
    FONTS.get_or_init(Fonts::discover)
}

fn load(info: &FontInfo) -> Option<FontData> {
    let data = FontData::from_blob(Arc::new(info.load(None)?), info.index());
    FontRef::from_index(data.bytes(), data.index).ok()?;
    Some(data)
}

fn monospace(info: &FontInfo) -> bool {
    let Some(data) = info.load(None) else {
        return false;
    };
    let Ok(face) = FontRef::from_index(data.as_ref(), info.index()) else {
        return false;
    };
    let size = Size::unscaled();
    let location = LocationRef::default();
    // Ширина ячейки терминала вычисляется по M. Исключаем растровые
    // и символьные шрифты, в которых нет контура этой буквы.
    let map = face.charmap();
    let Some(m) = map.map('M') else { return false };
    if face.outline_glyphs().get(m).is_none() {
        return false;
    }
    if face.metrics(size, location).is_monospace {
        return true;
    }
    // В некоторых шрифтах флаг isFixedPitch не выставлен.
    let metrics = face.glyph_metrics(size, location);
    let width = |c: char| metrics.advance_width(map.map(c)?);
    let Some(cell) = metrics.advance_width(m) else {
        return false;
    };
    cell > 0.0 && "iW.0 @".chars().all(|c| width(c) == Some(cell))
}

impl Fonts {
    fn discover() -> Self {
        let mut collection = Collection::default();
        let names: Vec<_> = collection.family_names().map(str::to_owned).collect();
        let mut mono = BTreeMap::new();
        for name in names {
            let Some(family) = collection.family_by_name(&name) else {
                continue;
            };
            let Some(info) = family.default_font().filter(|f| monospace(f)) else {
                continue;
            };
            #[cfg(target_os = "macos")]
            let name = if name == ".SF NS Mono" {
                DEFAULT_FONT.to_owned()
            } else {
                name
            };
            mono.insert(name, info.clone());
        }
        #[cfg(target_os = "macos")]
        let preferred = ".SF NS";
        #[cfg(windows)]
        let preferred = "Segoe UI";
        #[cfg(target_os = "linux")]
        let preferred = "Noto Sans";
        let interface = collection
            .family_by_name(preferred)
            .or_else(|| {
                let id = collection
                    .generic_families(GenericFamily::SansSerif)
                    .next()?;
                collection.family(id)
            })
            .and_then(|family| family.default_font().cloned());
        Self { mono, interface }
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.mono.keys().map(String::as_str)
    }

    pub fn resolve(&self, name: &str) -> &str {
        self.mono
            .get_key_value(name)
            .or_else(|| self.mono.get_key_value(DEFAULT_FONT))
            .or_else(|| self.mono.first_key_value())
            .map_or(DEFAULT_FONT, |(name, _)| name)
    }

    fn definitions(&self, requested: &str) -> FontDefinitions {
        let mut fonts = FontDefinitions::empty();
        let mono = self
            .mono
            .get(requested)
            .and_then(load)
            .or_else(|| self.mono.get(DEFAULT_FONT).and_then(load))
            .or_else(|| self.mono.values().find_map(load));
        for (name, data) in [
            ("terminal", mono),
            ("interface", self.interface.as_ref().and_then(load)),
        ] {
            if let Some(data) = data {
                fonts.font_data.insert(name.into(), data.into());
            }
        }
        for (family, names) in [
            (FontFamily::Monospace, ["terminal", "interface"]),
            (FontFamily::Proportional, ["interface", "terminal"]),
        ] {
            for name in names {
                if fonts.font_data.contains_key(name) {
                    fonts
                        .families
                        .entry(family.clone())
                        .or_default()
                        .push(name.into());
                }
            }
        }
        fonts
    }
}

#[cfg(test)]
#[path = "platform_tests.rs"]
mod tests;
