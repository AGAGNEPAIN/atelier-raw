//! Renommer une recette et l'envoyer dans C1 à C7.

use super::keys::{self, NONE};
use super::style::{primary, ACCENT, MUTED};
use crate::app::App;
use crate::camera::{backups, fuji};
use egui::{Key, RichText};

pub fn show(app: &mut App, ctx: &egui::Context) {
    rename(app, ctx);
    send(app, ctx);
    if app.writing_slot {
        egui::Modal::new(egui::Id::unique("writing")).show(ctx, |ui| {
            ui.set_width(320.0);
            ui.heading("Écriture dans l'appareil");
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Laissez l'appareil branché et allumé.");
            });
        });
    }
}

fn rename(app: &mut App, ctx: &egui::Context) {
    let Some((i, mut name)) = app.renaming.clone() else { return };
    let mut done = false;
    let mut cancel = false;
    let modal = egui::Modal::new(egui::Id::unique("rename")).show(ctx, |ui| {
        ui.set_width(340.0);
        ui.heading("Renommer la recette");
        let field = ui.add(egui::TextEdit::singleline(&mut name).desired_width(f32::INFINITY));
        if field.lost_focus() {
            done = ui.input(|i| i.key_pressed(Key::Enter));
        } else {
            field.request_focus();
        }
        let valid = app.can_rename(i, &name);
        if !valid {
            ui.label(RichText::new("Nom vide ou déjà pris").color(MUTED));
        }
        ui.horizontal(|ui| {
            done |= ui.add_enabled(valid, primary("Renommer (⏎)")).clicked();
            cancel = ui.button("Annuler (Échap)").clicked();
        });
    });
    app.renaming = Some((i, name.clone()));
    if done {
        app.rename_recipe(i, &name);
    } else if cancel || modal.should_close() || ctx.input(|i| i.key_pressed(Key::Escape)) {
        app.renaming = None;
    }
}

fn send(app: &mut App, ctx: &egui::Context) {
    let Some(mut send) = app.sending else { return };
    let ready = app.camera.ready && app.progress.is_none();
    let saved = backups::latest(send.slot).is_some();
    let mut write = false;
    let mut restore = false;
    let mut cancel = false;
    let modal = egui::Modal::new(egui::Id::unique("send")).show(ctx, |ui| {
        ui.set_width(430.0);
        ui.heading("Envoyer une recette dans l'appareil");
        ui.add_space(6.0);
        let name = app.library.get(send.recipe).map_or_else(String::new, |r| r.name.clone());
        egui::ComboBox::from_id_salt("recette").selected_text(&name).width(300.0).show_ui(ui, |ui| {
            for (i, r) in app.library.iter().enumerate() {
                ui.selectable_value(&mut send.recipe, i, &r.name);
            }
        });
        if let Some(r) = app.library.get(send.recipe) {
            ui.label(RichText::new(r.summary()).color(MUTED).size(11.0));
        }
        ui.add_space(8.0);
        ui.label("Emplacement à remplacer (touches 1 à 7)");
        for slot in 1..=7u16 {
            let current = app.slots.iter().find(|(n, _)| *n == slot).map_or("—", |(_, r)| r.name.as_str());
            ui.radio_value(&mut send.slot, slot, format!("C{slot}   {current}"));
        }
        if let Some(n) = keys::digit(ui.ctx(), NONE).filter(|n| (1..=7).contains(n)) {
            send.slot = n as u16;
        }
        ui.add_space(8.0);
        if let Some(r) = app.library.get(send.recipe) {
            let camera_name = fuji::slot_name(&r.name);
            if camera_name != r.name {
                ui.label(RichText::new(format!("Nom sur l'appareil : {camera_name}")).color(MUTED).size(11.0));
            }
        }
        ui.label(RichText::new(format!("Le réglage C{} actuel sera remplacé ; il est d'abord sauvegardé sur cet ordinateur.", send.slot)).color(ACCENT));
        ui.label(RichText::new("Ce que la recette ne précise pas est remis au neutre ; la simulation, la plage dynamique et l'espace colorimétrique restent.").color(MUTED).size(11.0));
        if !ready {
            ui.label("Branchez l'appareil en « USB RAW CONV./BACKUP RESTORE ».");
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let go = ui.add_enabled(ready, primary(format!("Écrire dans C{} (⏎)", send.slot))).clicked();
            write = go || (ready && keys::take(ui.ctx(), NONE, Key::Enter));
            if saved {
                let back = ui.add_enabled(ready, egui::Button::new(format!("Rétablir l'ancien C{} (R)", send.slot))).clicked();
                restore = back || (ready && keys::take(ui.ctx(), NONE, Key::R));
            }
            cancel = ui.button("Annuler (Échap)").clicked();
        });
    });
    app.sending = Some(send);
    if write {
        app.write_slot(send);
    } else if restore {
        app.restore_slot(send.slot);
    } else if cancel || modal.should_close() {
        app.sending = None;
    }
}
