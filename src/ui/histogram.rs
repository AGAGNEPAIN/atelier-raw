//! L'histogramme de l'image affichée, telle qu'elle est recadrée.

use crate::lang::tr;

use super::style::{self, icon, BG, MUTED};
use super::viewer::source_uv;
use crate::analysis::Histogram;
use crate::app::App;
use egui::{pos2, vec2, Color32, Rect, RichText, Sense};

/// Points lus dans l'image, en largeur et en hauteur.
const SAMPLES: (usize, usize) = (240, 160);

fn measure(app: &App) -> Option<Histogram> {
    let path = app.current_path()?;
    let edit = app.edit_of(&path);
    let layered = app.layers.sample(&path).filter(|_| !app.show_before);
    let sample = match layered {
        Some(sample) => sample,
        None => app.displayed()?.sample.as_ref()?,
    };
    let [w, h] = sample.resolution();
    let mut histogram = Histogram::default();
    for j in 0..SAMPLES.1 {
        for i in 0..SAMPLES.0 {
            let u = edit.frame.x + (i as f32 + 0.5) / SAMPLES.0 as f32 * edit.frame.w;
            let v = edit.frame.y + (j as f32 + 0.5) / SAMPLES.1 as f32 * edit.frame.h;
            let at = source_uv(vec2(w as f32, h as f32), &edit, u, v);
            let x = ((at.x * w as f32) as usize).min(w - 1);
            let y = ((at.y * h as f32) as usize).min(h - 1);
            histogram.add(sample.pixels()[y * w + x]);
        }
    }
    Some(histogram)
}

/// `auto` : proposer aussi le réglage automatique.
pub fn show(app: &mut App, ui: &mut egui::Ui, auto: bool) {
    // Vide pendant le chargement, pour que le panneau ne saute pas.
    let histogram = measure(app).unwrap_or_default();
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 72.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, BG);
    let inside = rect.shrink2(vec2(4.0, 3.0));
    // Les pics du noir et du blanc purs n'écrasent pas le reste.
    let top = histogram.channels.iter().flat_map(|c| &c[1..255]).copied().max().unwrap_or(0).max(1) as f32;
    let step = inside.width() / 256.0;
    // Couleurs ajoutées : les trois couches qui se recouvrent donnent du gris.
    let colors = [(150, 40, 40), (40, 140, 60), (40, 80, 170)];
    for (channel, (r, g, b)) in histogram.channels.iter().zip(colors) {
        let color = Color32::from_rgba_premultiplied(r, g, b, 0);
        for (level, &n) in channel.iter().enumerate() {
            if n == 0 {
                continue;
            }
            let height = (n as f32 / top).min(1.0) * inside.height();
            let x = inside.left() + level as f32 * step;
            painter.rect_filled(Rect::from_min_max(pos2(x, inside.bottom() - height), pos2(x + step + 0.3, inside.bottom())), 0.0, color);
        }
    }
    let (burnt, blocked) = histogram.clipped();
    ui.horizontal(|ui| {
        let amount = |name: &str, v: f32, color: Color32| {
            let mut text = format!("{name} {v:.1} %");
            if crate::lang::french() {
                text = text.replace('.', ",");
            }
            RichText::new(text).size(11.0).color(if v >= 0.1 { color } else { MUTED })
        };
        ui.label(amount(tr("Shadows lost", "Bouché"), blocked, Color32::from_rgb(110, 160, 255)));
        ui.label(amount(tr("Highlights lost", "Brûlé"), burnt, Color32::from_rgb(240, 110, 100)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if style::tool(ui, icon::WARNING, tr("Warning on the picture: red = blown highlights, blue = crushed shadows (J)", "Alerte sur l'image : rouge = brûlé, bleu = bouché (J)"), app.display.clipping, true).clicked() {
                app.display.clipping = !app.display.clipping;
                app.save_display();
            }
        });
    });
    if !auto {
        ui.add_space(6.0);
        return;
    }
    let targets = app.auto_targets().len();
    let text = match targets {
        0 | 1 => tf!("{}  Auto adjust", "{}  Réglage auto", icon::MAGIC_WAND),
        n => tf!("{}  Auto adjust {n} photos", "{}  Réglage auto de {n} photos", icon::MAGIC_WAND),
    };
    let button = egui::Button::new(text).min_size(vec2(ui.available_width(), 28.0));
    let why = if targets == 0 { tr("Select a RAW photo", "Sélectionnez une photo RAW") } else { tr("Connect the camera in RAW conversion mode", "Branchez l'appareil en mode conversion RAW") };
    if ui
        .add_enabled(targets > 0 && app.camera.ready, button)
        .on_hover_text(tr("Corrects exposure, highlights and shadows (⌘U)", "Corrige exposition, hautes lumières et ombres (⌘U)"))
        .on_disabled_hover_text(why)
        .clicked()
    {
        app.auto_adjust();
    }
    ui.add_space(6.0);
}
