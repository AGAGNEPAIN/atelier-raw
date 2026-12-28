//! Les aperçus déjà développés par l'appareil, gardés en mémoire tant que
//! l'application est ouverte : revenir sur une photo ne la redéveloppe pas.

use crate::recipe::Recipe;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Place totale accordée aux JPEG ; les moins récemment vus partent d'abord.
const BUDGET: usize = 600 * 1024 * 1024;

struct Entry {
    path: PathBuf,
    recipe: Recipe,
    jpeg: Arc<Vec<u8>>,
}

pub struct Previews {
    /// Du moins au plus récemment utilisé.
    entries: Vec<Entry>,
    budget: usize,
}

impl Default for Previews {
    fn default() -> Self {
        Previews { entries: Vec::new(), budget: BUDGET }
    }
}

impl Previews {
    pub fn put(&mut self, path: &Path, recipe: &Recipe, jpeg: Vec<u8>) {
        self.entries.retain(|e| e.path != path || e.recipe != *recipe);
        self.entries.push(Entry { path: path.to_path_buf(), recipe: recipe.clone(), jpeg: Arc::new(jpeg) });
        let mut total: usize = self.entries.iter().map(|e| e.jpeg.len()).sum();
        // Le dernier arrivé reste toujours.
        while total > self.budget && self.entries.len() > 1 {
            total -= self.entries.remove(0).jpeg.len();
        }
    }

    /// Vrai si le rendu de ces réglages est gardé.
    pub fn get_ready(&self, path: &Path, settings: &Recipe) -> bool {
        self.entries.iter().any(|e| e.path == path && e.recipe == *settings)
    }

    pub fn get(&mut self, path: &Path, recipe: &Recipe) -> Option<Arc<Vec<u8>>> {
        let i = self.entries.iter().position(|e| e.path == path && e.recipe == *recipe)?;
        let entry = self.entries.remove(i);
        let jpeg = entry.jpeg.clone();
        self.entries.push(entry);
        Some(jpeg)
    }

    /// Le fichier n'est plus là : un autre pourrait reprendre son nom.
    pub fn forget(&mut self, path: &Path) {
        self.entries.retain(|e| e.path != path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previews_are_kept_per_photo_and_recipe() {
        let mut p = Previews { budget: 25, ..Default::default() };
        let (a, b, c) = (Path::new("a.RAF"), Path::new("b.RAF"), Path::new("c.RAF"));
        let plain = Recipe::default();
        let bright = Recipe { exposure: Some(3), ..Default::default() };
        p.put(a, &plain, vec![1; 10]);
        p.put(a, &bright, vec![2; 10]);
        assert_eq!(p.get(a, &plain).unwrap()[0], 1);
        assert!(p.get(b, &plain).is_none());
        // Plus de place : le moins récemment vu part.
        p.put(b, &plain, vec![3; 10]);
        assert!(p.get(a, &bright).is_none());
        assert!(p.get(a, &plain).is_some() && p.get(b, &plain).is_some());
        p.forget(a);
        assert!(p.get(a, &plain).is_none());
        p.put(c, &plain, vec![4; 100]);
        assert!(p.get(c, &plain).is_some());
    }
}
