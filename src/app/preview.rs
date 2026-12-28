//! L'aperçu à l'écran : rendu de l'appareil, gardé ou imité.

use super::*;

impl App {
    /// Un aperçu déjà développé est en train d'être réaffiché.
    pub fn is_restoring(&self, path: &Path) -> bool {
        self.restoring.as_ref().is_some_and(|(p, s)| p == path && *s == self.settings(path))
    }

    /// Décode hors du fil d'affichage un aperçu gardé en mémoire.
    pub(super) fn restore(&mut self, ctx: &egui::Context, path: PathBuf, settings: Recipe, jpeg: Arc<Vec<u8>>) {
        let key = (path, settings);
        if self.restoring.as_ref() == Some(&key) {
            return;
        }
        self.restoring = Some(key.clone());
        let done = self.restored.0.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let decoded = scaled(&jpeg, VIEW_SIZE);
            let _ = done.send((key.0, key.1, decoded));
            ctx.request_repaint();
        });
    }

    pub(super) fn poll_restored(&mut self, ctx: &egui::Context) {
        while let Ok((path, settings, result)) = self.restored.1.try_recv() {
            if self.restoring.as_ref().is_some_and(|(p, s)| *p == path && *s == settings) {
                self.restoring = None;
            }
            if self.current_path().as_ref() != Some(&path) || self.settings(&path) != settings {
                continue;
            }
            match result {
                Ok(decoded) => {
                    if let Some(jpeg) = self.previews.get(&path, &settings) {
                        self.make_thumb(path.clone(), settings.clone(), jpeg);
                    }
                    self.developed = Some((path, settings, picture(ctx, "developed", decoded)));
                }
                Err(e) => {
                    self.previews.forget(&path);
                    self.preview_failed(path, settings, e);
                }
            }
        }
    }

    /// Recalcule l'imitation des réglages que l'appareil n'a pas encore rendus.
    pub(super) fn update_approximation(&mut self, ctx: &egui::Context) {
        let wanted = self.approximable();
        let Some((path, from, to, look)) = wanted else {
            if let Some(old) = self.approximation.take() {
                // Le vrai rendu est là : l'imitation s'efface dessus.
                if self.current_path().as_ref() == Some(&old.path) && self.developed.as_ref().is_some_and(|(_, s, _)| *s == old.to) {
                    self.fading = Some((old.path, old.texture, Instant::now()));
                }
            }
            return;
        };
        if self.approximation.as_ref().is_some_and(|a| a.path == path && a.from == from && a.to == to) {
            return;
        }
        let Some(base) = self.base_picture(&path).and_then(|(p, _)| p.base.as_ref()) else { return };
        let mut image = base.clone();
        for pixel in image.pixels_mut() {
            let [r, g, b] = look.apply([pixel.r(), pixel.g(), pixel.b()]);
            *pixel = egui::Color32::from_rgb(r, g, b);
        }
        let texture = ctx.load_texture("approximation", image, TextureOptions::LINEAR);
        self.fading = None;
        self.approximation = Some(Approximation { path, from, to, texture });
    }

    /// Le dernier rendu de la photo et ses réglages ; sinon l'image de prise de vue.
    pub(super) fn base_picture(&self, path: &Path) -> Option<(&Picture, Recipe)> {
        let original = || Some((self.original.as_ref().filter(|(p, _)| p == path)?.1.as_ref().ok()?, Recipe::default()));
        let shot = self.infos.get(path).map(|i| i.shot.clone()).unwrap_or_default();
        let settings = self.settings(path);
        match self.developed.as_ref().filter(|(p, s, _)| p == path && crate::approx::same_film(&shot, s, &settings)) {
            Some((_, s, picture)) => Some((picture, s.clone())),
            None => original(),
        }
    }

    pub(super) fn approximable(&self) -> Option<(PathBuf, Recipe, Recipe, crate::approx::Look)> {
        // Avec un calque, c'est lui qui compose l'image.
        let path = self.current_path().filter(|p| raf::is_raf(p) && self.layers_of(p).is_empty())?;
        let to = self.settings(&path);
        if self.show_before || to.is_empty() || self.developed.as_ref().is_some_and(|(p, s, _)| *p == path && *s == to) {
            return None;
        }
        // Un rendu gardé en mémoire revient tout de suite : rien à imiter.
        if self.previews.get_ready(&path, &to) {
            return None;
        }
        let shot = self.infos.get(&path)?.shot.clone();
        let (_, from) = self.base_picture(&path)?;
        let look = crate::approx::look(&shot, &from, &to)?;
        Some((path, from, to, look))
    }

    /// Demande à l'appareil un nouvel aperçu quand les réglages changent.
    pub(super) fn update_preview(&mut self, ctx: &egui::Context) {
        let Some(path) = self.current_path() else { return };
        if !raf::is_raf(&path) {
            return;
        }
        let settings = self.settings(&path);
        let up_to_date = self.developed.as_ref().is_some_and(|(p, s, _)| *p == path && *s == settings);
        // Sans recette, l'image de prise de vue est déjà dans le fichier.
        if settings.is_empty() || up_to_date {
            self.wanted = None;
            return;
        }
        // Déjà développé avec ces réglages : pas besoin de l'appareil.
        if let Some(jpeg) = self.previews.get(&path, &settings) {
            self.wanted = None;
            self.restore(ctx, path, settings, jpeg);
            return;
        }
        let failed = self.failed_preview.iter().any(|(p, s)| *p == path && *s == settings);
        if !self.camera.ready || self.progress.is_some() || self.writing_slot || failed {
            self.wanted = None;
            return;
        }
        match &self.wanted {
            Some((since, p, s)) if *p == path && *s == settings => {
                // Tant qu'un curseur est tenu, même immobile, l'appareil attend.
                let held = ctx.input(|i| i.pointer.any_down());
                if !held && since.elapsed() >= PREVIEW_DELAY && self.developing.is_none() {
                    self.developing = Some(path.clone());
                    let job = Job { source: path, recipe: settings, edit: Edit::default(), layers: Vec::new() };
                    let _ = self.requests.send(Request::Preview { job });
                    self.wanted = None;
                }
            }
            _ => self.wanted = Some((Instant::now(), path, settings)),
        }
        ctx.request_repaint_after(Duration::from_millis(150));
    }

    pub(super) fn current_is_up_to_date(&self) -> bool {
        let Some(path) = self.current_path() else { return true };
        let settings = self.settings(&path);
        settings.is_empty()
            || !raf::is_raf(&path)
            || self.developed.as_ref().is_some_and(|(p, s, _)| *p == path && *s == settings)
            || self.failed_preview.iter().any(|(p, s)| *p == path && *s == settings)
    }

    /// L'image montrée au centre : le rendu de l'appareil s'il y en a un.
    pub fn displayed(&self) -> Option<&Picture> {
        let path = self.current_path()?;
        let developed = self
            .developed
            .as_ref()
            .filter(|(p, _, _)| *p == path && !self.show_before && !self.settings(&path).is_empty());
        match developed {
            Some((_, _, picture)) => Some(picture),
            None => self.original.as_ref().filter(|(p, _)| *p == path)?.1.as_ref().ok(),
        }
    }
}
