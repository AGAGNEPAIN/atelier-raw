//! Le réglage automatique : lire les tons d'un rendu, et corriger exposition,
//! hautes lumières et ombres. Les seuils sont des repères usuels de
//! photographie.

use crate::analysis::{BLOCKED, BURNT};
use crate::edit::{self, Edit};

/// Gris moyen visé, et la plage où l'on ne touche pas à la luminosité.
const MEDIAN_TARGET: f32 = 112.0;
const MEDIAN_RANGE: (f32, f32) = (90.0, 140.0);
/// En dessous, l'image n'a pas de vrais blancs ; au-dessus, pas de vrais noirs.
const WHITE_POINT: f32 = 215.0;
const BLACK_POINT: f32 = 30.0;
/// Parts tolérées de zones brûlées et bouchées, en pour cent.
const BURNT_ALLOWED: f32 = 0.5;
const BLOCKED_ALLOWED: f32 = 1.5;
/// Écart maximal ajouté aux tons de la recette, en dixièmes : elle reste reconnaissable.
const TONE_REACH: i32 = 15;
/// Limites de l'appareil : exposition en tiers d'IL, tons en dixièmes.
const EXPOSURE_THIRDS: (i32, i32) = (-6, 9);
const TONE_RANGE: (i32, i32) = (-20, 40);

#[derive(Clone, Copy, Debug)]
pub struct Tones {
    /// Luminosité (0 à 255) : médiane, 1 % le plus sombre, 1 % le plus clair.
    pub median: f32,
    pub low: f32,
    pub high: f32,
    /// En pour cent.
    pub burnt: f32,
    pub blocked: f32,
}

/// Ce qu'il y a à redire : 0 = rien.
pub fn penalty(t: &Tones) -> f32 {
    let over = |v: f32, limit: f32| (v - limit).max(0.0);
    over(t.burnt, BURNT_ALLOWED) * 1.5
        + over(t.blocked, BLOCKED_ALLOWED)
        + over(MEDIAN_RANGE.0, t.median) / 8.0
        + over(t.median, MEDIAN_RANGE.1) / 8.0
        + over(WHITE_POINT, t.high) / 15.0
        + over(t.low, BLACK_POINT) / 10.0
}

/// Les tons de la partie recadrée d'un rendu.
pub fn measure(jpeg: &[u8], edit: &Edit) -> Result<Tones, String> {
    let img = crate::raf::decode_upright(jpeg)?.thumbnail(600, 600);
    let img = edit::crop(&edit::rotate(img, edit), edit.frame).to_rgb8();
    Ok(tones(img.pixels().map(|p| p.0)))
}

fn tones(pixels: impl Iterator<Item = [u8; 3]>) -> Tones {
    let mut levels = [0u32; 256];
    let (mut total, mut burnt, mut blocked) = (0u32, 0u32, 0u32);
    for [r, g, b] in pixels {
        let light = 0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32;
        levels[(light.round() as usize).min(255)] += 1;
        total += 1;
        burnt += u32::from(r.max(g).max(b) >= BURNT);
        blocked += u32::from(r.max(g).max(b) <= BLOCKED);
    }
    let at = |share: f32| {
        let wanted = (total as f32 * share) as u32;
        let mut seen = 0;
        levels.iter().position(|&n| {
            seen += n;
            seen > wanted
        })
        .unwrap_or(255) as f32
    };
    let percent = |n: u32| n as f32 * 100.0 / total.max(1) as f32;
    Tones { median: at(0.5), low: at(0.01), high: at(0.99), burnt: percent(burnt), blocked: percent(blocked) }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Values {
    /// Exposition en tiers d'IL.
    pub exposure: i32,
    /// En dixièmes. Négatif : hautes lumières adoucies, ombres débouchées.
    pub highlight: i32,
    pub shadow: i32,
}

/// Les valeurs à essayer après avoir vu `t`, rendu avec `now` ; `start` sont
/// celles d'avant le réglage automatique.
pub fn propose(t: &Tones, now: Values, start: Values) -> Values {
    let mut v = now;
    let burning = t.burnt > BURNT_ALLOWED;
    // Exposition : ramener une image trop sombre ou trop claire vers le gris moyen.
    let dark = t.median < MEDIAN_RANGE.0;
    let light = t.median > MEDIAN_RANGE.1;
    let thirds = if dark || light {
        // Écart en IL (la courbe des JPEG est proche d'un gamma 2,2), corrigé aux deux tiers.
        let ev = 2.2 * (MEDIAN_TARGET / t.median.max(8.0)).log2() * 0.66;
        (ev.clamp(-1.0, 1.34) * 3.0).round() as i32
    } else if t.burnt > 4.0 {
        -2
    } else if t.burnt > 1.5 {
        -1
    } else if t.high < WHITE_POINT && !burning {
        1
    } else {
        0
    };
    // Ne pas éclaircir une image qui brûle déjà beaucoup.
    let thirds = if thirds > 0 && t.burnt > 3.0 { 0 } else { thirds };
    v.exposure = (v.exposure + thirds).clamp(EXPOSURE_THIRDS.0, EXPOSURE_THIRDS.1);

    let tone = |value: i32, change: i32, start: i32| {
        (value + change)
            .clamp(start - TONE_REACH, start + TONE_REACH)
            .clamp(TONE_RANGE.0.min(start), TONE_RANGE.1.max(start))
    };
    if burning {
        v.highlight = tone(v.highlight, if t.burnt > 3.0 { -10 } else { -5 }, start.highlight);
    } else if t.high < WHITE_POINT && thirds <= 0 {
        v.highlight = tone(v.highlight, 5, start.highlight);
    }
    if t.blocked > BLOCKED_ALLOWED {
        v.shadow = tone(v.shadow, if t.blocked > 6.0 { -10 } else { -5 }, start.shadow);
    } else if t.low > BLACK_POINT {
        v.shadow = tone(v.shadow, 5, start.shadow);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Values = Values { exposure: 0, highlight: 0, shadow: 0 };

    fn gray(from: u8, to: u8) -> Tones {
        tones((0..1000u32).map(|i| [from + (i * (to - from) as u32 / 999) as u8; 3]))
    }

    #[test]
    fn a_balanced_image_is_left_alone() {
        let t = gray(5, 235);
        assert_eq!(penalty(&t), 0.0, "{t:?}");
        assert_eq!(propose(&t, START, START), START);
    }

    #[test]
    fn dark_burnt_and_blocked_images_are_corrected() {
        let dark = gray(3, 110);
        assert!(propose(&dark, START, START).exposure >= 2);
        let burnt = gray(60, 255);
        let burnt = Tones { burnt: 6.0, ..burnt };
        let v = propose(&burnt, START, START);
        assert!(v.exposure < 0 && v.highlight < 0, "{v:?}");
        let blocked = Tones { blocked: 8.0, ..gray(0, 235) };
        assert_eq!(propose(&blocked, START, START).shadow, -10);
    }

    #[test]
    fn the_recipe_tones_only_move_so_far() {
        let start = Values { shadow: 30, ..START };
        let blocked = Tones { blocked: 20.0, ..gray(0, 235) };
        let mut v = start;
        for _ in 0..5 {
            v = propose(&blocked, v, start);
        }
        assert_eq!(v.shadow, 15);
    }
}
