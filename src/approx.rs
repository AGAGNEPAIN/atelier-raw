//! Une imitation instantanée de quelques réglages, le temps que l'appareil
//! développe : exposition, hautes lumières, ombres, couleur et balance des
//! blancs. Le reste (simulation, grain, clarté…) n'est pas imité.

use crate::recipe::{Recipe, WB_KELVIN_CODE, is_monochrome};

/// Ce qu'il faut faire à une image déjà développée.
#[derive(Clone, PartialEq, Debug)]
pub struct Look {
    /// Courbe de chaque couleur : rouge, vert, bleu.
    pub curves: [[u8; 256]; 3],
    pub saturation: f32,
}

/// La valeur qu'aura la photo : celle de la recette, sinon celle de la prise de vue.
fn value(r: &Recipe, shot: &Recipe, field: fn(&Recipe) -> Option<i32>) -> i32 {
    field(r).or_else(|| field(shot)).unwrap_or(0)
}

/// Vrai si les deux réglages ont la même simulation : sans elle, imiter le
/// reste n'aurait pas de sens.
pub fn same_film(shot: &Recipe, a: &Recipe, b: &Recipe) -> bool {
    value(a, shot, |r| r.film) == value(b, shot, |r| r.film)
}

/// Une courbe mesurée : la sortie pour les entrées 0, 8, 16… 248 et 255.
type Curve = [u8; 33];

// Mesurées sur les rendus d'un X-T4 (trois photos, deux simulations), comparés
// pixel à pixel au rendu sans changement ; elles s'accordent à deux niveaux près.
const E_M2: Curve = [
    0, 2, 4, 5, 7, 9, 11, 14, 18, 21, 25,
    29, 33, 38, 43, 48, 53, 58, 64, 70, 77, 84,
    90, 97, 104, 112, 119, 125, 135, 146, 156, 166, 176,
];
const E_M1: Curve = [
    0, 4, 7, 11, 15, 19, 25, 30, 36, 42, 48,
    54, 61, 67, 73, 80, 87, 93, 100, 107, 115, 124,
    131, 140, 150, 159, 167, 171, 183, 194, 206, 218, 230,
];
const E_M067: Curve = [
    0, 5, 9, 14, 19, 25, 31, 37, 44, 51, 57,
    64, 71, 78, 85, 92, 99, 106, 113, 121, 129, 138,
    146, 155, 164, 173, 180, 187, 197, 207, 217, 227, 237,
];
const E_M033: Curve = [
    0, 6, 12, 19, 25, 32, 39, 47, 54, 61, 69,
    76, 84, 91, 98, 106, 113, 121, 129, 137, 145, 154,
    162, 170, 179, 187, 195, 203, 212, 221, 230, 239, 248,
];
const E_P033: Curve = [
    1, 11, 21, 30, 40, 49, 57, 66, 75, 84, 92,
    101, 109, 118, 126, 135, 143, 151, 159, 167, 174, 182,
    189, 197, 204, 212, 220, 227, 235, 242, 250, 255, 255,
];
const E_P067: Curve = [
    2, 14, 27, 38, 49, 59, 68, 78, 88, 97, 106,
    115, 124, 134, 142, 150, 158, 167, 175, 182, 189, 196,
    203, 210, 217, 224, 231, 238, 245, 252, 255, 255, 255,
];
const E_P1: Curve = [
    4, 20, 34, 47, 59, 70, 81, 91, 101, 111, 121,
    131, 140, 150, 158, 166, 174, 182, 190, 197, 203, 209,
    215, 221, 228, 234, 240, 248, 254, 255, 255, 255, 255,
];
const E_P2: Curve = [
    16, 39, 62, 80, 96, 110, 122, 134, 146, 157, 167,
    177, 186, 194, 201, 208, 215, 221, 227, 231, 234, 237,
    240, 245, 249, 253, 255, 255, 255, 255, 255, 255, 255,
];
const E_P3: Curve = [
    40, 69, 98, 120, 139, 155, 168, 180, 190, 199, 207,
    215, 222, 228, 233, 237, 242, 246, 248, 249, 251, 253,
    254, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
];
const HIGHLIGHT_LESS: Curve = [
    0, 8, 16, 24, 32, 40, 48, 56, 64, 72, 80,
    88, 96, 104, 112, 120, 127, 135, 143, 151, 158, 164,
    170, 178, 185, 192, 201, 211, 217, 224, 230, 236, 242,
];
const HIGHLIGHT_MORE: Curve = [
    0, 8, 16, 24, 32, 40, 48, 56, 64, 72, 80,
    88, 96, 104, 113, 122, 130, 139, 148, 157, 169, 182,
    195, 204, 213, 221, 227, 232, 244, 252, 255, 255, 255,
];
const SHADOW_MORE: Curve = [
    0, 1, 3, 6, 9, 13, 20, 27, 35, 43, 51,
    60, 71, 84, 95, 104, 113, 123, 135, 146, 158, 167,
    176, 184, 192, 200, 208, 216, 224, 232, 240, 248, 255,
];

/// L'exposition mesurée, en diaphragmes ; entre deux mesures, on interpole.
const EXPOSURES: [(f32, Option<&Curve>); 10] = [
    (-2.0, Some(&E_M2)),
    (-1.0, Some(&E_M1)),
    (-2.0 / 3.0, Some(&E_M067)),
    (-1.0 / 3.0, Some(&E_M033)),
    (0.0, None),
    (1.0 / 3.0, Some(&E_P033)),
    (2.0 / 3.0, Some(&E_P067)),
    (1.0, Some(&E_P1)),
    (2.0, Some(&E_P2)),
    (3.0, Some(&E_P3)),
];

fn at(curve: Option<&Curve>, x: f32) -> f32 {
    let Some(curve) = curve else { return x };
    let i = ((x / 8.0) as usize).min(31);
    let (from, to) = (i as f32 * 8.0, ((i + 1) as f32 * 8.0).min(255.0));
    curve[i] as f32 + (curve[i + 1] as f32 - curve[i] as f32) * ((x - from) / (to - from)).clamp(0.0, 1.0)
}

/// La courbe d'une exposition : ce qu'elle fait d'une image développée à zéro.
fn exposed(stops: f32) -> [f32; 256] {
    let stops = stops.clamp(EXPOSURES[0].0, EXPOSURES[9].0);
    let i = (EXPOSURES.iter().position(|e| e.0 >= stops).unwrap_or(9)).max(1);
    let ((a, low), (b, high)) = (EXPOSURES[i - 1], EXPOSURES[i]);
    let t = (stops - a) / (b - a);
    std::array::from_fn(|x| at(low, x as f32) * (1.0 - t) + at(high, x as f32) * t)
}

/// Sans jamais redescendre : une courbe qui s'inverserait troublerait l'image.
fn rising(mut curve: [f32; 256]) -> [f32; 256] {
    let mut highest = 0.0_f32;
    for v in &mut curve {
        highest = highest.max(v.clamp(0.0, 255.0));
        *v = highest;
    }
    curve
}

/// La valeur qui donne `y` par cette courbe.
fn inverse(curve: &[f32; 256], y: f32) -> f32 {
    let i = curve.partition_point(|&v| v < y);
    match i {
        0 => 0.0,
        256 => 255.0,
        _ => (i - 1) as f32 + (y - curve[i - 1]) / (curve[i] - curve[i - 1]),
    }
}

fn read(curve: &[f32; 256], x: f32) -> f32 {
    let i = (x as usize).min(254);
    curve[i] + (curve[i + 1] - curve[i]) * (x - i as f32).clamp(0.0, 1.0)
}

/// Le déplacement mesuré pour `measured` crans, porté à `amount` crans.
fn moved(curve: &Curve, amount: f32, measured: f32) -> [f32; 256] {
    rising(std::array::from_fn(|i| i as f32 + (at(Some(curve), i as f32) - i as f32) * amount / measured))
}

/// Ce qui fait passer une image développée avec `from` à peu près à `to`.
/// `None` : rien à imiter, ou rien d'imitable.
pub fn look(shot: &Recipe, from: &Recipe, to: &Recipe) -> Option<Look> {
    if !same_film(shot, from, to) {
        return None;
    }
    let change = |field: fn(&Recipe) -> Option<i32>| (value(to, shot, field) - value(from, shot, field)) as f32;
    // L'exposition s'ajoute à la prise de vue : sans valeur, elle vaut zéro.
    let stops = |r: &Recipe| r.exposure.unwrap_or(0) as f32 / 1000.0;
    let (before, after) = (stops(from), stops(to));
    let highlight = change(|r| r.highlight) / 10.0;
    let shadow = change(|r| r.shadow) / 10.0;
    let mono = is_monochrome(value(to, shot, |r| r.film));
    let color = if mono { 0.0 } else { change(|r| r.color) / 10.0 };

    // La balance des blancs n'est imitée qu'à mode égal.
    let mode = value(to, shot, |r| r.wb);
    let (mut red, mut blue) = (1.0_f32, 1.0_f32);
    if mode == value(from, shot, |r| r.wb) {
        red = 1.035_f32.powf(change(|r| r.wb_r));
        blue = 1.035_f32.powf(change(|r| r.wb_b));
        let kelvin = |r| value(r, shot, |r| r.wb_kelvin);
        if mode == WB_KELVIN_CODE && kelvin(from) > 0 && kelvin(to) > 0 {
            // Plus de kelvins demandés : une image plus chaude.
            let warmer = 1e6 / kelvin(from) as f32 - 1e6 / kelvin(to) as f32;
            red *= (warmer * 0.002).exp();
            blue *= (-warmer * 0.002).exp();
        }
    }
    if [after - before, highlight, shadow, color] == [0.0; 4] && red == 1.0 && blue == 1.0 {
        return None;
    }

    // De l'image de départ à celle sans exposition, puis à l'exposition voulue.
    let exposure = (after != before).then(|| (rising(exposed(before)), rising(exposed(after))));
    let lights = match highlight {
        h if h > 0.0 => Some(moved(&HIGHLIGHT_MORE, h, 3.0)),
        h if h < 0.0 => Some(moved(&HIGHLIGHT_LESS, (-h).min(3.0), 1.0)),
        _ => None,
    };
    // Éclaircir les ombres défait ce que les creuser aurait fait.
    let shadows = (shadow != 0.0).then(|| (moved(&SHADOW_MORE, shadow.abs(), 4.0), shadow > 0.0));

    let curves = [red, 1.0, blue].map(|balance| {
        std::array::from_fn(|i| {
            let mut x = i as f32;
            if balance != 1.0 {
                x = (255.0 * ((x / 255.0).powf(2.2) * balance).min(1.0).powf(1.0 / 2.2)).min(255.0);
            }
            if let Some((before, after)) = &exposure {
                x = read(after, inverse(before, x));
            }
            if let Some(lights) = &lights {
                x = read(lights, x);
            }
            if let Some((curve, deeper)) = &shadows {
                x = if *deeper { read(curve, x) } else { inverse(curve, x) };
            }
            x.clamp(0.0, 255.0).round() as u8
        })
    });
    Some(Look { curves, saturation: (1.0 + 0.09 * color).clamp(0.0, 2.0) })
}

impl Look {
    pub fn apply(&self, pixel: [u8; 3]) -> [u8; 3] {
        let [r, g, b] = [0, 1, 2].map(|c| self.curves[c][pixel[c] as usize]);
        if self.saturation == 1.0 {
            return [r, g, b];
        }
        let grey = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
        [r, g, b].map(|v| (grey + (v as f32 - grey) * self.saturation).round().clamp(0.0, 255.0) as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_setting_moves_the_picture_the_right_way() {
        let shot = Recipe { film: Some(1), ..Default::default() };
        let none = Recipe::default();
        let grey = |r: Recipe| look(&shot, &none, &r).unwrap().apply([180, 180, 180]);
        assert!(grey(Recipe { exposure: Some(1000), ..Default::default() })[0] > 200);
        assert!(grey(Recipe { highlight: Some(-20), ..Default::default() })[0] < 180);
        let dark = look(&shot, &none, &Recipe { shadow: Some(20), ..Default::default() }).unwrap();
        assert!(dark.apply([60; 3])[0] < 60 && dark.apply([255; 3])[0] == 255);
        let warm = grey(Recipe { wb_r: Some(5), ..Default::default() });
        assert!(warm[0] > warm[2]);
        // Les courbes ne s'inversent jamais, même aux extrêmes.
        let extreme = look(&shot, &none, &Recipe { highlight: Some(40), shadow: Some(40), ..Default::default() }).unwrap();
        assert!(extreme.curves[0].windows(2).all(|w| w[0] <= w[1]));
        // Autre simulation, ou rien de changé : pas d'imitation.
        assert!(look(&shot, &none, &Recipe { film: Some(2), exposure: Some(1000), ..Default::default() }).is_none());
        assert!(look(&shot, &none, &Recipe { grain: Some(3), ..Default::default() }).is_none());
    }
}
