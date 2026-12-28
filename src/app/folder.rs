//! Le dossier ouvert : photos montrées, sélection, suppression.

use super::*;

impl App {
    pub fn open_folder(&mut self, folder: PathBuf) {
        let mut files: Vec<PathBuf> = match std::fs::read_dir(&folder) {
            Ok(entries) => entries
                .filter_map(|e| Some(e.ok()?.path()))
                .filter(|p| p.is_file() && raf::is_supported(p))
                .filter(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')))
                .collect(),
            Err(e) => {
                self.message = Some((tf!("Can't read the folder: {e}", "Dossier illisible : {e}"), true));
                return;
            }
        };
        self.families = crate::folder::arrange(&mut files);
        self.to_trash = None;
        if self.options.screenshot.is_none() {
            let _ = std::fs::create_dir_all(recipe::data_dir());
            let _ = std::fs::write(recipe::data_dir().join("dossier.txt"), folder.to_string_lossy().as_bytes());
        }
        self.files = files;
        self.folder = Some(folder);
        self.thumbs.clear();
        self.thumb_queue.reset(&self.files);
        self.selection.clear();
        self.current = None;
        self.original = None;
        self.developed = None;
        self.crop = None;
        if let Some(&first) = self.shown().first() {
            self.show(first);
            self.selection.insert(first);
        }
    }

    pub(super) fn passes(&self, i: usize) -> bool {
        let path = &self.files[i];
        self.filter.matches(crate::raf::is_raf(path), self.families[i].is_some(), self.is_modified(path))
    }

    /// Les photos du bandeau : celles du filtre, et toujours celle qui est à
    /// l'écran, même si une retouche vient de l'en faire sortir.
    pub fn shown(&self) -> Vec<usize> {
        (0..self.files.len()).filter(|&i| self.current == Some(i) || self.passes(i)).collect()
    }

    pub fn set_filter(&mut self, filter: crate::folder::Filter) {
        if filter == self.filter {
            return;
        }
        self.filter = filter;
        self.crop = None;
        // Ne pas garder sélectionné ce qui n'est plus visible.
        let kept: Vec<usize> = (0..self.files.len()).filter(|&i| self.passes(i)).collect();
        self.selection.retain(|i| kept.contains(i));
        match self.current.filter(|i| kept.contains(i)) {
            Some(i) => {
                self.selection.insert(i);
            }
            None => {
                self.current = None;
                self.original = None;
                self.developed = None;
                if let Some(&first) = kept.first() {
                    self.show(first);
                    self.selection = [first].into();
                }
            }
        }
    }

    pub fn ask_trash(&mut self) {
        let targets = self.targets();
        if !targets.is_empty() && self.progress.is_none() {
            self.crop = None;
            self.to_trash = Some(targets);
        }
    }

    pub fn trash(&mut self, paths: Vec<PathBuf>) {
        let at = self.current.unwrap_or(0);
        let mut failed = None;
        let mut gone = 0;
        for path in &paths {
            match crate::folder::trash(path) {
                Ok(()) => {
                    gone += 1;
                    self.photos.remove(path);
                    self.previews.forget(path);
                    self.developed_thumbs.remove(path);
                    self.thumbs.remove(path);
                    self.thumb_queue.forget(path);
                    self.files.retain(|f| f != path);
                }
                Err(e) => failed = Some(e),
            }
        }
        self.families = crate::folder::arrange(&mut self.files);
        self.selection.clear();
        self.current = None;
        self.original = None;
        self.developed = None;
        let shown = self.shown();
        if let Some(&next) = shown.iter().find(|&&i| i >= at).or(shown.last()) {
            self.show(next);
            self.selection.insert(next);
        }
        let s = if gone > 1 { "s" } else { "" };
        self.message = Some(match failed {
            Some(e) => (tf!("Can't delete: {e}", "Suppression impossible : {e}"), true),
            None => (tf!("{gone} file{s} moved to the Trash", "{gone} fichier{s} mis à la corbeille"), false),
        });
    }

    pub fn show(&mut self, index: usize) {
        if self.current == Some(index) || index >= self.files.len() {
            return;
        }
        self.current = Some(index);
        self.crop = None;
        self.reset_zoom();
        self.original = None;
        let _ = self.load_queue.send(self.files[index].clone());
    }

    pub fn reset_zoom(&mut self) {
        self.zoom = 1.0;
        self.pan = egui::Vec2::ZERO;
        self.zoom_to_pixels = false;
    }

    /// La photo a des réglages que seul l'appareil peut montrer, et il n'est pas là.
    pub fn waits(&self, path: &Path) -> bool {
        if self.camera.ready || !raf::is_raf(path) {
            return false;
        }
        let Some(settings) = self.photos.get(path).map(|p| &p.settings).filter(|s| !s.is_empty()) else { return false };
        !self.previews.get_ready(path, settings) && !self.developed.as_ref().is_some_and(|(p, s, _)| p == path && s == settings)
    }

    /// Les photos du dossier qui attendent l'appareil.
    pub fn waiting(&self) -> Vec<usize> {
        (0..self.files.len()).filter(|&i| self.waits(&self.files[i])).collect()
    }

    pub fn show_next_waiting(&mut self) {
        let waiting = self.waiting();
        let after = self.current.and_then(|c| waiting.iter().find(|&&i| i > c));
        let Some(&next) = after.or_else(|| waiting.first()) else { return };
        if self.camera_view {
            self.set_view(false);
        }
        if !self.shown().contains(&next) {
            self.set_filter(Default::default());
        }
        self.show(next);
        self.selection = [next].into();
    }

    /// Ce qu'on ajoute à un message quand le rendu devra attendre l'appareil.
    pub(super) fn later(&self) -> &'static str {
        if self.targets().iter().any(|p| self.waits(p)) {
            tr(" — waiting for the camera", " — en attente de l'appareil")
        } else {
            ""
        }
    }

    pub fn set_view(&mut self, camera: bool) {
        self.finish_crop(false);
        self.camera_view = camera;
    }

    pub fn choose_folder(&mut self) {
        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
            self.camera_view = false;
            self.open_folder(folder);
        }
    }

    /// Photo précédente ou suivante ; `extend` l'ajoute à la sélection.
    pub fn step(&mut self, by: isize, extend: bool) {
        let shown = self.shown();
        if shown.is_empty() {
            return;
        }
        let at = shown.iter().position(|&i| Some(i) == self.current).unwrap_or(0);
        let i = shown[at.saturating_add_signed(by).min(shown.len() - 1)];
        self.show(i);
        if extend {
            self.selection.insert(i);
        } else {
            self.selection = [i].into();
        }
    }
}
