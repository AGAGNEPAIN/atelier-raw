//! Le style « studio sombre » : gris neutres, un seul accent, une police
//! système et les quelques éléments communs à tous les écrans.

use crate::lang::tr;

use egui::{pos2, vec2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Margin, RichText, Sense, Stroke};
pub use egui_phosphor::regular as icon;

/// Fond de la photo.
pub const BG: Color32 = Color32::from_gray(15);
pub const PANEL: Color32 = Color32::from_gray(24);
pub const CARD: Color32 = Color32::from_gray(34);
pub const HOVER: Color32 = Color32::from_gray(44);
pub const LINE: Color32 = Color32::from_gray(48);
pub const TEXT: Color32 = Color32::from_gray(228);
pub const MUTED: Color32 = Color32::from_gray(138);
pub const ACCENT: Color32 = Color32::from_rgb(218, 165, 96);
pub const ON_ACCENT: Color32 = Color32::from_rgb(24, 18, 10);
pub const GOOD: Color32 = Color32::from_rgb(120, 184, 140);
pub const BAD: Color32 = Color32::from_rgb(224, 110, 100);

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    // La police de macOS, lue sur la machine ; sinon celle d'egui.
    if let Ok(bytes) = std::fs::read("/System/Library/Fonts/SFNS.ttf") {
        fonts.font_data.insert("system".into(), FontData::from_owned(bytes).into());
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "system".into());
    }
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    fonts
}

pub fn theme(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        use egui::{FontId, TextStyle};
        s.text_styles.insert(TextStyle::Body, FontId::proportional(13.0));
        s.text_styles.insert(TextStyle::Button, FontId::proportional(13.0));
        s.text_styles.insert(TextStyle::Small, FontId::proportional(11.0));
        s.text_styles.insert(TextStyle::Heading, FontId::proportional(17.0));
        let v = &mut s.visuals;
        v.panel_fill = PANEL;
        v.window_fill = CARD;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.window_corner_radius = CornerRadius::same(10);
        v.menu_corner_radius = CornerRadius::same(8);
        v.extreme_bg_color = BG;
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = Color32::from_gray(62);
        v.selection.stroke = Stroke::new(1.0, TEXT);
        v.hyperlink_color = ACCENT;
        let w = &mut v.widgets;
        for (state, fill) in [
            (&mut w.noninteractive, PANEL),
            (&mut w.inactive, CARD),
            (&mut w.hovered, HOVER),
            (&mut w.active, Color32::from_gray(56)),
            (&mut w.open, HOVER),
        ] {
            state.corner_radius = CornerRadius::same(6);
            state.weak_bg_fill = fill;
            state.bg_fill = fill;
            state.bg_stroke = Stroke::NONE;
            state.expansion = 0.0;
        }
        w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        // Les cases à cocher doivent rester visibles sur le fond.
        w.inactive.bg_fill = Color32::from_gray(52);
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(10.0, 4.0);
        s.spacing.interact_size.y = 26.0;
    });
}

pub fn frame(fill: Color32, x: i8, y: i8) -> egui::Frame {
    egui::Frame::new().fill(fill).inner_margin(Margin::symmetric(x, y))
}

/// Texte en demi-gras (la police système est à graisse variable).
pub fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).variation("wght", 600.0)
}

/// Petit titre de groupe.
pub fn caption(text: &str) -> RichText {
    strong(text).size(10.5).color(MUTED).extra_letter_spacing(0.6)
}

pub fn primary(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(strong(text).color(ON_ACCENT)).fill(ACCENT).min_size(vec2(0.0, 30.0))
}

/// Bouton réduit à une icône ; son nom apparaît au survol.
pub fn tool(ui: &mut egui::Ui, glyph: &str, name: &str, selected: bool, enabled: bool) -> egui::Response {
    let color = if selected { ACCENT } else { TEXT };
    let button = egui::Button::new(RichText::new(glyph).size(17.0).color(color))
        .min_size(vec2(30.0, 28.0))
        .frame_when_inactive(selected)
        .selected(selected);
    ui.add_enabled(enabled, button).on_hover_text(name).on_disabled_hover_text(name)
}

/// Laisse à droite la place de la barre de défilement, qui flotte sur le
/// contenu : elle ne passe plus sur les curseurs.
pub fn clear(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new().inner_margin(Margin { right: 10, ..Margin::ZERO }).show(ui, add);
}

/// Section qui se replie. Le point signale un réglage modifié, même replié.
pub fn section(ui: &mut egui::Ui, title: &str, open: bool, changed: bool, toggle: bool, add: impl FnOnce(&mut egui::Ui)) {
    let id = ui.make_persistent_id(title);
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, open);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    if response.clicked() || toggle {
        state.toggle(ui);
    }
    let painter = ui.painter();
    painter.hline(rect.x_range(), rect.top(), Stroke::new(1.0, LINE));
    let color = if response.hovered() { TEXT } else { MUTED };
    let caret = if state.is_open() { icon::CARET_DOWN } else { icon::CARET_RIGHT };
    let y = rect.center().y;
    painter.text(pos2(rect.left(), y), egui::Align2::LEFT_CENTER, caret, egui::FontId::proportional(11.0), color);
    let galley = egui::WidgetText::from(caption(title).color(color))
        .into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body);
    let width = galley.size().x;
    let painter = ui.painter();
    painter.galley(pos2(rect.left() + 18.0, y - galley.size().y / 2.0), galley, color);
    if changed {
        painter.circle_filled(pos2(rect.left() + 26.0 + width, y), 2.5, ACCENT);
    }
    state.show_body_unindented(ui, |ui| {
        add(ui);
        ui.add_space(8.0);
    });
}

pub enum Change {
    Same,
    Set(f32),
    Reset,
}

/// Curseur sur deux lignes. `value` vaut `None` tant que le réglage de prise de
/// vue (`shot`) est gardé ; un double-clic ou la flèche y revient.
pub fn slider(
    ui: &mut egui::Ui,
    label: &str,
    value: Option<f32>,
    shot: Option<f32>,
    (lo, hi): (f32, f32),
    step: f32,
    format: impl Fn(f32) -> String,
) -> Change {
    let mut change = Change::Same;
    // Peint à hauteur fixe : la flèche qui apparaît ne déplace pas le curseur.
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
    let font = egui::TextStyle::Body.resolve(ui.style());
    let color = if value.is_some() { TEXT } else { MUTED };
    ui.painter().text(row.left_center(), egui::Align2::LEFT_CENTER, label, font.clone(), color);
    let text = match value {
        Some(v) => format(v),
        None => shot.map_or_else(|| tr("as shot", "prise de vue").to_string(), &format),
    };
    let written = ui.painter().text(row.right_center(), egui::Align2::RIGHT_CENTER, text, font, color);
    if value.is_none() {
        ui.interact(written, ui.scope_id().with((label, "shot")), Sense::hover()).on_hover_text(tr("Setting used when shooting", "Réglage de la prise de vue"));
    } else {
        let at = egui::Rect::from_center_size(pos2(written.left() - 14.0, row.center().y), vec2(18.0, 18.0));
        let reset = ui.interact(at, ui.scope_id().with((label, "reset")), Sense::click());
        let color = if reset.hovered() { TEXT } else { MUTED };
        ui.painter().text(at.center(), egui::Align2::CENTER_CENTER, icon::ARROW_U_UP_LEFT, egui::FontId::proportional(12.0), color);
        if reset.on_hover_text(tr("Back to the as-shot setting", "Revenir au réglage de prise de vue")).clicked() {
            change = Change::Reset;
        }
    }
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::click_and_drag());
    let track = rect.shrink2(vec2(6.0, 0.0));
    let at = |v: f32| track.left() + (v.clamp(lo, hi) - lo) / (hi - lo) * track.width();
    let painter = ui.painter();
    let y = rect.center().y;
    painter.hline(track.x_range(), y, Stroke::new(2.0, LINE));
    let zero = at(0.0);
    painter.vline(zero, y - 3.0..=y + 3.0, Stroke::new(1.0, Color32::from_gray(80)));
    if let Some(v) = value.or(shot) {
        let x = at(v);
        let color = if value.is_some() { ACCENT } else { Color32::from_gray(96) };
        painter.hline(zero.min(x)..=zero.max(x), y, Stroke::new(2.0, color));
    }
    let knob = pos2(at(value.or(shot).unwrap_or(0.0)), y);
    let fill = if value.is_some() { TEXT } else { Color32::from_gray(96) };
    let radius = if response.hovered() || response.dragged() { 6.5 } else { 5.5 };
    painter.circle_filled(knob, radius, fill);
    if response.double_clicked() {
        change = Change::Reset;
    } else if (response.clicked() || response.dragged())
        && let Some(p) = response.interact_pointer_pos() {
            let v = lo + ((p.x - track.left()) / track.width()).clamp(0.0, 1.0) * (hi - lo);
            change = Change::Set(((v / step).round() * step).clamp(lo, hi));
        }
    change
}
