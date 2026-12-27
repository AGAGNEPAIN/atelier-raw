//! État de l'application et échanges avec les fils de travail.

use crate::lang::tr;

use crate::analysis;
use crate::camera::worker::{self, Event, Job, Request};
use crate::edit::{Edit, Frame};
use crate::history::History;
use crate::output::Output;
use crate::previews::Previews;
use crate::raf;
use crate::shelf::Shelf;
use crate::recipe::{self, Recipe};
use crate::saved;
use crate::Options;
use egui::{ColorImage, TextureHandle, TextureOptions};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const THUMB_SIZE: u32 = 320;
const VIEW_SIZE: u32 = 2560;
const PREVIEW_DELAY: Duration = Duration::from_millis(600);

/// Les réglages propres à une photo.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Photo {
    pub settings: Recipe,
    pub edit: Edit,
}

pub struct Picture {
    pub texture: TextureHandle,
    /// La même image en pleine définition, montrée quand on zoome.
    pub detail: Option<TextureHandle>,
    /// Taille réelle de l'image avant réduction pour l'écran.
    pub full: [u32; 2],
    /// Copie réduite pour l'histogramme.
    pub sample: Option<ColorImage>,
    /// Calque des zones brûlées ou bouchées.
    pub clip: Option<TextureHandle>,
}

/// Envoi d'une de « Mes recettes » vers C1–C7.
#[derive(Clone, Copy)]
pub struct SendDialog {
    pub recipe: usize,
    pub slot: u16,
}

/// D'où vient la recette ouverte dans l'éditeur.
#[derive(Clone, Copy, PartialEq)]
pub enum Origin {
    New,
    Library(usize),
    Slot(u16),
}

/// Une recette modifiée directement, sans photo.
#[derive(Clone)]
pub struct Editor {
    pub recipe: Recipe,
    pub origin: Origin,
    /// Emplacement visé par l'envoi.
    pub slot: u16,
    pub focus_name: bool,
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Display {
    pub clipping: bool,
    /// L'interface est en anglais sinon.
    pub french: bool,
}

impl Default for Display {
    fn default() -> Self {
        Display { clipping: true, french: false }
    }
}

pub struct Loaded {
    path: PathBuf,
    thumb: bool,
    result: Result<(Decoded, raf::Info), String>,
}

/// Un aperçu repris de la mémoire et décodé : photo, recette, image.
type Restored = (PathBuf, Recipe, Result<Decoded, String>);

pub struct CameraState {
    pub name: Option<String>,
    /// Prêt à développer (mode conversion RAW).
    pub ready: bool,
    /// En mode lecteur de carte : les photos de la carte sont visibles.
    pub card: bool,
    pub error: Option<String>,
}

/// La recette reconnue dans les réglages d'une photo.
pub struct ShotRecipe {
    pub name: String,
    /// « C3 » ou « Mes recettes ».
    pub source: String,
    pub differences: Vec<&'static str>,
}

pub struct CropTool {
    pub edit: Edit,
    /// Rapport largeur / hauteur imposé ; `None` = libre.
    pub ratio: Option<f32>,
    pub portrait: bool,
    pub drag: Option<(u8, Frame, egui::Pos2)>,
}

pub struct App {
    pub options: Options,
    pub folder: Option<PathBuf>,
    pub files: Vec<PathBuf>,
    /// Pour chaque fichier, le groupe RAW + JPEG auquel il appartient.
    pub families: Vec<Option<String>>,
    /// Ce que le bandeau du bas montre du dossier.
    pub filter: crate::folder::Filter,
    /// Fichiers en attente de confirmation avant la corbeille.
    pub to_trash: Option<Vec<PathBuf>>,
    pub photos: HashMap<PathBuf, Photo>,
    pub selection: BTreeSet<usize>,
    pub current: Option<usize>,

    pub thumbs: HashMap<PathBuf, Option<Picture>>,
    pub infos: HashMap<PathBuf, raf::Info>,
    /// Image de prise de vue de la photo affichée.
    pub original: Option<(PathBuf, Result<Picture, String>)>,
    /// Dernier rendu développé par l'appareil.
    pub developed: Option<(PathBuf, Recipe, Picture)>,
    /// La photo que l'appareil est en train de développer.
    pub developing: Option<PathBuf>,
    wanted: Option<(Instant, PathBuf, Recipe)>,
    failed_preview: Vec<(PathBuf, Recipe)>,
    /// Vignettes avec la recette appliquée.
    pub developed_thumbs: HashMap<PathBuf, (Recipe, Picture)>,
    thumbing: Vec<(PathBuf, Recipe)>,
    thumb_jobs: Sender<(PathBuf, Recipe, Arc<Vec<u8>>)>,
    thumbed: Receiver<Restored>,
    history: History<HashMap<PathBuf, Photo>>,
    /// Les retouches telles qu'elles sont sur le disque.
    saved: saved::Photos,
    sizes: saved::Sizes,
    pub display: Display,
    /// Recette en cours de renommage : sa place et le nom saisi.
    pub renaming: Option<(usize, String)>,
    pub sending: Option<SendDialog>,
    pub editor: Option<Editor>,
    /// L'appareil est en train d'écrire un emplacement.
    pub writing_slot: bool,
    previews: Previews,
    /// Aperçu en mémoire en cours de décodage.
    restoring: Option<(PathBuf, Recipe)>,
    restored: (Sender<Restored>, Receiver<Restored>),

    pub camera: CameraState,
    pub slots: Vec<(u16, Recipe)>,
    pub library: Vec<Recipe>,
    pub new_name: String,

    /// La vue « Appareil photo » est affichée.
    pub camera_view: bool,
    pub shelf: Shelf,
    /// Mode de l'appareil : conversion (vrai) ou lecteur de carte (faux).
    mode: Option<bool>,

    pub crop: Option<CropTool>,
    /// Grossissement de la photo : 1 = ajustée à la place disponible.
    pub zoom: f32,
    /// Passer à 100 % (un pixel de l'image par point d'écran) au prochain dessin.
    pub zoom_to_pixels: bool,
    pub show_before: bool,
    /// Original à gauche, rendu en cours à droite.
    pub compare: bool,
    /// Décalage de la photo zoomée, en fraction de sa taille à l'écran.
    pub pan: egui::Vec2,
    /// Panneaux masqués : la photo seule.
    pub focus: bool,
    /// La fenêtre des raccourcis est ouverte.
    pub help: bool,
    pub updater: crate::update::Updater,
    #[cfg(target_os = "macos")]
    menu: Option<crate::menu::UpdateItem>,
    /// Section des réglages à ouvrir ou replier au prochain dessin.
    pub toggle_section: Option<usize>,
    /// Placer le curseur dans le nom de la recette au prochain dessin.
    pub name_recipe: bool,
    /// La fenêtre du format des JPEG est ouverte.
    pub export_dialog: bool,
    /// Le format choisi, retenu d'une fois sur l'autre.
    pub output: Output,
    pub progress: Option<(usize, usize, String)>,
    /// La progression affichée est celle du réglage automatique.
    pub adjusting: bool,
    pub message: Option<(String, bool)>,

    requests: Sender<Request>,
    events: Receiver<Event>,
    cancel: Arc<AtomicBool>,
    load_queue: Sender<(PathBuf, bool)>,
    loaded: Receiver<Loaded>,
    #[cfg(target_os = "macos")]
    status: crate::camera::icc::Shared,
    generation: u64,
    frames: u64,
    started: Instant,
}

fn output_file() -> PathBuf {
    recipe::data_dir().join("export.json")
}

/// Plus grande image envoyée à la carte graphique.
const DETAIL_SIZE: u32 = 8192;

pub struct Decoded {
    image: ColorImage,
    detail: Option<ColorImage>,
    full: [u32; 2],
    sample: Option<ColorImage>,
    clip: Option<ColorImage>,
}

fn color(img: &image::DynamicImage) -> ColorImage {
    let rgb = img.to_rgb8();
    ColorImage::from_rgb([rgb.width() as usize, rgb.height() as usize], rgb.as_raw())
}

fn load(path: &Path, size: u32) -> Result<(Decoded, raf::Info), String> {
    let jpeg = raf::jpeg_bytes(path)?;
    let info = raf::info(&jpeg);
    Ok((scaled(&jpeg, size)?, info))
}

fn scaled(jpeg: &[u8], size: u32) -> Result<Decoded, String> {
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
fn analysed(image: ColorImage, detail: Option<ColorImage>, full: [u32; 2], img: &image::DynamicImage, size: u32) -> Decoded {
    let view = size == VIEW_SIZE;
    let sample = view.then(|| color(&img.thumbnail(600, 600)));
    let clip = view.then(|| analysis::clip_mask(&image)).flatten();
    Decoded { image, detail, full, sample, clip }
}

fn picture(ctx: &egui::Context, name: &str, d: Decoded) -> Picture {
    Picture {
        texture: ctx.load_texture(name, d.image, TextureOptions::LINEAR),
        detail: d.detail.map(|i| ctx.load_texture(format!("{name} (détail)"), i, TextureOptions::LINEAR)),
        full: d.full,
        sample: d.sample,
        clip: d.clip.map(|i| ctx.load_texture(format!("{name} (alertes)"), i, TextureOptions::LINEAR)),
    }
}

/// Un fil qui réduit les rendus de l'appareil en vignettes.
fn start_thumbnailer(ctx: egui::Context) -> (Sender<(PathBuf, Recipe, Arc<Vec<u8>>)>, Receiver<Restored>) {
    let (tx, rx) = channel::<(PathBuf, Recipe, Arc<Vec<u8>>)>();
    let (done_tx, done_rx) = channel();
    std::thread::spawn(move || {
        for (path, recipe, jpeg) in rx {
            let _ = done_tx.send((path, recipe, scaled(&jpeg, THUMB_SIZE)));
            ctx.request_repaint();
        }
    });
    (tx, done_rx)
}

fn edits_file() -> PathBuf {
    recipe::data_dir().join("retouches.json")
}

fn display_file() -> PathBuf {
    recipe::data_dir().join("affichage.json")
}

/// Deux fils de chargement : un pour les vignettes, un pour la grande image.
fn start_loader(ctx: egui::Context) -> (Sender<(PathBuf, bool)>, Receiver<Loaded>) {
    let (tx, rx) = channel::<(PathBuf, bool)>();
    let (done_tx, done_rx) = channel();
    let (thumb_tx, thumb_rx) = channel::<(PathBuf, bool)>();
    let (view_tx, view_rx) = channel::<(PathBuf, bool)>();
    std::thread::spawn(move || {
        for (path, thumb) in rx {
            let _ = if thumb { thumb_tx.send((path, thumb)) } else { view_tx.send((path, thumb)) };
        }
    });
    let view_queue = Arc::new(Mutex::new(view_rx));
    let thumb_queue = Arc::new(Mutex::new(thumb_rx));
    for queue in [view_queue, thumb_queue] {
        let done = done_tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || loop {
            let Ok((mut path, thumb)) = queue.lock().unwrap().recv() else { return };
            if !thumb {
                // Seule la dernière grande image demandée est utile.
                while let Ok((newer, _)) = queue.lock().unwrap().try_recv() {
                    path = newer;
                }
            }
            let result = load(&path, if thumb { THUMB_SIZE } else { VIEW_SIZE });
            let _ = done.send(Loaded { path, thumb, result });
            ctx.request_repaint();
        });
    }
    (tx, done_rx)
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, options: Options) -> Self {
        crate::ui::theme(&cc.egui_ctx);
        let (requests, request_rx) = channel();
        let (event_tx, events) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (load_queue, loaded) = start_loader(cc.egui_ctx.clone());
        let (thumb_jobs, thumbed) = start_thumbnailer(cc.egui_ctx.clone());

        #[cfg(target_os = "macos")]
        let status = {
            // Une capture de contrôle ne touche pas à l'appareil.
            let status = if options.screenshot.is_some() && !options.camera {
                crate::camera::icc::Shared::default()
            } else {
                crate::camera::icc::start_browsing()
            };
            let ctx = cc.egui_ctx.clone();
            let shared = status.clone();
            let cancel = cancel.clone();
            std::thread::spawn(move || {
                worker::run(
                    crate::camera::icc::IccTransport,
                    request_rx,
                    event_tx,
                    move || shared.lock().unwrap().generation,
                    cancel,
                    move || ctx.request_repaint(),
                )
            });
            status
        };
        #[cfg(not(target_os = "macos"))]
        {
            struct NoCamera;
            impl crate::camera::Transport for NoCamera {
                fn command(&self, _: u16, _: &[u32], _: Option<&[u8]>) -> Result<crate::camera::Reply, String> {
                    Err(tr("connecting to the camera is only available on Mac", "la connexion à l'appareil n'est disponible que sur Mac").into())
                }
            }
            let ctx = cc.egui_ctx.clone();
            let cancel = cancel.clone();
            std::thread::spawn(move || {
                worker::run(NoCamera, request_rx, event_tx, || 0, cancel, move || ctx.request_repaint())
            });
        }

        // Une capture de contrôle ne lit ni n'écrit les retouches.
        let (restored, sizes) = match options.screenshot {
            Some(_) => Default::default(),
            None => saved::load(&edits_file()),
        };
        let mut app = App {
            folder: None,
            files: Vec::new(),
            families: Vec::new(),
            to_trash: None,
            photos: restored.clone(),
            selection: BTreeSet::new(),
            filter: Default::default(),
            current: None,
            thumbs: HashMap::new(),
            infos: HashMap::new(),
            original: None,
            developed: None,
            developing: None,
            wanted: None,
            failed_preview: Vec::new(),
            developed_thumbs: HashMap::new(),
            thumbing: Vec::new(),
            thumb_jobs,
            thumbed,
            history: History::starting_at(restored.clone()),
            saved: restored,
            sizes,
            display: match options.screenshot {
                Some(_) => Display::default(),
                None => std::fs::read_to_string(display_file())
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or_default(),
            },
            renaming: None,
            sending: None,
            editor: None,
            writing_slot: false,
            previews: Previews::default(),
            restoring: None,
            restored: channel(),
            camera: CameraState { name: None, ready: false, card: false, error: None },
            camera_view: options.camera,
            shelf: Shelf::default(),
            mode: None,
            slots: if options.screenshot.is_some() { Vec::new() } else { recipe::load_slots() },
            library: recipe::load_library(),
            new_name: String::new(),
            crop: None,
            zoom: 1.0,
            zoom_to_pixels: false,
            show_before: false,
            compare: options.compare,
            pan: egui::Vec2::ZERO,
            focus: false,
            help: false,
            updater: Default::default(),
            #[cfg(target_os = "macos")]
            menu: None,
            toggle_section: None,
            name_recipe: false,
            export_dialog: options.export,
            output: match options.screenshot {
                Some(_) => Output::default(),
                None => std::fs::read_to_string(output_file())
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or_default(),
            },
            progress: None,
            adjusting: false,
            message: None,
            requests,
            events,
            cancel,
            load_queue,
            loaded,
            #[cfg(target_os = "macos")]
            status,
            generation: 0,
            frames: 0,
            started: Instant::now(),
            options,
        };
        crate::lang::set_french(app.display.french);
        if app.options.screenshot.is_none() {
            #[cfg(target_os = "macos")]
            {
                app.menu = crate::menu::UpdateItem::install(&cc.egui_ctx);
            }
            // Une construction de développement n'annonce pas de mise à jour.
            if crate::update::packaged() {
                app.updater.check(&cc.egui_ctx, true);
            }
        }
        #[cfg(target_os = "macos")]
        app.shelf.start(&cc.egui_ctx, crate::camera::icc::IccCard);
        let start = app.options.folder.clone().or_else(|| {
            if app.options.screenshot.is_some() {
                return None;
            }
            std::fs::read_to_string(recipe::data_dir().join("dossier.txt"))
                .ok()
                .map(PathBuf::from)
                .filter(|p| p.is_dir())
        });
        if let Some(folder) = start {
            app.open_folder(folder);
        }
        app
    }

    pub fn toggle_language(&mut self) {
        self.display.french = !self.display.french;
        crate::lang::set_french(self.display.french);
        // Les messages déjà composés restent dans l'ancienne langue.
        self.message = None;
        self.shelf.problem = None;
        #[cfg(target_os = "macos")]
        if let Some(menu) = &self.menu {
            menu.retitle();
        }
        self.save_display();
    }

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

    fn passes(&self, i: usize) -> bool {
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

    pub fn is_modified(&self, path: &Path) -> bool {
        self.photos.get(path).is_some_and(|p| !p.settings.is_empty() || !p.edit.is_identity())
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

    pub fn current_path(&self) -> Option<PathBuf> {
        self.files.get(self.current?).cloned()
    }

    pub fn show(&mut self, index: usize) {
        if self.current == Some(index) || index >= self.files.len() {
            return;
        }
        self.current = Some(index);
        self.crop = None;
        self.reset_zoom();
        self.original = None;
        let _ = self.load_queue.send((self.files[index].clone(), false));
    }

    pub fn reset_zoom(&mut self) {
        self.zoom = 1.0;
        self.pan = egui::Vec2::ZERO;
        self.zoom_to_pixels = false;
    }

    pub fn thumbnail(&mut self, path: &Path) {
        if !self.thumbs.contains_key(path) {
            self.thumbs.insert(path.to_path_buf(), None);
            let _ = self.load_queue.send((path.to_path_buf(), true));
        }
    }

    /// Les photos visées par une recette ou un export.
    pub fn targets(&self) -> Vec<PathBuf> {
        self.selection.iter().filter_map(|&i| self.files.get(i).cloned()).collect()
    }

    pub fn settings(&self, path: &Path) -> Recipe {
        self.photos.get(path).map(|p| p.settings.clone()).unwrap_or_default()
    }

    pub fn edit_of(&self, path: &Path) -> Edit {
        self.photos.get(path).map(|p| p.edit).unwrap_or_default()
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
            self.message = Some((format!("{what} {n} photo{}", if n > 1 { "s" } else { "" }), false));
        }
    }

    pub fn save_recipe(&mut self) {
        let Some(path) = self.current_path() else { return };
        let mut r = self.settings(&path);
        r.name = self.new_name.trim().to_string();
        if r.name.is_empty() {
            return;
        }
        self.store_recipe(r);
        self.new_name.clear();
    }

    pub fn store_recipe(&mut self, r: Recipe) {
        self.library.retain(|x| x.name != r.name);
        self.library.push(r);
        self.persist_library();
    }

    pub fn persist_library(&mut self) {
        if let Err(e) = recipe::save_library(&self.library) {
            self.message = Some((tf!("Recipes not saved: {e}", "Recettes non enregistrées : {e}"), true));
        }
    }

    /// La recette de l'appareil ou de la bibliothèque qui correspond le mieux.
    pub fn shot_recipe(&self, shot: &Recipe) -> Option<ShotRecipe> {
        let all = self.slots.iter().map(|(_, r)| r).chain(&self.library);
        let (i, differences) = crate::shot::closest(shot, all)?;
        let (name, source) = match self.slots.get(i) {
            Some((slot, r)) => (r.name.clone(), format!("C{slot}")),
            None => (self.library.get(i - self.slots.len())?.name.clone(), tr("My recipes", "Mes recettes").into()),
        };
        Some(ShotRecipe { name, source, differences })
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

    pub fn keep_slot(&mut self, n: usize) {
        if let Some((_, r)) = self.slots.iter().find(|(slot, _)| *slot as usize == n) {
            let r = r.clone();
            self.message = Some((tf!("“{}” copied to “My recipes”", "« {} » copiée dans « Mes recettes »", r.name), false));
            self.store_recipe(r);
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
        self.message = Some((tf!("Settings copied to {n} photo{}", "Réglages copiés sur {n} photo{}", if n > 1 { "s" } else { "" }), false));
    }

    /// Enregistre si un nom est saisi, sinon va le demander.
    pub fn save_or_name_recipe(&mut self) {
        let Some(path) = self.current_path() else { return };
        if self.settings(&path).is_empty() {
            self.message = Some((tr("Change a setting first: the recipe would be empty", "Changez d'abord un réglage : la recette serait vide").into(), false));
        } else if self.new_name.trim().is_empty() {
            self.focus = false;
            self.name_recipe = true;
        } else {
            self.save_recipe();
        }
    }

    pub fn refresh_slots(&mut self) {
        let _ = self.requests.send(Request::ReadSlots);
    }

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
            .map(|source| Job { recipe: self.settings(&source), edit: self.edit_of(&source), source })
            .collect();
        self.cancel.store(false, Ordering::Relaxed);
        self.progress = Some((0, jobs.len(), String::new()));
        let _ = self.requests.send(Request::Export { jobs, folder, output: self.output.clone() });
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
            .map(|source| Job { recipe: self.settings(&source), edit: self.edit_of(&source), source })
            .collect();
        self.cancel.store(false, Ordering::Relaxed);
        self.adjusting = true;
        self.progress = Some((0, jobs.len(), String::new()));
        let _ = self.requests.send(Request::Auto { jobs });
    }

    pub fn cancel_export(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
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

    fn poll_camera(&mut self) {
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

    fn poll_events(&mut self, ctx: &egui::Context) {
        while let Ok(loaded) = self.loaded.try_recv() {
            let picture = loaded.result.map(|(decoded, info)| {
                self.infos.insert(loaded.path.clone(), info);
                picture(ctx, &loaded.path.to_string_lossy(), decoded)
            });
            if loaded.thumb {
                self.thumbs.insert(loaded.path, picture.ok());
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

    fn preview_failed(&mut self, source: PathBuf, settings: Recipe, error: String) {
        self.failed_preview.push((source, settings));
        self.message = Some((tf!("Preview: {error}", "Aperçu : {error}"), true));
    }

    /// Un aperçu déjà développé est en train d'être réaffiché.
    pub fn is_restoring(&self, path: &Path) -> bool {
        self.restoring.as_ref().is_some_and(|(p, s)| p == path && *s == self.settings(path))
    }

    /// Décode hors du fil d'affichage un aperçu gardé en mémoire.
    fn restore(&mut self, ctx: &egui::Context, path: PathBuf, settings: Recipe, jpeg: Arc<Vec<u8>>) {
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

    fn poll_restored(&mut self, ctx: &egui::Context) {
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

    /// Demande à l'appareil un nouvel aperçu quand les réglages changent.
    fn update_preview(&mut self, ctx: &egui::Context) {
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
                if since.elapsed() >= PREVIEW_DELAY && self.developing.is_none() {
                    self.developing = Some(path.clone());
                    let job = Job { source: path, recipe: settings, edit: Edit::default() };
                    let _ = self.requests.send(Request::Preview { job });
                    self.wanted = None;
                }
            }
            _ => self.wanted = Some((Instant::now(), path, settings)),
        }
        ctx.request_repaint_after(Duration::from_millis(150));
    }

    fn make_thumb(&mut self, path: PathBuf, settings: Recipe, jpeg: Arc<Vec<u8>>) {
        let done = self.developed_thumbs.get(&path).is_some_and(|(s, _)| *s == settings);
        let key = (path, settings);
        if !done && !self.thumbing.contains(&key) {
            self.thumbing.push(key.clone());
            let _ = self.thumb_jobs.send((key.0, key.1, jpeg));
        }
    }

    fn poll_thumbs(&mut self, ctx: &egui::Context) {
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
    fn fill_thumbnails(&mut self) {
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
                let job = Job { source: path, recipe: settings, edit: Edit::default() };
                let _ = self.requests.send(Request::Preview { job });
                return;
            }
        }
    }

    fn current_is_up_to_date(&self) -> bool {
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

    /// Les retouches sans les entrées vides, pour comparer deux états.
    fn edits(&self) -> HashMap<PathBuf, Photo> {
        self.photos.iter().filter(|(_, p)| **p != Photo::default()).map(|(k, v)| (k.clone(), v.clone())).collect()
    }

    /// Fin d'un geste : retenir l'état des retouches.
    fn remember(&mut self) {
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

    /// La recette de « Mes recettes » appliquée à la photo affichée.
    pub fn applied_recipe(&self) -> Option<usize> {
        let settings = self.settings(&self.current_path()?);
        if settings.is_empty() {
            return None;
        }
        self.library.iter().position(|r| r.name == settings.name && r.same_look(&settings)).or_else(|| self.library.iter().position(|r| r.same_look(&settings)))
    }

    pub fn move_recipe(&mut self, i: usize, by: isize) {
        let Some(j) = i.checked_add_signed(by).filter(|&j| j < self.library.len() && i < self.library.len()) else { return };
        self.library.swap(i, j);
        self.persist_library();
    }

    pub fn start_rename(&mut self, i: usize) {
        if let Some(r) = self.library.get(i) {
            self.renaming = Some((i, r.name.clone()));
        }
    }

    /// Faux si le nom est vide ou déjà pris par une autre recette.
    pub fn can_rename(&self, i: usize, name: &str) -> bool {
        let name = name.trim();
        !name.is_empty() && !self.library.iter().enumerate().any(|(j, r)| j != i && r.name == name)
    }

    pub fn rename_recipe(&mut self, i: usize, name: &str) {
        if self.can_rename(i, name) && i < self.library.len() {
            self.library[i].name = name.trim().to_string();
            self.persist_library();
            self.renaming = None;
        }
    }

    pub fn delete_recipe(&mut self, i: usize) {
        if i < self.library.len() {
            let r = self.library.remove(i);
            self.message = Some((tf!("Recipe “{}” deleted", "Recette « {} » supprimée", r.name), false));
            self.persist_library();
        }
    }

    /// Toutes « Mes recettes », ou une seule, dans un fichier.
    pub fn export_recipes(&mut self, only: Option<usize>) {
        let list: Vec<Recipe> = match only {
            Some(i) => self.library.get(i).cloned().into_iter().collect(),
            None => self.library.clone(),
        };
        let Some(first) = list.first() else {
            self.message = Some((tr("“My recipes” is empty", "« Mes recettes » est vide").into(), false));
            return;
        };
        let name = match only {
            Some(_) => format!("{}.json", first.name.replace(['/', ':'], "-")),
            None => tr("My recipes.json", "Mes recettes.json").into(),
        };
        let Some(path) = rfd::FileDialog::new().set_title(tr("Save recipes", "Enregistrer les recettes")).set_file_name(name).add_filter(tr("Recipes", "Recettes"), &["json"]).save_file() else {
            return;
        };
        let written = serde_json::to_string_pretty(&list).map_err(|e| e.to_string()).and_then(|s| std::fs::write(&path, s).map_err(|e| e.to_string()));
        self.message = Some(match written {
            Ok(()) => (tf!("{} recipe(s) saved", "{} recette(s) enregistrée(s)", list.len()), false),
            Err(e) => (tf!("Recipes not saved: {e}", "Recettes non enregistrées : {e}"), true),
        });
    }

    pub fn import_recipes(&mut self) {
        let Some(path) = rfd::FileDialog::new().set_title(tr("Import recipes", "Importer des recettes")).add_filter(tr("Recipes", "Recettes"), &["json"]).pick_file() else { return };
        let read = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| recipe::parse_file(&s));
        match read {
            Ok(incoming) => {
                let found = incoming.len();
                let added = recipe::merge(&mut self.library, incoming);
                self.persist_library();
                self.message = Some((tf!("{added} recipe(s) added, {} already there", "{added} recette(s) ajoutée(s), {} déjà présente(s)", found - added), false));
            }
            Err(e) => self.message = Some((tf!("Can't import: {e}", "Import impossible : {e}"), true)),
        }
    }

    /// Ouvre le choix de l'emplacement pour envoyer une recette à l'appareil.
    pub fn open_send(&mut self, recipe: Option<usize>) {
        if self.library.is_empty() {
            self.message = Some((tr("Save a recipe to “My recipes” first", "Enregistrez d'abord une recette dans « Mes recettes »").into(), false));
            return;
        }
        let recipe = recipe.or_else(|| self.applied_recipe()).unwrap_or(0);
        self.sending = Some(SendDialog { recipe, slot: 1 });
    }

    pub fn write_slot(&mut self, send: SendDialog) {
        let Some(recipe) = self.library.get(send.recipe).cloned() else { return };
        self.write_recipe(send.slot, recipe);
    }

    pub fn write_recipe(&mut self, slot: u16, mut recipe: Recipe) {
        if self.camera.ready && self.progress.is_none() && !self.writing_slot {
            recipe.name = recipe.name.trim().to_string();
            recipe.exposure = None;
            self.writing_slot = true;
            self.sending = None;
            let _ = self.requests.send(Request::WriteSlot { slot, recipe });
        }
    }

    pub fn edit_recipe(&mut self, origin: Origin) {
        self.finish_crop(false);
        self.editor = crate::ui::open_editor(self, origin);
    }

    /// La recette appliquée à la photo affichée, sinon une neuve.
    pub fn edit_active_recipe(&mut self) {
        let origin = match self.applied_recipe() {
            Some(i) => Origin::Library(i),
            None => {
                let settings = self.current_path().map(|p| self.settings(&p)).unwrap_or_default();
                let slot = self.slots.iter().find(|(_, r)| !settings.is_empty() && r.same_look(&settings));
                slot.map_or(Origin::New, |(n, _)| Origin::Slot(*n))
            }
        };
        self.edit_recipe(origin);
    }

    /// Où enregistrer la recette de l'éditeur : à la place d'une des miennes,
    /// ou en plus (`None`). Erreur si le nom appartient à une autre.
    pub fn save_target(&self, editor: &Editor) -> Result<Option<usize>, ()> {
        let name = editor.recipe.name.trim();
        let same = self.library.iter().position(|r| r.name == name);
        match editor.origin {
            Origin::Library(i) if same.is_some_and(|j| j != i) => Err(()),
            Origin::Library(i) => Ok(Some(i).filter(|&i| i < self.library.len())),
            _ => Ok(same),
        }
    }

    pub fn save_editor(&mut self) {
        let Some(editor) = self.editor.clone() else { return };
        let mut recipe = editor.recipe.clone();
        recipe.name = recipe.name.trim().to_string();
        let Ok(target) = self.save_target(&editor) else { return };
        if recipe.name.is_empty() {
            return;
        }
        self.message = Some((tf!("“{}” saved to “My recipes”", "« {} » enregistrée dans « Mes recettes »", recipe.name), false));
        match target {
            Some(i) => self.library[i] = recipe,
            None => self.library.push(recipe),
        }
        self.persist_library();
        self.editor = None;
    }

    pub fn restore_slot(&mut self, slot: u16) {
        if self.camera.ready && self.progress.is_none() {
            self.writing_slot = true;
            self.sending = None;
            let _ = self.requests.send(Request::RestoreSlot { slot });
        }
    }

    /// L'emplacement dont la recette est appliquée à la photo affichée.
    pub fn applied_slot(&self) -> Option<u16> {
        let settings = self.settings(&self.current_path()?);
        self.slots.iter().find(|(_, r)| !settings.is_empty() && r.same_look(&settings)).map(|(n, _)| *n)
    }

    pub fn can_move_slots(&self) -> bool {
        self.camera.ready && self.progress.is_none() && !self.writing_slot && self.editor.is_none()
    }

    /// La recette de C`from` prend la place `to`, les autres se décalent.
    pub fn move_slot(&mut self, from: u16, to: u16) {
        let order = crate::camera::fuji::moved(self.slots.len() as u16, from, to);
        if !self.can_move_slots() || order.iter().copied().eq(1..=order.len() as u16) {
            return;
        }
        // Affiché tout de suite ; l'appareil est relu après l'écriture.
        self.slots = (1..).zip(&order).map(|(n, &old)| (n, self.slots[old as usize - 1].1.clone())).collect();
        self.writing_slot = true;
        self.sending = None;
        let _ = self.requests.send(Request::ReorderSlots { order });
    }

    pub fn save_display(&self) {
        let _ = std::fs::create_dir_all(recipe::data_dir());
        if let Ok(json) = serde_json::to_string(&self.display) {
            let _ = std::fs::write(display_file(), json);
        }
    }

    fn screenshot(&mut self, ctx: &egui::Context) {
        let Some(target) = self.options.screenshot.clone() else { return };
        self.frames += 1;
        if self.options.crop && self.frames == 60 {
            self.start_crop();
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
        if self.options.camera && self.shelf.current.is_none() {
            if let Some(first) = self.shelf.files.first().cloned() {
                self.shelf.selection.insert(first.id);
                self.shelf.show(&first);
            }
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

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        #[cfg(target_os = "macos")]
        if self.menu.as_ref().is_some_and(|m| m.asked()) {
            self.updater.check(&ctx, false);
        }
        self.poll_camera();
        self.poll_events(&ctx);
        self.poll_card(&ctx);
        self.poll_restored(&ctx);
        self.poll_thumbs(&ctx);
        self.update_preview(&ctx);
        self.fill_thumbnails();
        crate::ui::draw(self, ui);
        // Un curseur que l'on fait glisser ne compte que pour une étape.
        if !ctx.input(|i| i.pointer.any_down()) {
            self.remember();
        }
        // L'état de l'appareil change hors de la fenêtre : le relire régulièrement.
        ctx.request_repaint_after(Duration::from_millis(500));
        self.screenshot(&ctx);
    }
}
