//! L'onglet Calques : la liste, les réglages du calque choisi, et ses poignées
//! sur la photo.

use crate::lang::tr;

use super::style::{self, icon, Change, ACCENT, MUTED};
use crate::app::App;
use crate::edit::{Edit, Frame};
use crate::layer::{Layer, Shape};
use egui::{pos2, vec2, Color32, Pos2, Rect, Stroke, Vec2};
use std::path::Path;

/// Distance à laquelle une poignée s'attrape.
const REACH: f32 = 14.0;

/// Passe de l'écran à la photo droite (en fractions) et retour, à travers le
/// recadrage, la rotation et le redressement.
pub struct Map {
    origin: Pos2,
    x: Vec2,
    y: Vec2,
    frame: Frame,
    rect: Rect,
    size: Vec2,
    edit: Edit,
}

impl Map {
    pub fn new(size: Vec2, edit: &Edit, rect: Rect) -> Map {
        let at = |u, v| super::viewer::source_uv(size, edit, u, v);
        let origin = at(0.0, 0.0);
        Map { origin, x: at(1.0, 0.0) - origin, y: at(0.0, 1.0) - origin, frame: edit.frame, rect, size, edit: *edit }
    }

    fn to_screen(&self, p: Pos2) -> Pos2 {
        let d = p - self.origin;
        let det = self.x.x * self.y.y - self.x.y * self.y.x;
        let u = (d.x * self.y.y - d.y * self.y.x) / det;
        let v = (self.x.x * d.y - self.x.y * d.x) / det;
        self.rect.min + vec2((u - self.frame.x) / self.frame.w * self.rect.width(), (v - self.frame.y) / self.frame.h * self.rect.height())
    }

    fn to_photo(&self, p: Pos2) -> Pos2 {
        let at = (p - self.rect.min) / self.rect.size();
        super::viewer::source_uv(self.size, &self.edit, self.frame.x + at.x * self.frame.w, self.frame.y + at.y * self.frame.h)
    }
}

/// Longueur, à l'écran, de la tige de la poignée qui fait tourner.
const STEM: f32 = 26.0;

/// L'ovale dans la photo. `aspect` : largeur sur hauteur, pour tourner sans
/// déformer ; les longueurs se comptent alors en hauteurs de photo.
#[derive(Clone, Copy)]
struct Oval {
    x: f32,
    y: f32,
    rx: f32,
    ry: f32,
    angle: f32,
    aspect: f32,
}

impl Oval {
    /// Le point de coordonnées (u, v) comptées en rayons depuis le centre.
    fn at(&self, u: f32, v: f32) -> Pos2 {
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let (a, b) = (u * self.rx * self.aspect, v * self.ry);
        pos2(self.x + (cos * a - sin * b) / self.aspect, self.y + sin * a + cos * b)
    }

    /// L'écart au centre, le long des axes de l'ovale.
    fn along(&self, p: Pos2) -> Vec2 {
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let (a, b) = ((p.x - self.x) * self.aspect, p.y - self.y);
        vec2(cos * a + sin * b, cos * b - sin * a)
    }

    fn holds(&self, p: Pos2) -> bool {
        let d = self.along(p);
        (d.x / (self.rx * self.aspect)).powi(2) + (d.y / self.ry).powi(2) < 1.0
    }

    /// Le centre, la droite, la gauche, le bas, le haut, puis la rotation, à l'écran.
    fn handles(&self, map: &Map) -> [Pos2; 6] {
        let [centre, right, left, bottom, top] = [(0.0, 0.0), (1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)].map(|(u, v)| map.to_screen(self.at(u, v)));
        [centre, right, left, bottom, top, top + (top - centre).normalized() * STEM]
    }
}

/// Les axes d'un dégradé : ses coordonnées se comptent en hauteurs de photo,
/// le long de la droite puis en travers.
fn axes(x: f32, y: f32, angle: f32, aspect: f32) -> Oval {
    Oval { x, y, rx: 1.0 / aspect, ry: 1.0, angle, aspect }
}

/// À l'écran : le milieu, les deux bords du fondu, puis la poignée qui tourne.
fn gradient_handles(axes: Oval, size: f32, map: &Map) -> [Pos2; 4] {
    let [centre, along, full, none] = [(0.0, 0.0), (0.1, 0.0), (0.0, -size / 2.0), (0.0, size / 2.0)].map(|(u, v)| map.to_screen(axes.at(u, v)));
    [centre, full, none, centre + (along - centre).normalized() * 2.5 * STEM]
}

/// Un dégradé a un sens : de -180 à 180 degrés.
fn full_turn(angle: f32) -> f32 {
    (angle + 180.0).rem_euclid(360.0) - 180.0
}

/// Un ovale revient sur lui-même au demi-tour : de -90 à 90 degrés.
fn half_turn(angle: f32) -> f32 {
    (angle + 90.0).rem_euclid(180.0) - 90.0
}

/// Tire une poignée de l'ovale ou du dégradé, ou garde les sujets cliqués. Vrai quand le
/// geste est pris : la photo ne se déplace pas.
pub fn interact(app: &mut App, response: &egui::Response, path: &Path, map: Map, zoom: f32) -> bool {
    if !app.layers.tab {
        return false;
    }
    let Some((i, mut layer)) = app.selected_layer() else { return false };
    let before = layer.clone();
    let pointer = response.interact_pointer_pos();
    let mut taken = false;
    match &mut layer.shape {
        Shape::Oval { x, y, rx, ry, angle, .. } => {
            let aspect = map.size.x / map.size.y;
            let oval = Oval { x: *x, y: *y, rx: *rx, ry: *ry, angle: *angle, aspect };
            if response.drag_started() {
                app.layers.drag = None;
                if let Some(press) = response.ctx.input(|i| i.pointer.press_origin()) {
                    let near = oval.handles(&map).iter().position(|h| h.distance(press) < REACH);
                    let p = map.to_photo(press);
                    // Zoomée, la photo se déplace par l'intérieur de l'ovale.
                    let inside = zoom <= 1.001 && oval.holds(p);
                    app.layers.drag = near.or_else(|| inside.then_some(0)).map(|h| (h as u8, before.shape.clone(), p));
                }
                return app.layers.drag.is_some();
            }
            if let (Some((handle, Shape::Oval { x: sx, y: sy, angle: turned, .. }, from)), Some(p)) = (&app.layers.drag, pointer)
                && response.dragged() {
                    let now = map.to_photo(p);
                    match handle {
                        0 => (*x, *y) = ((sx + now.x - from.x).clamp(0.0, 1.0), (sy + now.y - from.y).clamp(0.0, 1.0)),
                        1 | 2 => *rx = (oval.along(now).x.abs() / aspect).clamp(0.03, 1.5),
                        3 | 4 => *ry = oval.along(now).y.abs().clamp(0.03, 1.5),
                        // Tourne d'autant que le pointeur autour du centre.
                        _ => {
                            let bearing = |p: Pos2| (p.y - *y).atan2((p.x - *x) * aspect).to_degrees();
                            *angle = half_turn(turned + bearing(now) - bearing(*from));
                        }
                    }
                    taken = true;
                }
            if response.drag_stopped() {
                app.layers.drag = None;
            }
        }
        Shape::Linear { x, y, angle, size } => {
            let aspect = map.size.x / map.size.y;
            let line = axes(*x, *y, *angle, aspect);
            if response.drag_started() {
                app.layers.drag = None;
                if let Some(press) = response.ctx.input(|i| i.pointer.press_origin()) {
                    let handles = gradient_handles(line, *size, &map);
                    let near = handles.iter().position(|h| h.distance(press) < REACH);
                    // La droite du milieu se saisit aussi, partout sur sa longueur.
                    let along = (handles[3] - handles[0]).normalized();
                    let off = press - handles[0];
                    let on_line = (off.x * along.y - off.y * along.x).abs() < REACH / 2.0;
                    app.layers.drag = near.or_else(|| on_line.then_some(0)).map(|h| (h as u8, before.shape.clone(), map.to_photo(press)));
                }
                return app.layers.drag.is_some();
            }
            if let (Some((handle, Shape::Linear { x: sx, y: sy, angle: turned, .. }, from)), Some(p)) = (&app.layers.drag, pointer)
                && response.dragged() {
                    let now = map.to_photo(p);
                    match handle {
                        0 => (*x, *y) = ((sx + now.x - from.x).clamp(0.0, 1.0), (sy + now.y - from.y).clamp(0.0, 1.0)),
                        1 | 2 => *size = (2.0 * line.along(now).y.abs()).clamp(0.01, 1.5),
                        _ => {
                            let bearing = |p: Pos2| (p.y - *y).atan2((p.x - *x) * aspect).to_degrees();
                            *angle = full_turn(turned + bearing(now) - bearing(*from));
                        }
                    }
                    taken = true;
                }
            if response.drag_stopped() {
                app.layers.drag = None;
            }
        }
        Shape::Subject { picked } => {
            let found = app.layers.subjects(path).and_then(|s| s.as_ref().ok()).cloned();
            if let (Some(found), Some(p), true) = (found, pointer, response.clicked()) {
                let p = map.to_photo(p);
                let hit = found.iter().position(|m| {
                    let (w, h) = m.dimensions();
                    let (x, y) = ((p.x * w as f32) as u32, (p.y * h as f32) as u32);
                    x < w && y < h && m.get_pixel(x, y).0[0] > 127
                });
                if let Some(hit) = hit {
                    pick(picked, hit, found.len());
                }
            }
        }
    }
    if layer != before {
        app.set_layer(i, layer);
    }
    taken
}

/// Tous gardés : un clic ne garde que celui-là ; ensuite il ajoute ou retire.
fn pick(picked: &mut Vec<usize>, hit: usize, count: usize) {
    if picked.is_empty() {
        if count > 1 {
            picked.push(hit);
        }
    } else if let Some(i) = picked.iter().position(|&p| p == hit) {
        picked.remove(i);
    } else {
        picked.push(hit);
    }
    if picked.len() == count {
        picked.clear();
    }
}

impl App {
    /// Fait tourner l'ovale ou le dégradé choisi.
    pub fn turn_layer(&mut self, degrees: f32) {
        let Some((i, mut layer)) = self.selected_layer() else { return };
        match &mut layer.shape {
            Shape::Oval { angle, .. } => *angle = half_turn(*angle + degrees),
            Shape::Linear { angle, .. } => *angle = full_turn(*angle + degrees),
            Shape::Subject { .. } => return,
        }
        self.set_layer(i, layer);
    }
}

/// La zone du calque choisi : en rouge si demandé, et le tracé de l'ovale ou
/// du dégradé.
pub fn draw(app: &App, painter: &egui::Painter, path: &Path, map: Map) {
    if !app.layers.tab {
        return;
    }
    let Some((_, layer)) = app.selected_layer() else { return };
    if let Some(red) = app.layers.red(path) {
        super::viewer::paint_region(painter, map.rect, red, &map.edit, map.frame);
    }
    if let Shape::Linear { x, y, angle, size } = layer.shape {
        let line = axes(x, y, angle, map.size.x / map.size.y);
        // Les droites s'arrêtent au bord de la photo.
        let inside = painter.with_clip_rect(map.rect.intersect(painter.clip_rect()));
        let reach = 2.0 * (map.size.x / map.size.y + 1.0);
        for (v, stroke) in [(0.0, Stroke::new(1.5, Color32::WHITE)), (-size / 2.0, Stroke::new(1.0, Color32::from_white_alpha(110))), (size / 2.0, Stroke::new(1.0, Color32::from_white_alpha(110)))] {
            inside.line_segment([map.to_screen(line.at(-reach, v)), map.to_screen(line.at(reach, v))], stroke);
        }
        for (i, h) in gradient_handles(line, size, &map).into_iter().enumerate() {
            let fill = if i == 3 { Color32::WHITE } else { ACCENT };
            painter.circle(h, 5.0, fill, Stroke::new(1.0, Color32::BLACK));
        }
        return;
    }
    let Shape::Oval { x, y, rx, ry, feather, angle } = layer.shape else { return };
    let oval = Oval { x, y, rx, ry, angle, aspect: map.size.x / map.size.y };
    let ring = |k: f32| -> Vec<Pos2> {
        (0..72)
            .map(|i| {
                let (sin, cos) = (i as f32 / 72.0 * std::f32::consts::TAU).sin_cos();
                map.to_screen(oval.at(cos * k, sin * k))
            })
            .collect()
    };
    painter.add(egui::Shape::closed_line(ring(1.0), Stroke::new(1.5, Color32::WHITE)));
    painter.add(egui::Shape::closed_line(ring(1.0 - feather), Stroke::new(1.0, Color32::from_white_alpha(90))));
    let handles = oval.handles(&map);
    painter.line_segment([handles[4], handles[5]], Stroke::new(1.5, Color32::WHITE));
    for (i, h) in handles.into_iter().enumerate() {
        // La rotation, en blanc, se distingue des poignées de taille.
        let fill = if i == 5 { Color32::WHITE } else { ACCENT };
        painter.circle(h, 5.0, fill, Stroke::new(1.0, Color32::BLACK));
    }
}

/// Les deux onglets du panneau : les réglages de la photo, ou ses calques.
pub fn tabs(app: &mut App, ui: &mut egui::Ui, path: &Path) {
    let count = app.layers_of(path).len();
    let layers = match count {
        0 => tr("Layers", "Calques").to_string(),
        n => format!("{}  ({n})", tr("Layers", "Calques")),
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let size = vec2((ui.available_width() - 4.0) / 2.0, 30.0);
        for (tab, text) in [(false, tr("Adjustments", "Réglages").to_string()), (true, layers)] {
            if ui.add(egui::Button::selectable(app.layers.tab == tab, text).min_size(size)).on_hover_text("K").clicked() {
                app.layers.tab = tab;
            }
        }
    });
    ui.add_space(6.0);
}

fn note(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(egui::RichText::new(text.into()).color(MUTED).size(11.0));
}

/// Un curseur centré sur zéro.
fn slider(ui: &mut egui::Ui, label: &str, value: &mut f32, range: f32, step: f32) {
    let decimals = if step < 1.0 { 1 } else { 0 };
    let format = move |v: f32| if v > 0.0 { format!("+{v:.decimals$}") } else { format!("{v:.decimals$}") };
    let shown = Some(*value).filter(|&v| v != 0.0);
    match style::slider(ui, label, shown, Some(0.0), (-range, range), step, format) {
        Change::Set(v) => *value = (v / step).round() * step,
        Change::Reset => *value = 0.0,
        Change::Same => {}
    }
}

fn name(layer: &Layer, rank: usize) -> String {
    let (glyph, kind) = match layer.shape {
        Shape::Oval { .. } => (icon::CIRCLE_DASHED, tr("Oval", "Ovale")),
        Shape::Linear { .. } => (icon::GRADIENT, tr("Linear", "Linéaire")),
        Shape::Subject { .. } => (icon::USER_FOCUS, tr("Subject", "Sujet")),
    };
    format!("{glyph}  {kind} {}", rank + 1)
}

pub fn panel(app: &mut App, ui: &mut egui::Ui, path: &Path) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let size = vec2((ui.available_width() - 8.0) / 3.0, 30.0);
        ui.spacing_mut().button_padding.x = 4.0;
        let add = |text: &str| egui::Button::new(format!("{}  {text}", icon::PLUS)).min_size(size);
        if ui.add(add(tr("Oval", "Ovale"))).on_hover_text("M").clicked() {
            app.add_layer(Layer::oval());
        }
        if ui.add(add(tr("Linear", "Linéaire"))).on_hover_text("L").clicked() {
            app.add_layer(Layer::linear());
        }
        if ui.add(add(tr("Subject", "Sujet"))).on_hover_text("⇧M").clicked() {
            app.add_layer(Layer::subject());
        }
    });
    let layers = app.layers_of(path);
    let Some((selected, mut layer)) = app.selected_layer() else {
        ui.add_space(8.0);
        note(ui, tr("A layer changes the light, color and detail of one area only. Add one above.", "Un calque change la lumière, la couleur et le détail d'une zone seulement. Ajoutez-en un ci-dessus."));
        return;
    };

    ui.add_space(8.0);
    let mut delete = None;
    for (i, one) in layers.iter().enumerate() {
        // La corbeille d'abord, à droite ; le nom prend la place qui reste.
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 28.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if style::tool(ui, icon::TRASH, tr("Delete this layer (X)", "Supprimer ce calque (X)"), false, true).clicked() {
                delete = Some(i);
            }
            let size = vec2(ui.available_width(), 28.0);
            let row = egui::Button::selectable(i == selected, name(one, i)).min_size(size).right_text("");
            if ui.add(row).on_hover_text("N").clicked() {
                app.layers.selected = i;
            }
        });
    }
    if let Some(i) = delete {
        app.remove_layer(i);
        return;
    }
    ui.add_space(4.0);
    ui.separator();

    let before = layer.clone();
    let shape = layer.shape.clone();
    ui.label(egui::RichText::new(tr("Apply to", "Agit sur")).color(MUTED));
    ui.horizontal(|ui| {
        let (inside, around) = match shape {
            Shape::Subject { .. } => (tr("The subject", "Le sujet"), tr("The background", "L'arrière-plan")),
            Shape::Oval { .. } => (tr("Inside", "Dedans"), tr("Around", "Autour")),
            Shape::Linear { .. } => (tr("This side", "Ce côté"), tr("The other side", "L'autre côté")),
        };
        ui.selectable_value(&mut layer.outside, false, inside).on_hover_text("V");
        ui.selectable_value(&mut layer.outside, true, around).on_hover_text("V");
    });
    match &mut layer.shape {
        Shape::Oval { feather, angle, .. } => {
            let degrees = |v: f32| format!("{v:.0}°");
            match style::slider(ui, tr("Rotation", "Rotation"), Some(*angle).filter(|&a| a != 0.0), Some(0.0), (-90.0, 90.0), 1.0, degrees) {
                Change::Set(v) => *angle = v.round(),
                Change::Reset => *angle = 0.0,
                Change::Same => {}
            }
            let format = |v: f32| format!("{v:.0} %");
            match style::slider(ui, tr("Feather", "Contour doux"), Some(*feather * 100.0).filter(|&v| v != 50.0), Some(50.0), (5.0, 100.0), 5.0, format) {
                Change::Set(v) => *feather = v / 100.0,
                Change::Reset => *feather = 0.5,
                Change::Same => {}
            }
        }
        Shape::Linear { angle, size, .. } => {
            let degrees = |v: f32| format!("{v:.0}°");
            match style::slider(ui, tr("Rotation", "Rotation"), Some(*angle).filter(|&a| a != 0.0), Some(0.0), (-180.0, 180.0), 1.0, degrees) {
                Change::Set(v) => *angle = v.round(),
                Change::Reset => *angle = 0.0,
                Change::Same => {}
            }
            let format = |v: f32| format!("{v:.0} %");
            match style::slider(ui, tr("Transition", "Transition"), Some(*size * 100.0).filter(|&v| v != 35.0), Some(35.0), (1.0, 150.0), 1.0, format) {
                Change::Set(v) => *size = v / 100.0,
                Change::Reset => *size = 0.35,
                Change::Same => {}
            }
        }
        Shape::Subject { .. } => match app.layers.subjects(path) {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    note(ui, tr("Looking for the subject…", "Recherche du sujet…"));
                });
            }
            Some(Err(e)) => note(ui, e.clone()),
            Some(Ok(found)) if found.is_empty() => note(ui, tr("No subject found in this photo.", "Aucun sujet trouvé sur cette photo.")),
            Some(Ok(found)) if found.len() > 1 => note(ui, tf!("{} subjects found. Click one on the photo to keep it alone.", "{} sujets trouvés. Cliquez-en un sur la photo pour le garder seul.", found.len())),
            Some(Ok(_)) => note(ui, tr("Subject found.", "Sujet trouvé.")),
        },
    }
    ui.add_space(4.0);
    ui.checkbox(&mut app.layers.show_area, tr("Show the area in red", "Montrer la zone en rouge")).on_hover_text("O");
    ui.add_space(4.0);
    let t = &mut layer.tune;
    let toggled = app.toggle_section.take();
    let moved = |values: &[f32]| values.iter().any(|&v| v != 0.0);
    let changed = moved(&[t.exposure, t.contrast, t.highlights, t.shadows, t.whites, t.blacks]);
    style::section(ui, tr("LIGHT", "LUMIÈRE"), true, changed, toggled == Some(0), |ui| {
        slider(ui, tr("Exposure", "Exposition"), &mut t.exposure, 3.0, 0.1);
        slider(ui, tr("Contrast", "Contraste"), &mut t.contrast, 100.0, 5.0);
        slider(ui, tr("Highlights", "Hautes lumières"), &mut t.highlights, 100.0, 5.0);
        slider(ui, tr("Shadows", "Ombres"), &mut t.shadows, 100.0, 5.0);
        slider(ui, tr("Whites", "Blancs"), &mut t.whites, 100.0, 5.0);
        slider(ui, tr("Blacks", "Noirs"), &mut t.blacks, 100.0, 5.0);
    });
    let changed = moved(&[t.temperature, t.tint, t.color, t.hue]);
    style::section(ui, tr("COLOR", "COULEUR"), true, changed, toggled == Some(1), |ui| {
        slider(ui, tr("Temperature", "Température"), &mut t.temperature, 100.0, 5.0);
        slider(ui, tr("Green / magenta", "Vert / magenta"), &mut t.tint, 100.0, 5.0);
        slider(ui, tr("Saturation", "Saturation"), &mut t.color, 100.0, 5.0);
        slider(ui, tr("Hue", "Teinte"), &mut t.hue, 180.0, 5.0);
    });
    let changed = moved(&[t.clarity, t.dehaze, t.sharpness, t.blur]);
    style::section(ui, tr("DETAIL", "DÉTAIL"), true, changed, toggled == Some(2), |ui| {
        slider(ui, tr("Clarity", "Clarté"), &mut t.clarity, 100.0, 5.0);
        slider(ui, tr("Dehaze", "Voile"), &mut t.dehaze, 100.0, 5.0);
        slider(ui, tr("Sharpness", "Netteté"), &mut t.sharpness, 100.0, 5.0);
        // Seulement dans un sens : de rien à très flou.
        let format = |v: f32| format!("{v:.0}");
        match style::slider(ui, tr("Blur", "Flou"), Some(t.blur).filter(|&v| v != 0.0), Some(0.0), (0.0, 100.0), 5.0, format) {
            Change::Set(v) => t.blur = (v / 5.0).round() * 5.0,
            Change::Reset => t.blur = 0.0,
            Change::Same => {}
        }
    });
    if layer != before {
        app.set_layer(selected, layer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_keeps_one_subject_then_adds_others() {
        let mut picked = Vec::new();
        pick(&mut picked, 1, 3);
        assert_eq!(picked, [1]);
        pick(&mut picked, 0, 3);
        pick(&mut picked, 2, 3);
        assert!(picked.is_empty());
    }

    #[test]
    fn a_turned_oval_keeps_its_shape_on_a_wide_photo() {
        let oval = Oval { x: 0.5, y: 0.5, rx: 0.2, ry: 0.1, angle: 90.0, aspect: 1.5 };
        // Son axe droit pointe vers le bas, de la même longueur en pixels.
        let end = oval.at(1.0, 0.0);
        assert!((end.x - 0.5).abs() < 1e-5 && (end.y - 0.8).abs() < 1e-5, "{end:?}");
        assert!((oval.along(end) - vec2(0.3, 0.0)).length() < 1e-5);
        assert_eq!((half_turn(95.0), half_turn(-30.0)), (-85.0, -30.0));
    }

    #[test]
    fn the_screen_and_the_photo_agree_through_crop_and_rotation() {
        let edit = Edit { quarters: 1, angle: 7.0, frame: Frame { x: 0.1, y: 0.2, w: 0.5, h: 0.6 } };
        let map = Map::new(vec2(300.0, 200.0), &edit, Rect::from_min_size(pos2(10.0, 20.0), vec2(400.0, 500.0)));
        let p = pos2(123.0, 321.0);
        assert!(map.to_screen(map.to_photo(p)).distance(p) < 0.01);
    }
}
