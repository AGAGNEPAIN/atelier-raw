//! Le décodage des images et les vignettes, hors du fil d'affichage.

use super::*;

pub struct Decoded {
    image: ColorImage,
    detail: Option<ColorImage>,
    full: [u32; 2],
    sample: Option<ColorImage>,
    clip: Option<ColorImage>,
    base: Option<ColorImage>,
}

pub(super) fn color(img: &image::DynamicImage) -> ColorImage {
    let rgb = img.to_rgb8();
    ColorImage::from_rgb([rgb.width() as usize, rgb.height() as usize], rgb.as_raw())
}

pub(super) fn load(path: &Path, size: u32) -> Result<(Decoded, raf::Info), String> {
    let jpeg = raf::jpeg_bytes(path)?;
    let info = raf::info(&jpeg);
    Ok((scaled(&jpeg, size)?, info))
}

pub(super) fn scaled(jpeg: &[u8], size: u32) -> Result<Decoded, String> {
    let img = raf::decode_upright(jpeg)?;
    let full = [img.width(), img.height()];
    if img.width().max(img.height()) <= size {
        return Ok(analysed(color(&img), None, full, &img, size));
    }
    // Les vignettes n'ont pas besoin du détail.
    let detail = (size == VIEW_SIZE).then(|| match img.width().max(img.height()) > DETAIL_SIZE {
        true => color(&img.thumbnail(DETAIL_SIZE, DETAIL_SIZE)),
        false => color(&img),
    });
    Ok(analysed(color(&img.thumbnail(size, size)), detail, full, &img, size))
}

/// Les grandes images emportent de quoi tracer l'histogramme et les alertes.
pub(super) fn analysed(image: ColorImage, detail: Option<ColorImage>, full: [u32; 2], img: &image::DynamicImage, size: u32) -> Decoded {
    let view = size == VIEW_SIZE;
    let sample = view.then(|| color(&img.thumbnail(600, 600)));
    let clip = view.then(|| analysis::clip_mask(&image)).flatten();
    let base = view.then(|| color(&img.thumbnail(APPROX_SIZE, APPROX_SIZE)));
    Decoded { image, detail, full, sample, clip, base }
}

pub(super) fn picture(ctx: &egui::Context, name: &str, d: Decoded) -> Picture {
    Picture {
        texture: ctx.load_texture(name, d.image, TextureOptions::LINEAR),
        detail: d.detail.map(|i| ctx.load_texture(format!("{name} (détail)"), i, TextureOptions::LINEAR)),
        full: d.full,
        sample: d.sample,
        base: d.base,
        clip: d.clip.map(|i| ctx.load_texture(format!("{name} (alertes)"), i, TextureOptions::LINEAR)),
    }
}

/// Un fil qui réduit les rendus de l'appareil en vignettes.
pub(super) fn start_thumbnailer(ctx: egui::Context) -> (Sender<ThumbJob>, Receiver<Restored>) {
    let (tx, rx) = channel::<ThumbJob>();
    let (done_tx, done_rx) = channel();
    std::thread::spawn(move || {
        for (path, recipe, jpeg) in rx {
            let _ = done_tx.send((path, recipe, scaled(&jpeg, THUMB_SIZE)));
            ctx.request_repaint();
        }
    });
    (tx, done_rx)
}

/// Le fil qui décode la grande image.
pub(super) fn start_loader(ctx: egui::Context, done: Sender<Loaded>) -> Sender<PathBuf> {
    let (tx, rx) = channel::<PathBuf>();
    std::thread::spawn(move || {
        while let Ok(mut path) = rx.recv() {
            // Seule la dernière demandée est utile.
            while let Ok(newer) = rx.try_recv() {
                path = newer;
            }
            let result = load(&path, VIEW_SIZE);
            let _ = done.send(Loaded { path, thumb: false, quick: false, result });
            ctx.request_repaint();
        }
    });
    tx
}

/// Les fils qui font les vignettes, dans l'ordre de `thumbs::Queue`.
pub(super) fn start_thumb_loaders(ctx: egui::Context, done: Sender<Loaded>) -> thumbs::Queue {
    let queue = thumbs::Queue::default();
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).saturating_sub(2).clamp(2, 6);
    for _ in 0..threads {
        let (queue, done, ctx) = (queue.clone(), done.clone(), ctx.clone());
        std::thread::spawn(move || loop {
            let (path, quick) = queue.next();
            let result = if quick {
                // Sans petite image, la nette viendra à son tour.
                let Some((img, info)) = raf::quick_thumbnail(&path) else { continue };
                let full = [img.width(), img.height()];
                Ok((analysed(color(&img), None, full, &img, THUMB_SIZE), info))
            } else {
                load(&path, THUMB_SIZE)
            };
            let _ = done.send(Loaded { path, thumb: true, quick, result });
            ctx.request_repaint();
        });
    }
    queue
}

impl App {
    pub fn thumbnail(&mut self, path: &Path) {
        self.thumb_queue.want(path);
    }

    pub(super) fn make_thumb(&mut self, path: PathBuf, settings: Recipe, jpeg: Arc<Vec<u8>>) {
        let done = self.developed_thumbs.get(&path).is_some_and(|(s, _)| *s == settings);
        let key = (path, settings);
        if !done && !self.thumbing.contains(&key) {
            self.thumbing.push(key.clone());
            let _ = self.thumb_jobs.send((key.0, key.1, jpeg));
        }
    }

    pub(super) fn poll_thumbs(&mut self, ctx: &egui::Context) {
        while let Ok((path, settings, result)) = self.thumbed.try_recv() {
            self.thumbing.retain(|(p, s)| *p != path || *s != settings);
            match result {
                Ok(decoded) => {
                    let thumb = picture(ctx, &tf!("{} (recipe)", "{} (recette)", path.to_string_lossy()), decoded);
                    self.developed_thumbs.insert(path, (settings, thumb));
                }
                // Image illisible : ne pas la reprendre en boucle.
                Err(_) => {
                    self.previews.forget(&path);
                    self.failed_preview.push((path, settings));
                }
            }
        }
    }

    /// Une fois la photo affichée à jour, développer une à une les vignettes des
    /// autres photos modifiées, en commençant par les plus proches.
    pub(super) fn fill_thumbnails(&mut self) {
        if self.progress.is_some() || self.wanted.is_some() || !self.thumbing.is_empty() {
            return;
        }
        let at = self.current.unwrap_or(0);
        let camera = self.camera.ready && self.developing.is_none() && !self.writing_slot && self.current_is_up_to_date();
        let mut order: Vec<usize> = (0..self.files.len()).collect();
        order.sort_by_key(|i| i.abs_diff(at));
        for i in order {
            let path = &self.files[i];
            let Some(photo) = self.photos.get(path) else { continue };
            let settings = &photo.settings;
            if settings.is_empty() || !raf::is_raf(path) || self.developed_thumbs.get(path).is_some_and(|(s, _)| s == settings) {
                continue;
            }
            let (path, settings) = (path.clone(), settings.clone());
            if let Some(jpeg) = self.previews.get(&path, &settings) {
                self.make_thumb(path, settings, jpeg);
                return;
            }
            if camera && Some(i) != self.current && !self.failed_preview.iter().any(|(p, s)| *p == path && *s == settings) {
                self.developing = Some(path.clone());
                let job = Job { source: path, recipe: settings, edit: Edit::default(), layers: Vec::new() };
                let _ = self.requests.send(Request::Preview { job });
                return;
            }
        }
    }
}
