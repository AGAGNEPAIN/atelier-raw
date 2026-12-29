//! Les calques à l'écran : l'image développée, les sujets trouvés, et l'image
//! composée, recalculée hors du fil d'affichage à chaque geste.

use crate::lang::tr;

use crate::app::App;
use crate::layer::{Layer, Shape};
use crate::raf;
use crate::recipe::Recipe;
use egui::{ColorImage, TextureHandle, TextureOptions};
use image::{DynamicImage, GrayImage, RgbImage};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

/// Grand côté de l'image composée pour l'écran, et de celle cherchant le sujet.
const SIZE: u32 = 2560;
const DETECT_SIZE: u32 = 1600;
/// Rendus décodés et détections gardés en mémoire.
const KEPT: usize = 4;
/// Masques gardés : bouger la lumière ou la couleur ne les recalcule pas.
const MASKS: usize = 12;

type Key = (PathBuf, Recipe);
pub type Subjects = Arc<Vec<GrayImage>>;

enum Done {
    Picture(Key, Result<RgbImage, String>),
    Subjects(PathBuf, Result<Vec<GrayImage>, String>),
    /// L'image composée, et sa copie réduite pour l'histogramme.
    Composed(Box<Made>, RgbImage, RgbImage),
}

/// Ce dont l'image composée est faite : la refaire quand cela change.
#[derive(Clone, PartialEq)]
struct Made {
    path: PathBuf,
    /// Les réglages du rendu qui sert de fond, et ceux demandés.
    under: Recipe,
    base: Recipe,
    layers: Vec<Layer>,
    found: bool,
}

struct Shown {
    made: Made,
    texture: TextureHandle,
    /// Copie réduite pour l'histogramme.
    sample: ColorImage,
}

/// Ce qui décide d'un masque.
#[derive(Clone, PartialEq)]
struct Area {
    path: PathBuf,
    shape: Shape,
    outside: bool,
    size: (u32, u32),
    found: bool,
}

/// Du plus ancien au plus récent.
type Kept = Vec<(Area, Arc<GrayImage>)>;

/// Les masques déjà calculés, partagés avec le fil qui compose.
#[derive(Clone, Default)]
struct Masks(Arc<Mutex<Kept>>);


impl Masks {
    fn get(&self, path: &Path, layer: &Layer, size: (u32, u32), subjects: Option<&Subjects>) -> Arc<GrayImage> {
        let found = layer.is_subject() && subjects.is_some();
        let area = Area { path: path.to_path_buf(), shape: layer.shape.clone(), outside: layer.outside, size, found };
        if let Some((_, mask)) = self.0.lock().unwrap().iter().find(|(a, _)| *a == area) {
            return mask.clone();
        }
        let mask = Arc::new(layer.mask(size.0, size.1, subjects.map_or(&[], |s| s.as_slice())));
        let mut kept = self.0.lock().unwrap();
        if kept.len() >= MASKS {
            kept.remove(0);
        }
        kept.push((area, mask.clone()));
        mask
    }
}

pub struct Layers {
    /// Le panneau de droite montre les calques plutôt que les réglages.
    pub tab: bool,
    /// Le calque qu'on modifie.
    pub selected: usize,
    pub show_area: bool,
    /// La poignée tirée, la forme et le point de départ (fractions de l'image).
    pub drag: Option<(u8, Shape, egui::Pos2)>,
    pictures: Vec<(Key, Arc<RgbImage>)>,
    decoding: Vec<Key>,
    subjects: Vec<(PathBuf, Result<Subjects, String>)>,
    detecting: Option<PathBuf>,
    /// Une composition à la fois : la suivante part des derniers réglages.
    composing: bool,
    shown: Option<Shown>,
    /// La zone du calque choisi, en rouge transparent.
    red: Option<(Area, TextureHandle)>,
    masks: Masks,
    done: (Sender<Done>, Receiver<Done>),
}

impl Default for Layers {
    fn default() -> Self {
        Layers {
            tab: false,
            selected: 0,
            show_area: false,
            drag: None,
            pictures: Vec::new(),
            decoding: Vec::new(),
            subjects: Vec::new(),
            detecting: None,
            composing: false,
            shown: None,
            red: None,
            masks: Masks::default(),
            done: channel(),
        }
    }
}

impl Layers {
    fn shown(&self, path: &Path) -> Option<&Shown> {
        self.shown.as_ref().filter(|s| s.made.path == path)
    }

    /// L'image composée de la photo et ce qu'elle est.
    pub fn picture(&self, path: &Path) -> Option<(TextureHandle, &'static str)> {
        let shown = self.shown(path)?;
        // Sinon le rendu demandé n'est pas là, et ses réglages sont imités.
        let note = match (shown.made.under == shown.made.base, shown.made.base.is_empty()) {
            (false, _) => tr("Updating preview…", "Mise à jour de l'aperçu…"),
            (true, true) => tr("With layers", "Avec calques"),
            (true, false) => tr("Developed by the camera, with layers", "Développé par l'appareil, avec calques"),
        };
        Some((shown.texture.clone(), note))
    }

    pub fn sample(&self, path: &Path) -> Option<&ColorImage> {
        self.shown(path).map(|s| &s.sample)
    }

    pub fn red(&self, path: &Path) -> Option<&TextureHandle> {
        self.red.as_ref().filter(|(a, _)| a.path == path).map(|(_, t)| t)
    }

    pub fn settled(&self, path: &Path) -> bool {
        !self.composing && self.shown(path).is_some()
    }

    pub fn subjects(&self, path: &Path) -> Option<&Result<Subjects, String>> {
        self.subjects.iter().find(|(p, _)| p == path).map(|(_, s)| s)
    }

    fn decoded(&self, key: &Key) -> Option<Arc<RgbImage>> {
        self.pictures.iter().find(|(k, _)| k == key).map(|(_, i)| i.clone())
    }

    /// La détection du sujet, hors du fil d'affichage.
    fn detect(&mut self, ctx: &egui::Context, path: &Path) {
        if self.detecting.is_some() || self.subjects(path).is_some() {
            return;
        }
        self.detecting = Some(path.to_path_buf());
        let (path, done, ctx) = (path.to_path_buf(), self.done.0.clone(), ctx.clone());
        std::thread::spawn(move || {
            let found = raf::jpeg_bytes(&path)
                .and_then(|jpeg| raf::decode_upright(&jpeg))
                .and_then(|img| crate::detect::detect(&img.thumbnail(DETECT_SIZE, DETECT_SIZE).to_rgb8()));
            let _ = done.send(Done::Subjects(path, found));
            ctx.request_repaint();
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(done) = self.done.1.try_recv() {
            match done {
                Done::Picture(key, result) => {
                    self.decoding.retain(|k| *k != key);
                    if let Ok(image) = result {
                        self.pictures.push((key, Arc::new(image)));
                        if self.pictures.len() > KEPT {
                            let _ = self.pictures.remove(0);
                        }
                    }
                }
                Done::Subjects(path, found) => {
                    self.detecting = None;
                    self.subjects.push((path, found.map(Arc::new)));
                    if self.subjects.len() > KEPT {
                        let _ = self.subjects.remove(0);
                    }
                }
                Done::Composed(made, image, small) => {
                    self.composing = false;
                    let color = |i: &RgbImage| ColorImage::from_rgb([i.width() as usize, i.height() as usize], i.as_raw());
                    let texture = ctx.load_texture("layers", color(&image), TextureOptions::LINEAR);
                    self.shown = Some(Shown { made: *made, texture, sample: color(&small) });
                }
            }
        }
    }
}

impl App {
    pub fn add_layer(&mut self, layer: Layer) {
        let Some(path) = self.current_path() else { return };
        let layers = &mut self.photos.entry(path).or_default().layers;
        layers.push(layer);
        self.layers.selected = layers.len() - 1;
        self.layers.tab = true;
    }

    pub fn remove_layer(&mut self, i: usize) {
        if let Some(photo) = self.current_path().and_then(|p| self.photos.get_mut(&p))
            && i < photo.layers.len() {
                photo.layers.remove(i);
                self.layers.selected = self.layers.selected.min(photo.layers.len().saturating_sub(1));
            }
    }

    /// Le calque choisi de la photo affichée, avec sa place.
    pub fn selected_layer(&self) -> Option<(usize, Layer)> {
        let mut layers = self.layers_of(&self.current_path()?);
        let i = self.layers.selected.min(layers.len().checked_sub(1)?);
        Some((i, layers.swap_remove(i)))
    }

    pub fn set_layer(&mut self, i: usize, layer: Layer) {
        if let Some(slot) = self.current_path().and_then(|p| self.photos.get_mut(&p)).and_then(|p| p.layers.get_mut(i)) {
            *slot = layer;
        }
    }

    pub fn flip_layer(&mut self) {
        if let Some((i, mut layer)) = self.selected_layer() {
            layer.outside = !layer.outside;
            self.set_layer(i, layer);
        }
    }

    pub fn next_layer(&mut self) {
        let count = self.current_path().map_or(0, |p| self.layers_of(&p).len());
        if count > 0 {
            self.layers.selected = (self.layers.selected.min(count - 1) + 1) % count;
        }
    }

    /// Décode un rendu à la taille de l'écran : le fichier lui-même si la
    /// recette est vide, sinon le rendu de l'appareil gardé en mémoire.
    fn decode_for_layers(&mut self, ctx: &egui::Context, key: &Key) {
        if self.layers.decoded(key).is_some() || self.layers.decoding.contains(key) {
            return;
        }
        let kept = match key.1.is_empty() {
            true => None,
            false => match self.previews.get(&key.0, &key.1) {
                Some(jpeg) => Some(jpeg),
                None => return,
            },
        };
        self.layers.decoding.push(key.clone());
        let (key, done, ctx) = (key.clone(), self.layers.done.0.clone(), ctx.clone());
        std::thread::spawn(move || {
            let jpeg = match kept {
                Some(jpeg) => Ok(jpeg),
                None => raf::jpeg_bytes(&key.0).map(Arc::new),
            };
            let image = jpeg.and_then(|j| raf::decode_upright(&j)).map(|i| match i.width().max(i.height()) > SIZE {
                true => i.thumbnail(SIZE, SIZE).to_rgb8(),
                false => i.to_rgb8(),
            });
            let _ = done.send(Done::Picture(key, image));
            ctx.request_repaint();
        });
    }

    /// Tient l'image composée et la zone rouge à jour.
    pub fn update_layers(&mut self, ctx: &egui::Context) {
        self.layers.poll(ctx);
        let Some(path) = self.current_path() else { return };
        let layers = self.layers_of(&path);
        if layers.is_empty() {
            self.layers.shown = None;
            self.layers.red = None;
            return;
        }
        if layers.iter().any(Layer::is_subject) {
            self.layers.detect(ctx, &path);
        }
        // Un JPEG ne se développe pas : il est son propre rendu.
        let base = if raf::is_raf(&path) { self.settings(&path) } else { Recipe::default() };
        let ready = |app: &App, s: &Recipe| s.is_empty() || app.previews.get_ready(&path, s);
        // Le fond : le rendu des réglages, ou à défaut le précédent.
        let under = if ready(self, &base) {
            base.clone()
        } else {
            let last = self.layers.shown(&path).map(|s| s.made.under.clone());
            last.filter(|s| ready(self, s)).unwrap_or_default()
        };
        let under_key = (path.clone(), under.clone());
        self.decode_for_layers(ctx, &under_key);
        let Some(picture) = self.layers.decoded(&under_key) else { return };
        let size = picture.dimensions();

        let selected = self.layers.selected.min(layers.len() - 1);
        if self.layers.tab && self.layers.show_area {
            let layer = &layers[selected];
            let found = self.layers.subjects(&path).and_then(|s| s.as_ref().ok()).cloned();
            let area = Area { path: path.clone(), shape: layer.shape.clone(), outside: layer.outside, size, found: layer.is_subject() && found.is_some() };
            if !self.layers.red.as_ref().is_some_and(|(a, _)| *a == area) {
                let mask = self.layers.masks.get(&path, layer, size, found.as_ref());
                let pixels = mask.iter().map(|&m| egui::Color32::from_rgba_unmultiplied(255, 40, 40, (m as u32 * 120 / 255) as u8)).collect();
                let image = ColorImage::new([size.0 as usize, size.1 as usize], pixels);
                self.layers.red = Some((area, ctx.load_texture("layer-area", image, TextureOptions::LINEAR)));
            }
        } else {
            self.layers.red = None;
        }

        let found = self.layers.subjects(&path).is_some();
        let made = Made { path: path.clone(), under, base, layers, found };
        if self.layers.composing || self.layers.shown.as_ref().is_some_and(|s| s.made == made) {
            return;
        }
        self.layers.composing = true;
        let shot = self.infos.get(&path).map(|i| i.shot.clone()).unwrap_or_default();
        let subjects = self.layers.subjects(&path).and_then(|s| s.as_ref().ok()).cloned();
        let masks = self.layers.masks.clone();
        let (done, ctx) = (self.layers.done.0.clone(), ctx.clone());
        std::thread::spawn(move || {
            let mut image = (*picture).clone();
            if made.under != made.base
                && let Some(look) = crate::approx::look(&shot, &made.under, &made.base) {
                    image.pixels_mut().for_each(|p| p.0 = look.apply(p.0));
                }
            for layer in &made.layers {
                let mask = masks.get(&made.path, layer, size, subjects.as_ref());
                crate::effects::apply(&mut image, &layer.tune, &mask);
            }
            let small = DynamicImage::ImageRgb8(image.clone()).thumbnail(600, 600).to_rgb8();
            let _ = done.send(Done::Composed(Box::new(made), image, small));
            ctx.request_repaint();
        });
    }
}
