//! Les retouches (recette, recadrage, rotation) gardées d'une ouverture à
//! l'autre. Les photos elles-mêmes ne sont jamais modifiées.

use crate::app::Photo;
use crate::edit::Edit;
use crate::layer::Layer;
use crate::recipe::Recipe;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub type Photos = HashMap<PathBuf, Photo>;
/// Taille des fichiers retouchés : un autre fichier sous le même nom ne doit
/// pas hériter des retouches.
pub type Sizes = HashMap<PathBuf, u64>;

#[derive(Serialize, Deserialize)]
struct Entry {
    path: PathBuf,
    size: u64,
    #[serde(default)]
    settings: Recipe,
    #[serde(default)]
    edit: Edit,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    layers: Vec<Layer>,
}

pub fn load(file: &Path) -> (Photos, Sizes) {
    let (mut photos, mut sizes) = (Photos::new(), Sizes::new());
    let Ok(text) = std::fs::read_to_string(file) else { return (photos, sizes) };
    let Ok(entries) = serde_json::from_str::<Vec<Entry>>(&text) else {
        // Le mettre de côté plutôt que de l'écraser à la prochaine retouche.
        let _ = std::fs::rename(file, file.with_extension("illisible.json"));
        return (photos, sizes);
    };
    for e in entries {
        // Un fichier absent (disque débranché) garde ses retouches.
        if std::fs::metadata(&e.path).is_ok_and(|m| m.len() != e.size) {
            continue;
        }
        sizes.insert(e.path.clone(), e.size);
        photos.insert(e.path, Photo { settings: e.settings, edit: e.edit, layers: e.layers });
    }
    (photos, sizes)
}

pub fn save(file: &Path, photos: &Photos, sizes: &mut Sizes) -> Result<(), String> {
    let mut entries: Vec<Entry> = photos
        .iter()
        .map(|(path, photo)| {
            if let Ok(m) = std::fs::metadata(path) {
                sizes.insert(path.clone(), m.len());
            }
            let size = sizes.get(path).copied().unwrap_or(0);
            Entry { path: path.clone(), size, settings: photo.settings.clone(), edit: photo.edit, layers: photo.layers.clone() }
        })
        .collect();
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    let json = serde_json::to_string(&entries).map_err(|e| e.to_string())?;
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    // Écrire à côté puis remplacer : jamais de fichier à moitié écrit.
    let part = file.with_extension("json.part");
    std::fs::write(&part, json).and_then(|_| std::fs::rename(&part, file)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Frame;

    #[test]
    fn edits_survive_a_restart_unless_the_file_changed() {
        let dir = std::env::temp_dir().join(format!("xrawlab-retouches-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (kept, replaced, away) = (dir.join("a.RAF"), dir.join("b.RAF"), dir.join("ailleurs.RAF"));
        std::fs::write(&kept, b"abc").unwrap();
        std::fs::write(&replaced, b"abc").unwrap();
        let photo = Photo {
            settings: Recipe { film: Some(11), exposure: Some(333), ..Default::default() },
            edit: Edit { quarters: 1, angle: 1.5, frame: Frame { x: 0.1, y: 0.2, w: 0.5, h: 0.6 } },
            layers: vec![Layer::oval(), Layer::subject()],
        };
        let photos: Photos = [&kept, &replaced, &away].into_iter().map(|p| (p.clone(), photo.clone())).collect();
        let file = dir.join("retouches.json");
        save(&file, &photos, &mut Sizes::new()).unwrap();
        std::fs::write(&replaced, b"une autre photo").unwrap();
        let (read, _) = load(&file);
        assert!(read.get(&kept) == Some(&photo) && read.get(&away) == Some(&photo));
        assert!(!read.contains_key(&replaced));

        std::fs::write(&file, "abîmé").unwrap();
        assert!(load(&file).0.is_empty());
        assert!(dir.join("retouches.illisible.json").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
