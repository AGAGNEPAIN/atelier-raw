//! La fenêtre : barre du haut, recettes à gauche, réglages à droite,
//! pellicule en bas, image au centre.

use crate::lang::tr;

mod card;
mod editor;
mod export;
mod histogram;
mod keys;
mod layers;
mod manage;
mod panels;
mod settings;
pub mod style;
mod update;
mod viewer;

use crate::app::App;
use egui::Panel;
use style::{frame, primary, ACCENT, BG, CARD, MUTED, PANEL};
pub use editor::open as open_editor;
pub use style::theme;

pub fn draw(app: &mut App, ui: &mut egui::Ui) {
    keys::shortcuts(app, ui.ctx());
    Panel::top("top").exact_size(48.0).frame(frame(PANEL, 14, 9)).show(ui, |ui| panels::top_bar(app, ui));
    if app.camera_view {
        if !app.focus {
            Panel::right("card").exact_size(340.0).frame(frame(PANEL, 14, 14)).show(ui, |ui| card::side(app, ui));
        }
        egui::CentralPanel::default().frame(frame(BG, 14, 10)).show(ui, |ui| card::grid(app, ui));
    } else {
        if app.camera.card {
            Panel::top("mode").frame(frame(CARD, 14, 7)).show(ui, |ui| {
                ui.label(tr("The camera is in card reader mode. To develop, choose “USB RAW CONV./BACKUP RESTORE” on the camera and plug the cable again: your photos stay here.", "L'appareil est en mode lecteur de carte. Pour développer, choisissez sur l'appareil « USB RAW CONV./BACKUP RESTORE » puis rebranchez le câble : vos photos restent ici."));
            });
        }
        if !app.focus {
            Panel::bottom("film").exact_size(146.0).frame(frame(PANEL, 10, 6)).show(ui, |ui| panels::filmstrip(app, ui));
            Panel::left("recipes").exact_size(232.0).frame(frame(PANEL, 10, 10)).show(ui, |ui| panels::recipes(app, ui));
            // Peu de marge à droite : la barre de défilement a la sienne (`style::clear`).
            Panel::right("settings").exact_size(300.0).frame(frame(PANEL, 14, 10).inner_margin(egui::Margin { left: 14, right: 4, top: 10, bottom: 10 })).show(ui, |ui| settings::panel(app, ui));
        }
        egui::CentralPanel::default().frame(frame(BG, 14, 8)).show(ui, |ui| viewer::show(app, ui));
    }
    export::show(app, ui.ctx());
    editor::show(app, ui.ctx());
    manage::show(app, ui.ctx());
    progress(app, ui.ctx());
    confirm_trash(app, ui.ctx());
    keys::help(app, ui.ctx());
    update::show(app, ui.ctx());
}

fn confirm_trash(app: &mut App, ctx: &egui::Context) {
    let Some(paths) = app.to_trash.clone() else { return };
    let n = paths.len();
    let mut answer = None;
    let modal = egui::Modal::new(egui::Id::unique("trash")).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.heading(if n > 1 { tf!("Move {n} files to the Trash?", "Mettre {n} fichiers à la corbeille ?") } else { tr("Move this file to the Trash?", "Mettre ce fichier à la corbeille ?").into() });
        for path in paths.iter().take(6) {
            ui.label(path.file_name().unwrap_or_default().to_string_lossy());
        }
        if n > 6 {
            ui.label(tf!("… and {} more", "… et {} autres", n - 6));
        }
        ui.label(egui::RichText::new(tr("You can get them back from the Trash. Nothing is erased on the camera card.", "Récupérable dans la corbeille. Rien n'est effacé sur la carte de l'appareil.")).color(MUTED));
        ui.horizontal(|ui| {
            if ui.add(primary(tr("Move to Trash (⏎)", "Mettre à la corbeille (⏎)"))).clicked() || keys::take(ui.ctx(), keys::NONE, egui::Key::Enter) {
                answer = Some(true);
            }
            if ui.button(tr("Cancel (Esc)", "Annuler (Échap)")).clicked() {
                answer = Some(false);
            }
        });
    });
    if modal.should_close() {
        answer = answer.or(Some(false));
    }
    if let Some(yes) = answer {
        app.to_trash = None;
        if yes {
            app.trash(paths);
        }
    }
}

fn progress(app: &mut App, ctx: &egui::Context) {
    if let Some((done, total, current, part)) = app.shelf.importing.clone() {
        egui::Modal::new(egui::Id::unique("import")).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.heading(tr("Copying to the computer", "Copie sur l'ordinateur"));
            ui.label(tf!("Photo {} of {total}  {current}", "Photo {} sur {total}  {current}", (done + 1).min(total)));
            ui.add(egui::ProgressBar::new((done as f32 + part) / total.max(1) as f32).fill(ACCENT));
            ui.label(egui::RichText::new(tr("Keep the camera plugged in and on.", "Laissez l'appareil branché et allumé.")).color(MUTED));
            if ui.button(tr("Stop (Esc)", "Arrêter (Échap)")).clicked() || keys::take(ui.ctx(), keys::NONE, egui::Key::Escape) {
                app.shelf.cancel_import();
            }
        });
    }
    let Some((done, total, current)) = app.progress.clone() else { return };
    egui::Modal::new(egui::Id::unique("progress")).show(ctx, |ui| {
        ui.set_width(360.0);
        ui.heading(if app.adjusting { tr("Auto adjust", "Réglage automatique") } else { tr("Developing", "Développement en cours") });
        // Pour une seule photo, rien à compter : la barre montre seulement que ça travaille.
        let several = total > 1;
        if several {
            ui.label(tf!("Photo {} of {total}  {current}", "Photo {} sur {total}  {current}", (done + 1).min(total)));
            ui.add(egui::ProgressBar::new(done as f32 / total as f32).fill(ACCENT).animate(true));
        } else {
            ui.label(current.as_str());
            working(ui);
        }
        ui.label(egui::RichText::new(tr("Keep the camera plugged in and on.", "Laissez l'appareil branché et allumé.")).color(MUTED));
        if several && (ui.button(tr("Stop after this photo (Esc)", "Arrêter après cette photo (Échap)")).clicked() || keys::take(ui.ctx(), keys::NONE, egui::Key::Escape)) {
            app.cancel_export();
        }
    });
}

/// Une barre dont un morceau va et vient : un travail sans avancement connu.
fn working(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 8.0), egui::Sense::hover());
    let width = rect.width() * 0.35;
    let time = (ui.input(|i| i.time) / 1.4).fract() as f32;
    let left = rect.left() - width + (rect.width() + width) * time;
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, style::LINE);
    painter.rect_filled(egui::Rect::from_min_size(egui::pos2(left, rect.top()), egui::vec2(width, rect.height())), 4.0, ACCENT);
    ui.ctx().request_repaint();
}
