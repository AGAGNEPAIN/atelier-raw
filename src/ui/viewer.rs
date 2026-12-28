//! L'image au centre et l'outil de recadrage.

use crate::lang::tr;

use super::keys::{self, CMD, NONE, SHIFT};
use super::style::{self, icon, primary, ACCENT, MUTED, TEXT};
use crate::app::{App, CropTool, Picture};
use crate::edit::{inscribed_scale, Edit, Frame};
use egui::{pos2, vec2, Color32, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextureHandle, Vec2};

/// Plus petit cadre autorisé, en fraction de l'image.
const MIN_FRAME: f32 = 0.05;
/// Durée du fondu entre l'imitation et le rendu de l'appareil, en secondes.
const FADE: f32 = 0.25;

const RATIOS: &[(&str, f32)] = &[
    ("3:2", 1.5),
    ("4:3", 4.0 / 3.0),
    ("1:1", 1.0),
    ("5:4", 1.25),
    ("7:5", 1.4),
    ("16:9", 16.0 / 9.0),
    ("65:24", 65.0 / 24.0),
];

/// Dimensions de l'image après quarts de tour et redressement.
fn oriented_size(size: Vec2, edit: &Edit) -> Vec2 {
    let s = if edit.quarters % 2 == 1 { vec2(size.y, size.x) } else { size };
    s * inscribed_scale(s.x, s.y, edit.angle)
}

/// Pour un point (u, v) de l'image tournée, où lire dans la texture d'origine.
pub(super) fn source_uv(size: Vec2, edit: &Edit, u: f32, v: f32) -> Pos2 {
    let s = if edit.quarters % 2 == 1 { vec2(size.y, size.x) } else { size };
    let k = inscribed_scale(s.x, s.y, edit.angle);
    let d = vec2((u - 0.5) * s.x * k, (v - 0.5) * s.y * k);
    let (sin, cos) = edit.angle.to_radians().sin_cos();
    let a = (cos * d.x + sin * d.y) / s.x + 0.5;
    let b = (-sin * d.x + cos * d.y) / s.y + 0.5;
    match edit.quarters % 4 {
        1 => pos2(b, 1.0 - a),
        2 => pos2(1.0 - a, 1.0 - b),
        3 => pos2(1.0 - b, a),
        _ => pos2(a, b),
    }
}

/// Dessine la partie `frame` de l'image tournée dans `rect`.
pub(super) fn paint_region(painter: &egui::Painter, rect: Rect, texture: &TextureHandle, edit: &Edit, frame: Frame) {
    paint_tinted(painter, rect, texture, edit, frame, Color32::WHITE);
}

fn paint_tinted(painter: &egui::Painter, rect: Rect, texture: &TextureHandle, edit: &Edit, frame: Frame, tint: Color32) {
    let mut mesh = egui::Mesh::with_texture(texture.id());
    let size = texture.resolution_vec2();
    for (p, u, v) in [
        (rect.left_top(), 0.0, 0.0),
        (rect.right_top(), 1.0, 0.0),
        (rect.right_bottom(), 1.0, 1.0),
        (rect.left_bottom(), 0.0, 1.0),
    ] {
        let uv = source_uv(size, edit, frame.x + u * frame.w, frame.y + v * frame.h);
        mesh.vertices.push(egui::epaint::Vertex { pos: p, uv, color: tint });
    }
    mesh.indices = vec![0, 1, 2, 0, 2, 3];
    painter.add(mesh);
}

/// La taille, dans `area`, d'une image de proportions `size`.
fn fit(area: Rect, size: Vec2) -> Rect {
    let k = (area.width() / size.x).min(area.height() / size.y);
    Rect::from_center_size(area.center(), size * k)
}

/// Photo entière avec ses retouches, ajustée dans `area`.
pub fn paint_photo(painter: &egui::Painter, area: Rect, texture: &TextureHandle, edit: &Edit) {
    let o = oriented_size(texture.resolution_vec2(), edit);
    let shown = vec2(o.x * edit.frame.w, o.y * edit.frame.h);
    paint_region(painter, fit(area, shown), texture, edit, edit.frame);
}

fn empty(ui: &mut egui::Ui, title: &str, detail: &str) {
    let rect = ui.available_rect_before_wrap();
    let painter = ui.painter();
    let c = rect.center();
    // Un repère neutre en forme de diapositive.
    let slide = Rect::from_center_size(c - vec2(0.0, 70.0), vec2(120.0, 84.0));
    painter.rect_stroke(slide, 10.0, Stroke::new(2.0, MUTED), StrokeKind::Inside);
    painter.circle_filled(slide.center() + vec2(24.0, -14.0), 9.0, ACCENT);
    painter.line_segment([slide.left_bottom() + vec2(14.0, -14.0), slide.center() + vec2(-8.0, -2.0)], Stroke::new(2.0, MUTED));
    painter.line_segment([slide.center() + vec2(-8.0, -2.0), slide.right_bottom() + vec2(-14.0, -14.0)], Stroke::new(2.0, MUTED));
    painter.text(c + vec2(0.0, 10.0), egui::Align2::CENTER_CENTER, title, egui::FontId::proportional(20.0), TEXT);
    painter.text(c + vec2(0.0, 40.0), egui::Align2::CENTER_CENTER, detail, egui::FontId::proportional(13.0), MUTED);
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let Some(path) = app.current_path() else {
        if !app.files.is_empty() {
            empty(ui, tr("No photo matches the filter", "Aucune photo ne correspond au filtre"), tr("Change it above the photos at the bottom (R, ⇧R).", "Changez-le au-dessus des photos, en bas (R, ⇧R)."));
        } else if app.folder.is_some() {
            empty(ui, tr("No photo here", "Aucune photo ici"), tr("This folder holds no RAF or JPEG file.", "Ce dossier ne contient ni RAF ni JPEG."));
        } else {
            empty(ui, tr("Open a folder of photos", "Ouvrez un dossier de photos"), tr("Your RAF files show without the camera; it develops them once connected.", "Vos fichiers RAF s'affichent sans l'appareil ; il les développe une fois branché."));
        }
        return;
    };
    if app.crop.is_some() {
        crop_view(app, ui);
        return;
    }

    let edit = app.edit_of(&path);
    let settings = app.settings(&path);
    // Une seule ligne d'icônes, centrée au-dessus de la photo.
    ui.horizontal(|ui| {
        const WIDTH: f32 = 405.0;
        ui.add_space(((ui.available_width() - WIDTH) / 2.0).max(0.0));
        ui.spacing_mut().item_spacing.x = 3.0;
        if style::tool(ui, icon::ARROW_ARC_LEFT, tr("Undo (⌘Z)", "Annuler (⌘Z)"), false, app.can_undo()).clicked() {
            app.undo(false);
        }
        if style::tool(ui, icon::ARROW_ARC_RIGHT, tr("Redo (⌘⇧Z)", "Rétablir (⌘⇧Z)"), false, app.can_redo()).clicked() {
            app.undo(true);
        }
        ui.separator();
        if style::tool(ui, icon::CROP, tr("Crop (C)", "Recadrer (C)"), false, true).clicked() {
            app.start_crop();
        }
        if style::tool(ui, icon::ARROW_COUNTER_CLOCKWISE, tr("Rotate left (G)", "Pivoter à gauche (G)"), false, true).clicked() {
            app.rotate(3);
        }
        if style::tool(ui, icon::ARROW_CLOCKWISE, tr("Rotate right (D)", "Pivoter à droite (D)"), false, true).clicked() {
            app.rotate(1);
        }
        ui.separator();
        let text = egui::Button::new("100 %").frame_when_inactive(false).min_size(vec2(0.0, 28.0));
        if ui.add(text).on_hover_text(tr("One picture pixel per screen pixel (Z)", "Un pixel de l'image par pixel d'écran (Z)")).clicked() {
            app.zoom_to_pixels = true;
        }
        // Toujours affiché : la barre ne bouge pas pendant qu'on pince.
        let zoom = format!("{}  × {:.1}", icon::ARROWS_IN, app.zoom);
        let reset = egui::Button::new(zoom).frame_when_inactive(false).min_size(vec2(68.0, 28.0));
        if ui.add_enabled(app.zoom > 1.001, reset).on_hover_text(tr("Reset zoom (⇧Z)", "Réinitialiser le zoom (⇧Z)")).on_disabled_hover_text(tr("Pinch the trackpad, or + and −, to zoom", "Pincez le trackpad, ou + et −, pour zoomer")).clicked() {
            app.reset_zoom();
        }
        ui.separator();
        if style::tool(ui, icon::SQUARE_SPLIT_HORIZONTAL, tr("Side by side (S)", "Côte à côte (S)"), app.compare, true).clicked() {
            app.compare = !app.compare;
        }
        let held = style::tool(ui, icon::EYE, tr("Hold to see the previous picture (A)", "Maintenir pour voir l'image d'avant (A)"), false, !app.compare);
        let key = !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.modifiers.is_none() && i.key_down(egui::Key::A));
        app.show_before = !app.compare && (held.is_pointer_button_down_on() || key);
    });
    ui.add_space(4.0);

    let developed = app
        .developed
        .as_ref()
        .filter(|(p, _, _)| *p == path && !app.show_before && !settings.is_empty())
        .map(|(_, s, picture)| (picture, *s == settings));
    // Ne pas montrer l'original le temps de reprendre un aperçu déjà fait.
    if developed.is_none() && !app.show_before && app.is_restoring(&path) {
        ui.centered_and_justified(|ui| ui.spinner());
        return;
    }
    let (picture, caption) = match (developed, &app.original) {
        (Some((picture, fresh)), _) => (
            picture,
            if fresh { tr("Developed by the camera", "Développé par l'appareil") } else { tr("Updating preview…", "Mise à jour de l'aperçu…") },
        ),
        (None, Some((p, Ok(picture)))) if *p == path => (
            picture,
            if app.developing.as_ref() == Some(&path) && !app.show_before {
                tr("Developing preview…", "Développement de l'aperçu…")
            } else if app.show_before || settings.is_empty() {
                tr("As shot", "Image de prise de vue")
            } else {
                tr("As shot — the recipe will show once the camera is connected", "Image de prise de vue — la recette sera visible avec l'appareil branché")
            },
        ),
        (None, Some((p, Err(e)))) if *p == path => {
            empty(ui, tr("Unreadable picture", "Image illisible"), &e.clone());
            return;
        }
        _ => {
            ui.centered_and_justified(|ui| ui.spinner());
            return;
        }
    };

    let approximation = app.approximation.as_ref().map(|a| a.texture.clone()).filter(|_| !app.show_before);
    let fading = app.fading.as_ref().filter(|(p, _, since)| *p == path && since.elapsed().as_secs_f32() < FADE).map(|(_, t, since)| (t.clone(), 1.0 - since.elapsed().as_secs_f32() / FADE));
    let caption = if approximation.is_some() { tr("Approximate preview", "Aperçu approché") } else { caption };
    // Avec un calque, l'image composée remplace le rendu.
    let layered = app.layers.picture(&path).filter(|_| !app.show_before);
    let caption = layered.as_ref().map_or(caption, |(_, note)| *note);

    // Les réglages que l'appareil n'a pas pu rendre : le dire sur l'image.
    let waits = !app.show_before && app.waits(&path);
    let caption = match () {
        _ if !waits => caption,
        _ if layered.is_some() => tr("With layers — waiting for the camera", "Avec calques — en attente de l'appareil"),
        _ if approximation.is_some() => tr("Approximate preview — waiting for the camera", "Aperçu approché — en attente de l'appareil"),
        _ if developed.is_some() => tr("Previous rendering — waiting for the camera", "Rendu précédent — en attente de l'appareil"),
        _ => tr("As shot — waiting for the camera to show your settings", "Image de prise de vue — en attente de l'appareil pour montrer vos réglages"),
    };
    let texture_size = picture.texture.resolution_vec2();
    let o = oriented_size(texture_size, &edit);
    let shown = vec2(o.x * edit.frame.w, o.y * edit.frame.h);
    let held = |p: &Picture| (p.texture.clone(), p.detail.clone(), p.clip.clone());
    let full_width = picture.full[0] as f32;
    // Côte à côte : même cadrage et même taille des deux côtés, seul le rendu change.
    let panes: Vec<(&str, _)> = if app.compare {
        let Some((_, Ok(original))) = app.original.as_ref().filter(|(p, _)| *p == path) else {
            ui.centered_and_justified(|ui| ui.spinner());
            return;
        };
        let caption = if settings.is_empty() && layered.is_none() { tr("No recipe applied", "Aucune recette appliquée") } else { caption };
        vec![(tr("Original", "Original"), held(original)), (caption, held(picture))]
    } else {
        vec![(caption, held(picture))]
    };

    const GAP: f32 = 10.0;
    let area = ui.available_rect_before_wrap();
    let width = (area.width() - GAP * (panes.len() - 1) as f32) / panes.len() as f32;
    let title = 20.0;
    // La place réservée à chaque image, sous son titre.
    let spaces: Vec<Rect> = (0..panes.len())
        .map(|i| {
            let min = area.min + vec2(i as f32 * (width + GAP), title);
            Rect::from_min_size(min, vec2(width, area.height() - title))
        })
        .collect();
    let fitted = fit(spaces[0], shown).size();
    let pixels = shown.x * full_width / texture_size.x;
    let native = pixels / ui.ctx().pixels_per_point() / fitted.x;
    let max_zoom = (native * 4.0).max(8.0);

    let (mut zoom, mut pan) = (app.zoom, app.pan);
    if std::mem::take(&mut app.zoom_to_pixels) {
        zoom = native.max(1.0);
    }
    for (i, space) in spaces.iter().enumerate() {
        let response = ui.interact(*space, ui.scope_id().with(("photo", i)), Sense::click_and_drag());
        // Sur le rendu, les poignées du calque passent avant le déplacement.
        let size = fitted * zoom;
        let grabbed = i + 1 == spaces.len() && !app.show_before && {
            let rect = Rect::from_center_size(space.center() + pan * size, size);
            super::layers::interact(app, &response, &path, super::layers::Map::new(texture_size, &edit, rect), zoom)
        };
        if response.dragged() && !grabbed {
            pan += response.drag_delta() / (fitted * zoom);
        }
        if let Some(pointer) = response.hover_pos() {
            // Pincement du trackpad (ou Cmd + défilement) et défilement à deux doigts.
            let (pinch, scroll) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta()));
            pan += scroll / (fitted * zoom);
            if pinch != 1.0 {
                (zoom, pan) = zoom_at(zoom, pan, pointer - space.center(), fitted, pinch, max_zoom);
            }
        }
        if response.double_clicked() {
            (zoom, pan) = match (zoom > 1.001, response.interact_pointer_pos()) {
                (false, Some(p)) => zoom_at(zoom, pan, p - space.center(), fitted, native.max(2.0), max_zoom),
                _ => (1.0, Vec2::ZERO),
            };
        }
    }
    pan = clamp_pan(pan, fitted * zoom, spaces[0].size());
    if (zoom, pan) != (app.zoom, app.pan) {
        (app.zoom, app.pan) = (zoom, pan);
        ui.ctx().request_repaint();
    }

    let size = fitted * zoom;
    let clipping = app.display.clipping;
    for ((caption, (small, detail, clip)), space) in panes.into_iter().zip(spaces) {
        let corner = pos2(space.left(), space.top() - title);
        let heading = Rect::from_min_size(corner, vec2(space.width(), title));
        // Le rendu est à droite quand l'original est à côté.
        let color = if waits && (!app.compare || space.left() > area.left() + 1.0) { ACCENT } else { MUTED };
        ui.painter_at(heading).text(corner, egui::Align2::LEFT_TOP, caption, egui::FontId::proportional(11.5), color);
        let rect = Rect::from_center_size(space.center() + pan * size, size);
        // La pleine définition dès que la réduite serait agrandie.
        let reduced = oriented_size(small.resolution_vec2(), &edit).x * edit.frame.w;
        let sharp = size.x * ui.ctx().pixels_per_point() > reduced;
        let texture = detail.as_ref().filter(|_| sharp).unwrap_or(&small);
        // L'imitation ne remplace que le rendu, pas l'original à côté.
        let rendered = !app.compare || space.left() > area.left() + 1.0;
        let texture = approximation.as_ref().filter(|_| rendered).unwrap_or(texture);
        let texture = layered.as_ref().filter(|_| rendered).map_or(texture, |(t, _)| t);
        paint_region(&ui.painter_at(space), rect, texture, &edit, edit.frame);
        if let Some((old, alpha)) = fading.as_ref().filter(|_| rendered) {
            paint_tinted(&ui.painter_at(space), rect, old, &edit, edit.frame, Color32::WHITE.gamma_multiply(*alpha));
            ui.ctx().request_repaint();
        }
        if let Some(clip) = clip.as_ref().filter(|_| clipping && approximation.is_none() && layered.is_none()) {
            paint_region(&ui.painter_at(space), rect, clip, &edit, edit.frame);
        }
        if rendered && !app.show_before {
            let map = super::layers::Map::new(texture_size, &edit, rect);
            super::layers::draw(app, &ui.painter_at(space), &path, map);
        }
    }
}

/// Grossit de `factor` en gardant sous le pointeur le même point de l'image.
/// `pointer` est compté depuis le centre de la place.
fn zoom_at(zoom: f32, pan: Vec2, pointer: Vec2, fitted: Vec2, factor: f32, max: f32) -> (f32, Vec2) {
    let new = (zoom * factor).clamp(1.0, max.max(1.0));
    let point = (pointer - pan * fitted * zoom) / (fitted * zoom);
    (new, (pointer - point * fitted * new) / (fitted * new))
}

/// L'image ne quitte pas sa place : centrée tant qu'elle y tient.
fn clamp_pan(pan: Vec2, size: Vec2, space: Vec2) -> Vec2 {
    let limit = vec2((size.x - space.x).max(0.0) / 2.0 / size.x, (size.y - space.y).max(0.0) / 2.0 / size.y);
    vec2(pan.x.clamp(-limit.x, limit.x), pan.y.clamp(-limit.y, limit.y))
}

/// Le plus grand cadre centré au rapport demandé. `image` = largeur / hauteur.
fn ratio_frame(ratio: f32, image: f32) -> Frame {
    let (w, h) = if ratio > image { (1.0, image / ratio) } else { (ratio / image, 1.0) };
    Frame { x: (1.0 - w) / 2.0, y: (1.0 - h) / 2.0, w, h }
}

/// Nouveau cadre quand on tire la poignée `handle` de `delta` (en fractions).
/// 0 = déplacer ; bits : 1 gauche, 2 droite, 4 haut, 8 bas.
fn resize(start: Frame, handle: u8, delta: Vec2, ratio: Option<f32>, image: f32) -> Frame {
    if handle == 0 {
        return Frame {
            x: (start.x + delta.x).clamp(0.0, 1.0 - start.w),
            y: (start.y + delta.y).clamp(0.0, 1.0 - start.h),
            ..start
        };
    }
    let (mut l, mut t, mut r, mut b) = (start.x, start.y, start.x + start.w, start.y + start.h);
    if handle & 1 != 0 {
        l = (l + delta.x).clamp(0.0, r - MIN_FRAME);
    }
    if handle & 2 != 0 {
        r = (r + delta.x).clamp(l + MIN_FRAME, 1.0);
    }
    if handle & 4 != 0 {
        t = (t + delta.y).clamp(0.0, b - MIN_FRAME);
    }
    if handle & 8 != 0 {
        b = (b + delta.y).clamp(t + MIN_FRAME, 1.0);
    }
    if let Some(ratio) = ratio {
        // Largeur et hauteur en fractions vérifient w = h * k.
        let k = ratio / image;
        // L'ancre est le côté qui ne bouge pas.
        let anchor_x = if handle & 1 != 0 { r } else { l };
        let anchor_y = if handle & 4 != 0 { b } else { t };
        let max_w = if handle & 1 != 0 { anchor_x } else { 1.0 - anchor_x };
        let max_h = if handle & 4 != 0 { anchor_y } else { 1.0 - anchor_y };
        let wanted = if handle & 3 != 0 { r - l } else { (b - t) * k };
        let w = wanted.min(max_w).min(max_h * k).max(MIN_FRAME);
        let h = w / k;
        if handle & 1 != 0 {
            l = anchor_x - w;
        } else {
            r = anchor_x + w;
        }
        if handle & 4 != 0 {
            t = anchor_y - h;
        } else {
            b = anchor_y + h;
        }
    }
    Frame { x: l, y: t, w: r - l, h: b - t }
}

fn crop_view(app: &mut App, ui: &mut egui::Ui) {
    let Some(path) = app.current_path() else { return };
    let Some((_, Ok(picture))) = app.original.as_ref().filter(|(p, _)| *p == path) else {
        ui.centered_and_justified(|ui| ui.spinner());
        return;
    };
    let texture = picture.texture.clone();
    let full = vec2(picture.full[0] as f32, picture.full[1] as f32);
    let Some(tool) = app.crop.as_mut() else { return };
    let mut done = None;

    let image_ratio = {
        let o = oriented_size(full, &tool.edit);
        o.x / o.y
    };
    ui.horizontal_wrapped(|ui| {
        let mut chosen = None;
        if ui.selectable_label(tool.ratio.is_none(), tr("Free", "Libre")).on_hover_text("0").clicked() || keys::take(ui.ctx(), NONE, egui::Key::Num0) {
            tool.ratio = None;
        }
        let active = |tool: &CropTool, r: f32| {
            tool.ratio.is_some_and(|t| (t - r).abs() < 0.001 || (t - 1.0 / r).abs() < 0.001)
        };
        let original = ui.selectable_label(tool.ratio.is_some_and(|t| (t - image_ratio).abs() < 0.001), tr("Original", "Original"));
        if original.on_hover_text("O").clicked() || keys::take(ui.ctx(), NONE, egui::Key::O) {
            chosen = Some(image_ratio);
        }
        let pressed = keys::digit(ui.ctx(), NONE);
        for (n, &(name, r)) in RATIOS.iter().enumerate() {
            if ui.selectable_label(active(tool, r), name).on_hover_text(format!("{}", n + 1)).clicked() || pressed == Some(n + 1) {
                chosen = Some(if tool.portrait { 1.0 / r } else { r });
            }
        }
        let flip = keys::take(ui.ctx(), NONE, egui::Key::V);
        tool.portrait ^= flip;
        if ui.checkbox(&mut tool.portrait, tr("Vertical", "Vertical")).on_hover_text("V").changed() || flip {
            chosen = tool.ratio.map(|r| 1.0 / r);
        }
        if let Some(r) = chosen {
            tool.ratio = Some(r);
            tool.edit.frame = ratio_frame(r, image_ratio);
        }
    });
    ui.horizontal(|ui| {
        ui.label(tr("Straighten", "Redresser"));
        let slider = egui::Slider::new(&mut tool.edit.angle, -45.0..=45.0).suffix("°").fixed_decimals(1);
        let mut turned = ui.add(slider).on_hover_text(tr("← → (⇧: fine)", "← → (⇧ : finement)")).changed();
        for (key, sign) in [(egui::Key::ArrowLeft, -1.0), (egui::Key::ArrowRight, 1.0)] {
            let by = if keys::take(ui.ctx(), NONE, key) { 0.5 } else if keys::take(ui.ctx(), SHIFT, key) { 0.1 } else { 0.0 };
            if by > 0.0 {
                tool.edit.angle = (tool.edit.angle + sign * by).clamp(-45.0, 45.0);
                turned = true;
            }
        }
        if turned
            && let Some(r) = tool.ratio {
                let o = oriented_size(full, &tool.edit);
                tool.edit.frame = ratio_frame(r, o.x / o.y);
            }
        let left = keys::take(ui.ctx(), NONE, egui::Key::G);
        if ui.button(tr("Quarter turn", "Quart de tour")).on_hover_text(tr("D (G: the other way)", "D (G : dans l'autre sens)")).clicked() || keys::take(ui.ctx(), NONE, egui::Key::D) || left {
            tool.edit.quarters = (tool.edit.quarters + if left { 3 } else { 1 }) % 4;
            tool.edit.frame = Frame::FULL;
            tool.ratio = None;
        }
        if ui.button(tr("Reset", "Réinitialiser")).on_hover_text("⌘R").clicked() || keys::take(ui.ctx(), CMD, egui::Key::R) {
            tool.edit = Edit::default();
            tool.ratio = None;
        }
        ui.separator();
        if ui.add(primary(tf!("{}  Apply (Enter)", "{}  Valider (Entrée)", icon::CHECK))).clicked() {
            done = Some(true);
        }
        if ui.button(tr("Cancel (Esc)", "Annuler (Échap)")).clicked() {
            done = Some(false);
        }
    });

    let o = oriented_size(full, &tool.edit);
    let pixels = (o.x * tool.edit.frame.w, o.y * tool.edit.frame.h);
    let warn = if pixels.0.min(pixels.1) < 1000.0 { tr(" — small picture, quality may suffer", " — petite image, la qualité peut en souffrir") } else { "" };
    ui.label(RichText::new(format!("{:.0} × {:.0} pixels{warn}", pixels.0, pixels.1)).color(MUTED).size(11.5));

    let area = ui.available_rect_before_wrap().shrink(12.0);
    let shown = fit(area, o);
    let painter = ui.painter();
    paint_region(painter, shown, &texture, &tool.edit, Frame::FULL);

    let f = tool.edit.frame;
    let to_screen = |x: f32, y: f32| shown.min + vec2(x * shown.width(), y * shown.height());
    let frame = Rect::from_min_max(to_screen(f.x, f.y), to_screen(f.x + f.w, f.y + f.h));
    let shade = Color32::from_black_alpha(160);
    for r in [
        Rect::from_min_max(shown.min, pos2(shown.right(), frame.top())),
        Rect::from_min_max(pos2(shown.left(), frame.bottom()), shown.max),
        Rect::from_min_max(pos2(shown.left(), frame.top()), pos2(frame.left(), frame.bottom())),
        Rect::from_min_max(pos2(frame.right(), frame.top()), pos2(shown.right(), frame.bottom())),
    ] {
        painter.rect_filled(r, 0.0, shade);
    }
    painter.rect_stroke(frame, 0.0, Stroke::new(1.5, TEXT), StrokeKind::Middle);
    let thin = Stroke::new(1.0, Color32::from_white_alpha(70));
    for i in 1..3 {
        let t = i as f32 / 3.0;
        let x = frame.left() + frame.width() * t;
        let y = frame.top() + frame.height() * t;
        painter.line_segment([pos2(x, frame.top()), pos2(x, frame.bottom())], thin);
        painter.line_segment([pos2(frame.left(), y), pos2(frame.right(), y)], thin);
    }
    let handles = [
        (1 | 4, frame.left_top()),
        (4, frame.center_top()),
        (2 | 4, frame.right_top()),
        (2, frame.right_center()),
        (2 | 8, frame.right_bottom()),
        (8, frame.center_bottom()),
        (1 | 8, frame.left_bottom()),
        (1, frame.left_center()),
    ];
    for (_, p) in handles {
        painter.rect_filled(Rect::from_center_size(p, vec2(10.0, 10.0)), 2.0, ACCENT);
    }

    let response = ui.interact(area.expand(12.0), ui.scope_id().with("crop"), Sense::drag());
    if response.drag_started()
        && let Some(p) = ui.input(|i| i.pointer.press_origin()) {
            let near = handles.iter().find(|(_, h)| h.distance(p) < 16.0).map(|(h, _)| *h);
            let hit = near.or_else(|| frame.contains(p).then_some(0));
            tool.drag = hit.map(|h| (h, tool.edit.frame, p));
        }
    if let (Some((handle, start, origin)), Some(p)) = (tool.drag, response.interact_pointer_pos()) {
        let delta = vec2((p.x - origin.x) / shown.width(), (p.y - origin.y) / shown.height());
        tool.edit.frame = resize(start, handle, delta, tool.ratio, o.x / o.y);
    }
    if response.drag_stopped() {
        tool.drag = None;
    }

    if let Some(keep) = done {
        app.finish_crop(keep);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_stay_inside_and_keep_their_ratio() {
        let image = 1.5;
        for handle in [1u8, 2, 4, 8, 5, 6, 9, 10] {
            for d in [vec2(0.7, 0.9), vec2(-0.7, -0.9), vec2(0.2, -0.1)] {
                let f = resize(ratio_frame(1.0, image), handle, d, Some(1.0), image);
                assert!(f.x >= -1e-4 && f.y >= -1e-4 && f.x + f.w <= 1.0001 && f.y + f.h <= 1.0001, "{handle} {d:?} {f:?}");
                assert!((f.w * image / f.h - 1.0).abs() < 1e-3, "{handle} {d:?} {f:?}");
            }
        }
    }

    #[test]
    fn zoom_keeps_the_point_under_the_pointer() {
        let fitted = vec2(600.0, 400.0);
        let pointer = vec2(150.0, -80.0);
        let (zoom, pan) = zoom_at(1.0, Vec2::ZERO, pointer, fitted, 3.0, 8.0);
        // Avant : (pointer - 0) / fitted. Après : le même point.
        let after = (pointer - pan * fitted * zoom) / (fitted * zoom);
        assert!((after - pointer / fitted).length() < 1e-4);
        assert_eq!(zoom_at(zoom, pan, pointer, fitted, 0.01, 8.0).0, 1.0);
        assert_eq!(clamp_pan(pan, fitted, fitted), Vec2::ZERO);
    }

    #[test]
    fn quarter_turn_reads_the_right_corner() {
        let edit = Edit { quarters: 1, ..Default::default() };
        // Le haut droit de l'image pivotée vient du haut gauche de l'originale.
        let p = source_uv(vec2(300.0, 200.0), &edit, 1.0, 0.0);
        assert!(p.distance(pos2(0.0, 0.0)) < 1e-4);
    }
}
