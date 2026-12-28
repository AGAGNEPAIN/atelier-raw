//! État de l'application et échanges avec les fils de travail.

use crate::lang::tr;

use crate::analysis;
use crate::camera::worker::{self, Event, Job, Request};
use crate::edit::{Edit, Frame};
use crate::layer::Layer;
use crate::history::History;
use crate::output::Output;
use crate::previews::Previews;
use crate::raf;
use crate::shelf::Shelf;
use crate::recipe::{self, Recipe};
use crate::saved;
use crate::thumbs;
use crate::Options;
use egui::{ColorImage, TextureHandle, TextureOptions};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

mod camera;
mod edits;
mod folder;
mod pictures;
mod preview;
mod recipes;
mod screenshot;

use pictures::*;

const THUMB_SIZE: u32 = 320;
const VIEW_SIZE: u32 = 2560;
/// Assez grande pour juger, assez petite pour suivre un curseur.
const APPROX_SIZE: u32 = 1600;
const PREVIEW_DELAY: Duration = Duration::from_millis(300);

/// Les réglages propres à une photo.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Photo {
    pub settings: Recipe,
    pub edit: Edit,
    pub layers: Vec<Layer>,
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
    /// Copie réduite à retoucher pour l'aperçu approché.
    pub base: Option<ColorImage>,
}

/// L'image montrée en attendant l'appareil : une imitation des réglages.
pub struct Approximation {
    path: PathBuf,
    from: Recipe,
    to: Recipe,
    pub texture: TextureHandle,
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
    /// La petite image de l'Exif, en attendant la nette.
    quick: bool,
    result: Result<(Decoded, raf::Info), String>,
}

/// Un aperçu repris de la mémoire et décodé : photo, recette, image.
type Restored = (PathBuf, Recipe, Result<Decoded, String>);

/// Un rendu à réduire en vignette : photo, recette, JPEG.
type ThumbJob = (PathBuf, Recipe, Arc<Vec<u8>>);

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
    pub approximation: Option<Approximation>,
    pub layers: crate::layers::Layers,
    /// L'imitation qui s'efface sur le rendu qui vient d'arriver.
    pub fading: Option<(PathBuf, TextureHandle, Instant)>,
    /// La photo que l'appareil est en train de développer.
    pub developing: Option<PathBuf>,
    wanted: Option<(Instant, PathBuf, Recipe)>,
    failed_preview: Vec<(PathBuf, Recipe)>,
    /// Vignettes avec la recette appliquée.
    pub developed_thumbs: HashMap<PathBuf, (Recipe, Picture)>,
    thumbing: Vec<(PathBuf, Recipe)>,
    thumb_jobs: Sender<ThumbJob>,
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
    pub(crate) previews: Previews,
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
    load_queue: Sender<PathBuf>,
    thumb_queue: thumbs::Queue,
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

fn edits_file() -> PathBuf {
    recipe::data_dir().join("retouches.json")
}

fn display_file() -> PathBuf {
    recipe::data_dir().join("affichage.json")
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, options: Options) -> Self {
        crate::ui::theme(&cc.egui_ctx);
        let (requests, request_rx) = channel();
        let (event_tx, events) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (loads_done, loaded) = channel();
        let load_queue = start_loader(cc.egui_ctx.clone(), loads_done.clone());
        let thumb_queue = start_thumb_loaders(cc.egui_ctx.clone(), loads_done);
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
            approximation: None,
            layers: Default::default(),
            fading: None,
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
            thumb_queue,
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

    pub fn is_modified(&self, path: &Path) -> bool {
        self.photos.get(path).is_some_and(|p| !p.settings.is_empty() || !p.edit.is_identity() || !p.layers.is_empty())
    }

    pub fn current_path(&self) -> Option<PathBuf> {
        self.files.get(self.current?).cloned()
    }

    /// Les photos visées par une recette ou un export.
    pub fn targets(&self) -> Vec<PathBuf> {
        self.selection.iter().filter_map(|&i| self.files.get(i).cloned()).collect()
    }

    pub fn settings(&self, path: &Path) -> Recipe {
        self.photos.get(path).map(|p| p.settings.clone()).unwrap_or_default()
    }

    pub fn layers_of(&self, path: &Path) -> Vec<Layer> {
        self.photos.get(path).map(|p| p.layers.clone()).unwrap_or_default()
    }

    pub fn edit_of(&self, path: &Path) -> Edit {
        self.photos.get(path).map(|p| p.edit).unwrap_or_default()
    }

    pub fn save_display(&self) {
        let _ = std::fs::create_dir_all(recipe::data_dir());
        if let Ok(json) = serde_json::to_string(&self.display) {
            let _ = std::fs::write(display_file(), json);
        }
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
        self.update_approximation(&ctx);
        self.update_layers(&ctx);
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
