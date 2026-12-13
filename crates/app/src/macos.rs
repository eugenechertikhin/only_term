//! Команды AppKit обрабатываются в следующем проходе приложения.
use eframe::egui::{self, Key};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained,
    runtime::NSObject, sel,
};
use objc2_app_kit::{NSApplication, NSEventModifierFlags as Flags, NSMenu, NSMenuItem};
use objc2_foundation::NSString;
use std::cell::RefCell;
use ui::menu::{Action, Keys, MENUS};

// Табами управляет oterm. AppKit не должен группировать окна с разными размерами.
pub fn disable_window_tabbing() {
    if let Some(mtm) = MainThreadMarker::new() {
        objc2_app_kit::NSWindow::setAllowsAutomaticWindowTabbing(false, mtm);
    }
}

pub(super) struct State {
    ctx: egui::Context,
    actions: RefCell<Vec<Action>>,
}
fn actions() -> impl Iterator<Item = Action> {
    MENUS
        .into_iter()
        .flat_map(|(_, _, items)| items.iter().copied())
}
define_class!(
    // SAFETY: NSObject не требует специального порядка инициализации подкласса.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = State]
    pub(super) struct MenuTarget;
    impl MenuTarget {
        // SAFETY: обработчик установлен только для NSMenuItem.
        #[unsafe(method(otermAction:))]
        fn dispatch(&self,sender:&NSMenuItem) {
            if let Some(action)=actions().nth(sender.tag() as usize){
                self.ivars().actions.borrow_mut().push(action);
                self.ivars().ctx.send_viewport_cmd_to(egui::ViewportId::ROOT,egui::ViewportCommand::RequestPaintWhileHidden);
            }
        }
    }
);

impl MenuTarget {
    pub fn install(ctx: &egui::Context) -> Option<Retained<Self>> {
        let mtm = MainThreadMarker::new()?;
        let this = Self::alloc(mtm).set_ivars(State {
            ctx: ctx.clone(),
            actions: Default::default(),
        });
        // SAFETY: инициализация через NSObject.init после установки ivars.
        Some(unsafe { msg_send![super(this), init] })
    }
    pub fn take(&self) -> Vec<Action> {
        self.ivars().actions.take()
    }
    pub fn refresh(&self, ru: bool, keys: &Keys, capture: bool) {
        let mtm = self.mtm();
        let Some(main) = NSApplication::sharedApplication(mtm).mainMenu() else {
            return;
        };
        let Some(app) = main.itemAtIndex(0).and_then(|i| i.submenu()) else {
            return;
        };
        for i in 0..app.numberOfItems() {
            if let Some(item) = app.itemAtIndex(i)
                && (item.action() == Some(sel!(terminate:))
                    || item.action() == Some(sel!(otermAction:)))
            {
                self.bind(&item, Action::Quit, keys, capture);
            }
        }
        const MENU_TAG: isize = 0x4f544d;
        for i in (1..main.numberOfItems()).rev() {
            if main
                .itemAtIndex(i)
                .is_some_and(|item| item.tag() == MENU_TAG)
            {
                main.removeItemAtIndex(i);
            }
        }
        for (index, (en, rus, items)) in MENUS.into_iter().enumerate() {
            let title = NSString::from_str(if ru { rus } else { en });
            let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &title);
            for &action in items {
                if action.separator() {
                    menu.addItem(&NSMenuItem::separatorItem(mtm));
                }
                let item = NSMenuItem::new(mtm);
                item.setTitle(&NSString::from_str(&action.label(ru)));
                self.bind(&item, action, keys, capture);
                menu.addItem(&item);
            }
            let parent = NSMenuItem::new(mtm);
            parent.setTitle(&title);
            parent.setSubmenu(Some(&menu));
            parent.setTag(MENU_TAG);
            main.insertItem_atIndex(&parent, index as isize + 1);
        }
    }
    fn bind(&self, item: &NSMenuItem, a: Action, keys: &Keys, capture: bool) {
        item.setTag(actions().position(|v| v == a).unwrap() as isize);
        // SAFETY: приложение удерживает обработчик до завершения цикла AppKit.
        unsafe {
            item.setTarget(Some(self));
            item.setAction(Some(sel!(otermAction:)));
        }
        let mut mask = Flags::empty();
        let mut key = String::new();
        if let Some(c) = keys.get(a).filter(|_| !capture) {
            if c.ctrl {
                mask |= Flags::Control;
            }
            if c.cmd {
                mask |= Flags::Command;
            }
            if c.shift {
                mask |= Flags::Shift;
            }
            if c.alt {
                mask |= Flags::Option;
            }
            key = match c.key {
                Key::Tab => "\t".into(),
                Key::Enter => "\r".into(),
                Key::Space => " ".into(),
                Key::Backspace => "\u{8}".into(),
                Key::Delete => "\u{7f}".into(),
                Key::ArrowUp => "\u{f700}".into(),
                Key::ArrowDown => "\u{f701}".into(),
                Key::ArrowLeft => "\u{f702}".into(),
                Key::ArrowRight => "\u{f703}".into(),
                Key::Minus => "-".into(),
                Key::Home => "\u{f729}".into(),
                Key::End => "\u{f72b}".into(),
                Key::PageUp => "\u{f72c}".into(),
                Key::PageDown => "\u{f72d}".into(),
                k if k
                    .name()
                    .strip_prefix('F')
                    .is_some_and(|s| s.parse::<u8>().is_ok()) =>
                {
                    let n = k.name()[1..].parse::<u32>().unwrap();
                    char::from_u32(0xf703 + n).unwrap().to_string()
                }
                k => k.symbol_or_name().to_lowercase(),
            };
        }
        item.setKeyEquivalent(&NSString::from_str(&key));
        item.setKeyEquivalentModifierMask(mask);
    }
}
