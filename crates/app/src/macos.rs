//! Стандартный пункт Quit и Cmd+Q проходят через общее подтверждение.
use eframe::egui;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject},
    sel,
};
use objc2_app_kit::NSApplication;
use std::cell::Cell;

pub(super) struct State {
    ctx: egui::Context,
    requested: Cell<bool>,
}

define_class!(
    // SAFETY: NSObject не требует специального порядка инициализации подкласса.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = State]
    pub(super) struct OtermQuitTarget;

    impl OtermQuitTarget {
        // SAFETY: стандартная сигнатура действия NSMenuItem с одним отправителем.
        #[unsafe(method(otermQuit:))]
        fn quit(&self, _sender: &AnyObject) {
            self.ivars().requested.set(true);
            self.ivars().ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
    }
);

impl OtermQuitTarget {
    pub fn install(ctx: &egui::Context) -> Option<Retained<Self>> {
        let mtm = MainThreadMarker::new()?;
        let menu = NSApplication::sharedApplication(mtm)
            .mainMenu()?
            .itemAtIndex(0)?
            .submenu()?;
        let item = (0..menu.numberOfItems())
            .filter_map(|i| menu.itemAtIndex(i))
            .find(|item| item.action() == Some(sel!(terminate:)))?;
        let this = Self::alloc(mtm).set_ivars(State {
            ctx: ctx.clone(),
            requested: Cell::new(false),
        });
        // SAFETY: вызываем NSObject.init. Приложение удерживает обработчик, пока работает меню.
        unsafe {
            let target: Retained<Self> = msg_send![super(this), init];
            item.setTarget(Some(&target));
            item.setAction(Some(sel!(otermQuit:)));
            Some(target)
        }
    }
    pub fn take_request(&self) -> bool {
        self.ivars().requested.replace(false)
    }
}
