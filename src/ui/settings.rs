//! Réglages de développement de la photo affichée, en sections repliables.

use crate::lang::tr;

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
            for &(code, en, fr) in choices {
                ui.selectable_value(value, Some(code), tr(en, fr));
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
    choice(ui, tr("Simulation", "Simulation"), &mut r.film, FILMS, shot.film, unset);
    choice(ui, tr("Grain", "Grain"), &mut r.grain, GRAINS, shot.grain, unset);
    choice(ui, tr("Color chrome", "Couleur chrome"), &mut r.chrome, STRENGTHS, shot.chrome, unset);
    choice(ui, tr("Chrome blue", "Chrome bleu"), &mut r.chrome_blue, STRENGTHS, shot.chrome_blue, unset);
    choice(ui, tr("Smooth skin", "Peau lisse"), &mut r.smooth_skin, STRENGTHS, shot.smooth_skin, unset);
}

/// Tonalités et plage dynamique.
pub(super) fn tones(ui: &mut egui::Ui, r: &mut Recipe, shot: &Recipe, unset: &str) {
    slider(ui, tr("Highlights", "Hautes lumières"), &mut r.highlight, shot.highlight, (-2.0, 4.0), 0.5, 10.0);
    slider(ui, tr("Shadows", "Ombres"), &mut r.shadow, shot.shadow, (-2.0, 4.0), 0.5, 10.0);
    // Pas au-delà de la prise de vue : une recette plus haute est ramenée.
    let most = shot.dr.unwrap_or(400);
    let allowed = &DYNAMIC_RANGES[..DYNAMIC_RANGES.iter().take_while(|c| c.0 <= most).count()];
    let mut dr = r.dr.map(|v| v.min(most));
    let before = dr;
    choice(ui, tr("Dyn. range", "Plage dyn."), &mut dr, allowed, shot.dr, unset);
    if dr != before {
        r.dr = dr;
    }
    if r.dr.is_some_and(|v| v > most) {
        let note = tf!("Shot in DR{most}: developed in DR{most}", "Prise en DR{most} : développée en DR{most}");
        ui.label(egui::RichText::new(note).color(MUTED).size(11.0));
    }
}

/// Balance des blancs et couleur.
pub(super) fn colors(ui: &mut egui::Ui, r: &mut Recipe, shot: &Recipe, unset: &str) {
    choice(ui, tr("White bal.", "Balance"), &mut r.wb, WHITE_BALANCES, shot.wb, unset);
    if r.wb == Some(WB_KELVIN_CODE) {
        let k = *r.wb_kelvin.get_or_insert(shot.wb_kelvin.unwrap_or(5600));
        let format = |v: f32| format!("{v:.0} K");
        if let Change::Set(v) = style::slider(ui, tr("Temperature", "Température"), Some(k as f32), None, (2500.0, 10000.0), 100.0, format) {
            r.wb_kelvin = Some(v as _);
        }
    }
    slider(ui, tr("Red shift", "Décalage rouge"), &mut r.wb_r, shot.wb_r, (-9.0, 9.0), 1.0, 1.0);
    slider(ui, tr("Blue shift", "Décalage bleu"), &mut r.wb_b, shot.wb_b, (-9.0, 9.0), 1.0, 1.0);
    if r.film.or(shot.film).is_some_and(is_monochrome) {
        slider(ui, tr("Warm / cool", "Chaud / froid"), &mut r.mono_wc, shot.mono_wc, (-18.0, 18.0), 1.0, 10.0);
        slider(ui, tr("Magenta / green", "Magenta / vert"), &mut r.mono_mg, shot.mono_mg, (-18.0, 18.0), 1.0, 10.0);
    } else {
        slider(ui, tr("Color", "Couleur"), &mut r.color, shot.color, (-4.0, 4.0), 1.0, 10.0);
    }
    choice(ui, tr("Color space", "Espace"), &mut r.color_space, COLOR_SPACES, shot.color_space, unset);
}

/// Netteté, clarté et bruit.
pub(super) fn details(ui: &mut egui::Ui, r: &mut Recipe, shot: &Recipe, unset: &str) {
    slider(ui, tr("Sharpness", "Netteté"), &mut r.sharpness, shot.sharpness, (-4.0, 4.0), 1.0, 10.0);
    slider(ui, tr("Clarity", "Clarté"), &mut r.clarity, shot.clarity, (-5.0, 5.0), 1.0, 10.0);
    choice(ui, tr("Noise red.", "Réduc. bruit"), &mut r.nr, NOISE_REDUCTION, shot.nr, unset);
}

pub(super) fn as_shot() -> &'static str {
    tr("As shot", "Prise de vue")
}

fn waiting(ui: &mut egui::Ui, card: bool) {
    style::frame(CARD, 10, 8).corner_radius(8).stroke(egui::Stroke::new(1.0, ACCENT)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(style::strong(tf!("{}  Waiting for the camera", "{}  En attente de l'appareil", icon::HOURGLASS)).color(ACCENT));
        let how = match card {
            true => tr("Your settings are saved. To see them, choose “USB RAW CONV./BACKUP RESTORE” on the camera and plug it again.", "Vos réglages sont gardés. Pour les voir, choisissez « USB RAW CONV./BACKUP RESTORE » sur l'appareil et rebranchez-le."),
            false => tr("Your settings are saved. The real rendering will show once the camera is connected in RAW conversion mode.", "Vos réglages sont gardés. Le vrai rendu apparaîtra quand l'appareil sera branché en mode conversion RAW."),
        };
        ui.label(egui::RichText::new(how).color(MUTED).size(11.0));
    });
    ui.add_space(6.0);
}

pub fn panel(app: &mut App, ui: &mut egui::Ui) {
    let Some(path) = app.current_path() else {
        ui.label(style::caption(tr("SETTINGS", "RÉGLAGES")));
        ui.label(egui::RichText::new(tr("Open a folder with your RAF files.", "Ouvrez un dossier contenant vos fichiers RAF.")).color(MUTED));
        return;
    };
    let before = app.settings(&path);
    let mut r = before.clone();
    let raw = crate::raf::is_raf(&path);
    let shot = app.infos.get(&path).map(|i| i.shot.clone()).unwrap_or_default();
    let taken_with = app.shot_recipe(&shot);

    // Hors du défilement : toujours visible.
    let layered = app.layers.tab;
    style::clear(ui, |ui| {
        super::histogram::show(app, ui, !layered);
        super::layers::tabs(app, ui, &path);
        // Là où l'on règle : dire que l'effet viendra avec l'appareil.
        if !layered && app.waits(&path) {
            waiting(ui, app.camera.card);
        }
    });
    if layered {
        egui::ScrollArea::vertical().id_salt("layers").auto_shrink([false, false]).show(ui, |ui| style::clear(ui, |ui| super::layers::panel(app, ui, &path)));
        return;
    }
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        style::clear(ui, |ui| {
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
                        ui.label(style::caption(tr("RECIPE WHEN SHOT", "RECETTE À LA PRISE DE VUE")));
                        match &taken_with {
                            Some(m) if m.differences.is_empty() => {
                                ui.label(style::strong(format!("{}  ({})", m.name, m.source)).color(ACCENT));
                            }
                            Some(m) => {
                                ui.label(style::strong(tf!("Close to {}  ({})", "Proche de {}  ({})", m.name, m.source)));
                                let text = tf!("Differs: {}", "Diffère : {}", m.differences.join(", "));
                                ui.label(egui::RichText::new(text).color(MUTED).size(11.0));
                            }
                            None => {
                                ui.label(tr("Custom settings", "Réglages personnalisés"));
                                let text = tr("None of your known recipes matches.", "Aucune de vos recettes connues ne correspond.");
                                ui.label(egui::RichText::new(text).color(MUTED).size(11.0));
                            }
                        }
                    }
                });
                ui.add_space(6.0);
            }
            if !raw {
                ui.label(egui::RichText::new(tr("JPEG picture: only rotation, crop and layers apply.", "Image JPEG : seuls la rotation, le recadrage et les calques s'appliquent.")).color(MUTED));
            }
            ui.add_enabled_ui(raw, |ui| {
                let changed = [r.film, r.grain, r.chrome, r.chrome_blue, r.smooth_skin].iter().any(Option::is_some);
                let toggled = app.toggle_section.take();
                style::section(ui, tr("LOOK", "RENDU"), true, changed, toggled == Some(0), |ui| {
                    rendering(ui, &mut r, &shot, as_shot());
                });

                let changed = [r.exposure, r.highlight, r.shadow].iter().any(Option::is_some) || r.dr.is_some();
                style::section(ui, tr("LIGHT", "LUMIÈRE"), true, changed, toggled == Some(1), |ui| {
                    // L'appareil attend des millièmes d'IL, par tiers.
                    let thirds = r.exposure.map(|v| (v as f32 * 0.003).round());
                    let format = |t: f32| format!("{:+.1}", t / 3.0);
                    match style::slider(ui, tr("Exposure", "Exposition"), thirds, shot.exposure.map(|_| 0.0), (-6.0, 9.0), 1.0, format) {
                        Change::Set(t) => r.exposure = Some(t as i32).filter(|&t| t != 0).map(|t| (t as f32 * 1000.0 / 3.0).round() as i32),
                        Change::Reset => r.exposure = None,
                        Change::Same => {}
                    }
                    tones(ui, &mut r, &shot, as_shot());
                });

                let changed = [r.color, r.mono_wc, r.mono_mg, r.wb, r.wb_r, r.wb_b, r.color_space].iter().any(Option::is_some);
                style::section(ui, tr("COLOR", "COULEUR"), false, changed, toggled == Some(2), |ui| {
                    colors(ui, &mut r, &shot, as_shot());
                });

                let changed = [r.sharpness, r.clarity, r.nr].iter().any(Option::is_some);
                style::section(ui, tr("DETAIL", "DÉTAIL"), false, changed, toggled == Some(3), |ui| {
                    details(ui, &mut r, &shot, as_shot());
                });

                style::section(ui, tr("SAVE THE RECIPE", "ENREGISTRER LA RECETTE"), true, false, false, |ui| {
                    ui.horizontal(|ui| {
                        let width = ui.available_width() - 38.0;
                        let field = ui.add(egui::TextEdit::singleline(&mut app.new_name).hint_text(tr("Recipe name", "Nom de la recette")).desired_width(width).margin(egui::vec2(8.0, 5.0)));
                        if std::mem::take(&mut app.name_recipe) {
                            field.request_focus();
                            field.scroll_to_me(None);
                        }
                        let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let ok = !app.new_name.trim().is_empty() && !r.is_empty();
                        if style::tool(ui, icon::FLOPPY_DISK, tr("Save to “My recipes” (⌘S or ⏎)", "Enregistrer dans « Mes recettes » (⌘S, ou ⏎)"), false, ok).clicked() || (ok && entered) {
                            app.photos.entry(path.clone()).or_default().settings = r.clone();
                            app.save_recipe();
                        }
                    });
                });
            });

            if app.selection.len() > 1 {
                ui.add_space(4.0);
                let text = tf!("{}  Copy these settings to the {} photos", "{}  Copier ces réglages sur les {} photos", icon::COPY, app.selection.len());
                if ui.button(egui::RichText::new(text).color(ACCENT)).on_hover_text("⌘⇧S").clicked() {
                    app.photos.entry(path.clone()).or_default().settings = r.clone();
                    app.copy_to_selection();
                }
            }
        });
    });

    if r != before {
        app.photos.entry(path).or_default().settings = r;
    }
}
