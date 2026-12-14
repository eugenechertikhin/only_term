//! Интерфейс и отрисовка терминала.

mod input;
pub mod menu;
pub mod platform;
mod pointer;
pub mod tab_bar;
pub mod viewport;

#[derive(Clone)]
pub struct Options {
    pub keys: menu::Keys,
    pub terminal: terminal::Options,
    pub colors: u32,
    pub wheel: u32,
    pub copy_on_select: bool,
    pub word: bool,
    pub line: bool,
    pub mouse: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            keys: Default::default(),
            terminal: Default::default(),
            colors: 16777216,
            wheel: 3,
            copy_on_select: true,
            word: true,
            line: true,
            mouse: true,
        }
    }
}
