//! Barre du haut, recettes et pellicule.

use super::style::{self, icon, primary, ACCENT, BAD, BG, CARD, GOOD, HOVER, LINE, MUTED, TEXT};
use crate::app::{App, Origin};
use crate::raf;
use crate::recipe::Recipe;
use egui::{Align, Align2, Color32, FontId, Layout, Rect, RichText, Sense, Stroke, StrokeKind};

/// Le trait qui réunit un RAW et ses JPEG.
const LINK: Color32 = Color32::from_gray(190);

pub fn top_bar(app: &mut App, ui: &mut egui::Ui) {
    ui.horizontal_centered(|ui| {
        ui.label(style::strong("Atelier RAW").size(14.5));
        ui.add_space(12.0);
        // Les deux vues, en un seul sélecteur.
        style::frame(BG, 3, 3).corner_radius(8).show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let tab = |ui: &mut egui::Ui, text: String, keys: &str, active: bool| {
                let color = if active { TEXT } else { MUTED };
                let fill = if active { HOVER } else { Color32::TRANSPARENT };
                ui.add(egui::Button::new(RichText::new(text).color(color)).fill(fill).min_size(egui::vec2(0.0, 24.0))).on_hover_text(keys).clicked()
            };
            if tab(ui, format!("{}  Ordinateur", icon::DESKTOP), "⌘1", !app.camera_view) {
                app.set_view(false);
            }
            if tab(ui, format!("{}  Appareil photo", icon::CAMERA), "⌘2", app.camera_view) {
                app.set_view(true);
            }
        });
        if style::tool(ui, icon::FOLDER_OPEN, "Ouvrir un dossier… (⌘O)", false, true).clicked() {
            app.choose_folder();
        }
        ui.add_space(8.0);
        let open = app.camera.ready || app.camera.card;
        let (color, text) = match (&app.camera.name, open, &app.camera.error) {
            (_, _, Some(e)) => (BAD, format!("Appareil : {e}")),
            (Some(n), true, _) if app.camera.card => (GOOD, format!("{n} · lecteur de carte")),
            (Some(n), true, _) => (GOOD, format!("{n} · prêt à développer")),
            (Some(n), false, _) => (ACCENT, format!("{n} · ouverture…")),
            _ => (MUTED, "Aucun appareil".to_string()),
        };
        let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), Sense::hover());
        ui.painter().circle_filled(dot.center(), 3.5, color);
        ui.label(RichText::new(text).color(MUTED).size(12.0)).on_hover_text(
            "Branchez l'appareil en USB. Mode de connexion à choisir sur l'appareil :\n• voir les photos de la carte : « USB CARD READER »\n• développer : « USB RAW CONV./BACKUP RESTORE »",
        );

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !app.camera_view {
                let targets = app.targets();
                let n = targets.len();
                let ready = n > 0 && (app.camera.ready || !App::needs_camera(&targets));
                let text = match n {
                    0 | 1 => format!("{}  Développer…", icon::EXPORT),
                    _ => format!("{}  Développer {n} photos…", icon::EXPORT),
                };
                let why = if n == 0 { "Sélectionnez au moins une photo" } else { "Branchez l'appareil pour développer des RAW" };
                if ui.add_enabled(ready, primary(text)).on_hover_text("⌘E").on_disabled_hover_text(why).clicked() {
                    app.export();
                }
            }
            if style::tool(ui, icon::SIDEBAR, "Masquer les panneaux (F)", app.focus, true).clicked() {
                app.focus = !app.focus;
            }
            if style::tool(ui, icon::KEYBOARD, "Raccourcis clavier (H)", app.help, true).clicked() {
                app.help = true;
            }
            if let Some((text, error)) = app.message.clone() {
                let text = RichText::new(text).color(if error { BAD } else { MUTED }).size(12.0);
                if ui.add(egui::Label::new(text).truncate().sense(Sense::click())).on_hover_text("Cliquer pour effacer").clicked() {
                    app.message = None;
                }
            }
        });
    });
}

/// Le crayon d'une ligne de recette ; vrai s'il vient d'être cliqué.
fn pencil(ui: &mut egui::Ui, row: Rect, key: (&str, u16), name: &str) -> bool {
    let at = egui::pos2(row.right() - 12.0, row.bottom() - 11.0);
    let response = ui.interact(Rect::from_center_size(at, egui::vec2(22.0, 20.0)), ui.scope_id().with(("crayon", key)), Sense::click());
    let color = if response.hovered() { ACCENT } else if ui.rect_contains_pointer(row) { TEXT } else { MUTED };
    ui.painter().text(at, Align2::CENTER_CENTER, icon::PENCIL_SIMPLE, FontId::proportional(13.0), color);
    response.on_hover_text(name).clicked()
}

/// La recette avec laquelle la photo affichée a été prise (en gris : proche).
fn taken_mark(ui: &egui::Ui, rect: Rect, exact: bool) {
    let at = egui::pos2(rect.right() - 12.0, rect.top() + 13.0);
    ui.painter().text(at, Align2::CENTER_CENTER, icon::CAMERA, FontId::proportional(13.0), if exact { ACCENT } else { MUTED });
}

/// Une ligne de la liste des recettes.
fn row(ui: &mut egui::Ui, title: &str, detail: &str, badge: &str, keys: &str, active: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), Sense::click());
    let painter = ui.painter_at(rect);
    if active {
        painter.rect_filled(rect, 6.0, HOVER);
        painter.rect_filled(Rect::from_min_size(rect.min + egui::vec2(0.0, 8.0), egui::vec2(3.0, 24.0)), 2.0, ACCENT);
    } else if response.hovered() {
        painter.rect_filled(rect, 6.0, CARD);
    }
    let mut x = rect.left() + 11.0;
    if !badge.is_empty() {
        let b = Rect::from_min_size(egui::pos2(x, rect.center().y - 9.0), egui::vec2(24.0, 18.0));
        painter.rect_stroke(b, 4.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
        let color = if active { ACCENT } else { MUTED };
        painter.text(b.center(), Align2::CENTER_CENTER, badge, FontId::proportional(10.5), color);
        x += 34.0;
    }
    let y = if detail.is_empty() { rect.center().y } else { rect.top() + 13.0 };
    // Une ligne chacun, coupée par « … » si elle dépasse.
    let line = |text: &str, size: f32, color: Color32, y: f32| {
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), FontId::proportional(size), color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(rect.right() - 24.0 - x);
        let galley = painter.layout_job(job);
        painter.galley(egui::pos2(x, y - galley.size().y / 2.0), galley, color);
    };
    line(title, 13.0, TEXT, y);
    line(detail, 10.5, MUTED, rect.top() + 29.0);
    let hint = if keys.is_empty() { String::new() } else { format!("  ({keys})") };
    response.on_hover_text(if detail.is_empty() { format!("{title}{hint}") } else { format!("{title}{hint}\n{detail}") })
}

pub fn recipes(app: &mut App, ui: &mut egui::Ui) {
    let current = app.current_path().map(|p| app.settings(&p));
    let taken = app
        .current_path()
        .and_then(|p| app.infos.get(&p))
        .and_then(|i| app.shot_recipe(&i.shot))
        .map(|m| (m.name, m.differences.is_empty()));
    let active = |r: &Recipe| current.as_ref().is_some_and(|c| c.same_look(r));
    let mut apply = None;
    let mut keep = None;
    let mut delete = None;
    let mut rename = None;
    let mut moved = None;
    let mut export = None;
    let mut send = None;
    let mut restore = None;
    let mut import = false;
    let mut edit = None;

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let n = app.selection.len();
        ui.label(style::caption("RECETTES")).on_hover_text(format!("Un clic applique à la sélection ({n})"));
        ui.add_space(4.0);
        if row(ui, "Comme à la prise de vue", "Aucune recette", "", "0", active(&Recipe::default())).clicked() {
            apply = Some(Recipe::default());
        }

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.label(style::caption("DANS L'APPAREIL"));
            if app.camera.ready {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if style::tool(ui, icon::ARROWS_CLOCKWISE, "Relire les recettes de l'appareil (⌘⇧L)", false, true).clicked() {
                        app.refresh_slots();
                    }
                });
            }
        });
        if app.slots.is_empty() {
            let text = if app.camera.ready {
                "Lecture des recettes…"
            } else {
                "Branchez l'appareil pour voir vos réglages C1 à C7."
            };
            ui.label(RichText::new(text).color(MUTED));
        }
        for (slot, r) in &app.slots {
            let response = row(ui, &r.name, &r.summary(), &format!("C{slot}"), &slot.to_string(), active(r));
            if let Some((_, exact)) = taken.as_ref().filter(|(name, _)| *name == r.name) {
                taken_mark(ui, response.rect, *exact);
            }
            if pencil(ui, response.rect, ("c", *slot), &format!("Modifier C{slot} directement (⌥⌘{slot})")) {
                edit = Some(Origin::Slot(*slot));
            } else if response.clicked() {
                apply = Some(r.clone());
            }
            response.context_menu(|ui| {
                if ui.add(egui::Button::new("Modifier…").shortcut_text(format!("⌥⌘{slot}"))).clicked() {
                    edit = Some(Origin::Slot(*slot));
                    ui.close();
                }
                if ui.add(egui::Button::new("Copier dans « Mes recettes »").shortcut_text(format!("⌥{slot}"))).clicked() {
                    keep = Some(r.clone());
                    ui.close();
                }
                let saved = crate::camera::backups::latest(*slot).is_some();
                if saved && ui.add_enabled(app.camera.ready, egui::Button::new("Rétablir l'ancien réglage")).clicked() {
                    restore = Some(*slot);
                    ui.close();
                }
            });
        }

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.label(style::caption("MES RECETTES"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                if style::tool(ui, icon::PLUS, "Nouvelle recette (⌘N)", false, true).clicked() {
                    edit = Some(Origin::New);
                }
                let any = !app.library.is_empty();
                if style::tool(ui, icon::UPLOAD_SIMPLE, "Exporter toutes mes recettes (⌘⇧E)", false, any).clicked() {
                    export = Some(None);
                }
                if style::tool(ui, icon::DOWNLOAD_SIMPLE, "Importer des recettes (⌘⇧I)", false, true).clicked() {
                    import = true;
                }
            });
        });
        if app.library.is_empty() {
            ui.label(RichText::new("Créez-en une avec +, ou réglez une photo à droite puis enregistrez-la.").color(MUTED));
        }
        for (i, r) in app.library.iter().enumerate() {
            let keys = if i < 9 { format!("⇧{}", i + 1) } else { String::new() };
            let response = row(ui, &r.name, &r.summary(), "", &keys, active(r));
            if let Some((_, exact)) = taken.as_ref().filter(|(name, _)| *name == r.name) {
                taken_mark(ui, response.rect, *exact);
            }
            if pencil(ui, response.rect, ("m", i as u16), "Modifier cette recette (E si elle est appliquée)") {
                edit = Some(Origin::Library(i));
            } else if response.clicked() {
                apply = Some(r.clone());
            }
            response.context_menu(|ui| {
                let item = |ui: &mut egui::Ui, text: &str, keys: &str, enabled: bool| {
                    let clicked = ui.add_enabled(enabled, egui::Button::new(text).shortcut_text(keys)).clicked();
                    if clicked {
                        ui.close();
                    }
                    clicked
                };
                if item(ui, "Modifier…", "E", true) {
                    edit = Some(Origin::Library(i));
                }
                if item(ui, "Renommer…", "⌘⇧R", true) {
                    rename = Some(i);
                }
                if item(ui, "Monter", "⌥↑", i > 0) {
                    moved = Some((i, -1));
                }
                if item(ui, "Descendre", "⌥↓", i + 1 < app.library.len()) {
                    moved = Some((i, 1));
                }
                if item(ui, "Envoyer dans l'appareil…", "⌘⇧K", true) {
                    send = Some(Some(i));
                }
                if item(ui, "Exporter cette recette…", "", true) {
                    export = Some(Some(i));
                }
                if item(ui, "Supprimer", "⌘⇧⌫", true) {
                    delete = Some(i);
                }
            });
        }
    });

    if let Some(r) = apply {
        app.apply_recipe(&r);
    }
    if let Some(r) = keep {
        app.store_recipe(r);
    }
    if let Some(i) = delete {
        app.delete_recipe(i);
    }
    if let Some(i) = rename {
        app.start_rename(i);
    }
    if let Some((i, by)) = moved {
        app.move_recipe(i, by);
    }
    if let Some(only) = export {
        app.export_recipes(only);
    }
    if let Some(only) = send {
        app.open_send(only);
    }
    if let Some(slot) = restore {
        app.restore_slot(slot);
    }
    if import {
        app.import_recipes();
    }
    if let Some(origin) = edit {
        app.edit_recipe(origin);
    }
}

pub fn filmstrip(app: &mut App, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        let folder = app.folder.as_ref().and_then(|f| f.file_name()).map(|n| n.to_string_lossy().into_owned());
        ui.label(style::strong(folder.unwrap_or_else(|| "Aucun dossier".into())).size(12.0));
        let (n, s) = (app.files.len(), app.selection.len());
        let plural = |n: usize| if n > 1 { "s" } else { "" };
        let count = format!("{n} photo{} · {s} sélectionnée{}", plural(n), plural(s));
        ui.label(RichText::new(count).color(MUTED).size(12.0)).on_hover_text("Cmd ou Maj + clic pour en choisir plusieurs");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if style::tool(ui, icon::X, "Tout désélectionner (⌘D)", false, s > 0).clicked() {
                app.selection.clear();
            }
            if style::tool(ui, icon::CHECKS, "Tout sélectionner (⌘A)", false, n > 0).clicked() {
                app.selection = (0..app.files.len()).collect();
            }
            ui.separator();
            let targets = app.targets();
            if style::tool(ui, icon::TRASH, "Supprimer… (⌫)", false, !targets.is_empty()).clicked() {
                app.ask_trash();
            }
            let modified = targets.iter().any(|p| app.is_modified(p));
            if style::tool(ui, icon::ARROW_U_UP_LEFT, "Annuler les modifications (⌘R)", false, modified).clicked() {
                app.revert();
            }
        });
    });

    let files = app.files.clone();
    let families = app.families.clone();
    let mut clicked = None;
    let mut menu = None;
    let mut adjust = None;
    egui::ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| {
        ui.horizontal(|ui| {
            for (i, path) in files.iter().enumerate() {
                let (rect, response) = ui.allocate_exact_size(egui::vec2(128.0, 100.0), Sense::click());
                if response.clicked() {
                    clicked = Some((i, ui.input(|s| s.modifiers)));
                }
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                let modified = app.is_modified(path);
                response.context_menu(|ui| {
                    let auto = app.camera.ready && raf::is_raf(path);
                    if ui.add_enabled(auto, egui::Button::new("Réglage auto").shortcut_text("⌘U")).clicked() {
                        adjust = Some(i);
                        ui.close();
                    }
                    if ui.add_enabled(modified, egui::Button::new("Annuler les modifications").shortcut_text("⌘R")).clicked() {
                        menu = Some((i, false));
                        ui.close();
                    }
                    if ui.add(egui::Button::new("Mettre à la corbeille…").shortcut_text("⌫")).clicked() {
                        menu = Some((i, true));
                        ui.close();
                    }
                });
                if response.secondary_clicked() && !app.selection.contains(&i) {
                    app.selection = [i].into();
                    app.show(i);
                }
                app.thumbnail(path);
                let painter = ui.painter_at(rect);
                let selected = app.selection.contains(&i);
                // Un RAW et ses JPEG forment un seul bloc, souligné en bleu.
                let family = families.get(i).and_then(|f| f.as_deref());
                if family.is_some() {
                    let same = |j: Option<usize>| j.and_then(|j| families.get(j)).is_some_and(|f| f.as_deref() == family);
                    let gap = ui.spacing().item_spacing.x;
                    let mut block = rect;
                    if same(i.checked_sub(1)) {
                        block.min.x -= gap;
                    }
                    let fill = Color32::from_gray(48);
                    ui.painter().rect_filled(block, if same(i.checked_sub(1)) || same(Some(i + 1)) { 0.0 } else { 7.0 }, fill);
                    let bar = Rect::from_min_max(block.min, egui::pos2(block.right(), block.top() + 2.0));
                    ui.painter().rect_filled(bar, 0.0, LINK);
                } else {
                    painter.rect_filled(rect, 7.0, CARD);
                }
                let area = Rect::from_min_max(rect.min + egui::vec2(5.0, 5.0), egui::pos2(rect.right() - 5.0, rect.bottom() - 20.0));
                let settings = app.settings(path);
                let rendered = app.developed_thumbs.get(path).filter(|(s, _)| !settings.is_empty() && *s == settings).map(|(_, p)| p);
                if let Some(picture) = rendered.or_else(|| app.thumbs.get(path).and_then(Option::as_ref)) {
                    let edit = app.edit_of(path);
                    super::viewer::paint_photo(&painter, area, &picture.texture, &edit);
                }
                // La recette n'est pas encore rendue sur cette vignette.
                if rendered.is_none() && !settings.is_empty() && raf::is_raf(path) {
                    let at = egui::pos2(rect.right() - 13.0, rect.top() + 13.0);
                    painter.circle_filled(at, 8.0, Color32::from_black_alpha(190));
                    painter.text(at, Align2::CENTER_CENTER, icon::HOURGLASS, FontId::proportional(10.0), TEXT);
                }
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                painter.text(
                    egui::pos2(rect.left() + 7.0, rect.bottom() - 10.0),
                    Align2::LEFT_CENTER,
                    name,
                    FontId::proportional(10.5),
                    MUTED,
                );
                // Pastilles : recette appliquée (orange), recadrage (blanc).
                let mut x = rect.right() - 10.0;
                if app.photos.get(path).is_some_and(|p| !p.settings.is_empty()) {
                    painter.circle_filled(egui::pos2(x, rect.bottom() - 10.0), 3.5, ACCENT);
                    x -= 10.0;
                }
                if !app.edit_of(path).is_identity() {
                    painter.circle_filled(egui::pos2(x, rect.bottom() - 10.0), 3.5, TEXT);
                }
                let raw = raf::is_raf(path);
                if !raw || family.is_some() {
                    let text = if raw { "RAW" } else { "JPEG" };
                    let color = if family.is_some() { LINK } else { TEXT };
                    // Sur un fond sombre : lisible même sur une photo claire.
                    let label = painter.layout_no_wrap(text.to_owned(), FontId::proportional(9.0), color);
                    let at = rect.min + egui::vec2(8.0, 8.0);
                    painter.rect_filled(Rect::from_min_size(at, label.size()).expand2(egui::vec2(3.0, 1.0)), 3.0, Color32::from_black_alpha(190));
                    painter.galley(at, label, color);
                }
                if selected {
                    let width = if app.current == Some(i) { 2.5 } else { 1.5 };
                    painter.rect_stroke(rect, 7.0, Stroke::new(width, ACCENT), StrokeKind::Inside);
                }
                if app.current == Some(i) && ui.input(|s| s.key_pressed(egui::Key::ArrowLeft) || s.key_pressed(egui::Key::ArrowRight)) {
                    response.scroll_to_me(None);
                }
            }
        });
    });

    if let Some(i) = adjust {
        if !app.selection.contains(&i) {
            app.selection = [i].into();
        }
        app.auto_adjust();
    }
    if let Some((i, delete)) = menu {
        if !app.selection.contains(&i) {
            app.selection = [i].into();
        }
        if delete {
            app.ask_trash();
        } else {
            app.revert();
        }
    }
    if let Some((i, modifiers)) = clicked {
        if modifiers.shift {
            let from = app.current.unwrap_or(i);
            app.selection.extend(from.min(i)..=from.max(i));
            app.show(i);
        } else if modifiers.command {
            if !app.selection.remove(&i) {
                app.selection.insert(i);
                app.show(i);
            }
        } else {
            app.selection = [i].into();
            app.show(i);
        }
    }
}
