//! L'entrée « Rechercher les mises à jour » dans le menu de l'application, en
//! haut de l'écran.

use crate::lang::tr;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSMenuItem};
use objc2_foundation::NSString;
use std::cell::Cell;
use std::rc::Rc;

struct Ivars {
    asked: Rc<Cell<bool>>,
    ctx: egui::Context,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    struct Target;

    impl Target {
        #[unsafe(method(checkForUpdates:))]
        fn check_for_updates(&self, _sender: Option<&AnyObject>) {
            self.ivars().asked.set(true);
            self.ivars().ctx.request_repaint();
        }
    }
);

pub struct UpdateItem {
    item: Retained<NSMenuItem>,
    /// Le menu ne retient pas sa cible.
    _target: Retained<Target>,
    asked: Rc<Cell<bool>>,
}

fn title() -> Retained<NSString> {
    NSString::from_str(tr("Check for Updates…", "Rechercher les mises à jour…"))
}

impl UpdateItem {
    /// À appeler une fois l'application lancée, quand son menu existe.
    pub fn install(ctx: &egui::Context) -> Option<UpdateItem> {
        let mtm = MainThreadMarker::new()?;
        let menu = NSApplication::sharedApplication(mtm).mainMenu()?.itemAtIndex(0)?.submenu()?;
        let asked = Rc::new(Cell::new(false));
        let target = Target::alloc(mtm).set_ivars(Ivars { asked: asked.clone(), ctx: ctx.clone() });
        let target: Retained<Target> = unsafe { msg_send![super(target), init] };
        let item = unsafe {
            let item = NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &title(), Some(sel!(checkForUpdates:)), &NSString::from_str("u"));
            item.setTarget(Some(&target));
            item
        };
        item.setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Shift);
        // Sous « À propos », comme dans les autres applications.
        menu.insertItem_atIndex(&item, 1);
        // Les entrées créées d'office portent le nom du fichier exécutable.
        for i in 0..menu.numberOfItems() {
            if let Some(other) = menu.itemAtIndex(i) {
                let title = other.title().to_string();
                if title.contains("x-raw-lab") {
                    other.setTitle(&NSString::from_str(&title.replace("x-raw-lab", "X Raw Lab")));
                }
            }
        }
        Some(UpdateItem { item, _target: target, asked })
    }

    /// Vrai une fois après chaque choix de l'entrée.
    pub fn asked(&self) -> bool {
        self.asked.take()
    }

    /// Reprend le titre dans la langue choisie.
    pub fn retitle(&self) {
        self.item.setTitle(&title());
    }
}
