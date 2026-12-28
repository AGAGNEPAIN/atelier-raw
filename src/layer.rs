//! Les calques : des zones de la photo (ovale, dégradé linéaire, ou sujet trouvé par macOS) où
//! l'exposition, les tons et la couleur changent. Tout se calcule sur le Mac, à
//! partir de l'image développée : ce qu'on voit est ce qui est enregistré.

use crate::lang::tr;

use crate::effects::{self, Tune};
use crate::output::{Chroma, Output};
use image::{DynamicImage, GrayImage, RgbImage, imageops};
use serde::{Deserialize, Serialize};

/// Grand côté de la copie sur laquelle macOS cherche le sujet.
const DETECT_SIZE: u32 = 1600;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum Shape {
    /// Centre et rayons en fractions de la largeur et de la hauteur de la photo
    /// droite ; `feather` : la part du rayon sur laquelle le bord s'adoucit ;
    /// `angle` : en degrés, dans le sens des aiguilles d'une montre.
    Oval {
        x: f32,
        y: f32,
        rx: f32,
        ry: f32,
        feather: f32,
        #[serde(default)]
        angle: f32,
    },
    /// Un dégradé : plein d'un côté d'une droite, nul de l'autre. `x`, `y` : un
    /// point de la droite du milieu ; `size` : la largeur du fondu, en hauteurs
    /// de photo ; `angle` : en degrés, 0 pour plein en haut.
    Linear { x: f32, y: f32, angle: f32, size: f32 },
    /// Les sujets gardés, par rang ; vide : tous.
    Subject { picked: Vec<usize> },
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Layer {
    pub shape: Shape,
    /// Vrai : les réglages vont autour de la zone, pas dedans.
    pub outside: bool,
    pub tune: Tune,
}

impl Layer {
    /// Un calque neuf : l'entourage assombri d'un diaphragme, pour qu'on voie l'effet.
    pub fn new(shape: Shape) -> Layer {
        Layer { shape, outside: true, tune: Tune { exposure: -1.0, ..Default::default() } }
    }

    pub fn oval() -> Layer {
        Layer::new(Shape::Oval { x: 0.5, y: 0.5, rx: 0.3, ry: 0.35, feather: 0.5, angle: 0.0 })
    }

    /// Plein en haut : là où va d'habitude un ciel à retenir.
    pub fn linear() -> Layer {
        Layer { outside: false, ..Layer::new(Shape::Linear { x: 0.5, y: 0.4, angle: 0.0, size: 0.35 }) }
    }

    pub fn subject() -> Layer {
        Layer::new(Shape::Subject { picked: Vec::new() })
    }

    pub fn is_subject(&self) -> bool {
        matches!(self.shape, Shape::Subject { .. })
    }

    /// Le masque à la taille voulue : 0 laisse la photo, 255 applique les
    /// réglages du calque. `subjects` : ce que la détection a trouvé.
    pub fn mask(&self, width: u32, height: u32, subjects: &[GrayImage]) -> GrayImage {
        let mut mask = match &self.shape {
            Shape::Oval { x, y, rx, ry, feather, angle } => {
                let feather = feather.clamp(0.02, 1.0);
                let (w, h) = (width as f32, height as f32);
                let (sin, cos) = angle.to_radians().sin_cos();
                GrayImage::from_fn(width, height, |px, py| {
                    // En pixels, pour tourner sans déformer, puis le long des axes de l'ovale.
                    let (a, b) = (px as f32 + 0.5 - x * w, py as f32 + 0.5 - y * h);
                    let dx = (cos * a + sin * b) / (rx.max(0.01) * w);
                    let dy = (cos * b - sin * a) / (ry.max(0.01) * h);
                    let t = ((1.0 - (dx * dx + dy * dy).sqrt()) / feather).clamp(0.0, 1.0);
                    image::Luma([(t * t * (3.0 - 2.0 * t) * 255.0).round() as u8])
                })
            }
            Shape::Linear { x, y, angle, size } => {
                let (w, h) = (width as f32, height as f32);
                let (sin, cos) = angle.to_radians().sin_cos();
                let length = size.max(0.005) * h;
                GrayImage::from_fn(width, height, |px, py| {
                    // La distance à la droite du milieu, comptée vers le côté nul.
                    let across = cos * (py as f32 + 0.5 - y * h) - sin * (px as f32 + 0.5 - x * w);
                    let t = (0.5 - across / length).clamp(0.0, 1.0);
                    image::Luma([(t * t * (3.0 - 2.0 * t) * 255.0).round() as u8])
                })
            }
            Shape::Subject { picked } => {
                let mut all = GrayImage::new(width, height);
                for (i, one) in subjects.iter().enumerate() {
                    if !picked.is_empty() && !picked.contains(&i) {
                        continue;
                    }
                    let one = imageops::resize(one, width, height, imageops::FilterType::Triangle);
                    all.iter_mut().zip(one.iter()).for_each(|(a, &b)| *a = (*a).max(b));
                }
                all
            }
        };
        // Sans sujet trouvé, rien ne change, dedans comme autour.
        let empty = matches!(self.shape, Shape::Subject { .. }) && subjects.is_empty();
        if self.outside && !empty {
            imageops::invert(&mut mask);
        }
        mask
    }
}

/// L'image développée avec ses calques, les uns sur les autres. `shot` : l'image
/// de prise de vue, sur laquelle le sujet a été choisi à l'écran.
pub fn render(developed: &[u8], shot: &[u8], layers: &[Layer]) -> Result<Vec<u8>, String> {
    let mut image = crate::raf::decode_upright(developed)?.to_rgb8();
    let (w, h) = image.dimensions();
    let subjects = match layers.iter().any(Layer::is_subject) {
        true => detect(&crate::raf::decode_upright(shot)?.to_rgb8())?,
        false => Vec::new(),
    };
    for layer in layers {
        effects::apply(&mut image, &layer.tune, &layer.mask(w, h, &subjects));
    }
    let output = Output { recompress: true, quality: 97, chroma: Chroma::Full, ..Default::default() };
    output.encode(&DynamicImage::ImageRgb8(image), &crate::edit::kept_segments(developed, true))
}

/// Les sujets que macOS trouve dans la photo, un masque chacun. Tout se passe
/// sur l'ordinateur.
#[cfg(target_os = "macos")]
pub fn detect(image: &RgbImage) -> Result<Vec<GrayImage>, String> {
    use objc2::rc::{Retained, autoreleasepool};
    use objc2::runtime::AnyClass;
    use objc2::AnyThread;
    use objc2_foundation::{NSArray, NSData, NSDictionary, NSIndexSet, NSNotFound};
    use objc2_vision::{VNGenerateForegroundInstanceMaskRequest, VNImageRequestHandler, VNRequest};

    if AnyClass::get(c"VNGenerateForegroundInstanceMaskRequest").is_none() {
        return Err(tr("subject detection needs macOS 14 or later", "la détection du sujet demande macOS 14 ou plus récent").into());
    }
    let small = DynamicImage::ImageRgb8(image.clone()).thumbnail(DETECT_SIZE, DETECT_SIZE);
    let jpeg = Output { recompress: true, quality: 92, ..Default::default() }.encode(&small, &[])?;
    autoreleasepool(|_| {
        let data = NSData::with_bytes(&jpeg);
        let handler = VNImageRequestHandler::initWithData_options(VNImageRequestHandler::alloc(), &data, &NSDictionary::new());
        let request = unsafe { VNGenerateForegroundInstanceMaskRequest::new() };
        let plain: Retained<VNRequest> = Retained::into_super(Retained::into_super(request.clone()));
        handler.performRequests_error(&NSArray::from_retained_slice(&[plain])).map_err(|e| e.localizedDescription().to_string())?;
        let Some(found) = (unsafe { request.results() }).and_then(|r| r.firstObject()) else { return Ok(Vec::new()) };
        let all = unsafe { found.allInstances() };
        let mut masks = Vec::new();
        let mut index = all.firstIndex();
        while index != NSNotFound as usize {
            let one = NSIndexSet::indexSetWithIndex(index);
            let buffer = unsafe { found.generateScaledMaskForImageForInstances_fromRequestHandler_error(&one, &handler) }
                .map_err(|e| e.localizedDescription().to_string())?;
            masks.push(gray(&buffer)?);
            index = all.indexGreaterThanIndex(index);
        }
        Ok(masks)
    })
}

/// Le masque rendu par macOS (un nombre par pixel) en niveaux de gris.
#[cfg(target_os = "macos")]
fn gray(buffer: &objc2_core_video::CVPixelBuffer) -> Result<GrayImage, String> {
    use objc2_core_video::*;
    let unreadable = || tr("the subject mask can't be read", "le masque du sujet est illisible").to_string();
    if unsafe { CVPixelBufferLockBaseAddress(buffer, CVPixelBufferLockFlags::ReadOnly) } != 0 {
        return Err(unreadable());
    }
    let (w, h) = (CVPixelBufferGetWidth(buffer), CVPixelBufferGetHeight(buffer));
    let stride = CVPixelBufferGetBytesPerRow(buffer);
    let format = CVPixelBufferGetPixelFormatType(buffer);
    let start = CVPixelBufferGetBaseAddress(buffer) as *const u8;
    let float = format == kCVPixelFormatType_OneComponent32Float;
    let known = float || format == kCVPixelFormatType_OneComponent8;
    let mask = (known && !start.is_null()).then(|| {
        GrayImage::from_fn(w as u32, h as u32, |x, y| {
            // SAFETY : la ligne `y` commence à `stride * y`, et `x` reste dans la largeur.
            let value = unsafe {
                let row = start.add(stride * y as usize);
                match float {
                    true => (row.cast::<f32>().add(x as usize).read_unaligned().clamp(0.0, 1.0) * 255.0).round() as u8,
                    false => *row.add(x as usize),
                }
            };
            image::Luma([value])
        })
    });
    unsafe { CVPixelBufferUnlockBaseAddress(buffer, CVPixelBufferLockFlags::ReadOnly) };
    mask.ok_or_else(unreadable)
}

#[cfg(not(target_os = "macos"))]
pub fn detect(_: &RgbImage) -> Result<Vec<GrayImage>, String> {
    Err(tr("subject detection needs a Mac", "la détection du sujet demande un Mac").into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_oval_keeps_its_middle_and_changes_around_it() {
        let layer = Layer::oval();
        let mask = layer.mask(100, 80, &[]);
        assert_eq!((mask.get_pixel(50, 40).0[0], mask.get_pixel(0, 0).0[0]), (0, 255));
        let inside = Layer { outside: false, ..layer }.mask(100, 80, &[]);
        assert_eq!(inside.get_pixel(50, 40).0[0], 255);
        // Aucun sujet trouvé : rien ne change.
        assert!(Layer::subject().mask(10, 10, &[]).iter().all(|&v| v == 0));
    }

    #[test]
    fn a_turned_oval_swaps_its_axes() {
        let mut layer = Layer { outside: false, ..Layer::oval() };
        let Shape::Oval { rx, ry, angle, feather, .. } = &mut layer.shape else { unreachable!() };
        (*rx, *ry, *angle, *feather) = (0.4, 0.1, 90.0, 0.1);
        // 200 × 100 : couché, 80 pixels de demi-largeur ; debout, 80 de demi-hauteur.
        let mask = layer.mask(200, 100, &[]);
        assert_eq!((mask.get_pixel(100, 95).0[0], mask.get_pixel(130, 50).0[0]), (255, 0));
        assert_eq!(mask.get_pixel(100, 10).0[0], 255);
    }

    #[test]
    fn a_linear_gradient_fades_across_its_line() {
        let mut layer = Layer::linear();
        let mask = layer.mask(100, 200, &[]);
        let at = |m: &GrayImage, x, y| m.get_pixel(x, y).0[0];
        assert_eq!((at(&mask, 5, 0), at(&mask, 95, 199)), (255, 0));
        // Au milieu du fondu, à 40 % de la hauteur : à moitié.
        assert!(at(&mask, 50, 80).abs_diff(128) < 5);
        // Tourné d'un quart : plein à droite.
        let Shape::Linear { angle, y, .. } = &mut layer.shape else { unreachable!() };
        (*angle, *y) = (90.0, 0.5);
        let mask = layer.mask(100, 200, &[]);
        assert_eq!((at(&mask, 99, 100), at(&mask, 0, 100)), (255, 0));
    }

    #[test]
    fn layers_stack_on_the_developed_picture() {
        let flat = DynamicImage::ImageRgb8(RgbImage::from_pixel(64, 48, image::Rgb([200, 200, 200])));
        let jpeg = Output { recompress: true, quality: 97, ..Default::default() }.encode(&flat, &[]).unwrap();
        let joined = render(&jpeg, &jpeg, &[Layer::oval(), Layer::oval()]).unwrap();
        let image = crate::raf::decode_upright(&joined).unwrap().to_rgb8();
        assert_eq!(image.dimensions(), (64, 48));
        assert!(image.get_pixel(32, 24).0[0] > 190 && image.get_pixel(1, 1).0[0] < 110);
    }

    /// À lancer à la main : `PHOTOS=dossier cargo test detects -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn detects_subjects_in_pictures() {
        let folder = std::env::var("PHOTOS").expect("PHOTOS");
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            let image = image::open(entry.path()).unwrap().to_rgb8();
            let found = detect(&image).unwrap();
            let shares: Vec<String> = found
                .iter()
                .map(|m| format!("{}x{} {:.0}%", m.width(), m.height(), m.iter().filter(|&&v| v > 127).count() as f32 * 100.0 / m.len() as f32))
                .collect();
            println!("{:?}: {shares:?}", entry.file_name());
        }
    }
}
