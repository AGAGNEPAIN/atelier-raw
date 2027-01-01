//! Lecture d'un fichier photo sans l'appareil : le JPEG intégré au RAF et
//! les informations de prise de vue.

use crate::lang::tr;

use crate::recipe::Recipe;
use image::DynamicImage;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::Path;

pub fn is_raf(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("raf"))
}

pub fn is_supported(path: &Path) -> bool {
    path.extension().is_some_and(|e| {
        ["raf", "jpg", "jpeg"].iter().any(|k| e.eq_ignore_ascii_case(k))
    })
}

/// Les octets JPEG d'une photo : le fichier lui-même, ou le JPEG intégré au RAF
/// (position et longueur en tête de fichier, aux octets 84 et 88).
pub fn jpeg_bytes(path: &Path) -> Result<Vec<u8>, String> {
    let err = |e: std::io::Error| e.to_string();
    if !is_raf(path) {
        return std::fs::read(path).map_err(err);
    }
    let mut file = std::fs::File::open(path).map_err(err)?;
    let mut head = [0u8; 92];
    file.read_exact(&mut head).map_err(err)?;
    if &head[..15] != b"FUJIFILMCCD-RAW" {
        return Err(tr("not a RAF file", "ce n'est pas un fichier RAF").into());
    }
    let offset = u32::from_be_bytes([head[84], head[85], head[86], head[87]]) as u64;
    let length = u32::from_be_bytes([head[88], head[89], head[90], head[91]]) as u64;
    if length == 0 || length > 64 << 20 {
        return Err(tr("RAF without an embedded image", "RAF sans image intégrée").into());
    }
    file.seek(SeekFrom::Start(offset)).map_err(err)?;
    let mut jpeg = vec![0; length as usize];
    file.read_exact(&mut jpeg).map_err(err)?;
    Ok(jpeg)
}

#[derive(Clone, Default)]
pub struct Info {
    pub camera: String,
    pub lens: String,
    pub date: String,
    pub exposure: String,
    /// Les réglages de développement du boîtier à la prise de vue.
    pub shot: Recipe,
}

fn exif_of(jpeg: &[u8]) -> Option<exif::Exif> {
    exif::Reader::new().read_from_container(&mut Cursor::new(jpeg)).ok()
}

fn shot_of(x: &exif::Exif) -> Recipe {
    let Some(exif::Value::Undefined(note, _)) = x.get_field(exif::Tag::MakerNote, exif::In::PRIMARY).map(|f| &f.value) else {
        return Recipe::default();
    };
    let mut shot = crate::shot::settings(note);
    if shot.film.is_some() {
        // 1 = sRGB ; « non calibré » désigne ici Adobe RGB.
        let space = x.get_field(exif::Tag::ColorSpace, exif::In::PRIMARY).and_then(|f| f.value.get_uint(0));
        shot.color_space = space.map(|v| if v == 1 { 1 } else { 2 });
        shot.exposure = Some(0);
    }
    shot
}

/// La plage dynamique de la prise de vue, si le fichier la note.
pub fn shot_dr(path: &Path) -> Option<i32> {
    info(&jpeg_bytes(path).ok()?).shot.dr
}

pub fn info(jpeg: &[u8]) -> Info {
    let Some(x) = exif_of(jpeg) else { return Info::default() };
    let get = |tag| {
        x.get_field(tag, exif::In::PRIMARY)
            // Certains champs (l'objectif) sont suivis de chaînes vides.
            .map(|f| {
                let v = f.display_value().to_string();
                v.split("\", \"").next().unwrap_or_default().trim_matches('"').trim().to_string()
            })
            .unwrap_or_default()
    };
    let mut parts = Vec::new();
    for (tag, before, after) in [
        (exif::Tag::ExposureTime, "", " s"),
        (exif::Tag::FNumber, "f/", ""),
        (exif::Tag::PhotographicSensitivity, "ISO ", ""),
        (exif::Tag::FocalLength, "", " mm"),
    ] {
        let v = get(tag);
        if !v.is_empty() {
            parts.push(format!("{before}{v}{after}"));
        }
    }
    Info {
        camera: get(exif::Tag::Model),
        lens: get(exif::Tag::LensModel),
        date: get(exif::Tag::DateTimeOriginal),
        exposure: parts.join(" · "),
        shot: shot_of(&x),
    }
}

pub fn orientation(jpeg: &[u8]) -> u32 {
    exif_of(jpeg)
        .and_then(|x| x.get_field(exif::Tag::Orientation, exif::In::PRIMARY)?.value.get_uint(0))
        .unwrap_or(1)
}

/// Assez pour le bloc Exif, qui ouvre le JPEG et ne dépasse pas 64 Ko.
const HEAD: u64 = 128 * 1024;

/// Le début du JPEG d'une photo, sans lire le reste.
fn jpeg_head(path: &Path) -> Option<Vec<u8>> {
    let mut file = std::fs::File::open(path).ok()?;
    if is_raf(path) {
        let mut head = [0u8; 92];
        file.read_exact(&mut head).ok()?;
        let offset = u32::from_be_bytes([head[84], head[85], head[86], head[87]]);
        file.seek(SeekFrom::Start(offset.into())).ok()?;
    }
    let mut bytes = Vec::new();
    file.take(HEAD).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// La petite image (160 pixels) que l'appareil range dans l'Exif, remise à
/// l'endroit et sans ses bandes noires, avec les informations de prise de vue.
/// Quelques millisecondes, contre des dizaines pour décoder la photo.
pub fn quick_thumbnail(path: &Path) -> Option<(DynamicImage, Info)> {
    let head = jpeg_head(path)?;
    let x = exif_of(&head)?;
    let number = |tag, ifd| x.get_field(tag, ifd)?.value.get_uint(0);
    let at = number(exif::Tag::JPEGInterchangeFormat, exif::In::THUMBNAIL)? as usize;
    let length = number(exif::Tag::JPEGInterchangeFormatLength, exif::In::THUMBNAIL)? as usize;
    let mut image = image::load_from_memory(x.buf().get(at..at.checked_add(length)?)?).ok()?;
    // La vignette est en 4:3 quelle que soit la photo : le surplus est noir.
    if let (Some(w), Some(h)) = (number(exif::Tag::PixelXDimension, exif::In::PRIMARY), number(exif::Tag::PixelYDimension, exif::In::PRIMARY)) {
        let (tw, th) = (image.width(), image.height());
        let shown = (tw as f32 * h as f32 / w.max(1) as f32).round() as u32;
        if shown > 0 && shown < th {
            image = image.crop_imm(0, (th - shown).div_ceil(2), tw, shown - shown % 2);
        }
    }
    let turn = number(exif::Tag::Orientation, exif::In::PRIMARY).unwrap_or(1);
    Some((upright(image, turn), info(&head)))
}

fn upright(img: DynamicImage, orientation: u32) -> DynamicImage {
    match orientation {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    }
}

/// Décode un JPEG et le remet à l'endroit.
pub fn decode_upright(jpeg: &[u8]) -> Result<DynamicImage, String> {
    let img = image::load_from_memory(jpeg).map_err(|e| e.to_string())?;
    Ok(upright(img, orientation(jpeg)))
}

#[cfg(test)]
mod timing {
    use super::*;

    /// À lancer à la main : `PHOTOS=dossier cargo test --release thumbnails_are_quick -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn thumbnails_are_quick() {
        let folder = std::env::var("PHOTOS").expect("PHOTOS");
        let files: Vec<_> = std::fs::read_dir(folder).unwrap().flatten().map(|e| e.path()).filter(|p| is_supported(p)).collect();
        let start = std::time::Instant::now();
        let sizes: std::collections::BTreeSet<_> = files.iter().filter_map(|p| quick_thumbnail(p)).map(|(i, _)| (i.width(), i.height())).collect();
        println!("small: {} files in {:?}, sizes {sizes:?}", files.len(), start.elapsed());
        let start = std::time::Instant::now();
        for path in files.iter().take(10) {
            let _ = decode_upright(&jpeg_bytes(path).unwrap()).unwrap().thumbnail(320, 320);
        }
        println!("sharp: 10 files in {:?}", start.elapsed());
    }
}
