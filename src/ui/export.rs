//! La fenêtre « Développer » : choisir le format des JPEG avant de les écrire.

use super::keys::{self, NONE};
use super::style::{self, primary, MUTED};
use crate::app::App;
use crate::output::{Chroma, Output, MIN_QUALITY};
use egui::{Key, RichText};

const SIZES: &[(u32, &str)] = &[
    (4000, "4000 px"),
    (3000, "3000 px"),
    (2560, "2560 px (écran)"),
    (2048, "2048 px"),
    (1600, "1600 px"),
    (1080, "1080 px (réseaux sociaux)"),
];

const WEIGHTS: &[f32] = &[10.0, 5.0, 3.0, 2.0, 1.0, 0.5];

const CHROMAS: &[(Chroma, &str)] = &[
    (Chroma::Full, "Fines (4:4:4) — fichier plus lourd"),
    (Chroma::Half, "Normales (4:2:2)"),
    (Chroma::Quarter, "Légères (4:2:0) — fichier plus petit"),
];

fn weight(mb: f32) -> String {
    format!("{mb} Mo").replace('.', ",")
}

fn label(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).color(MUTED));
}

fn settings(ui: &mut egui::Ui, o: &mut Output) {
    egui::Grid::new("sortie").num_columns(2).spacing([14.0, 9.0]).min_col_width(96.0).show(ui, |ui| {
        label(ui, "Qualité");
        ui.vertical(|ui| {
            ui.radio_value(&mut o.recompress, false, "Celle de l'appareil")
                .on_hover_text("Le fichier de l'appareil est gardé tel quel. S'il faut le recadrer, le réduire ou l'alléger, il est réécrit en qualité 95.");
            ui.horizontal(|ui| {
                ui.radio_value(&mut o.recompress, true, "Choisir");
                let slider = egui::Slider::new(&mut o.quality, MIN_QUALITY..=100).suffix(" %");
                ui.add_enabled(o.recompress, slider).on_hover_text("Plus bas : fichier plus petit, moins de détails");
            });
        });
        ui.end_row();

        label(ui, "Grand côté");
        let shown = match o.long_edge {
            None => "Taille d'origine".to_string(),
            Some(edge) => SIZES.iter().find(|s| s.0 == edge).map_or(format!("{edge} px"), |s| s.1.to_string()),
        };
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("taille").selected_text(shown).width(190.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut o.long_edge, None, "Taille d'origine");
                for &(edge, name) in SIZES {
                    ui.selectable_value(&mut o.long_edge, Some(edge), name);
                }
            });
            if let Some(edge) = o.long_edge.as_mut() {
                ui.add(egui::DragValue::new(edge).range(320..=12000).suffix(" px")).on_hover_text("Taille libre : glisser ou cliquer pour saisir");
            }
        });
        ui.end_row();

        label(ui, "Poids maximal");
        let shown = o.max_mb.map_or("Aucun".to_string(), weight);
        egui::ComboBox::from_id_salt("poids").selected_text(shown).width(190.0).show_ui(ui, |ui| {
            ui.selectable_value(&mut o.max_mb, None, "Aucun");
            for &mb in WEIGHTS {
                ui.selectable_value(&mut o.max_mb, Some(mb), weight(mb));
            }
        })
        .response
        .on_hover_text("La qualité, puis la taille, sont réduites jusqu'à passer sous ce poids");
        ui.end_row();

        label(ui, "Couleurs");
        let chroma = if o.recompress { o.chroma } else { Chroma::Half };
        let shown = CHROMAS.iter().find(|c| c.0 == chroma).map_or("", |c| c.1);
        ui.add_enabled_ui(o.recompress, |ui| {
            egui::ComboBox::from_id_salt("couleurs").selected_text(shown).width(280.0).show_ui(ui, |ui| {
                for &(value, name) in CHROMAS {
                    ui.selectable_value(&mut o.chroma, value, name);
                }
            });
        });
        ui.end_row();

        label(ui, "Options");
        ui.vertical(|ui| {
            ui.checkbox(&mut o.progressive, "JPEG progressif").on_hover_text("S'affiche peu à peu sur le web. Prend effet quand le fichier est réécrit.");
            if o.progressive && !o.recompress {
                label(ui, "Sans effet si le fichier de l'appareil est gardé tel quel");
            }
            ui.checkbox(&mut o.metadata, "Garder les informations de prise de vue (Exif)")
                .on_hover_text("Date, réglages, appareil, position GPS s'il y en a. Sans elles, un fichier en Adobe RGB peut paraître moins saturé.");
        });
        ui.end_row();

        label(ui, "Nom");
        ui.horizontal(|ui| {
            label(ui, "DSCF0001");
            ui.add(egui::TextEdit::singleline(&mut o.suffix).hint_text("suffixe, ex. -web").desired_width(130.0));
            label(ui, ".jpg");
        });
        ui.end_row();
    });
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    if !app.export_dialog {
        return;
    }
    let n = app.targets().len();
    let before = app.output.clone();
    let mut go = false;
    let mut cancel = false;
    let modal = egui::Modal::new(egui::Id::unique("export")).show(ctx, |ui| {
        ui.set_width(440.0);
        ui.heading(if n > 1 { format!("Développer {n} photos") } else { "Développer la photo".into() });
        ui.add_space(6.0);
        let typing = ui.ctx().egui_wants_keyboard_input();
        let pressed = if typing { None } else { keys::digit(ui.ctx(), NONE) };
        ui.horizontal(|ui| {
            for (i, (name, preset)) in app.output.presets().into_iter().enumerate() {
                let active = app.output == preset;
                if ui.selectable_label(active, name).on_hover_text(format!("Touche {}", i + 1)).clicked() || pressed == Some(i + 1) {
                    app.output = preset;
                }
            }
        });
        ui.separator();
        settings(ui, &mut app.output);
        ui.add_space(8.0);
        ui.label(style::caption("Les fichiers existants ne sont jamais remplacés."));
        ui.horizontal(|ui| {
            if ui.add(primary("Choisir le dossier… (⏎)")).clicked() || (!typing && keys::take(ui.ctx(), NONE, Key::Enter)) {
                go = true;
            }
            if ui.button("Annuler (Échap)").clicked() {
                cancel = true;
            }
        });
    });
    if app.output != before {
        app.save_output();
    }
    if go {
        app.run_export();
    } else if cancel || modal.should_close() {
        app.export_dialog = false;
    }
}
