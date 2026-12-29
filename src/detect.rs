//! La détection du sujet par macOS (Vision). Le téléphone a la sienne, en Kotlin.

use crate::lang::tr;
use crate::layer::{self, Layer};
use crate::output::Output;
use image::{DynamicImage, GrayImage, RgbImage};

/// Grand côté de la copie sur laquelle macOS cherche le sujet.
const DETECT_SIZE: u32 = 1600;

/// L'image développée avec ses calques, les uns sur les autres. `shot` : l'image
/// de prise de vue, sur laquelle le sujet a été choisi à l'écran.
pub fn render(developed: &[u8], shot: &[u8], layers: &[Layer]) -> Result<Vec<u8>, String> {
    let subjects = match layers.iter().any(Layer::is_subject) {
        true => detect(&crate::raf::decode_upright(shot)?.to_rgb8())?,
        false => Vec::new(),
    };
    layer::render_with(developed, layers, &subjects)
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
