//! Créer ou modifier une recette directement, sans passer par une photo.

use crate::lang::tr;

use super::keys::{self, CMD, NONE};
use super::settings;
use super::style::{self, icon, primary, MUTED};
use crate::app::{App, Editor, Origin};
use crate::recipe::Recipe;
use egui::{Key, RichText};

pub fn show(app: &mut App, ctx: &egui::Context) {
    let Some(mut editor) = app.editor.clone() else { return };
    let ready = app.camera.ready && app.progress.is_none() && !app.writing_slot;
    let mut save = false;
    let mut send = false;
    let mut cancel = false;
    let modal = egui::Modal::new(egui::Id::unique("editor")).show(ctx, |ui| {
        ui.set_width(640.0);
        ui.heading(match editor.origin {
            Origin::New => tr("New recipe", "Nouvelle recette").to_string(),
            Origin::Library(_) => tr("Edit my recipe", "Modifier ma recette").to_string(),
            Origin::Slot(n) => tf!("Edit C{n} setting", "Modifier le réglage C{n}"),
        });
        ui.add_space(4.0);
        let field = ui.add(egui::TextEdit::singleline(&mut editor.recipe.name).hint_text(tr("Recipe name", "Nom de la recette")).desired_width(f32::INFINITY));
        if std::mem::take(&mut editor.focus_name) {
            field.request_focus();
        }
        ui.add_space(8.0);
        let none = Recipe::default();
        // Ce qui n'est pas précisé : laissé à la photo, ou tel quel sur l'appareil.
        let library = matches!(editor.origin, Origin::Library(_));
        let unset = if library { settings::as_shot() } else { tr("Unchanged", "Inchangé") };
        // Dans une petite fenêtre, les réglages défilent ; les boutons restent.
        let height = (ui.ctx().content_rect().height() - 250.0).max(200.0);
        egui::ScrollArea::vertical().max_height(height).show(ui, |ui| {
            ui.columns(2, |columns| {
                let ui = &mut columns[0];
                ui.label(style::caption(tr("LOOK", "RENDU")));
                settings::rendering(ui, &mut editor.recipe, &none, unset);
                ui.add_space(8.0);
                ui.label(style::caption(tr("LIGHT", "LUMIÈRE")));
                settings::tones(ui, &mut editor.recipe, &none, unset);
                let ui = &mut columns[1];
                ui.label(style::caption(tr("COLOR", "COULEUR")));
                settings::colors(ui, &mut editor.recipe, &none, unset);
                ui.add_space(8.0);
                ui.label(style::caption(tr("DETAIL", "DÉTAIL")));
                settings::details(ui, &mut editor.recipe, &none, unset);
            });
        });
        // Revenir en arrière remet au neutre.
        if !library {
            fill_neutral(&mut editor.recipe);
        }
        ui.separator();

        ui.horizontal(|ui| {
            ui.label(tr("Slot on the camera", "Emplacement sur l'appareil"));
            for slot in 1..=7u16 {
                let name = app.slots.iter().find(|(n, _)| *n == slot).map_or("", |(_, r)| r.name.as_str());
                if ui.selectable_label(editor.slot == slot, format!("C{slot}")).on_hover_text(name).clicked() {
                    editor.slot = slot;
                }
            }
        });
        if !ui.ctx().egui_wants_keyboard_input() {
            if let Some(n) = keys::digit(ui.ctx(), NONE).filter(|n| (1..=7).contains(n)) {
                editor.slot = n as u16;
            }
        }
        let replaced = app.slots.iter().find(|(n, _)| *n == editor.slot).map(|(_, r)| r.name.clone());
        let note = match replaced {
            Some(name) if ready => tf!("Sending replaces C{} “{name}”; the previous setting is backed up on this computer.", "Envoyer remplace C{} « {name} » ; l'ancien réglage est sauvegardé sur cet ordinateur.", editor.slot),
            _ if ready => tf!("Sending replaces C{}; the previous setting is backed up on this computer.", "Envoyer remplace C{} ; l'ancien réglage est sauvegardé sur cet ordinateur.", editor.slot),
            _ => tr("To send, connect the camera in “USB RAW CONV./BACKUP RESTORE” mode.", "Pour envoyer, branchez l'appareil en « USB RAW CONV./BACKUP RESTORE ».").to_string(),
        };
        ui.label(RichText::new(note).color(MUTED).size(11.0));
        ui.add_space(6.0);

        let named = !editor.recipe.name.trim().is_empty();
        let target = app.save_target(&editor);
        ui.horizontal(|ui| {
            let text = match (&editor.origin, target) {
                (Origin::Library(_), _) => tr("Save (⌘S)", "Enregistrer (⌘S)"),
                (_, Ok(Some(_))) => tr("Replace in “My recipes” (⌘S)", "Remplacer dans « Mes recettes » (⌘S)"),
                _ => tr("Add to “My recipes” (⌘S)", "Ajouter à « Mes recettes » (⌘S)"),
            };
            let ok = named && target.is_ok();
            let clicked = ui.add_enabled(ok, primary(format!("{}  {text}", icon::FLOPPY_DISK))).clicked();
            save = clicked || (ok && keys::take(ui.ctx(), CMD, Key::S));
            let label = tf!("{}  Send to C{} (⌘⏎)", "{}  Envoyer dans C{} (⌘⏎)", icon::PAPER_PLANE_TILT, editor.slot);
            let clicked = ui.add_enabled(named && ready, egui::Button::new(label).min_size(egui::vec2(0.0, 30.0))).clicked();
            send = clicked || (named && ready && keys::take(ui.ctx(), CMD, Key::Enter));
            cancel = ui.button(tr("Close (Esc)", "Fermer (Échap)")).clicked();
        });
        if !named {
            ui.label(RichText::new(tr("Give the recipe a name.", "Donnez un nom à la recette.")).color(MUTED).size(11.0));
        } else if target.is_err() {
            ui.label(RichText::new(tr("Another of your recipes already has this name.", "Une autre de vos recettes porte déjà ce nom.")).color(MUTED).size(11.0));
        }
    });
    let close = cancel || (modal.should_close() && !app.writing_slot);
    app.editor = Some(editor.clone());
    if save {
        app.save_editor();
    } else if send {
        app.write_recipe(editor.slot, editor.recipe);
    } else if close {
        app.editor = None;
    }
}

/// Donne leur valeur neutre aux réglages sans valeur. La plage dynamique, la
/// peau lisse et l'espace colorimétrique restent tels quels.
fn fill_neutral(recipe: &mut Recipe) {
    recipe.grain.get_or_insert(1);
    recipe.chrome.get_or_insert(1);
    recipe.chrome_blue.get_or_insert(1);
    recipe.wb.get_or_insert(2);
    recipe.wb_r.get_or_insert(0);
    recipe.wb_b.get_or_insert(0);
    recipe.highlight.get_or_insert(0);
    recipe.shadow.get_or_insert(0);
    recipe.color.get_or_insert(0);
    recipe.sharpness.get_or_insert(0);
    recipe.clarity.get_or_insert(0);
    recipe.nr.get_or_insert(0x2000);
}

/// Une copie de travail à partir de l'origine choisie.
pub fn open(app: &App, origin: Origin) -> Option<Editor> {
    let (mut recipe, slot) = match origin {
        Origin::New => {
            // Tout est explicite dans une recette neuve.
            (Recipe { film: Some(1), dr: Some(100), ..Default::default() }, 1)
        }
        Origin::Library(i) => (app.library.get(i)?.clone(), 1),
        Origin::Slot(n) => (app.slots.iter().find(|(slot, _)| *slot == n)?.1.clone(), n),
    };
    // Une de mes recettes garde ce qu'elle ne précise pas : la photo décide.
    if !matches!(origin, Origin::Library(_)) {
        fill_neutral(&mut recipe);
    }
    Some(Editor { recipe, origin, slot, focus_name: origin == Origin::New })
}
