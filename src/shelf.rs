//! La vue « Appareil photo » : ce qu'on sait des photos de la carte et les
//! fils qui les lisent.

use crate::lang::tr;

use crate::app::App;
use crate::camera::card::{self, Card, CardFile};
use crate::raf;
use egui::{ColorImage, TextureHandle, TextureOptions};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

/// La grande image de la photo choisie, ou pourquoi elle manque.
pub type Shown = Result<(TextureHandle, raf::Info), String>;

pub enum CardEvent {
    Thumb(u64, Option<ColorImage>),
    Preview(u64, Box<Result<(ColorImage, raf::Info), String>>),
    Progress { done: usize, total: usize, current: String, part: f32 },
    Imported { folder: PathBuf, copied: Vec<PathBuf>, failed: Vec<String>, left: usize },
}

struct Import {
    files: Vec<CardFile>,
    folder: PathBuf,
}

#[derive(Default)]
pub struct Shelf {
    /// Les photos de la carte, la plus récente d'abord.
    pub files: Vec<CardFile>,
    pub listing: u8,
    pub selection: BTreeSet<u64>,
    pub raw_only: bool,
    /// Colonnes de la grille, pour les flèches haut et bas.
    pub columns: usize,
    /// Faire défiler la grille jusqu'à la photo courante.
    pub follow: bool,
    /// La photo montrée en grand et le début d'une plage (Maj + clic).
    pub current: Option<u64>,
    pub thumbs: HashMap<u64, Option<TextureHandle>>,
    pub preview: Option<(u64, Shown)>,
    /// Vignettes demandées et pas encore reçues.
    pub waiting: usize,
    pub importing: Option<(usize, usize, String, f32)>,
    /// Pourquoi la dernière copie s'est arrêtée.
    pub problem: Option<String>,
    links: Option<Links>,
}

struct Links {
    thumbs: Sender<CardFile>,
    previews: Sender<CardFile>,
    imports: Sender<Import>,
    events: Receiver<CardEvent>,
    cancel: Arc<AtomicBool>,
}

fn color(img: image::DynamicImage) -> ColorImage {
    let rgb = img.to_rgb8();
    ColorImage::from_rgb([rgb.width() as usize, rgb.height() as usize], rgb.as_raw())
}

impl Shelf {
    pub fn start(&mut self, ctx: &egui::Context, reader: impl Card + Clone + Send + 'static) {
        let (event_tx, events) = channel();
        let cancel = Arc::new(AtomicBool::new(false));

        let (thumbs, rx) = channel::<CardFile>();
        let (tx, c, r) = (event_tx.clone(), ctx.clone(), reader.clone());
        std::thread::spawn(move || {
            for file in rx {
                let picture = card::thumbnail(&r, &file).ok().map(color);
                let _ = tx.send(CardEvent::Thumb(file.id, picture));
                c.request_repaint();
            }
        });

        let (previews, rx) = channel::<CardFile>();
        let (tx, c, r) = (event_tx.clone(), ctx.clone(), reader.clone());
        std::thread::spawn(move || {
            while let Ok(mut file) = rx.recv() {
                // Seule la dernière photo cliquée compte.
                while let Ok(newer) = rx.try_recv() {
                    file = newer;
                }
                let result = card::photo_jpeg(&r, &file).and_then(|jpeg| {
                    let img = raf::decode_upright(&jpeg)?;
                    Ok((color(img.thumbnail(1600, 1600)), raf::info(&jpeg)))
                });
                let _ = tx.send(CardEvent::Preview(file.id, Box::new(result)));
                c.request_repaint();
            }
        });

        let (imports, rx) = channel::<Import>();
        let (c, stop) = (ctx.clone(), cancel.clone());
        std::thread::spawn(move || {
            for Import { files, folder } in rx {
                let total = files.len();
                let (mut copied, mut failed) = (Vec::new(), Vec::new());
                let mut in_a_row = 0;
                #[cfg(target_os = "macos")]
                let _awake = crate::camera::icc::keep_awake(tr("Copying photos from the camera", "Copie des photos de l'appareil"));
                for (done, file) in files.iter().enumerate() {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let mut report = |part: f32| {
                        let _ = event_tx.send(CardEvent::Progress { done, total, current: file.name.clone(), part });
                        c.request_repaint();
                        !stop.load(Ordering::Relaxed)
                    };
                    report(0.0);
                    let result = card::import(&reader, file, &folder, &mut report);
                    match result {
                        Ok(path) => {
                            copied.push(path);
                            in_a_row = 0;
                        }
                        Err(_) if stop.load(Ordering::Relaxed) => {}
                        Err(e) => {
                            failed.push(format!("{} : {e}", file.name));
                            in_a_row += 1;
                            // Appareil bloqué ou débranché : ne pas attendre chaque photo.
                            if e == card::stalled() || in_a_row == 3 {
                                break;
                            }
                        }
                    }
                }
                let left = if failed.is_empty() { 0 } else { total - copied.len() };
                let _ = event_tx.send(CardEvent::Imported { folder, copied, failed, left });
                c.request_repaint();
            }
        });

        self.links = Some(Links { thumbs, previews, imports, events, cancel });
    }

    /// La liste lue sur l'appareil.
    pub fn set_files(&mut self, files: &[CardFile]) {
        let changed = files.len() != self.files.len()
            || files.iter().any(|f| !self.files.iter().any(|g| g.id == f.id));
        if !changed {
            return;
        }
        self.files = files.to_vec();
        self.files.sort_by(|a, b| b.date.total_cmp(&a.date).then_with(|| b.name.cmp(&a.name)));
        let ids: BTreeSet<u64> = self.files.iter().map(|f| f.id).collect();
        self.selection.retain(|id| ids.contains(id));
        self.thumbs.retain(|id, _| ids.contains(id));
        if self.current.is_some_and(|id| !ids.contains(&id)) {
            self.current = None;
            self.preview = None;
        }
        if self.files.is_empty() {
            self.waiting = 0;
        }
    }

    /// Les photos visibles dans la grille.
    pub fn shown(&self) -> Vec<CardFile> {
        let raw = |f: &&CardFile| !self.raw_only || raf::is_raf(std::path::Path::new(&f.name));
        self.files.iter().filter(raw).cloned().collect()
    }

    pub fn set_raw_only(&mut self, raw_only: bool) {
        self.raw_only = raw_only;
        // Ne pas garder sélectionné ce qui n'est plus visible.
        let visible: BTreeSet<u64> = self.shown().iter().map(|f| f.id).collect();
        self.selection.retain(|id| visible.contains(id));
    }

    pub fn step(&mut self, by: isize, extend: bool) {
        let shown = self.shown();
        if shown.is_empty() {
            return;
        }
        let at = shown.iter().position(|f| Some(f.id) == self.current);
        let i = at.map_or(0, |i| i.saturating_add_signed(by).min(shown.len() - 1));
        if !extend {
            self.selection.clear();
        }
        self.selection.insert(shown[i].id);
        self.show(&shown[i]);
        self.follow = true;
    }

    pub fn thumbnail(&mut self, file: &CardFile) {
        if let (false, Some(links)) = (self.thumbs.contains_key(&file.id), &self.links) {
            self.thumbs.insert(file.id, None);
            self.waiting += 1;
            let _ = links.thumbs.send(file.clone());
        }
    }

    pub fn show(&mut self, file: &CardFile) {
        if self.current != Some(file.id) {
            self.current = Some(file.id);
            self.preview = None;
            if let Some(links) = &self.links {
                let _ = links.previews.send(file.clone());
            }
        }
    }

    pub fn import(&mut self, folder: PathBuf) {
        let files: Vec<CardFile> = self.files.iter().filter(|f| self.selection.contains(&f.id)).cloned().collect();
        if let (false, Some(links)) = (files.is_empty(), &self.links) {
            links.cancel.store(false, Ordering::Relaxed);
            self.problem = None;
            self.importing = Some((0, files.len(), String::new(), 0.0));
            let _ = links.imports.send(Import { files, folder });
        }
    }

    pub fn cancel_import(&self) {
        if let Some(links) = &self.links {
            links.cancel.store(true, Ordering::Relaxed);
        }
    }
}

/// Le dossier proposé pour les photos copiées.
pub fn default_folder() -> PathBuf {
    dirs::picture_dir().unwrap_or_default().join("X Raw Lab")
}

impl App {
    pub fn poll_card(&mut self, ctx: &egui::Context) {
        let Some(links) = &self.shelf.links else { return };
        let events: Vec<CardEvent> = links.events.try_iter().collect();
        for event in events {
            match event {
                CardEvent::Thumb(id, picture) => {
                    self.shelf.waiting = self.shelf.waiting.saturating_sub(1);
                    let texture = picture.map(|p| ctx.load_texture(format!("carte-{id}"), p, TextureOptions::LINEAR));
                    self.shelf.thumbs.insert(id, texture);
                }
                CardEvent::Preview(id, result) => {
                    if self.shelf.current == Some(id) {
                        let result = (*result).map(|(image, info)| (ctx.load_texture("carte", image, TextureOptions::LINEAR), info));
                        self.shelf.preview = Some((id, result));
                    }
                }
                CardEvent::Progress { done, total, current, part } => {
                    self.shelf.importing = Some((done, total, current, part));
                }
                CardEvent::Imported { folder, copied, failed, left } => {
                    self.shelf.importing = None;
                    self.imported(folder, copied, failed, left);
                }
            }
        }
    }

    /// Après la copie : ouvrir le dossier, les nouvelles photos sélectionnées.
    fn imported(&mut self, folder: PathBuf, copied: Vec<PathBuf>, failed: Vec<String>, left: usize) {
        let n = copied.len();
        let s = if n > 1 { "s" } else { "" };
        // En cas d'échec, rester sur la carte avec la sélection, pour relancer.
        if n > 0 && failed.is_empty() {
            self.shelf.selection.clear();
            self.camera_view = false;
            self.filter = Default::default();
            self.open_folder(folder);
            let chosen: BTreeSet<usize> = (0..self.files.len()).filter(|&i| copied.contains(&self.files[i])).collect();
            if let Some(&first) = chosen.first() {
                self.show(first);
                self.selection = chosen;
            }
        }
        self.message = Some(match failed.first() {
            Some(e) => {
                self.shelf.problem = Some(tf!("The copy stopped: {n} photo{s} copied, {left} left.\n{e}\nTurn the camera off and on again, then restart the copy: photos already copied will be skipped.", "La copie s'est arrêtée : {n} photo{s} copiée{s}, {left} restante(s).\n{e}\nÉteignez puis rallumez l'appareil et relancez la copie : les photos déjà copiées seront passées."
                ));
                (tf!("Copy interrupted: {n} copied, {left} left", "Copie interrompue : {n} copiée{s}, {left} restante(s)"), true)
            }
            None => (tf!("{n} photo{s} copied to the computer", "{n} photo{s} copiée{s} sur l'ordinateur"), false),
        });
    }
}
