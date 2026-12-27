//! Le contenu d'un dossier : chaque RAW suivi de ses JPEG, et la corbeille.


use crate::raf;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

fn stem(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().to_lowercase()
}

/// Le RAW auquel rattacher un fichier : même nom, avec ou sans le « -2 » que
/// l'application ajoute pour ne rien remplacer.
fn family(path: &Path, raws: &HashSet<String>) -> String {
    let name = stem(path);
    if raws.contains(&name) {
        return name;
    }
    match name.rsplit_once('-') {
        Some((base, n)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) && raws.contains(base) => base.into(),
        _ => name,
    }
}

/// Range les fichiers (le RAW puis ses JPEG) et rend, pour chacun, le nom de
/// son groupe quand il en partage un avec au moins un autre fichier.
pub fn arrange(files: &mut [PathBuf]) -> Vec<Option<String>> {
    let raws: HashSet<String> = files.iter().filter(|p| raf::is_raf(p)).map(|p| stem(p)).collect();
    files.sort_by_cached_key(|p| (family(p, &raws), !raf::is_raf(p), stem(p).len(), p.clone()));
    let keys: Vec<String> = files.iter().map(|p| family(p, &raws)).collect();
    let mut count: HashMap<&str, usize> = HashMap::new();
    for k in &keys {
        *count.entry(k).or_default() += 1;
    }
    keys.iter().map(|k| (raws.contains(k) && count[k.as_str()] > 1).then(|| k.clone())).collect()
}

/// Le genre de fichiers montrés dans le dossier.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Kind {
    #[default]
    All,
    Raw,
    Jpeg,
}

/// Où en est une photo.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Stage {
    #[default]
    Any,
    /// Retouchée dans l'application.
    Edited,
    /// Un RAW qu'aucun JPEG du dossier n'accompagne.
    WithoutJpeg,
    /// Un RAW et ses JPEG.
    WithJpeg,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Filter {
    pub kind: Kind,
    pub stage: Stage,
}

impl Filter {
    /// `paired` : la photo partage son nom avec un RAW et au moins un JPEG.
    pub fn matches(&self, raw: bool, paired: bool, edited: bool) -> bool {
        let kind = match self.kind {
            Kind::All => true,
            Kind::Raw => raw,
            Kind::Jpeg => !raw,
        };
        kind && match self.stage {
            Stage::Any => true,
            Stage::Edited => edited,
            Stage::WithoutJpeg => raw && !paired,
            Stage::WithJpeg => paired,
        }
    }
}

/// Met un fichier à la corbeille : il reste récupérable.
#[cfg(target_os = "macos")]
pub fn trash(path: &Path) -> Result<(), String> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, None)
        .map_err(|e| e.localizedDescription().to_string())
}

#[cfg(not(target_os = "macos"))]
pub fn trash(_: &Path) -> Result<(), String> {
    Err(crate::lang::tr("the Trash is only available on Mac", "la corbeille n'est disponible que sur Mac").into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_keep_what_they_say() {
        let raw_only = Filter { kind: Kind::Raw, ..Default::default() };
        assert!(raw_only.matches(true, true, false) && !raw_only.matches(false, true, false));
        let undone = Filter { stage: Stage::WithoutJpeg, ..Default::default() };
        assert!(undone.matches(true, false, false) && !undone.matches(true, true, false) && !undone.matches(false, false, false));
        assert!(Filter::default().matches(false, false, false));
    }

    #[test]
    fn each_raw_is_followed_by_its_jpegs() {
        let mut files: Vec<PathBuf> = ["DSCF2-2.jpg", "DSCF2.RAF", "DSCF1.RAF", "DSCF2.jpg", "vacances-2.jpg"].map(PathBuf::from).to_vec();
        let groups = arrange(&mut files);
        let names: Vec<_> = files.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["DSCF1.RAF", "DSCF2.RAF", "DSCF2.jpg", "DSCF2-2.jpg", "vacances-2.jpg"]);
        let linked: Vec<bool> = groups.iter().map(Option::is_some).collect();
        assert_eq!(linked, [false, true, true, true, false]);
    }
}
