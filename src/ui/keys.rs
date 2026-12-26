//! Les raccourcis clavier : un pour chaque action, et la fenêtre qui les liste.

use super::style::{self, MUTED};
use crate::app::{App, Origin};
use egui::{Event, Key, Modifiers};

pub const NONE: Modifiers = Modifiers::NONE;
pub const CMD: Modifiers = Modifiers::COMMAND;
pub const SHIFT: Modifiers = Modifiers::SHIFT;
pub const ALT: Modifiers = Modifiers::ALT;
pub const CMD_SHIFT: Modifiers = Modifiers { shift: true, ..Modifiers::COMMAND };
pub const CMD_ALT: Modifiers = Modifiers { alt: true, ..Modifiers::COMMAND };

const DIGITS: [Key; 10] = [Key::Num0, Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];

/// Vrai (et la touche est consommée) si `key` vient d'être pressée avec
/// exactement ces modificateurs. Les chiffres sont reconnus à leur place sur
/// le clavier : en AZERTY, pas besoin de Maj.
pub fn take(ctx: &egui::Context, modifiers: Modifiers, key: Key) -> bool {
    let digit = DIGITS.contains(&key);
    ctx.input_mut(|i| {
        let found = i.events.iter().position(|e| match e {
            Event::Key { key: k, physical_key, pressed: true, modifiers: m, .. } => {
                (*k == key || (digit && *physical_key == Some(key)))
                    && m.command == modifiers.command
                    && m.alt == modifiers.alt
                    // « + » et « ? » demandent Maj sur certains claviers.
                    && (m.shift == modifiers.shift || matches!(key, Key::Plus | Key::Questionmark | Key::Minus))
            }
            _ => false,
        });
        found.map(|at| i.events.remove(at)).is_some()
    })
}

/// Le chiffre pressé avec ces modificateurs.
pub fn digit(ctx: &egui::Context, modifiers: Modifiers) -> Option<usize> {
    (0..10).find(|&n| take(ctx, modifiers, DIGITS[n]))
}

const HELP: &[(&str, &[(&str, &str)])] = &[
    ("Général", &[
        ("⌘1  ⌘2", "Ordinateur · Appareil photo"),
        ("⌘O", "Ouvrir un dossier"),
        ("⌘E", "Développer (1 2 3 : format, ⏎ : dossier)"),
        ("F", "Masquer les panneaux"),
        ("H  ?", "Cette aide"),
        ("Échap", "Fermer, arrêter, effacer le message"),
    ]),
    ("Photo", &[
        ("←  →", "Photo précédente, suivante (⇧ : étendre)"),
        ("C", "Recadrer"),
        ("G  D", "Pivoter à gauche, à droite"),
        ("Z", "Zoom 100 %"),
        ("⇧Z", "Réinitialiser le zoom"),
        ("+  −", "Zoomer, dézoomer"),
        ("S", "Côte à côte"),
        ("A (maintenu)", "Voir l'image d'avant"),
        ("⌘Z  ⌘⇧Z", "Annuler, rétablir"),
        ("⌘U", "Réglage auto de la sélection"),
        ("J", "Alerte zones brûlées et bouchées"),
    ]),
    ("Sélection et fichiers", &[
        ("⌘A  ⌘D", "Tout sélectionner, désélectionner"),
        ("⌘R", "Annuler les modifications"),
        ("⌘⇧S", "Copier les réglages sur la sélection"),
        ("⌫", "Mettre à la corbeille (⏎ pour confirmer)"),
    ]),
    ("Recettes et réglages", &[
        ("1 … 7", "Appliquer C1 à C7"),
        ("0", "Comme à la prise de vue"),
        ("⇧1 … ⇧9", "Appliquer « Mes recettes »"),
        ("⌥1 … ⌥7", "Copier C1 à C7 dans « Mes recettes »"),
        ("⌘S", "Enregistrer la recette"),
        ("⌘⇧⌫", "Supprimer ma recette appliquée"),
        ("⌘N", "Nouvelle recette"),
        ("E", "Modifier la recette appliquée"),
        ("⌥⌘1 … 7", "Modifier C1 à C7"),
        ("⌘S  ⌘⏎", "Dans l'éditeur : enregistrer, envoyer"),
        ("⌘⇧L", "Relire les recettes de l'appareil"),
        ("⌘⇧R", "Renommer ma recette appliquée"),
        ("⌥↑  ⌥↓", "La monter, la descendre"),
        ("⌘⇧K", "Envoyer une recette dans C1 à C7"),
        ("⌘⇧E  ⌘⇧I", "Exporter, importer mes recettes"),
        ("⌘3 … ⌘6", "Ouvrir ou replier Rendu, Lumière, Couleur, Détail"),
    ]),
    ("Recadrage", &[
        ("⏎  Échap", "Valider, annuler"),
        ("0  O", "Libre, format d'origine"),
        ("1 … 7", "3:2, 4:3, 1:1, 5:4, 7:5, 16:9, 65:24"),
        ("V", "Vertical"),
        ("←  →", "Redresser (⇧ : finement)"),
        ("G  D", "Quart de tour"),
        ("⌘R", "Réinitialiser"),
    ]),
    ("Appareil photo", &[
        ("←  →  ↑  ↓", "Parcourir (⇧ : étendre)"),
        ("R", "RAW uniquement"),
        ("⌘A  ⌘D", "Tout sélectionner, désélectionner"),
        ("⌘I  ⏎", "Copier sur l'ordinateur"),
    ]),
];

pub fn help(app: &mut App, ctx: &egui::Context) {
    if !app.help {
        return;
    }
    let modal = egui::Modal::new(egui::Id::unique("help")).show(ctx, |ui| {
        ui.set_width(720.0);
        ui.heading("Raccourcis clavier");
        ui.add_space(6.0);
        ui.columns(2, |columns| {
            for (n, (title, lines)) in HELP.iter().enumerate() {
                // Trois groupes à gauche, trois à droite.
                let ui = &mut columns[if n < 3 { 0 } else { 1 }];
                ui.label(style::caption(&title.to_uppercase()));
                egui::Grid::new(*title).num_columns(2).min_col_width(96.0).spacing([10.0, 3.0]).show(ui, |ui| {
                    for (keys, what) in *lines {
                        ui.label(style::strong(*keys));
                        ui.label(egui::RichText::new(*what).color(MUTED));
                        ui.end_row();
                    }
                });
                ui.add_space(10.0);
            }
        });
    });
    if modal.should_close() {
        app.help = false;
    }
}

pub fn shortcuts(app: &mut App, ctx: &egui::Context) {
    // Les fenêtres de confirmation et d'attente lisent leurs propres touches.
    if ctx.egui_wants_keyboard_input() || app.progress.is_some() || app.shelf.importing.is_some() || app.to_trash.is_some() || app.export_dialog || app.renaming.is_some() || app.sending.is_some() || app.editor.is_some() || app.writing_slot {
        return;
    }
    if take(ctx, NONE, Key::H) || take(ctx, NONE, Key::Questionmark) {
        app.help = !app.help;
    }
    if app.help {
        return;
    }
    match digit(ctx, CMD) {
        Some(1) => app.set_view(false),
        Some(2) => app.set_view(true),
        Some(n @ 3..=6) => app.toggle_section = Some(n - 3),
        _ => {}
    }
    if take(ctx, CMD, Key::O) {
        app.choose_folder();
    }
    if take(ctx, CMD, Key::E) && !app.camera_view {
        app.export();
    }
    if take(ctx, NONE, Key::F) {
        app.focus = !app.focus;
    }
    if app.camera_view {
        camera(app, ctx);
    } else if app.crop.is_some() {
        // Les autres touches du recadrage sont lues par l'outil lui-même.
        if take(ctx, NONE, Key::Enter) {
            app.finish_crop(true);
        } else if take(ctx, NONE, Key::Escape) {
            app.finish_crop(false);
        }
    } else {
        photo(app, ctx);
    }
}

fn camera(app: &mut App, ctx: &egui::Context) {
    if take(ctx, CMD, Key::A) {
        app.shelf.selection = app.shelf.shown().iter().map(|f| f.id).collect();
    }
    if take(ctx, CMD, Key::D) || take(ctx, NONE, Key::Escape) {
        app.shelf.selection.clear();
        app.message = None;
    }
    if take(ctx, NONE, Key::R) {
        app.shelf.set_raw_only(!app.shelf.raw_only);
    }
    if take(ctx, CMD, Key::I) || take(ctx, NONE, Key::Enter) {
        super::card::copy(app);
    }
    let columns = app.shelf.columns.max(1) as isize;
    for (key, step) in [(Key::ArrowLeft, -1), (Key::ArrowRight, 1), (Key::ArrowUp, -columns), (Key::ArrowDown, columns)] {
        if take(ctx, NONE, key) {
            app.shelf.step(step, false);
        } else if take(ctx, SHIFT, key) {
            app.shelf.step(step, true);
        }
    }
}

fn photo(app: &mut App, ctx: &egui::Context) {
    for (key, step) in [(Key::ArrowLeft, -1), (Key::ArrowRight, 1)] {
        if take(ctx, NONE, key) {
            app.step(step, false);
        } else if take(ctx, SHIFT, key) {
            app.step(step, true);
        }
    }
    if take(ctx, CMD, Key::A) {
        app.selection = (0..app.files.len()).collect();
    }
    if take(ctx, CMD, Key::D) {
        app.selection.clear();
    }
    if take(ctx, NONE, Key::Escape) {
        app.message = None;
    }
    if take(ctx, CMD_SHIFT, Key::Z) {
        app.undo(true);
    }
    if take(ctx, CMD, Key::Z) {
        app.undo(false);
    }
    if take(ctx, CMD, Key::U) {
        app.auto_adjust();
    }
    if take(ctx, NONE, Key::J) {
        app.display.clipping = !app.display.clipping;
        app.save_display();
    }
    if take(ctx, CMD_SHIFT, Key::E) {
        app.export_recipes(None);
    }
    if take(ctx, CMD_SHIFT, Key::I) {
        app.import_recipes();
    }
    if take(ctx, CMD, Key::N) {
        app.edit_recipe(Origin::New);
    }
    if take(ctx, NONE, Key::E) {
        app.edit_active_recipe();
    }
    if take(ctx, CMD_SHIFT, Key::K) {
        app.open_send(None);
    }
    if let Some(i) = app.applied_recipe() {
        if take(ctx, CMD_SHIFT, Key::R) {
            app.start_rename(i);
        }
        if take(ctx, ALT, Key::ArrowUp) {
            app.move_recipe(i, -1);
        }
        if take(ctx, ALT, Key::ArrowDown) {
            app.move_recipe(i, 1);
        }
    }
    if take(ctx, CMD_SHIFT, Key::Backspace) {
        app.delete_applied_recipe();
    }
    if take(ctx, CMD, Key::Backspace) || take(ctx, NONE, Key::Backspace) || take(ctx, NONE, Key::Delete) {
        app.ask_trash();
    }
    if take(ctx, CMD, Key::R) {
        app.revert();
    }
    if take(ctx, CMD_SHIFT, Key::S) {
        app.copy_to_selection();
    }
    if take(ctx, CMD, Key::S) {
        app.save_or_name_recipe();
    }
    if take(ctx, CMD_SHIFT, Key::L) && app.camera.ready {
        app.refresh_slots();
    }
    if app.current.is_none() {
        return;
    }
    if take(ctx, NONE, Key::C) {
        app.start_crop();
    }
    if take(ctx, NONE, Key::G) {
        app.rotate(3);
    }
    if take(ctx, NONE, Key::D) {
        app.rotate(1);
    }
    if take(ctx, NONE, Key::S) {
        app.compare = !app.compare;
    }
    if take(ctx, SHIFT, Key::Z) {
        app.reset_zoom();
    }
    if take(ctx, NONE, Key::Z) {
        app.zoom_to_pixels = true;
    }
    if take(ctx, NONE, Key::Plus) || take(ctx, NONE, Key::Equals) {
        app.zoom = (app.zoom * 1.25).min(16.0);
    }
    if take(ctx, NONE, Key::Minus) {
        app.zoom = (app.zoom / 1.25).max(1.0);
    }
    if let Some(n) = digit(ctx, NONE) {
        app.apply_slot(n);
    }
    if let Some(n) = digit(ctx, SHIFT) {
        app.apply_library(n);
    }
    if let Some(n) = digit(ctx, CMD_ALT) {
        app.edit_recipe(Origin::Slot(n as u16));
    }
    if let Some(n) = digit(ctx, ALT) {
        app.keep_slot(n);
    }
}
