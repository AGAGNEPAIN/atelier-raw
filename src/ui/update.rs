//! La fenêtre de mise à jour.

use super::keys;
use super::style::{primary, BAD, MUTED};
use crate::app::App;
use crate::lang::tr;
use crate::update::{self, State};
use egui::{Key, RichText};

pub fn show(app: &mut App, ctx: &egui::Context) {
    let state = app.updater.state();
    if matches!(state, State::Installed) {
        // La nouvelle version s'ouvre dès que celle-ci est fermée.
        update::reopen_after_exit();
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        app.updater = Default::default();
        return;
    }
    if !app.updater.open {
        return;
    }
    let installing = matches!(state, State::Installing);
    // Redémarrer au milieu d'un développement, d'une copie ou d'une écriture le couperait.
    let busy = app.progress.is_some() || app.shelf.importing.is_some() || app.writing_slot;
    let mut close = false;
    let modal = egui::Modal::new(egui::Id::unique("update")).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.heading(tr("Update", "Mise à jour"));
        ui.add_space(4.0);
        let enter = |ui: &mut egui::Ui| keys::take(ui.ctx(), keys::NONE, Key::Enter);
        let dismiss = |ui: &mut egui::Ui, text: &str| ui.button(text).clicked();
        let later = tr("Close (Esc)", "Fermer (Échap)");
        match &state {
            State::Idle | State::Installed => {}
            State::Checking => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr("Looking for a new version…", "Recherche d'une nouvelle version…"));
                });
                close = dismiss(ui, later);
            }
            State::UpToDate => {
                ui.label(tf!("You have the latest version ({}).", "Vous avez la dernière version ({}).", update::CURRENT));
                close = dismiss(ui, later);
            }
            State::Available(release) => {
                ui.label(tf!("Version {} is available. You have {}.", "La version {} est disponible. Vous avez la {}.", release.version, update::CURRENT));
                let installable = update::bundle().is_some();
                let note = if !installable {
                    tr("Move the app to your Applications folder to update it from here.", "Placez l'application dans le dossier Applications pour la mettre à jour d'ici.")
                } else if busy {
                    tr("Wait for the current task to finish.", "Attendez la fin du travail en cours.")
                } else {
                    tr("The app restarts when it is done. Your recipes and edits are kept.", "L'application redémarre ensuite. Vos recettes et retouches sont conservées.")
                };
                ui.label(RichText::new(note).color(MUTED).size(11.0));
                ui.horizontal(|ui| {
                    if installable {
                        let button = primary(tr("Update and restart (⏎)", "Mettre à jour et redémarrer (⏎)"));
                        if ui.add_enabled(!busy, button).clicked() || (!busy && enter(ui)) {
                            app.updater.install(ui.ctx(), release.clone());
                        }
                    } else if ui.add(primary(tr("Open the download page (⏎)", "Ouvrir la page de téléchargement (⏎)"))).clicked() || enter(ui) {
                        update::open_page();
                        close = true;
                    }
                    close |= dismiss(ui, tr("Later (Esc)", "Plus tard (Échap)"));
                });
            }
            State::Installing => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr("Downloading and installing…", "Téléchargement et installation…"));
                });
                ui.label(RichText::new(tr("The app will restart by itself.", "L'application redémarrera toute seule.")).color(MUTED).size(11.0));
            }
            State::Failed(error) => {
                ui.label(RichText::new(error).color(BAD));
                ui.horizontal(|ui| {
                    if ui.add(primary(tr("Open the download page (⏎)", "Ouvrir la page de téléchargement (⏎)"))).clicked() || enter(ui) {
                        update::open_page();
                        close = true;
                    }
                    close |= dismiss(ui, later);
                });
            }
        }
    });
    // Une installation commencée ne se ferme pas.
    if !installing && (close || modal.should_close()) {
        app.updater.open = false;
    }
}
