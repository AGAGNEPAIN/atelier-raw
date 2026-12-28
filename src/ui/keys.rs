//! Les raccourcis clavier : un pour chaque action, et la fenêtre qui les liste.

use super::style::{self, MUTED};
use crate::lang::tr;
use crate::app::{App, Origin};
use crate::layer::Layer;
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

/// Les raccourcis, par groupe : touches et action.
fn lines() -> [(&'static str, Vec<(&'static str, &'static str)>); 7] {
    [
        (tr("General", "Général"), vec![
            ("⌘1  ⌘2", tr("Computer · Camera", "Ordinateur · Appareil photo")),
            ("⌘O", tr("Open a folder", "Ouvrir un dossier")),
            ("⌘E", tr("Develop (1 2 3: preset, ⏎: folder)", "Développer (1 2 3 : format, ⏎ : dossier)")),
            ("F", tr("Hide panels", "Masquer les panneaux")),
            ("⌘L", tr("English · French", "Anglais · Français")),
            ("⌘⇧U", tr("Check for updates", "Chercher une mise à jour")),
            ("H  ?", tr("This help", "Cette aide")),
            (tr("Esc", "Échap"), tr("Close, stop, dismiss the message", "Fermer, arrêter, effacer le message")),
        ]),
        ("Photo", vec![
            ("←  →", tr("Previous, next photo (⇧: extend)", "Photo précédente, suivante (⇧ : étendre)")),
            ("C", tr("Crop", "Recadrer")),
            ("G  D", tr("Rotate left, right", "Pivoter à gauche, à droite")),
            ("Z", tr("Zoom 100%", "Zoom 100 %")),
            ("⇧Z", tr("Reset zoom", "Réinitialiser le zoom")),
            ("+  −", tr("Zoom in, out", "Zoomer, dézoomer")),
            ("S", tr("Side by side", "Côte à côte")),
            (tr("A (hold)", "A (maintenu)"), tr("See the previous picture", "Voir l'image d'avant")),
            ("⌘Z  ⌘⇧Z", tr("Undo, redo", "Annuler, rétablir")),
            ("⌘U", tr("Auto adjust the selection", "Réglage auto de la sélection")),
            ("J", tr("Clipping warning", "Alerte zones brûlées et bouchées")),
            ("W", tr("Next photo waiting for the camera", "Photo suivante en attente de l'appareil")),
        ]),
        (tr("Selection and files", "Sélection et fichiers"), vec![
            ("R  ⇧R", tr("Filter by type, by state", "Filtrer par type, par état")),
            ("⌘A  ⌘D", tr("Select all, deselect", "Tout sélectionner, désélectionner")),
            ("⌘R", tr("Remove edits", "Annuler les modifications")),
            ("⌘⇧S", tr("Copy settings to the selection", "Copier les réglages sur la sélection")),
            ("⌫", tr("Move to Trash (⏎ to confirm)", "Mettre à la corbeille (⏎ pour confirmer)")),
        ]),
        (tr("Recipes and settings", "Recettes et réglages"), vec![
            ("1 … 7", tr("Apply C1 to C7", "Appliquer C1 à C7")),
            ("0", tr("As shot", "Comme à la prise de vue")),
            ("⇧1 … ⇧9", tr("Apply one of “My recipes”", "Appliquer « Mes recettes »")),
            ("⌥1 … ⌥7", tr("Copy C1 to C7 to “My recipes”", "Copier C1 à C7 dans « Mes recettes »")),
            ("⌘S", tr("Save the recipe", "Enregistrer la recette")),
            ("⌘⇧⌫", tr("Delete the applied recipe", "Supprimer ma recette appliquée")),
            ("⌘N", tr("New recipe", "Nouvelle recette")),
            ("E", tr("Edit the applied recipe", "Modifier la recette appliquée")),
            ("⌥⌘1 … 7", tr("Edit C1 to C7", "Modifier C1 à C7")),
            ("⌘S  ⌘⏎", tr("In the editor: save, send", "Dans l'éditeur : enregistrer, envoyer")),
            ("⌘⇧L", tr("Read the camera recipes again", "Relire les recettes de l'appareil")),
            ("⌘⇧R", tr("Rename the applied recipe", "Renommer ma recette appliquée")),
            ("⌥↑  ⌥↓", tr("Move it up, down", "La monter, la descendre")),
            ("⌥⇧↑  ⌥⇧↓", tr("Move the applied camera recipe", "Changer de place la recette de l'appareil")),
            ("⌘⇧K", tr("Send a recipe to C1 to C7", "Envoyer une recette dans C1 à C7")),
            ("⌘⇧E  ⌘⇧I", tr("Export, import my recipes", "Exporter, importer mes recettes")),
            ("⌘3 … ⌘6", tr("Fold Look, Light, Color, Detail", "Replier Rendu, Lumière, Couleur, Détail")),
        ]),
        (tr("Crop", "Recadrage"), vec![
            (tr("⏎  Esc", "⏎  Échap"), tr("Apply, cancel", "Valider, annuler")),
            ("0  O", tr("Free, original ratio", "Libre, format d'origine")),
            ("1 … 7", "3:2, 4:3, 1:1, 5:4, 7:5, 16:9, 65:24"),
            ("V", "Vertical"),
            ("←  →", tr("Straighten (⇧: fine)", "Redresser (⇧ : finement)")),
            ("G  D", tr("Quarter turn", "Quart de tour")),
            ("⌘R", tr("Reset", "Réinitialiser")),
        ]),
        (tr("Camera", "Appareil photo"), vec![
            ("←  →  ↑  ↓", tr("Browse (⇧: extend)", "Parcourir (⇧ : étendre)")),
            ("R", tr("RAW only", "RAW uniquement")),
            ("⌘A  ⌘D", tr("Select all, deselect", "Tout sélectionner, désélectionner")),
            ("⌘I  ⏎", tr("Copy to computer", "Copier sur l'ordinateur")),
        ]),
        (tr("Layers", "Calques"), vec![
            ("K", tr("Adjustments · Layers", "Réglages · Calques")),
            ("M  L  ⇧M", tr("Add an oval, linear, subject layer", "Ajouter un calque ovale, linéaire, sujet")),
            ("N", tr("Next layer", "Calque suivant")),
            ("V", tr("Inside or around the area", "Dans la zone ou autour")),
            ("⇧G  ⇧D", tr("Turn the oval or the gradient", "Tourner l'ovale ou le dégradé")),
            ("O", tr("Show the area", "Montrer la zone")),
            ("X", tr("Delete the selected layer", "Supprimer le calque choisi")),
            ("⌘3  ⌘4  ⌘5", tr("Fold Light, Color, Detail", "Replier Lumière, Couleur, Détail")),
        ]),
    ]
}

pub fn help(app: &mut App, ctx: &egui::Context) {
    if !app.help {
        return;
    }
    let modal = egui::Modal::new(egui::Id::unique("help")).show(ctx, |ui| {
        ui.set_width(960.0);
        ui.heading(tr("Keyboard shortcuts", "Raccourcis clavier"));
        ui.add_space(6.0);
        ui.columns(3, |columns| {
            for (n, (title, lines)) in lines().into_iter().enumerate() {
                // Général et Photo, puis les recettes, puis le reste.
                let ui = &mut columns[[0, 0, 2, 1, 2, 2, 2][n]];
                ui.label(style::caption(&title.to_uppercase()));
                egui::Grid::new(title).num_columns(2).min_col_width(72.0).spacing([10.0, 3.0]).show(ui, |ui| {
                    for (keys, what) in lines {
                        ui.label(style::strong(keys));
                        ui.label(egui::RichText::new(what).color(MUTED));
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
    if ctx.egui_wants_keyboard_input() || app.progress.is_some() || app.shelf.importing.is_some() || app.to_trash.is_some() || app.export_dialog || app.renaming.is_some() || app.sending.is_some() || app.editor.is_some() || app.writing_slot || app.updater.open {
        return;
    }
    if take(ctx, NONE, Key::H) || take(ctx, NONE, Key::Questionmark) {
        app.help = !app.help;
    }
    if app.help {
        return;
    }
    if take(ctx, CMD_SHIFT, Key::U) {
        app.updater.check(ctx, false);
    }
    match digit(ctx, CMD) {
        Some(1) => app.set_view(false),
        Some(2) => app.set_view(true),
        Some(n @ 3..=6) => app.toggle_section = Some(n - 3),
        _ => {}
    }
    if take(ctx, CMD, Key::L) {
        app.toggle_language();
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
        app.selection = app.shown().into_iter().collect();
    }
    for (modifiers, stage) in [(SHIFT, true), (NONE, false)] {
        if take(ctx, modifiers, Key::R) {
            app.set_filter(super::panels::next_filter(app.filter, stage));
        }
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
    if take(ctx, NONE, Key::W) {
        app.show_next_waiting();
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
    if let Some(slot) = app.applied_slot() {
        let alt_shift = Modifiers { shift: true, ..ALT };
        if take(ctx, alt_shift, Key::ArrowUp) {
            app.move_slot(slot, slot - 1);
        }
        if take(ctx, alt_shift, Key::ArrowDown) {
            app.move_slot(slot, slot + 1);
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
    if take(ctx, NONE, Key::M) {
        app.add_layer(Layer::oval());
    }
    if take(ctx, SHIFT, Key::M) {
        app.add_layer(Layer::subject());
    }
    if take(ctx, NONE, Key::L) {
        app.add_layer(Layer::linear());
    }
    if take(ctx, NONE, Key::K) {
        app.layers.tab ^= true;
    }
    if app.layers.tab {
        if take(ctx, NONE, Key::N) {
            app.next_layer();
        }
        if take(ctx, NONE, Key::V) {
            app.flip_layer();
        }
        for (key, degrees) in [(Key::G, -5.0), (Key::D, 5.0)] {
            if take(ctx, SHIFT, key) {
                app.turn_layer(degrees);
            }
        }
        if take(ctx, NONE, Key::O) {
            app.layers.show_area ^= true;
        }
        if take(ctx, NONE, Key::X) {
            app.remove_layer(app.layers.selected);
        }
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
