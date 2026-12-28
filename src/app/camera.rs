//! Les échanges avec l'appareil et le développement des JPEG.

use super::*;

impl App {
    pub fn needs_camera(paths: &[PathBuf]) -> bool {
        paths.iter().any(|p| raf::is_raf(p))
    }

    pub fn save_output(&self) {
        let _ = std::fs::create_dir_all(recipe::data_dir());
        if let Ok(json) = serde_json::to_string_pretty(&self.output) {
            let _ = std::fs::write(output_file(), json);
        }
    }

    /// Ouvre le choix du format avant de développer la sélection.
    pub fn export(&mut self) {
        self.finish_crop(true);
        let targets = self.targets();
        if targets.is_empty() || self.progress.is_some() {
            return;
        }
        if !self.camera.ready && Self::needs_camera(&targets) {
            self.message = Some((tr("Connect the camera in RAW conversion mode to develop", "Branchez l'appareil en mode conversion RAW pour développer").into(), true));
            return;
        }
        self.export_dialog = true;
    }

    pub fn run_export(&mut self) {
        let targets = self.targets();
        if targets.is_empty() || (!self.camera.ready && Self::needs_camera(&targets)) {
            self.export_dialog = false;
            return;
        }
        let default = self.folder.clone().unwrap_or_default();
        let Some(folder) = rfd::FileDialog::new()
            .set_title(tr("Where to save the pictures", "Dossier où enregistrer les images"))
            .set_directory(default)
            .pick_folder()
        else {
            return;
        };
        self.export_dialog = false;
        self.adjusting = false;
        let jobs: Vec<Job> = targets
            .into_iter()
            .map(|source| Job { recipe: self.settings(&source), edit: self.edit_of(&source), layers: self.layers_of(&source), source })
            .collect();
        self.cancel.store(false, Ordering::Relaxed);
        self.progress = Some((0, jobs.len(), String::new()));
        let _ = self.requests.send(Request::Export { jobs, folder, output: self.output.clone() });
    }

    pub fn cancel_export(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub(super) fn poll_camera(&mut self) {
        #[cfg(target_os = "macos")]
        {
            let s = self.status.lock().unwrap().clone();
            let changed = s.generation != self.generation;
            self.generation = s.generation;
            if changed {
                self.mode = None;
            }
            self.camera = CameraState {
                name: s.name,
                ready: s.ready && self.mode == Some(true),
                card: s.ready && self.mode == Some(false),
                error: s.error,
            };
            self.shelf.set_files(&s.files);
            self.shelf.listing = s.listing;
            if changed {
                self.developed = None;
                self.developing = None;
                self.failed_preview.clear();
                self.writing_slot = false;
                // Les recettes C1 à C7 déjà lues restent utilisables pendant
                // que l'appareil est en mode lecteur de carte.
                if s.ready {
                    self.refresh_slots();
                }
            }
        }
    }

    pub(super) fn poll_events(&mut self, ctx: &egui::Context) {
        while let Ok(loaded) = self.loaded.try_recv() {
            let picture = loaded.result.map(|(decoded, info)| {
                self.infos.insert(loaded.path.clone(), info);
                picture(ctx, &loaded.path.to_string_lossy(), decoded)
            });
            if loaded.thumb {
                let shown = self.thumbs.entry(loaded.path).or_default();
                // La petite ne remplace jamais la nette, ni un échec ce qui est là.
                if picture.is_ok() && !(loaded.quick && shown.is_some()) {
                    *shown = picture.ok();
                }
            } else if self.current_path().as_ref() == Some(&loaded.path) {
                self.original = Some((loaded.path, picture));
            }
        }
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Mode(convert) => {
                    self.mode = Some(convert);
                    // La carte n'est visible que dans l'un des deux modes.
                    self.camera_view = !convert;
                }
                Event::Slots(Ok(slots)) => {
                    recipe::save_slots(&slots);
                    self.slots = slots;
                }
                Event::Slots(Err(e)) => self.message = Some((tf!("Camera recipes: {e}", "Recettes de l'appareil : {e}"), true)),
                // Le rendu est étiqueté avec la recette demandée, pas avec les
                // réglages actuels : ils ont pu changer pendant le développement.
                Event::Preview { source, recipe: settings, result } => {
                    self.developing = None;
                    let shown = self.current_path().as_ref() == Some(&source);
                    match result {
                        Ok(jpeg) => {
                            self.previews.put(&source, &settings, jpeg);
                            let Some(jpeg) = self.previews.get(&source, &settings) else { continue };
                            self.make_thumb(source.clone(), settings.clone(), jpeg.clone());
                            // Une photo quittée entre-temps sera décodée à son retour.
                            if shown {
                                match scaled(&jpeg, VIEW_SIZE) {
                                    Ok(decoded) => self.developed = Some((source, settings, picture(ctx, "developed", decoded))),
                                    Err(e) => self.preview_failed(source, settings, e),
                                }
                            }
                        }
                        Err(e) if shown => self.preview_failed(source, settings, e),
                        // En tâche de fond : ne pas insister, sans déranger.
                        Err(_) => self.failed_preview.push((source, settings)),
                    }
                }
                Event::AutoDone { adjusted, unchanged, failed, cancelled } => {
                    self.progress = None;
                    let n = adjusted.len();
                    for a in adjusted {
                        self.photos.entry(a.source.clone()).or_default().settings = a.recipe.clone();
                        self.previews.put(&a.source, &a.recipe, a.jpeg);
                        if let Some(jpeg) = self.previews.get(&a.source, &a.recipe) {
                            self.make_thumb(a.source, a.recipe, jpeg);
                        }
                    }
                    let s = if n > 1 { "s" } else { "" };
                    let mut text = tf!("Auto: {n} photo{s} corrected", "Auto : {n} photo{s} corrigée{s}");
                    if unchanged > 0 {
                        text += &tf!(", {unchanged} left unchanged", ", {unchanged} laissée(s) telle(s) quelle(s)");
                    }
                    if cancelled {
                        text += tr(", stopped on request", ", arrêt demandé");
                    }
                    if let Some(first) = failed.first() {
                        text += &tf!(", {} failed — {first}", ", {} en erreur — {first}", failed.len());
                    } else if n > 0 {
                        text += tr(" (⌘Z to undo)", " (⌘Z pour annuler)");
                    }
                    self.message = Some((text, !failed.is_empty()));
                }
                Event::SlotWritten(result) => {
                    self.writing_slot = false;
                    // En cas de refus, la recette en cours de saisie reste ouverte.
                    if result.is_ok() {
                        self.editor = None;
                    }
                    self.message = Some(match result {
                        Ok(text) => (text, false),
                        Err(e) => (tf!("Camera: {e}", "Appareil : {e}"), true),
                    });
                }
                Event::Progress { done, total, current } => self.progress = Some((done, total, current)),
                Event::ExportDone { written, failed, cancelled } => {
                    self.progress = None;
                    let mut text = tf!("{} picture(s) saved", "{} image(s) enregistrée(s)", written.len());
                    if cancelled {
                        text += tr(", stopped on request", ", arrêt demandé");
                    }
                    if let Some(first) = failed.first() {
                        text += &tf!(", {} failed — {first}", ", {} en erreur — {first}", failed.len());
                    }
                    self.message = Some((text, !failed.is_empty()));
                }
            }
        }
    }

    pub(super) fn preview_failed(&mut self, source: PathBuf, settings: Recipe, error: String) {
        self.failed_preview.push((source, settings));
        self.message = Some((tf!("Preview: {error}", "Aperçu : {error}"), true));
    }
}
