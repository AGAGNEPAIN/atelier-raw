//! La capture de contrôle (`--screenshot`).

use super::*;

impl App {
    pub(super) fn screenshot(&mut self, ctx: &egui::Context) {
        let Some(target) = self.options.screenshot.clone() else { return };
        self.frames += 1;
        if self.options.crop && self.frames == 60 {
            self.start_crop();
        }
        if let (Some(kinds), 60) = (self.options.layer.clone(), self.frames) {
            for kind in kinds.split(',') {
                self.add_layer(match kind {
                    "subject" => Layer::subject(),
                    "linear" => Layer::linear(),
                    _ => Layer::oval(),
                });
            }
            self.layers.show_area = true;
        }
        // Avec la carte, attendre que ses vignettes soient arrivées.
        if self.options.camera && self.frames == 119 {
            let settled = !self.shelf.files.is_empty() && self.shelf.listing == 100 && self.shelf.waiting == 0 && self.shelf.preview.is_some();
            if !settled && self.started.elapsed() < Duration::from_secs(30) {
                self.frames -= 1;
                ctx.request_repaint_after(Duration::from_millis(100));
                return;
            }
            self.options.camera = false;
        }
        // Pour la capture : montrer l'aperçu de la photo la plus récente.
        if self.options.camera && self.shelf.current.is_none()
            && let Some(first) = self.shelf.files.first().cloned() {
                self.shelf.selection.insert(first.id);
                self.shelf.show(&first);
            }
        // Avec un calque, attendre le sujet et l'image composée.
        if self.options.layer.is_some() && self.frames == 119 && self.started.elapsed() < Duration::from_secs(15) {
            self.frames -= 1;
            ctx.request_repaint_after(Duration::from_millis(100));
            let ready = self.current_path().is_some_and(|p| {
                self.layers.settled(&p) && (self.layers.subjects(&p).is_some() || !self.layers_of(&p).iter().any(Layer::is_subject))
            });
            if !ready || self.started.elapsed() < Duration::from_secs(4) {
                return;
            }
            self.options.layer = None;
            return;
        }
        if self.frames == 120 {
            let ctx2 = ctx.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |image| {
                let rgba: Vec<u8> = image.pixels().iter().flat_map(|c| c.to_array()).collect();
                let [w, h] = image.resolution();
                let saved = image::save_buffer(&target, &rgba, w as u32, h as u32, image::ExtendedColorType::Rgba8);
                if let Err(e) = &saved {
                    eprintln!("screenshot not saved: {e}");
                }
                std::process::exit(if saved.is_ok() { 0 } else { 1 });
            })));
            ctx2.request_repaint();
        }
        ctx.request_repaint();
    }
}
