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

/// Décode un JPEG et le remet à l'endroit.
pub fn decode_upright(jpeg: &[u8]) -> Result<DynamicImage, String> {
    let img = image::load_from_memory(jpeg).map_err(|e| e.to_string())?;
    Ok(match orientation(jpeg) {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    })
}
