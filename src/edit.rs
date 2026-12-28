//! Recadrage, rotation et écriture du JPEG final.

use crate::output::Output;
use crate::raf;
use image::{DynamicImage, RgbImage};
use std::path::{Path, PathBuf};

/// Cadre en fractions (0..1) de l'image redressée.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Frame {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Frame {
    pub const FULL: Frame = Frame { x: 0.0, y: 0.0, w: 1.0, h: 1.0 };
}

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Edit {
    /// Quarts de tour horaires.
    pub quarters: u8,
    /// Redressement en degrés (horaire).
    pub angle: f32,
    pub frame: Frame,
}

impl Default for Edit {
    fn default() -> Self {
        Edit { quarters: 0, angle: 0.0, frame: Frame::FULL }
    }
}

impl Edit {
    pub fn is_identity(&self) -> bool {
        *self == Edit::default()
    }
}

/// Le plus grand rectangle de même proportion qui tient dans l'image tournée
/// de `angle` degrés, en fraction de ses dimensions d'origine.
pub fn inscribed_scale(w: f32, h: f32, angle: f32) -> f32 {
    let a = angle.abs().to_radians();
    let (s, c) = (a.sin(), a.cos());
    (w / (w * c + h * s)).min(h / (w * s + h * c))
}

/// Tourne l'image autour de son centre et garde la zone sans coins vides.
fn straighten(src: &RgbImage, angle: f32) -> RgbImage {
    let (w, h) = (src.width() as f32, src.height() as f32);
    let k = inscribed_scale(w, h, angle);
    let (ow, oh) = ((w * k).floor().max(1.0) as u32, (h * k).floor().max(1.0) as u32);
    let (s, c) = angle.to_radians().sin_cos();
    let max_x = src.width() - 1;
    let max_y = src.height() - 1;
    RgbImage::from_fn(ow, oh, |x, y| {
        let dx = x as f32 + 0.5 - ow as f32 / 2.0;
        let dy = y as f32 + 0.5 - oh as f32 / 2.0;
        // Rotation inverse : où lire dans la source.
        let sx = (c * dx + s * dy + w / 2.0 - 0.5).clamp(0.0, max_x as f32);
        let sy = (-s * dx + c * dy + h / 2.0 - 0.5).clamp(0.0, max_y as f32);
        let (x0, y0) = (sx as u32, sy as u32);
        let (x1, y1) = ((x0 + 1).min(max_x), (y0 + 1).min(max_y));
        let (fx, fy) = (sx - x0 as f32, sy - y0 as f32);
        let (a, b, cc, d) = (src.get_pixel(x0, y0), src.get_pixel(x1, y0), src.get_pixel(x0, y1), src.get_pixel(x1, y1));
        image::Rgb(std::array::from_fn(|i| {
            let top = a[i] as f32 * (1.0 - fx) + b[i] as f32 * fx;
            let bottom = cc[i] as f32 * (1.0 - fx) + d[i] as f32 * fx;
            (top * (1.0 - fy) + bottom * fy).round() as u8
        }))
    })
}

/// Rotation par quarts puis redressement (sans le cadre).
pub fn rotate(img: DynamicImage, edit: &Edit) -> DynamicImage {
    let img = match edit.quarters % 4 {
        1 => img.rotate90(),
        2 => img.rotate180(),
        3 => img.rotate270(),
        _ => img,
    };
    if edit.angle.abs() < 0.05 {
        img
    } else {
        DynamicImage::ImageRgb8(straighten(&img.to_rgb8(), edit.angle))
    }
}

pub fn crop(img: &DynamicImage, f: Frame) -> DynamicImage {
    if f == Frame::FULL {
        return img.clone();
    }
    let (w, h) = (img.width() as f32, img.height() as f32);
    let x = (f.x * w).round().clamp(0.0, w - 1.0) as u32;
    let y = (f.y * h).round().clamp(0.0, h - 1.0) as u32;
    let cw = ((f.w * w).round() as u32).clamp(1, img.width() - x);
    let ch = ((f.h * h).round() as u32).clamp(1, img.height() - y);
    img.crop_imm(x, y, cw, ch)
}

/// Les blocs à recopier dans un JPEG réécrit : le profil couleur, et les
/// informations de prise de vue (Exif) si demandé, avec l'orientation remise à
/// « normale », l'image étant déjà redressée.
pub(crate) fn kept_segments(jpeg: &[u8], metadata: bool) -> Vec<u8> {
    let mut kept = Vec::new();
    let mut at = 2;
    while at + 4 <= jpeg.len() && jpeg[at] == 0xFF {
        let marker = jpeg[at + 1];
        let len = u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]) as usize;
        if marker == 0xDA || len < 2 || at + 2 + len > jpeg.len() {
            break;
        }
        let segment = &jpeg[at..at + 2 + len];
        if metadata && marker == 0xE1 && segment.len() > 18 && &segment[4..10] == b"Exif\0\0" {
            let mut s = segment.to_vec();
            clean_exif(&mut s[10..]);
            kept.extend(s);
        } else if marker == 0xE2 && segment[4..].starts_with(b"ICC_PROFILE\0") {
            kept.extend_from_slice(segment);
        }
        at += 2 + len;
    }
    kept
}

/// Orientation « normale », et plus de vignette : elle montrerait l'image
/// d'avant le recadrage.
fn clean_exif(tiff: &mut [u8]) {
    let little = tiff.starts_with(b"II");
    let r16 = |t: &[u8], o: usize| -> Option<u16> {
        let b: [u8; 2] = t.get(o..o + 2)?.try_into().ok()?;
        Some(if little { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) })
    };
    let r32 = |t: &[u8], o: usize| -> Option<usize> {
        let b: [u8; 4] = t.get(o..o + 4)?.try_into().ok()?;
        Some(if little { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } as usize)
    };
    let Some(ifd) = r32(tiff, 4) else { return };
    let Some(n) = r16(tiff, ifd) else { return };
    for i in 0..n as usize {
        let entry = ifd + 2 + i * 12;
        if r16(tiff, entry) == Some(0x0112) && entry + 10 <= tiff.len() {
            let one = if little { 1u16.to_le_bytes() } else { 1u16.to_be_bytes() };
            tiff[entry + 8..entry + 10].copy_from_slice(&one);
        }
    }
    let next = ifd + 2 + n as usize * 12;
    let Some(thumbs) = r32(tiff, next).filter(|&o| o != 0) else { return };
    let (mut offset, mut length) = (0, 0);
    for i in 0..r16(tiff, thumbs).unwrap_or(0) as usize {
        let entry = thumbs + 2 + i * 12;
        match r16(tiff, entry) {
            Some(0x0201) => offset = r32(tiff, entry + 8).unwrap_or(0),
            Some(0x0202) => length = r32(tiff, entry + 8).unwrap_or(0),
            _ => {}
        }
    }
    if let Some(data) = tiff.get_mut(offset..offset.saturating_add(length)) {
        data.fill(0);
    }
    tiff[next..next + 4].fill(0);
}

/// Un nom libre : on n'écrase jamais un fichier existant.
fn free_path(folder: &Path, stem: &str) -> PathBuf {
    let mut p = folder.join(format!("{stem}.jpg"));
    let mut n = 2;
    while p.exists() {
        p = folder.join(format!("{stem}-{n}.jpg"));
        n += 1;
    }
    p
}

/// Écrit l'image développée dans `folder`, au format demandé. Quand rien
/// n'oblige à la réécrire, les octets de l'appareil sont conservés tels quels.
pub fn write_export(jpeg: &[u8], source: &Path, folder: &Path, edit: &Edit, output: &Output) -> Result<PathBuf, String> {
    let mut stem = source.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    stem.extend(output.suffix.trim_end().chars().filter(|c| !matches!(c, '/' | '\\' | ':') && !c.is_control()));
    let path = free_path(folder, &stem);
    let kept = edit.is_identity()
        && image::ImageReader::new(std::io::Cursor::new(jpeg))
            .with_guessed_format()
            .ok()
            .and_then(|r| r.into_dimensions().ok())
            .is_some_and(|(w, h)| output.keeps(jpeg.len(), w, h));
    let bytes = if kept {
        jpeg.to_vec()
    } else {
        let img = crop(&rotate(raf::decode_upright(jpeg)?, edit), edit.frame);
        output.encode(&img, &kept_segments(jpeg, output.metadata))?
    };
    std::fs::write(&path, bytes).map_err(|e| tf!("can't write the file: {e}", "écriture impossible : {e}"))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::codecs::jpeg::JpegEncoder;

    #[test]
    fn straightening_leaves_no_empty_corner() {
        let white = DynamicImage::ImageRgb8(RgbImage::from_pixel(300, 200, image::Rgb([255; 3])));
        let out = rotate(white, &Edit { angle: 7.0, ..Default::default() }).to_rgb8();
        assert!(out.width() < 300 && out.pixels().all(|p| p[0] == 255));
    }

    #[test]
    fn export_crops_and_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("xrawlab-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut jpeg = Vec::new();
        JpegEncoder::new(&mut jpeg).encode_image(&RgbImage::new(400, 200)).unwrap();
        let edit = Edit { quarters: 1, frame: Frame { x: 0.0, y: 0.0, w: 0.5, h: 1.0 }, ..Default::default() };
        let plain = Output::default();
        let a = write_export(&jpeg, Path::new("DSCF1.RAF"), &dir, &edit, &plain).unwrap();
        let b = write_export(&jpeg, Path::new("DSCF1.RAF"), &dir, &Edit::default(), &plain).unwrap();
        assert_ne!(a, b);
        assert_eq!(std::fs::read(&b).unwrap(), jpeg);
        let small = Output { long_edge: Some(100), suffix: "-web/".into(), ..plain };
        let c = write_export(&jpeg, Path::new("DSCF1.RAF"), &dir, &Edit::default(), &small).unwrap();
        assert_eq!(c.file_name().unwrap(), "DSCF1-web.jpg");
        assert_eq!(image::image_dimensions(&c).unwrap(), (100, 50));
        let img = image::open(&a).unwrap();
        assert_eq!((img.width(), img.height()), (100, 400));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
