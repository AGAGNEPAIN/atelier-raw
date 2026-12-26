//! Le format des JPEG produits : qualité, taille, compression, informations.

use crate::lang::tr;

use image::{DynamicImage, RgbImage};
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
use serde::{Deserialize, Serialize};

/// Qualité employée quand une retouche oblige à réécrire le JPEG de l'appareil.
const KEPT_QUALITY: u8 = 95;
pub const MIN_QUALITY: u8 = 40;

/// Finesse des couleurs dans le fichier.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Chroma {
    /// 4:4:4
    Full,
    /// 4:2:2
    Half,
    /// 4:2:0
    Quarter,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Output {
    /// Faux : le JPEG de l'appareil est gardé tel quel tant que c'est possible.
    pub recompress: bool,
    pub quality: u8,
    /// Plus grand côté en pixels ; `None` : taille d'origine.
    pub long_edge: Option<u32>,
    /// Poids à ne pas dépasser, en mégaoctets (millions d'octets).
    pub max_mb: Option<f32>,
    pub chroma: Chroma,
    pub progressive: bool,
    /// Garder les informations de prise de vue (Exif).
    pub metadata: bool,
    /// Ajouté au nom du fichier.
    pub suffix: String,
}

impl Default for Output {
    fn default() -> Self {
        Output {
            recompress: false,
            quality: 92,
            long_edge: None,
            max_mb: None,
            chroma: Chroma::Half,
            progressive: false,
            metadata: true,
            suffix: String::new(),
        }
    }
}

impl Output {
    /// Les préréglages proposés ; le suffixe choisi est conservé.
    pub fn presets(&self) -> [(&'static str, Output); 3] {
        let base = Output { suffix: self.suffix.clone(), ..Default::default() };
        [
            (tr("Best quality", "Qualité maximale"), base.clone()),
            (tr("Sharing", "Partage"), Output { recompress: true, quality: 85, long_edge: Some(2560), chroma: Chroma::Quarter, progressive: true, ..base.clone() }),
            (tr("Email (under 1 MB)", "E-mail (moins de 1 Mo)"), Output { recompress: true, quality: 85, long_edge: Some(1600), max_mb: Some(1.0), chroma: Chroma::Quarter, ..base }),
        ]
    }

    fn resizes(&self, width: u32, height: u32) -> bool {
        self.long_edge.is_some_and(|edge| edge < width.max(height))
    }

    fn limit(&self) -> Option<usize> {
        self.max_mb.map(|mb| (mb.max(0.05) * 1_000_000.0) as usize)
    }

    /// Vrai si le JPEG de l'appareil, non retouché, convient déjà.
    pub fn keeps(&self, len: usize, width: u32, height: u32) -> bool {
        !self.recompress && self.metadata && !self.resizes(width, height) && self.limit().is_none_or(|max| len <= max)
    }

    /// Compresse l'image ; `segments` (Exif, profil couleur) comptent dans le poids.
    pub fn encode(&self, img: &DynamicImage, segments: &[u8]) -> Result<Vec<u8>, String> {
        let mut rgb = match self.long_edge.filter(|_| self.resizes(img.width(), img.height())) {
            Some(edge) => img.resize(edge, edge, image::imageops::FilterType::Lanczos3).to_rgb8(),
            None => img.to_rgb8(),
        };
        let (quality, chroma) = match self.recompress {
            true => (self.quality.clamp(1, 100), self.chroma),
            false => (KEPT_QUALITY, Chroma::Half),
        };
        let write = |rgb: &RgbImage, quality: u8| -> Result<Vec<u8>, String> {
            let (w, h) = (rgb.width(), rgb.height());
            let (Ok(w), Ok(h)) = (u16::try_from(w), u16::try_from(h)) else {
                return Err(tr("picture too large for a JPEG", "image trop grande pour un JPEG").into());
            };
            let mut out = Vec::new();
            let mut encoder = Encoder::new(&mut out, quality);
            encoder.set_sampling_factor(match chroma {
                Chroma::Full => SamplingFactor::F_1_1,
                Chroma::Half => SamplingFactor::F_2_1,
                Chroma::Quarter => SamplingFactor::F_2_2,
            });
            encoder.set_progressive(self.progressive);
            encoder.set_optimized_huffman_tables(true);
            encoder.encode(rgb.as_raw(), w, h, ColorType::Rgb).map_err(|e| e.to_string())?;
            out.splice(2..2, segments.iter().copied());
            Ok(out)
        };
        let out = write(&rgb, quality)?;
        let Some(max) = self.limit().filter(|&max| out.len() > max) else { return Ok(out) };
        loop {
            // La meilleure qualité qui tient ; sinon réduire l'image.
            let (mut low, mut high, mut best) = (MIN_QUALITY, quality.saturating_sub(1), None);
            while low <= high {
                let middle = low + (high - low) / 2;
                let out = write(&rgb, middle)?;
                if out.len() <= max {
                    best = Some(out);
                    low = middle + 1;
                } else {
                    high = middle - 1;
                }
            }
            if let Some(out) = best {
                return Ok(out);
            }
            let (w, h) = (rgb.width() * 85 / 100, rgb.height() * 85 / 100);
            if w.max(h) < 320 {
                return write(&rgb, MIN_QUALITY);
            }
            rgb = image::imageops::resize(&rgb, w.max(1), h.max(1), image::imageops::FilterType::Lanczos3);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(w: u32, h: u32) -> DynamicImage {
        DynamicImage::ImageRgb8(RgbImage::from_fn(w, h, |x, y| {
            let v = (x.wrapping_mul(2654435761) ^ y.wrapping_mul(40503)).wrapping_mul(2246822519);
            image::Rgb([(v >> 24) as u8, (v >> 16) as u8, (v >> 8) as u8])
        }))
    }

    #[test]
    fn size_quality_and_weight_are_respected() {
        let img = noise(900, 600);
        let base = Output { recompress: true, ..Default::default() };
        let full = base.encode(&img, &[]).unwrap();
        let low = Output { quality: 60, ..base.clone() }.encode(&img, &[]).unwrap();
        assert!(low.len() < full.len());

        let small = Output { long_edge: Some(300), ..base.clone() }.encode(&img, &[]).unwrap();
        let small = image::load_from_memory(&small).unwrap();
        assert_eq!((small.width(), small.height()), (300, 200));
        // Jamais d'agrandissement.
        let same = Output { long_edge: Some(4000), ..base.clone() }.encode(&img, &[]).unwrap();
        assert_eq!(image::load_from_memory(&same).unwrap().width(), 900);

        let light = Output { max_mb: Some(0.1), progressive: true, ..base }.encode(&img, &[]).unwrap();
        assert!(light.len() <= 100_000, "{}", light.len());
        assert!(image::load_from_memory(&light).is_ok());
    }

    #[test]
    fn the_camera_file_is_kept_only_when_it_fits() {
        let plain = Output::default();
        assert!(plain.keeps(9_000_000, 6240, 4160));
        assert!(!Output { long_edge: Some(2000), ..plain.clone() }.keeps(9_000_000, 6240, 4160));
        assert!(!Output { max_mb: Some(1.0), ..plain.clone() }.keeps(9_000_000, 6240, 4160));
        assert!(!Output { metadata: false, ..plain }.keeps(9_000_000, 6240, 4160));
    }
}
