//! La vue « Appareil photo » : la grille des photos de la carte et l'aperçu.

use crate::lang::tr;

use super::style::{self, icon, primary, ACCENT, BAD, CARD, MUTED, TEXT};
use crate::app::App;
use egui::{Align, Align2, Color32, FontId, Layout, Rect, RichText, Sense, Stroke, StrokeKind};

const CELL: egui::Vec2 = egui::vec2(170.0, 150.0);
const GAP: f32 = 8.0;

fn fit(area: Rect, size: egui::Vec2) -> Rect {
    let k = (area.width() / size.x).min(area.height() / size.y);
    Rect::from_center_size(area.center(), size * k)
}

fn image(painter: &egui::Painter, area: Rect, texture: &egui::TextureHandle) {
    let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    painter.image(texture.id(), fit(area, texture.resolution_vec2()), uv, Color32::WHITE);
}

fn notice(ui: &mut egui::Ui, title: &str, detail: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.35);
        ui.label(RichText::new(title).size(19.0).strong());
        ui.add_space(6.0);
        ui.label(RichText::new(detail).color(MUTED));
    });
}

/// Demande le dossier puis copie la sélection.
pub fn copy(app: &mut App) {
    if app.shelf.selection.is_empty() || app.shelf.importing.is_some() {
        return;
    }
    let folder = crate::shelf::default_folder();
    let _ = std::fs::create_dir_all(&folder);
    if let Some(folder) = rfd::FileDialog::new().set_title(tr("Where to copy the photos", "Dossier où copier les photos")).set_directory(folder).pick_folder() {
        app.shelf.import(folder);
    }
}

/// Panneau de droite : la photo cliquée et le bouton de copie.
pub fn side(app: &mut App, ui: &mut egui::Ui) {
    let n = app.shelf.selection.len();
    let text = match n {
        0 | 1 => tf!("{}  Copy to computer", "{}  Copier sur l'ordinateur", icon::DOWNLOAD_SIMPLE),
        _ => tf!("{}  Copy {n} photos to computer", "{}  Copier {n} photos sur l'ordinateur", icon::DOWNLOAD_SIMPLE),
    };
    let button = primary(text).min_size(egui::vec2(ui.available_width(), 36.0));
    let ready = n > 0 && app.shelf.importing.is_none();
    if ui.add_enabled(ready, button).on_hover_text(tr("⌘I or ⏎", "⌘I ou ⏎")).on_disabled_hover_text(tr("Click one or more photos", "Cliquez sur une ou plusieurs photos")).clicked() {
        copy(app);
    }
    ui.label(RichText::new(tr("They then open, ready to develop. Nothing is changed on the card.", "Elles s'ouvrent ensuite pour être développées. Rien n'est modifié sur la carte.")).color(MUTED).size(11.0));
    ui.add_space(12.0);
    if let Some(problem) = &app.shelf.problem {
        ui.label(RichText::new(problem).color(BAD));
        ui.add_space(12.0);
    }

    let Some(current) = app.shelf.current else { return };
    let Some(file) = app.shelf.files.iter().find(|f| f.id == current) else { return };
    ui.label(style::strong(&file.name));
    match &app.shelf.preview {
        Some((id, Ok((texture, info)))) if *id == current => {
            let size = texture.resolution_vec2();
            let width = ui.available_width();
            let height = (width * size.y / size.x).min(380.0);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
            image(ui.painter(), rect, texture);
            for line in [&info.date, &info.camera, &info.lens, &info.exposure] {
                if !line.is_empty() {
                    ui.label(RichText::new(line).color(MUTED));
                }
            }
        }
        Some((id, Err(e))) if *id == current => {
            ui.label(RichText::new(tf!("No preview: {e}", "Aperçu impossible : {e}")).color(MUTED));
        }
        _ => {
            ui.spinner();
        }
    }
}

pub fn grid(app: &mut App, ui: &mut egui::Ui) {
    if app.shelf.files.is_empty() {
        if app.camera.card && app.shelf.listing < 100 {
            notice(ui, tr("Reading the card…", "Lecture de la carte…"), &format!("{} %", app.shelf.listing));
        } else if app.camera.card {
            notice(ui, tr("No photo on the card", "Aucune photo sur la carte"), tr("The card holds no RAF or JPEG file.", "La carte ne contient ni RAF ni JPEG."));
        } else {
            notice(
                ui,
                tr("The camera card is not visible", "La carte de l'appareil n'est pas visible"),
                tr("On the camera, choose the “USB CARD READER” connection mode,\nthen unplug and plug the cable again.", "Sur l'appareil, choisissez le mode de connexion « USB CARD READER »,\npuis débranchez et rebranchez le câble."),
            );
        }
        return;
    }

    let shown = app.shelf.shown();
    ui.horizontal(|ui| {
        let n = shown.len();
        let s = app.shelf.selection.len();
        let plural = |n: usize| if n > 1 { "s" } else { "" };
        ui.label(RichText::new(tf!("{n} photo{} on the card · {s} selected{:.0}", "{n} photo{} sur la carte · {s} sélectionnée{}", plural(n), plural(s))).strong());
        let mut raw_only = app.shelf.raw_only;
        if ui.checkbox(&mut raw_only, tr("RAW only", "RAW uniquement")).on_hover_text("R").changed() {
            app.shelf.set_raw_only(raw_only);
        }
        if app.shelf.listing < 100 {
            ui.label(RichText::new(tf!("reading {}%", "lecture {} %", app.shelf.listing)).color(MUTED));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if style::tool(ui, icon::X, tr("Deselect all (⌘D)", "Tout désélectionner (⌘D)"), false, !app.shelf.selection.is_empty()).clicked() {
                app.shelf.selection.clear();
            }
            if style::tool(ui, icon::CHECKS, tr("Select all (⌘A)", "Tout sélectionner (⌘A)"), false, true).clicked() {
                app.shelf.selection = shown.iter().map(|f| f.id).collect();
            }
                    });
    });
    ui.add_space(4.0);

    let files = shown;
    ui.spacing_mut().item_spacing.x = GAP;
    let columns = (((ui.available_width() + GAP) / (CELL.x + GAP)).floor() as usize).max(1);
    // La place restante est partagée entre les colonnes (sans la barre de défilement).
    let bar = ui.spacing().scroll.allocated_width();
    let cell = egui::vec2((ui.available_width() - bar - GAP * (columns - 1) as f32) / columns as f32, CELL.y);
    let rows = files.len().div_ceil(columns);
    let mut clicked = None;
    app.shelf.columns = columns;
    let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
    // Au clavier, la photo courante reste visible.
    if std::mem::take(&mut app.shelf.follow) {
        if let Some(i) = files.iter().position(|f| Some(f.id) == app.shelf.current) {
            let row = (i / columns) as f32 * (CELL.y + ui.spacing().item_spacing.y);
            area = area.vertical_scroll_offset((row - (ui.available_height() - CELL.y) / 2.0).max(0.0));
        }
    }
    area.show_rows(ui, CELL.y, rows, |ui, range| {
        for row in range {
            ui.horizontal(|ui| {
                for (i, file) in files.iter().enumerate().skip(row * columns).take(columns) {
                    let (rect, response) = ui.allocate_exact_size(cell, Sense::click());
                    if response.clicked() {
                        clicked = Some((i, ui.input(|s| s.modifiers)));
                    }
                    app.shelf.thumbnail(file);
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(rect, 8.0, CARD);
                    let area = Rect::from_min_max(rect.min + egui::vec2(6.0, 6.0), egui::pos2(rect.right() - 6.0, rect.bottom() - 22.0));
                    if let Some(Some(texture)) = app.shelf.thumbs.get(&file.id) {
                        image(&painter, area, texture);
                    }
                    painter.text(
                        egui::pos2(rect.left() + 8.0, rect.bottom() - 11.0),
                        Align2::LEFT_CENTER,
                        &file.name,
                        FontId::proportional(11.0),
                        if app.shelf.selection.contains(&file.id) { TEXT } else { MUTED },
                    );
                    if app.shelf.selection.contains(&file.id) {
                        let width = if app.shelf.current == Some(file.id) { 2.5 } else { 1.5 };
                        painter.rect_stroke(rect, 8.0, Stroke::new(width, ACCENT), StrokeKind::Inside);
                    }
                }
            });
        }
    });

    if let Some((i, modifiers)) = clicked {
        let file = &files[i];
        let shelf = &mut app.shelf;
        if modifiers.shift {
            let from = files.iter().position(|f| Some(f.id) == shelf.current).unwrap_or(i);
            shelf.selection.extend(files[from.min(i)..=from.max(i)].iter().map(|f| f.id));
        } else if modifiers.command {
            if shelf.selection.remove(&file.id) {
                return;
            }
            shelf.selection.insert(file.id);
        } else {
            shelf.selection = [file.id].into();
        }
        shelf.show(file);
    }
}
