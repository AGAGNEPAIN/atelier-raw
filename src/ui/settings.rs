//! Réglages de développement de la photo affichée, en sections repliables.

use super::style::{self, icon, Change, ACCENT, CARD, MUTED};
use crate::app::App;
use crate::recipe::*;

/// Liste déroulante. Tant que rien n'est choisi, elle montre (en gris) le
/// réglage de la prise de vue, `shot`.
fn choice(ui: &mut egui::Ui, label_text: &str, value: &mut Option<i32>, choices: Choices, shot: Option<i32>, unset: &str) {
    ui.horizontal(|ui| {
        let color = if value.is_some() { style::TEXT } else { MUTED };
        ui.allocate_ui_with_layout(egui::vec2(96.0, 26.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(96.0);
            ui.label(egui::RichText::new(label_text).color(color));
        });
        let taken = shot.map(|v| label(choices, v));
        let as_shot = taken.map_or_else(|| unset.to_string(), |t| format!("{unset} · {t}"));
        let selected = egui::RichText::new(value.map_or_else(|| taken.unwrap_or(unset), |v| label(choices, v))).color(color);
        let width = ui.available_width();
        egui::ComboBox::from_id_salt(label_text).selected_text(selected).width(width).height(420.0).truncate().show_ui(ui, |ui| {
            ui.selectable_value(value, None, as_shot);
            for &(code, name) in choices {
                ui.selectable_value(value, Some(code), name);
            }
        });
    });
}

/// `scale` : nombre d'unités de l'appareil pour 1 affiché.
fn slider(ui: &mut egui::Ui, label_text: &str, value: &mut Option<i32>, shot: Option<i32>, range: (f32, f32), step: f32, scale: f32) {
    let decimals = if step < 1.0 { 1 } else { 0 };
    let shown = value.map(|v| v as f32 / scale);
    let format = move |v: f32| if v > 0.0 { format!("+{v:.decimals$}") } else { format!("{v:.decimals$}") };
    match style::slider(ui, label_text, shown, shot.map(|v| v as f32 / scale), range, step, format) {
        Change::Set(v) => *value = Some((v * scale).round() as i32),
        Change::Reset => *value = None,
        Change::Same => {}
    }
}

/// Simulation, grain et effets.
pub(super) fn rendering(ui: &mut egui::Ui, r: &mut Recipe, shot: &Recipe, unset: &str) {
    choice(ui, "Simulation", &mut r.film, FILMS, shot.film, unset);
    choice(ui, "Grain", &mut r.grain, GRAINS, shot.grain, unset);
    choice(ui, "Couleur chrome", &mut r.chrome, STRENGTHS, shot.chrome, unset);
    choice(ui, "Chrome bleu", &mut r.chrome_blue, STRENGTHS, shot.chrome_blue, unset);
    choice(ui, "Peau lisse", &mut r.smooth_skin, STRENGTHS, shot.smooth_skin, unset);
}

/// Tonalités et plage dynamique.
pub(super) fn tones(ui: &mut egui::Ui, r: &mut Recipe, shot: &Recipe, unset: &str) {
    slider(ui, "Hautes lumières", &mut r.highlight, shot.highlight, (-2.0, 4.0), 0.5, 10.0);
    slider(ui, "Ombres", &mut r.shadow, shot.shadow, (-2.0, 4.0), 0.5, 10.0);
    choice(ui, "Plage dyn.", &mut r.dr, DYNAMIC_RANGES, shot.dr, unset);
}

/// Balance des blancs et couleur.
pub(super) fn colors(ui: &mut egui::Ui, r: &mut Recipe, shot: &Recipe, unset: &str) {
    choice(ui, "Balance", &mut r.wb, WHITE_BALANCES, shot.wb, unset);
    if r.wb == Some(WB_KELVIN_CODE) {
        let k = *r.wb_kelvin.get_or_insert(shot.wb_kelvin.unwrap_or(5600));
        let format = |v: f32| format!("{v:.0} K");
        if let Change::Set(v) = style::slider(ui, "Température", Some(k as f32), None, (2500.0, 10000.0), 100.0, format) {
            r.wb_kelvin = Some(v as _);
        }
    }
    slider(ui, "Décalage rouge", &mut r.wb_r, shot.wb_r, (-9.0, 9.0), 1.0, 1.0);
    slider(ui, "Décalage bleu", &mut r.wb_b, shot.wb_b, (-9.0, 9.0), 1.0, 1.0);
    if r.film.or(shot.film).is_some_and(is_monochrome) {
        slider(ui, "Chaud / froid", &mut r.mono_wc, shot.mono_wc, (-18.0, 18.0), 1.0, 10.0);
        slider(ui, "Magenta / vert", &mut r.mono_mg, shot.mono_mg, (-18.0, 18.0), 1.0, 10.0);
    } else {
        slider(ui, "Couleur", &mut r.color, shot.color, (-4.0, 4.0), 1.0, 10.0);
    }
    choice(ui, "Espace", &mut r.color_space, COLOR_SPACES, shot.color_space, unset);
}

/// Netteté, clarté et bruit.
pub(super) fn details(ui: &mut egui::Ui, r: &mut Recipe, shot: &Recipe, unset: &str) {
    slider(ui, "Netteté", &mut r.sharpness, shot.sharpness, (-4.0, 4.0), 1.0, 10.0);
    slider(ui, "Clarté", &mut r.clarity, shot.clarity, (-5.0, 5.0), 1.0, 10.0);
    choice(ui, "Réduc. bruit", &mut r.nr, NOISE_REDUCTION, shot.nr, unset);
}

pub(super) const AS_SHOT: &str = "Prise de vue";

pub fn panel(app: &mut App, ui: &mut egui::Ui) {
    let Some(path) = app.current_path() else {
        ui.label(style::caption("RÉGLAGES"));
        ui.label(egui::RichText::new("Ouvrez un dossier contenant vos fichiers RAF.").color(MUTED));
        return;
    };
    let before = app.settings(&path);
    let mut r = before.clone();
    let raw = crate::raf::is_raf(&path);
    let shot = app.infos.get(&path).map(|i| i.shot.clone()).unwrap_or_default();
    let taken_with = app.shot_recipe(&shot);

    // Hors du défilement : toujours visible.
    super::histogram::show(app, ui);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        // En tête : la photo et ses conditions de prise de vue.
        let known = |i: &&crate::raf::Info| [&i.exposure, &i.lens, &i.camera, &i.date].iter().any(|s| !s.is_empty());
        if let Some(info) = app.infos.get(&path).filter(known) {
            style::frame(CARD, 10, 8).corner_radius(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if !info.exposure.is_empty() {
                    ui.label(style::strong(&info.exposure));
                }
                for line in [&info.lens, &info.camera, &info.date] {
                    if !line.is_empty() {
                        ui.label(egui::RichText::new(line).color(MUTED).size(11.0));
                    }
                }
                if shot.film.is_some() {
                    ui.separator();
                    ui.label(style::caption("RECETTE À LA PRISE DE VUE"));
                    match &taken_with {
                        Some(m) if m.differences.is_empty() => {
                            ui.label(style::strong(format!("{}  ({})", m.name, m.source)).color(ACCENT));
                        }
                        Some(m) => {
                            ui.label(style::strong(format!("Proche de {}  ({})", m.name, m.source)));
                            let text = format!("Diffère : {}", m.differences.join(", "));
                            ui.label(egui::RichText::new(text).color(MUTED).size(11.0));
                        }
                        None => {
                            ui.label("Réglages personnalisés");
                            let text = "Aucune de vos recettes connues ne correspond.";
                            ui.label(egui::RichText::new(text).color(MUTED).size(11.0));
                        }
                    }
                }
            });
            ui.add_space(6.0);
        }
        if !raw {
            ui.label(egui::RichText::new("Image JPEG : seuls la rotation et le recadrage s'appliquent.").color(MUTED));
        }
        ui.add_enabled_ui(raw, |ui| {
            let changed = [r.film, r.grain, r.chrome, r.chrome_blue, r.smooth_skin].iter().any(Option::is_some);
            let toggled = app.toggle_section.take();
            style::section(ui, "RENDU", true, changed, toggled == Some(0), |ui| {
                rendering(ui, &mut r, &shot, AS_SHOT);
            });

            let changed = [r.exposure, r.highlight, r.shadow].iter().any(Option::is_some) || r.dr.is_some();
            style::section(ui, "LUMIÈRE", true, changed, toggled == Some(1), |ui| {
                // L'appareil attend des millièmes d'IL, par tiers.
                let thirds = r.exposure.map(|v| (v as f32 * 0.003).round());
                let format = |t: f32| format!("{:+.1}", t / 3.0);
                match style::slider(ui, "Exposition", thirds, shot.exposure.map(|_| 0.0), (-6.0, 9.0), 1.0, format) {
                    Change::Set(t) => r.exposure = Some(t as i32).filter(|&t| t != 0).map(|t| (t as f32 * 1000.0 / 3.0).round() as i32),
                    Change::Reset => r.exposure = None,
                    Change::Same => {}
                }
                tones(ui, &mut r, &shot, AS_SHOT);
            });

            let changed = [r.color, r.mono_wc, r.mono_mg, r.wb, r.wb_r, r.wb_b, r.color_space].iter().any(Option::is_some);
            style::section(ui, "COULEUR", false, changed, toggled == Some(2), |ui| {
                colors(ui, &mut r, &shot, AS_SHOT);
            });

            let changed = [r.sharpness, r.clarity, r.nr].iter().any(Option::is_some);
            style::section(ui, "DÉTAIL", false, changed, toggled == Some(3), |ui| {
                details(ui, &mut r, &shot, AS_SHOT);
            });

            style::section(ui, "ENREGISTRER LA RECETTE", true, false, false, |ui| {
                ui.horizontal(|ui| {
                    let width = ui.available_width() - 38.0;
                    let field = ui.add(egui::TextEdit::singleline(&mut app.new_name).hint_text("Nom de la recette").desired_width(width).margin(egui::vec2(8.0, 5.0)));
                    if std::mem::take(&mut app.name_recipe) {
                        field.request_focus();
                        field.scroll_to_me(None);
                    }
                    let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let ok = !app.new_name.trim().is_empty() && !r.is_empty();
                    if style::tool(ui, icon::FLOPPY_DISK, "Enregistrer dans « Mes recettes » (⌘S, ou ⏎)", false, ok).clicked() || (ok && entered) {
                        app.photos.entry(path.clone()).or_default().settings = r.clone();
                        app.save_recipe();
                    }
                });
            });
        });

        if app.selection.len() > 1 {
            ui.add_space(4.0);
            let text = format!("{}  Copier ces réglages sur les {} photos", icon::COPY, app.selection.len());
            if ui.button(egui::RichText::new(text).color(ACCENT)).on_hover_text("⌘⇧S").clicked() {
                app.photos.entry(path.clone()).or_default().settings = r.clone();
                app.copy_to_selection();
            }
        }
    });

    if r != before {
        app.photos.entry(path).or_default().settings = r;
    }
}
