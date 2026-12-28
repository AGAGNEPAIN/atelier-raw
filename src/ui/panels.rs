//! Barre du haut, recettes et pellicule.

use crate::folder::{Filter, Kind, Stage};
use crate::lang::tr;

use super::style::{self, icon, primary, ACCENT, BAD, BG, CARD, GOOD, HOVER, LINE, MUTED, TEXT};
use crate::app::{App, Origin};
use crate::raf;
use crate::recipe::Recipe;
use egui::{Align, Align2, Color32, FontId, Layout, Rect, RichText, Sense, Stroke, StrokeKind};

/// Le trait qui réunit un RAW et ses JPEG.
const LINK: Color32 = Color32::from_gray(190);

pub fn top_bar(app: &mut App, ui: &mut egui::Ui) {
    ui.horizontal_centered(|ui| {
        let name = egui::Label::new(style::strong("X Raw Lab").size(14.5)).selectable(false).sense(Sense::click());
        let version = crate::update::CURRENT;
        if ui.add(name).on_hover_text(tf!("Version {version} · check for updates (⌘⇧U)", "Version {version} · chercher une mise à jour (⌘⇧U)")).clicked() {
            app.updater.check(ui.ctx(), false);
        }
        ui.add_space(12.0);
        // Les deux vues, en un seul sélecteur.
        style::frame(BG, 3, 3).corner_radius(8).show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let tab = |ui: &mut egui::Ui, text: String, keys: &str, active: bool| {
                let color = if active { TEXT } else { MUTED };
                let fill = if active { HOVER } else { Color32::TRANSPARENT };
                ui.add(egui::Button::new(RichText::new(text).color(color)).fill(fill).min_size(egui::vec2(0.0, 24.0))).on_hover_text(keys).clicked()
            };
            if tab(ui, tf!("{}  Computer", "{}  Ordinateur", icon::DESKTOP), "⌘1", !app.camera_view) {
                app.set_view(false);
            }
            if tab(ui, tf!("{}  Camera", "{}  Appareil photo", icon::CAMERA), "⌘2", app.camera_view) {
                app.set_view(true);
            }
        });
        if style::tool(ui, icon::FOLDER_OPEN, tr("Open a folder… (⌘O)", "Ouvrir un dossier… (⌘O)"), false, true).clicked() {
            app.choose_folder();
        }
        ui.add_space(8.0);
        let open = app.camera.ready || app.camera.card;
        let (color, text) = match (&app.camera.name, open, &app.camera.error) {
            (_, _, Some(e)) => (BAD, tf!("Camera: {e}", "Appareil : {e}")),
            (Some(n), true, _) if app.camera.card => (GOOD, tf!("{n} · card reader", "{n} · lecteur de carte")),
            (Some(n), true, _) => (GOOD, tf!("{n} · ready to develop", "{n} · prêt à développer")),
            (Some(n), false, _) => (ACCENT, tf!("{n} · opening…", "{n} · ouverture…")),
            _ => (MUTED, tr("No camera", "Aucun appareil").to_string()),
        };
        let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), Sense::hover());
        ui.painter().circle_filled(dot.center(), 3.5, color);
        ui.label(RichText::new(text).color(MUTED).size(12.0)).on_hover_text(
            tr("Connect the camera with USB. Connection mode to choose on the camera:\n• browse the photos on the card: “USB CARD READER”\n• develop: “USB RAW CONV./BACKUP RESTORE”", "Branchez l'appareil en USB. Mode de connexion à choisir sur l'appareil :\n• voir les photos de la carte : « USB CARD READER »\n• développer : « USB RAW CONV./BACKUP RESTORE »"),
        );

        // Ce qui attend l'appareil, visible d'où que l'on soit.
        let waiting = app.waiting().len();
        if waiting > 0 {
            ui.add_space(6.0);
            let text = tf!("{}  {waiting} waiting for the camera", "{}  {waiting} en attente de l'appareil", icon::HOURGLASS);
            let pill = egui::Button::new(RichText::new(text).color(ACCENT).size(12.0)).fill(CARD).corner_radius(12);
            let why = tr("Photos whose settings will show once the camera is connected in RAW conversion mode. Click to see the next one (W).", "Photos dont les réglages apparaîtront quand l'appareil sera branché en mode conversion RAW. Cliquez pour voir la suivante (W).");
            if ui.add(pill).on_hover_text(why).clicked() {
                app.show_next_waiting();
            }
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !app.camera_view {
                let targets = app.targets();
                let n = targets.len();
                let ready = n > 0 && (app.camera.ready || !App::needs_camera(&targets));
                let text = match n {
                    0 | 1 => tf!("{}  Develop…", "{}  Développer…", icon::EXPORT),
                    _ => tf!("{}  Develop {n} photos…", "{}  Développer {n} photos…", icon::EXPORT),
                };
                let why = if n == 0 { tr("Select at least one photo", "Sélectionnez au moins une photo") } else { tr("Connect the camera to develop RAW files", "Branchez l'appareil pour développer des RAW") };
                if ui.add_enabled(ready, primary(text)).on_hover_text("⌘E").on_disabled_hover_text(why).clicked() {
                    app.export();
                }
            }
            if style::tool(ui, icon::SIDEBAR, tr("Hide panels (F)", "Masquer les panneaux (F)"), app.focus, true).clicked() {
                app.focus = !app.focus;
            }
            if let crate::update::State::Available(release) = app.updater.state() {
                let text = RichText::new(tf!("{}  Update {}", "{}  Mettre à jour {}", icon::DOWNLOAD_SIMPLE, release.version)).color(ACCENT).size(12.0);
                if ui.add(egui::Button::new(text)).on_hover_text("⌘⇧U").clicked() {
                    app.updater.open = true;
                }
            }
            let language = egui::Button::new(RichText::new(if app.display.french { "FR" } else { "EN" }).size(12.0).color(MUTED)).frame(false).min_size(egui::vec2(28.0, 28.0));
            if ui.add(language).on_hover_text(tr("Switch to French (⌘L)", "Passer en anglais (⌘L)")).clicked() {
                app.toggle_language();
            }
            if style::tool(ui, icon::KEYBOARD, tr("Keyboard shortcuts (H)", "Raccourcis clavier (H)"), app.help, true).clicked() {
                app.help = true;
            }
            if let Some((text, error)) = app.message.clone() {
                let text = RichText::new(text).color(if error { BAD } else { MUTED }).size(12.0);
                if ui.add(egui::Label::new(text).truncate().sense(Sense::click())).on_hover_text(tr("Click to dismiss", "Cliquer pour effacer")).clicked() {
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
    let mut place = None;
    let mut import = false;
    let mut edit = None;

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let n = app.selection.len();
        ui.label(style::caption(tr("RECIPES", "RECETTES"))).on_hover_text(tf!("A click applies to the selection ({n})", "Un clic applique à la sélection ({n})"));
        ui.add_space(4.0);
        if row(ui, tr("As shot", "Comme à la prise de vue"), tr("No recipe", "Aucune recette"), "", "0", active(&Recipe::default())).clicked() {
            apply = Some(Recipe::default());
        }

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.label(style::caption(tr("IN THE CAMERA", "DANS L'APPAREIL")));
            if app.camera.ready {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if style::tool(ui, icon::ARROWS_CLOCKWISE, tr("Read the camera recipes again (⌘⇧L)", "Relire les recettes de l'appareil (⌘⇧L)"), false, true).clicked() {
                        app.refresh_slots();
                    }
                });
            }
        });
        if app.slots.is_empty() {
            let text = if app.camera.ready {
                tr("Reading recipes…", "Lecture des recettes…")
            } else {
                tr("Connect the camera to see your C1 to C7 settings.", "Branchez l'appareil pour voir vos réglages C1 à C7.")
            };
            ui.label(RichText::new(text).color(MUTED));
        }
        let movable = app.can_move_slots();
        let last = app.slots.len() as u16;
        for (slot, r) in &app.slots {
            let mut response = row(ui, &r.name, &r.summary(), &format!("C{slot}"), &slot.to_string(), active(r));
            if movable {
                // Glisser une ligne sur une autre lui donne sa place.
                response = response.interact(Sense::click_and_drag());
                response.dnd_set_drag_payload(*slot);
                if response.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                }
                if let Some(from) = response.dnd_hover_payload::<u16>().filter(|from| **from != *slot) {
                    let y = if *from < *slot { response.rect.bottom() } else { response.rect.top() };
                    ui.painter().hline(response.rect.x_range(), y, Stroke::new(2.0, ACCENT));
                }
                if let Some(from) = response.dnd_release_payload::<u16>() {
                    place = Some((*from, *slot));
                }
            }
            if let Some((_, exact)) = taken.as_ref().filter(|(name, _)| *name == r.name) {
                taken_mark(ui, response.rect, *exact);
            }
            if pencil(ui, response.rect, ("c", *slot), &tf!("Edit C{slot} directly (⌥⌘{slot})", "Modifier C{slot} directement (⌥⌘{slot})")) {
                edit = Some(Origin::Slot(*slot));
            } else if response.clicked() {
                apply = Some(r.clone());
            }
            response.context_menu(|ui| {
                if ui.add(egui::Button::new(tr("Edit…", "Modifier…")).shortcut_text(format!("⌥⌘{slot}"))).clicked() {
                    edit = Some(Origin::Slot(*slot));
                    ui.close();
                }
                if ui.add(egui::Button::new(tr("Copy to “My recipes”", "Copier dans « Mes recettes »")).shortcut_text(format!("⌥{slot}"))).clicked() {
                    keep = Some(r.clone());
                    ui.close();
                }
                let item = |ui: &mut egui::Ui, text: &str, keys: &str, enabled: bool| ui.add_enabled(enabled, egui::Button::new(text).shortcut_text(keys)).clicked();
                if item(ui, tr("Move up", "Monter"), "⌥⇧↑", movable && *slot > 1) {
                    place = Some((*slot, slot - 1));
                    ui.close();
                }
                if item(ui, tr("Move down", "Descendre"), "⌥⇧↓", movable && *slot < last) {
                    place = Some((*slot, slot + 1));
                    ui.close();
                }
                let saved = crate::camera::backups::latest(*slot).is_some();
                if saved && ui.add_enabled(app.camera.ready, egui::Button::new(tr("Restore previous setting", "Rétablir l'ancien réglage"))).clicked() {
                    restore = Some(*slot);
                    ui.close();
                }
            });
        }

        if app.writing_slot {
            ui.label(RichText::new(tr("Writing to the camera…", "Écriture dans l'appareil…")).color(ACCENT).size(11.0));
        } else if movable && last > 1 {
            ui.label(RichText::new(tr("Drag a recipe to change its place.", "Glissez une recette pour la changer de place.")).color(MUTED).size(11.0));
        }

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.label(style::caption(tr("MY RECIPES", "MES RECETTES")));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                if style::tool(ui, icon::PLUS, tr("New recipe (⌘N)", "Nouvelle recette (⌘N)"), false, true).clicked() {
                    edit = Some(Origin::New);
                }
                let any = !app.library.is_empty();
                if style::tool(ui, icon::UPLOAD_SIMPLE, tr("Export all my recipes (⌘⇧E)", "Exporter toutes mes recettes (⌘⇧E)"), false, any).clicked() {
                    export = Some(None);
                }
                if style::tool(ui, icon::DOWNLOAD_SIMPLE, tr("Import recipes (⌘⇧I)", "Importer des recettes (⌘⇧I)"), false, true).clicked() {
                    import = true;
                }
            });
        });
        if app.library.is_empty() {
            ui.label(RichText::new(tr("Create one with +, or adjust a photo on the right and save it.", "Créez-en une avec +, ou réglez une photo à droite puis enregistrez-la.")).color(MUTED));
        }
        for (i, r) in app.library.iter().enumerate() {
            let keys = if i < 9 { format!("⇧{}", i + 1) } else { String::new() };
            let response = row(ui, &r.name, &r.summary(), "", &keys, active(r));
            if let Some((_, exact)) = taken.as_ref().filter(|(name, _)| *name == r.name) {
                taken_mark(ui, response.rect, *exact);
            }
            if pencil(ui, response.rect, ("m", i as u16), tr("Edit this recipe (E when applied)", "Modifier cette recette (E si elle est appliquée)")) {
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
                if item(ui, tr("Edit…", "Modifier…"), "E", true) {
                    edit = Some(Origin::Library(i));
                }
                if item(ui, tr("Rename…", "Renommer…"), "⌘⇧R", true) {
                    rename = Some(i);
                }
                if item(ui, tr("Move up", "Monter"), "⌥↑", i > 0) {
                    moved = Some((i, -1));
                }
                if item(ui, tr("Move down", "Descendre"), "⌥↓", i + 1 < app.library.len()) {
                    moved = Some((i, 1));
                }
                if item(ui, tr("Send to camera…", "Envoyer dans l'appareil…"), "⌘⇧K", true) {
                    send = Some(Some(i));
                }
                if item(ui, tr("Export this recipe…", "Exporter cette recette…"), "", true) {
                    export = Some(Some(i));
                }
                if item(ui, tr("Delete", "Supprimer"), "⌘⇧⌫", true) {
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
    if let Some((from, to)) = place {
        app.move_slot(from, to);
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

const STAGES: [Stage; 4] = [Stage::Any, Stage::Edited, Stage::WithoutJpeg, Stage::WithJpeg];

pub fn stage_name(stage: Stage) -> &'static str {
    match stage {
        Stage::Any => tr("All photos", "Toutes les photos"),
        Stage::Edited => tr("Edited", "Retouchées"),
        Stage::WithoutJpeg => tr("RAW without JPEG", "RAW sans JPEG"),
        Stage::WithJpeg => tr("RAW with JPEG", "RAW avec JPEG"),
    }
}

/// Le filtre suivant, pour les raccourcis R et ⇧R.
pub fn next_filter(mut filter: Filter, stage: bool) -> Filter {
    if stage {
        let at = STAGES.iter().position(|&s| s == filter.stage).unwrap_or(0);
        filter.stage = STAGES[(at + 1) % STAGES.len()];
    } else {
        filter.kind = match filter.kind {
            Kind::All => Kind::Raw,
            Kind::Raw => Kind::Jpeg,
            Kind::Jpeg => Kind::All,
        };
    }
    filter
}

pub fn filmstrip(app: &mut App, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        let folder = app.folder.as_ref().and_then(|f| f.file_name()).map(|n| n.to_string_lossy().into_owned());
        ui.label(style::strong(folder.unwrap_or_else(|| tr("No folder", "Aucun dossier").into())).size(12.0));
        let (n, s) = (app.shown().len(), app.selection.len());
        let total = app.files.len();
        let plural = |n: usize| if n > 1 { "s" } else { "" };
        let count = tf!("{n} photo{} · {s} selected{:.0}", "{n} photo{} · {s} sélectionnée{}", plural(n), plural(s));
        ui.label(RichText::new(count).color(MUTED).size(12.0)).on_hover_text(tr("Cmd or Shift + click to pick several", "Cmd ou Maj + clic pour en choisir plusieurs"));
        if n < total {
            ui.label(RichText::new(tf!("({} hidden)", "({} masquée(s))", total - n)).color(ACCENT).size(12.0));
        }
        ui.add_space(10.0);
        let mut filter = app.filter;
        for (kind, name) in [(Kind::All, tr("All", "Tout")), (Kind::Raw, "RAW"), (Kind::Jpeg, "JPEG")] {
            ui.selectable_value(&mut filter.kind, kind, RichText::new(name).size(12.0)).on_hover_text(tr("File type (R)", "Type de fichier (R)"));
        }
        ui.separator();
        egui::ComboBox::from_id_salt("etat").selected_text(RichText::new(stage_name(filter.stage)).size(12.0)).width(130.0).show_ui(ui, |ui| {
            for stage in STAGES {
                ui.selectable_value(&mut filter.stage, stage, stage_name(stage));
            }
        })
        .response
        .on_hover_text(tr("Which photos (⇧R)", "Quelles photos (⇧R)"));
        app.set_filter(filter);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if style::tool(ui, icon::X, tr("Deselect all (⌘D)", "Tout désélectionner (⌘D)"), false, s > 0).clicked() {
                app.selection.clear();
            }
            if style::tool(ui, icon::CHECKS, tr("Select all (⌘A)", "Tout sélectionner (⌘A)"), false, n > 0).clicked() {
                app.selection = app.shown().into_iter().collect();
            }
            ui.separator();
            let targets = app.targets();
            if style::tool(ui, icon::TRASH, tr("Delete… (⌫)", "Supprimer… (⌫)"), false, !targets.is_empty()).clicked() {
                app.ask_trash();
            }
            let modified = targets.iter().any(|p| app.is_modified(p));
            if style::tool(ui, icon::ARROW_U_UP_LEFT, tr("Remove edits (⌘R)", "Annuler les modifications (⌘R)"), false, modified).clicked() {
                app.revert();
            }
        });
    });

    let files = app.files.clone();
    let shown = app.shown();
    if shown.is_empty() && !files.is_empty() {
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("No photo matches the filter.", "Aucune photo ne correspond au filtre.")).color(MUTED));
            if ui.button(tr("Show all", "Tout montrer")).clicked() {
                app.set_filter(Filter::default());
            }
        });
    }
    let families = app.families.clone();
    let mut clicked = None;
    let mut menu = None;
    let mut adjust = None;
    egui::ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| {
        ui.horizontal(|ui| {
            for (at, &i) in shown.iter().enumerate() {
                let Some(path) = files.get(i) else { continue };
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
                    if ui.add_enabled(auto, egui::Button::new(tr("Auto adjust", "Réglage auto")).shortcut_text("⌘U")).clicked() {
                        adjust = Some(i);
                        ui.close();
                    }
                    if ui.add_enabled(modified, egui::Button::new(tr("Remove edits", "Annuler les modifications")).shortcut_text("⌘R")).clicked() {
                        menu = Some((i, false));
                        ui.close();
                    }
                    if ui.add(egui::Button::new(tr("Move to Trash…", "Mettre à la corbeille…")).shortcut_text("⌫")).clicked() {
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
                    let before = same(at.checked_sub(1).map(|p| shown[p]));
                    let after = same(shown.get(at + 1).copied());
                    if before {
                        block.min.x -= gap;
                    }
                    let fill = Color32::from_gray(48);
                    ui.painter().rect_filled(block, if before || after { 0.0 } else { 7.0 }, fill);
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
                    if app.waits(path) {
                        response.clone().on_hover_text(tr("Waiting for the camera", "En attente de l'appareil"));
                    }
                    let at = egui::pos2(rect.right() - 13.0, rect.top() + 13.0);
                    painter.circle_filled(at, 8.0, Color32::from_black_alpha(190));
                    let color = if app.waits(path) { ACCENT } else { TEXT };
                    painter.text(at, Align2::CENTER_CENTER, icon::HOURGLASS, FontId::proportional(10.0), color);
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
            app.selection.extend(shown.iter().copied().filter(|&j| j >= from.min(i) && j <= from.max(i)));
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
