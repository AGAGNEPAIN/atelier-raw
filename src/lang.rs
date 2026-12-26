//! La langue de l'interface : anglais par défaut, français en option.

use std::sync::atomic::{AtomicBool, Ordering};

static FRENCH: AtomicBool = AtomicBool::new(false);

pub fn french() -> bool {
    FRENCH.load(Ordering::Relaxed)
}

pub fn set_french(french: bool) {
    FRENCH.store(french, Ordering::Relaxed);
}

/// Le texte dans la langue choisie.
pub fn tr(en: &'static str, fr: &'static str) -> &'static str {
    if french() { fr } else { en }
}

/// `format!` dans la langue choisie.
macro_rules! tf {
    ($en:literal, $fr:literal $(, $($arg:tt)*)?) => {
        if crate::lang::french() {
            format!($fr $(, $($arg)*)?)
        } else {
            format!($en $(, $($arg)*)?)
        }
    };
}
