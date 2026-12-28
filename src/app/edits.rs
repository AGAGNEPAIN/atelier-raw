//! Les retouches des photos : recettes appliquées, recadrage, annulation.

use super::*;

impl App {
    /// Retire recette, exposition, recadrage et rotation des photos choisies.
    pub fn revert(&mut self) {
        let mut n = 0;
        for path in self.targets() {
            n += self.is_modified(&path) as usize;
            self.photos.remove(&path);
        }
        self.crop = None;
        self.failed_preview.clear();
        self.reset_zoom();
        let s = if n > 1 { "s" } else { "" };
        self.message = Some((tf!("Edits removed from {n} photo{s}", "Modifications annulées sur {n} photo{s}"), false));
    }

    /// Applique une recette à la sélection ; l'exposition propre à chaque photo reste.
    pub fn apply_recipe(&mut self, r: &Recipe) {
        let targets = self.targets();
        for path in &targets {
            let photo = self.photos.entry(path.clone()).or_default();
            let exposure = photo.settings.exposure;
            photo.settings = r.clone();
            if photo.settings.exposure.is_none() {
                photo.settings.exposure = exposure;
            }
        }
        if !targets.is_empty() {
            let what = if r.is_empty() {
                tr("As-shot settings restored on", "Réglages de prise de vue rétablis sur").to_string()
            } else {
                tf!("Recipe “{}” applied to", "Recette « {} » appliquée à", r.name)
            };
            let n = targets.len();
            self.message = Some((format!("{what} {n} photo{}{}", if n > 1 { "s" } else { "" }, self.later()), false));
        }
    }

    /// `n` = 0 : réglages de prise de vue ; sinon la recette C`n` de l'appareil.
    pub fn apply_slot(&mut self, n: usize) {
        if n == 0 {
            self.apply_recipe(&Recipe::default());
        } else if let Some((_, r)) = self.slots.iter().find(|(slot, _)| *slot as usize == n) {
            let r = r.clone();
            self.apply_recipe(&r);
        } else {
            self.message = Some((tf!("No C{n} recipe: connect the camera to read them", "Pas de recette C{n} : branchez l'appareil pour les lire"), false));
        }
    }

    /// La `n`-ième de « Mes recettes », à partir de 1.
    pub fn apply_library(&mut self, n: usize) {
        if let Some(r) = n.checked_sub(1).and_then(|i| self.library.get(i)).cloned() {
            self.apply_recipe(&r);
        }
    }

    pub fn delete_applied_recipe(&mut self) {
        let Some(path) = self.current_path() else { return };
        let current = self.settings(&path);
        if let Some(i) = self.library.iter().position(|r| r.same_look(&current)) {
            let r = self.library.remove(i);
            self.message = Some((tf!("Recipe “{}” deleted", "Recette « {} » supprimée", r.name), false));
            self.persist_library();
        }
    }

    pub fn copy_to_selection(&mut self) {
        let Some(path) = self.current_path() else { return };
        let settings = self.settings(&path);
        let targets = self.targets();
        for p in &targets {
            self.photos.entry(p.clone()).or_default().settings = settings.clone();
        }
        let n = targets.len();
        let mut text = tf!("Settings copied to {n} photo{}", "Réglages copiés sur {n} photo{}", if n > 1 { "s" } else { "" });
        text += self.later();
        self.message = Some((text, false));
    }

    /// Les RAW de la sélection, pour le réglage automatique.
    pub fn auto_targets(&self) -> Vec<PathBuf> {
        self.targets().into_iter().filter(|p| raf::is_raf(p)).collect()
    }

    /// Corrige exposition, hautes lumières et ombres de la sélection.
    pub fn auto_adjust(&mut self) {
        self.finish_crop(true);
        let targets = self.auto_targets();
        if targets.is_empty() || self.progress.is_some() {
            return;
        }
        if !self.camera.ready {
            self.message = Some((tr("Connect the camera in RAW conversion mode for auto adjust", "Branchez l'appareil en mode conversion RAW pour le réglage auto").into(), true));
            return;
        }
        let jobs: Vec<Job> = targets
            .into_iter()
            .map(|source| Job { recipe: self.settings(&source), edit: self.edit_of(&source), layers: Vec::new(), source })
            .collect();
        self.cancel.store(false, Ordering::Relaxed);
        self.adjusting = true;
        self.progress = Some((0, jobs.len(), String::new()));
        let _ = self.requests.send(Request::Auto { jobs });
    }

    /// Ouvre l'outil de recadrage sur la photo affichée.
    pub fn start_crop(&mut self) {
        if let Some(path) = self.current_path() {
            self.crop = Some(CropTool { edit: self.edit_of(&path), ratio: None, portrait: false, drag: None });
        }
    }

    pub fn finish_crop(&mut self, keep: bool) {
        let Some(tool) = self.crop.take() else { return };
        if let (true, Some(path)) = (keep, self.current_path()) {
            self.photos.entry(path).or_default().edit = tool.edit;
        }
    }

    pub fn rotate(&mut self, quarters: u8) {
        for path in self.targets() {
            let edit = &mut self.photos.entry(path).or_default().edit;
            edit.quarters = (edit.quarters + quarters) % 4;
            edit.frame = Frame::FULL;
        }
    }

    /// Les retouches sans les entrées vides, pour comparer deux états.
    pub(super) fn edits(&self) -> HashMap<PathBuf, Photo> {
        self.photos.iter().filter(|(_, p)| **p != Photo::default()).map(|(k, v)| (k.clone(), v.clone())).collect()
    }

    /// Fin d'un geste : retenir l'état des retouches.
    pub(super) fn remember(&mut self) {
        let now = self.edits();
        self.history.record(&now);
        // Enregistré à chaque changement : rien à faire en quittant.
        if now != self.saved && self.options.screenshot.is_none() {
            if let Err(e) = saved::save(&edits_file(), &now, &mut self.sizes) {
                self.message = Some((tf!("Edits not saved: {e}", "Retouches non enregistrées : {e}"), true));
            }
            self.saved = now;
        }
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    pub fn undo(&mut self, redo: bool) {
        self.crop = None;
        self.remember();
        let state = if redo { self.history.redo() } else { self.history.undo() };
        let what = if redo { tr("redo", "rétablir") } else { tr("undo", "annuler") };
        self.message = Some(match state {
            Some(photos) => {
                // Montrer une photo concernée si celle affichée ne change pas.
                let changed: Vec<usize> = (0..self.files.len())
                    .filter(|&i| self.photos.get(&self.files[i]).cloned().unwrap_or_default() != photos.get(&self.files[i]).cloned().unwrap_or_default())
                    .collect();
                self.photos = photos;
                self.failed_preview.clear();
                if let Some(&first) = changed.first().filter(|_| !self.current.is_some_and(|c| changed.contains(&c))) {
                    self.show(first);
                    self.selection = [first].into();
                }
                (if redo { tr("Change redone", "Modification rétablie").into() } else { tr("Change undone", "Modification annulée").into() }, false)
            }
            None => (tf!("Nothing to {what}", "Rien à {what}"), false),
        });
    }
}
