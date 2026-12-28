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

/// Relève (ou abaisse, `amount` négatif) la partie de la courbe au-delà de 0,35
/// en gardant ses deux bouts, sans jamais l'inverser.
fn bend(x: f32, amount: f32) -> f32 {
    const FROM: f32 = 0.35;
    if x <= FROM {
        return x;
    }
    let t = (x - FROM) / (1.0 - FROM);
    FROM + (1.0 - FROM) * (t + amount.clamp(-0.95, 2.5) * t * t * (1.0 - t))
}

/// Ce qui fait passer une image développée avec `from` à peu près à `to`.
/// `None` : rien à imiter, ou rien d'imitable.
pub fn look(shot: &Recipe, from: &Recipe, to: &Recipe) -> Option<Look> {
    if !same_film(shot, from, to) {
        return None;
    }
    let change = |field: fn(&Recipe) -> Option<i32>| (value(to, shot, field) - value(from, shot, field)) as f32;
    // L'exposition s'ajoute à la prise de vue : sans valeur, elle vaut zéro.
    let stops = (to.exposure.unwrap_or(0) - from.exposure.unwrap_or(0)) as f32 / 1000.0;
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
    if [stops, highlight, shadow, color] == [0.0; 4] && red == 1.0 && blue == 1.0 {
        return None;
    }

    let curves = [red, 1.0, blue].map(|balance| {
        let gain = 2.0_f32.powf(stops) * balance;
        std::array::from_fn(|i| {
            let mut light = (i as f32 / 255.0).powf(2.2) * gain;
            // Les blancs poussés s'écrasent en douceur, comme dans l'appareil.
            if gain > 1.0 && light > 0.8 {
                light = 0.8 + 0.2 * (1.0 - (-(light - 0.8) / 0.2).exp());
            }
            let mut x = light.clamp(0.0, 1.0).powf(1.0 / 2.2);
            x = bend(x, highlight * 0.22);
            // Les ombres, de même en partant du blanc : une valeur positive les creuse.
            x = 1.0 - bend(1.0 - x, shadow * 0.22);
            (x.clamp(0.0, 1.0) * 255.0).round() as u8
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
