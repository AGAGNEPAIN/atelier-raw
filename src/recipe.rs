//! Une recette : les réglages de développement, avec les codes de l'appareil.
//! `None` = garder le réglage de prise de vue.

use crate::lang::tr;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Default, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Recipe {
    pub name: String,
    pub film: Option<i32>,
    /// 100, 200 ou 400.
    pub dr: Option<i32>,
    /// Priorité plage dynamique.
    pub dr_priority: Option<i32>,
    /// Code combiné force + taille.
    pub grain: Option<i32>,
    pub chrome: Option<i32>,
    pub chrome_blue: Option<i32>,
    pub smooth_skin: Option<i32>,
    pub wb: Option<i32>,
    pub wb_r: Option<i32>,
    pub wb_b: Option<i32>,
    pub wb_kelvin: Option<i32>,
    /// Les tonalités sont en dixièmes (15 = +1,5).
    pub highlight: Option<i32>,
    pub shadow: Option<i32>,
    pub color: Option<i32>,
    pub sharpness: Option<i32>,
    pub clarity: Option<i32>,
    pub mono_wc: Option<i32>,
    pub mono_mg: Option<i32>,
    /// Code de réduction du bruit.
    pub nr: Option<i32>,
    pub color_space: Option<i32>,
    /// Exposition en millièmes d'IL.
    pub exposure: Option<i32>,
}

impl Recipe {
    pub fn is_empty(&self) -> bool {
        Recipe { name: String::new(), ..self.clone() } == Recipe::default()
    }

    /// Résumé d'une ligne.
    /// Même rendu, sans compter le nom ni l'exposition propre à chaque photo.
    pub fn same_look(&self, other: &Recipe) -> bool {
        let bare = |r: &Recipe| Recipe { name: String::new(), exposure: None, ..r.clone() };
        bare(self) == bare(other)
    }

    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if let Some(f) = self.film {
            parts.push(label(FILMS, f).to_string());
        }
        if let Some(d) = self.dr {
            parts.push(format!("DR{d}"));
        }
        if let Some(g) = self.grain.filter(|&g| g != 1) {
            parts.push(format!("Grain {}", label(GRAINS, g).to_lowercase()));
        }
        if let Some(wb) = self.wb {
            parts.push(label(WHITE_BALANCES, wb).to_string());
        }
        parts.join(" · ")
    }
}

/// Code de l'appareil, nom anglais, nom français.
pub type Choices = &'static [(i32, &'static str, &'static str)];

pub const FILMS: Choices = &[
    (1, "Provia / Standard", "Provia / Standard"),
    (2, "Velvia / Vivid", "Velvia / Vive"),
    (3, "Astia / Soft", "Astia / Douce"),
    (11, "Classic Chrome", "Classic Chrome"),
    (20, "Reala Ace", "Reala Ace"),
    (4, "PRO Neg. Hi", "PRO Neg. Hi"),
    (5, "PRO Neg. Std", "PRO Neg. Std"),
    (17, "Classic Neg.", "Classic Neg."),
    (19, "Nostalgic Neg.", "Nostalgic Neg."),
    (16, "Eterna / Cinema", "Eterna / Cinéma"),
    (18, "Eterna Bleach Bypass", "Eterna Bleach Bypass"),
    (12, "Acros", "Acros"),
    (13, "Acros + yellow filter", "Acros + filtre jaune"),
    (14, "Acros + red filter", "Acros + filtre rouge"),
    (15, "Acros + green filter", "Acros + filtre vert"),
    (6, "Monochrome", "Monochrome"),
    (7, "Monochrome + yellow filter", "Monochrome + filtre jaune"),
    (8, "Monochrome + red filter", "Monochrome + filtre rouge"),
    (9, "Monochrome + green filter", "Monochrome + filtre vert"),
    (10, "Sepia", "Sépia"),
];

pub const DYNAMIC_RANGES: Choices = &[(100, "DR100", "DR100"), (200, "DR200", "DR200"), (400, "DR400", "DR400")];

pub const GRAINS: Choices = &[
    (1, "Off", "Sans"),
    (2, "Weak, small", "Faible, petit"),
    (3, "Strong, small", "Fort, petit"),
    (4, "Weak, large", "Faible, gros"),
    (5, "Strong, large", "Fort, gros"),
];

pub const STRENGTHS: Choices = &[(1, "Off", "Sans"), (2, "Weak", "Faible"), (3, "Strong", "Fort")];

pub const WHITE_BALANCES: Choices = &[
    (2, "Auto", "Auto"),
    (32800, "Auto, white priority", "Auto priorité blanc"),
    (32801, "Auto, ambience priority", "Auto priorité ambiance"),
    (4, "Daylight", "Lumière du jour"),
    (32774, "Shade", "Ombre"),
    (32769, "Fluorescent 1", "Fluorescent 1"),
    (32770, "Fluorescent 2", "Fluorescent 2"),
    (32771, "Fluorescent 3", "Fluorescent 3"),
    (6, "Incandescent", "Incandescent"),
    (8, "Underwater", "Sous l'eau"),
    (32775, "Temperature (K)", "Température (K)"),
    (32776, "Custom 1", "Perso 1"),
    (32777, "Custom 2", "Perso 2"),
    (32778, "Custom 3", "Perso 3"),
];
pub const WB_KELVIN_CODE: i32 = 32775;

pub const NOISE_REDUCTION: Choices = &[
    (0x8000, "-4", "-4"),
    (0x7000, "-3", "-3"),
    (0x4000, "-2", "-2"),
    (0x3000, "-1", "-1"),
    (0x2000, "0", "0"),
    (0x1000, "+1", "+1"),
    (0x0000, "+2", "+2"),
    (0x6000, "+3", "+3"),
    (0x5000, "+4", "+4"),
];

pub const COLOR_SPACES: Choices = &[(1, "sRGB", "sRGB"), (2, "Adobe RGB", "Adobe RGB")];

pub fn label(choices: Choices, code: i32) -> &'static str {
    choices.iter().find(|c| c.0 == code).map_or(tr("Other", "Autre"), |c| tr(c.1, c.2))
}

pub fn is_monochrome(film: i32) -> bool {
    matches!(film, 6..=9 | 12..=15)
}

/// Lit un fichier de recettes : une liste, ou une seule.
pub fn parse_file(text: &str) -> Result<Vec<Recipe>, String> {
    let list: Vec<Recipe> = serde_json::from_str(text)
        .or_else(|_| serde_json::from_str::<Recipe>(text).map(|r| vec![r]))
        .map_err(|_| tr("this file contains no recipes", "ce fichier ne contient pas de recettes").to_string())?;
    let list: Vec<Recipe> = list.into_iter().filter(|r| !r.name.trim().is_empty() && !r.is_empty()).collect();
    if list.is_empty() {
        return Err(tr("this file contains no recipes", "ce fichier ne contient pas de recettes").into());
    }
    Ok(list)
}

/// Ajoute les recettes reçues sans rien remplacer : un nom déjà pris est
/// numéroté, une recette identique est ignorée. Rend le nombre ajouté.
pub fn merge(library: &mut Vec<Recipe>, incoming: Vec<Recipe>) -> usize {
    let mut added = 0;
    for mut r in incoming {
        let base = r.name.clone();
        let mut n = 2;
        loop {
            match library.iter().find(|x| x.name == r.name) {
                None => {
                    library.push(r);
                    added += 1;
                    break;
                }
                Some(x) if Recipe { name: x.name.clone(), ..r.clone() } == *x => break,
                Some(_) => {
                    r.name = format!("{base} ({n})");
                    n += 1;
                }
            }
        }
    }
    added
}

/// Android ne donne pas de dossier de données au code natif : l'application le fournit.
#[cfg(target_os = "android")]
pub static ANDROID_DATA: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Dossier des données de l'application (recettes enregistrées).
pub fn data_dir() -> PathBuf {
    #[cfg(target_os = "android")]
    if let Some(dir) = ANDROID_DATA.get() {
        return dir.clone();
    }
    dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("XRawLab")
}

/// Reprend les recettes et retouches enregistrées sous l'ancien nom de l'application.
pub fn adopt_old_data() {
    let new = data_dir();
    let old = new.with_file_name("AtelierRaw");
    if !new.exists() && old.is_dir() {
        let _ = std::fs::rename(old, new);
    }
}

pub fn load_library() -> Vec<Recipe> {
    std::fs::read_to_string(data_dir().join("recettes.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// La dernière lecture de C1 à C7, pour les reconnaître sans l'appareil.
pub fn load_slots() -> Vec<(u16, Recipe)> {
    std::fs::read_to_string(data_dir().join("appareil.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_slots(slots: &[(u16, Recipe)]) {
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(json) = serde_json::to_string(slots) {
        let _ = std::fs::write(dir.join("appareil.json"), json);
    }
}

pub fn save_library(recipes: &[Recipe]) -> Result<(), String> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(recipes).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("recettes.json"), json).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imported_recipes_never_replace_mine() {
        let named = |name: &str, film| Recipe { name: name.into(), film: Some(film), ..Default::default() };
        let mut library = vec![named("A", 1)];
        let file = serde_json::to_string(&[named("A", 1), named("A", 2), named("B", 3)]).unwrap();
        assert_eq!(merge(&mut library, parse_file(&file).unwrap()), 2);
        let names: Vec<_> = library.iter().map(|r| (r.name.as_str(), r.film.unwrap())).collect();
        assert_eq!(names, [("A", 1), ("A (2)", 2), ("B", 3)]);
        // Réimporter le même fichier n'ajoute rien.
        assert_eq!(merge(&mut library, parse_file(&file).unwrap()), 0);
        assert!(parse_file("{}").is_err() && parse_file("bonjour").is_err());
    }
}
