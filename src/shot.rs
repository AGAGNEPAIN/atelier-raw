//! Les réglages de la prise de vue, lus dans le fichier sans l'appareil : la
//! « MakerNote » Fujifilm de l'Exif, traduite dans les codes d'une recette.

use crate::lang::tr;

use crate::recipe::{is_monochrome, Recipe, WB_KELVIN_CODE};
use std::collections::HashMap;

/// Les valeurs entières de la MakerNote : « FUJIFILM », position de la table,
/// puis des entrées de 12 octets (petit-boutiste, positions relatives).
fn tags(note: &[u8]) -> HashMap<u16, Vec<i64>> {
    let mut found = HashMap::new();
    let le = |at: usize, n: usize| -> Option<u32> {
        let b = note.get(at..at + n)?;
        Some(b.iter().rev().fold(0, |v, &x| v << 8 | x as u32))
    };
    if !note.starts_with(b"FUJIFILM") {
        return found;
    }
    let Some(table) = le(8, 4).map(|v| v as usize) else { return found };
    for i in 0..le(table, 2).unwrap_or(0) as usize {
        let at = table + 2 + 12 * i;
        let (Some(tag), Some(kind), Some(count)) = (le(at, 2), le(at + 2, 2), le(at + 4, 4)) else { break };
        let size = match kind {
            1 | 6 => 1,
            3 => 2,
            4 | 9 => 4,
            _ => continue,
        };
        let count = count.min(8) as usize;
        let start = if size * count <= 4 { at + 8 } else { le(at + 8, 4).unwrap_or(u32::MAX) as usize };
        let values: Option<Vec<i64>> = (0..count)
            .map(|n| {
                let v = le(start.checked_add(n * size)?, size)?;
                Some(match kind {
                    6 => v as u8 as i8 as i64,
                    9 => v as i32 as i64,
                    _ => v as i64,
                })
            })
            .collect();
        if let Some(values) = values {
            found.insert(tag as u16, values);
        }
    }
    found
}

fn pick(table: &[(i64, i32)], v: Option<i64>) -> Option<i32> {
    let v = v?;
    table.iter().find(|(k, _)| *k == v).map(|(_, code)| *code)
}

/// Les réglages enregistrés dans le fichier ; ce qui n'y figure pas reste `None`.
pub fn settings(note: &[u8]) -> Recipe {
    let t = tags(note);
    if t.is_empty() {
        return Recipe::default();
    }
    let one = |tag: u16| t.get(&tag).and_then(|v| v.first().copied());
    let saturation = one(0x1003);
    // Le noir et blanc est rangé avec la saturation, la couleur à part.
    let mono = pick(&[(0x300, 6), (0x301, 8), (0x302, 7), (0x303, 9), (0x310, 10), (0x500, 12), (0x501, 14), (0x502, 13), (0x503, 15)], saturation);
    let film = mono.or_else(|| {
        pick(
            &[(0, 1), (0x120, 3), (0x200, 2), (0x400, 2), (0x500, 5), (0x501, 4), (0x600, 11), (0x700, 16), (0x800, 17), (0x900, 18), (0xA00, 19), (0xB00, 20)],
            one(0x1401),
        )
    });
    let monochrome = film.is_some_and(is_monochrome);
    let strength = |tag| pick(&[(0, 1), (32, 2), (64, 3)], one(tag));
    let grain = match (one(0x1047), one(0x104C)) {
        (Some(0), _) => Some(1),
        (Some(32), Some(16)) => Some(2),
        (Some(64), Some(16)) => Some(3),
        (Some(32), Some(32)) => Some(4),
        (Some(64), Some(32)) => Some(5),
        _ => None,
    };
    let wb = pick(
        &[(0, 2), (1, 32800), (2, 32801), (0x100, 4), (0x200, 32774), (0x300, 32769), (0x301, 32770), (0x302, 32771), (0x400, 6), (0x600, 8), (0xF00, 32776), (0xF01, 32777), (0xF02, 32778), (0xFF0, 32775)],
        one(0x1002),
    );
    let fine = t.get(&0x100A).filter(|v| v.len() == 2);
    // Les tonalités sont en seizièmes, de signe opposé.
    let tone = |tag| one(tag).map(|v| (-v * 10 / 16) as i32);
    Recipe {
        film,
        dr: one(0x1403).or_else(|| one(0x140B)).map(|v| v as i32).filter(|v| matches!(v, 100 | 200 | 400)),
        grain,
        chrome: strength(0x1048),
        chrome_blue: strength(0x104E),
        wb,
        wb_r: fine.map(|v| (v[0] / 20) as i32),
        wb_b: fine.map(|v| (v[1] / 20) as i32),
        wb_kelvin: one(0x1005).filter(|_| wb == Some(WB_KELVIN_CODE)).map(|v| v as i32),
        highlight: tone(0x1041),
        shadow: tone(0x1040),
        color: pick(&[(0, 0), (0x80, 10), (0x100, 20), (0xC0, 30), (0xE0, 40), (0x180, -10), (0x400, -20), (0x4C0, -30), (0x4E0, -40)], saturation)
            .filter(|_| !monochrome),
        sharpness: pick(&[(0, -40), (1, -30), (2, -20), (0x82, -10), (3, 0), (0x84, 10), (4, 20), (5, 30), (6, 40)], one(0x1001)),
        clarity: one(0x100F).map(|v| (v / 100) as i32),
        mono_wc: one(0x1049).map(|v| v as i32 * 10).filter(|_| monochrome),
        mono_mg: one(0x104B).map(|v| v as i32 * 10).filter(|_| monochrome),
        nr: pick(
            &[(0x2E0, 0x8000), (0x2C0, 0x7000), (0x200, 0x4000), (0x280, 0x3000), (0, 0x2000), (0x180, 0x1000), (0x100, 0), (0x1C0, 0x6000), (0x1E0, 0x5000)],
            one(0x100E),
        ),
        ..Recipe::default()
    }
}

/// Les réglages d'une recette qui ne sont pas ceux de la photo. Ce que l'un
/// des deux n'indique pas n'est pas comparé.
pub fn differences(shot: &Recipe, recipe: &Recipe) -> Vec<&'static str> {
    let pairs = [
        (tr("simulation", "simulation"), shot.film, recipe.film),
        (tr("dynamic range", "plage dynamique"), shot.dr, recipe.dr),
        (tr("grain", "grain"), shot.grain, recipe.grain),
        (tr("color chrome", "couleur chrome"), shot.chrome, recipe.chrome),
        (tr("chrome blue", "chrome bleu"), shot.chrome_blue, recipe.chrome_blue),
        (tr("white balance", "balance"), shot.wb, recipe.wb),
        (tr("red shift", "décalage rouge"), shot.wb_r, recipe.wb_r),
        (tr("blue shift", "décalage bleu"), shot.wb_b, recipe.wb_b),
        (tr("temperature", "température"), shot.wb_kelvin, recipe.wb_kelvin),
        (tr("highlights", "hautes lumières"), shot.highlight, recipe.highlight),
        (tr("shadows", "ombres"), shot.shadow, recipe.shadow),
        (tr("color", "couleur"), shot.color, recipe.color),
        (tr("sharpness", "netteté"), shot.sharpness, recipe.sharpness),
        (tr("clarity", "clarté"), shot.clarity, recipe.clarity),
        (tr("warm / cool", "chaud / froid"), shot.mono_wc, recipe.mono_wc),
        (tr("magenta / green", "magenta / vert"), shot.mono_mg, recipe.mono_mg),
        (tr("noise reduction", "réduction du bruit"), shot.nr, recipe.nr),
    ];
    pairs.into_iter().filter(|(_, a, b)| a.is_some() && b.is_some() && a != b).map(|(name, ..)| name).collect()
}

/// La recette la plus proche de la prise de vue : sa place dans la liste et ce
/// qui diffère. Rien au-delà de deux écarts, ni pour une autre simulation.
pub fn closest<'a>(shot: &Recipe, recipes: impl Iterator<Item = &'a Recipe>) -> Option<(usize, Vec<&'static str>)> {
    if shot.film.is_none() {
        return None;
    }
    recipes
        .enumerate()
        .filter(|(_, r)| r.film == shot.film)
        .map(|(i, r)| (i, differences(shot, r)))
        .filter(|(_, d)| d.len() <= 2)
        .min_by_key(|(_, d)| d.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une MakerNote d'entiers de 4 octets.
    fn note(entries: &[(u16, u16, &[i32])]) -> Vec<u8> {
        let mut out = b"FUJIFILM\x0c\0\0\0".to_vec();
        out.extend((entries.len() as u16).to_le_bytes());
        let mut data = Vec::new();
        let data_at = 14 + entries.len() * 12;
        for &(tag, kind, values) in entries {
            out.extend(tag.to_le_bytes());
            out.extend(kind.to_le_bytes());
            out.extend((values.len() as u32).to_le_bytes());
            let size = if kind == 3 { 2 } else { 4 };
            let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()[..size].to_vec()).collect();
            if bytes.len() <= 4 {
                out.extend(&bytes);
                out.extend(std::iter::repeat_n(0, 4 - bytes.len()));
            } else {
                out.extend(((data_at + data.len()) as u32).to_le_bytes());
                data.extend(bytes);
            }
        }
        out.extend(data);
        out
    }

    #[test]
    fn shot_settings_are_read_and_matched() {
        // Valeurs relevées sur un RAF de X-T4.
        let shot = settings(&note(&[
            (0x1401, 3, &[0x600]),
            (0x1003, 3, &[0x100]),
            (0x100A, 9, &[40, -80]),
            (0x1040, 9, &[16]),
            (0x1041, 9, &[-8]),
            (0x1047, 9, &[32]),
            (0x104C, 3, &[16]),
        ]));
        assert_eq!((shot.film, shot.color, shot.grain), (Some(11), Some(20), Some(2)));
        assert_eq!((shot.wb_r, shot.wb_b, shot.shadow, shot.highlight), (Some(2), Some(-4), Some(-10), Some(5)));
        let other = Recipe { film: Some(1), ..shot.clone() };
        let near = Recipe { shadow: Some(20), ..shot.clone() };
        let found = closest(&shot, [&other, &near].into_iter());
        assert_eq!(found, Some((1, vec!["shadows"])));
        assert_eq!(settings(b"autre chose"), Recipe::default());
    }
}
