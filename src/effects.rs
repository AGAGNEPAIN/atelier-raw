//! Ce qu'un calque fait aux pixels : lumière, couleur et détail. Les rayons
//! sont comptés sur le grand côté, pour que l'écran et le fichier se ressemblent.

use image::{GrayImage, RgbImage};
use serde::{Deserialize, Serialize};

/// Les réglages d'une zone : exposition en IL, teinte en degrés, flou de 0 à
/// 100, le reste de -100 à 100.
#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Tune {
    pub exposure: f32,
    pub contrast: f32,
    pub highlights: f32,
    pub shadows: f32,
    pub whites: f32,
    pub blacks: f32,
    pub temperature: f32,
    pub tint: f32,
    pub color: f32,
    pub hue: f32,
    pub clarity: f32,
    pub dehaze: f32,
    pub sharpness: f32,
    pub blur: f32,
}

impl Tune {
    /// Ces réglages regardent les pixels voisins.
    fn spatial(&self) -> bool {
        [self.clarity, self.dehaze, self.sharpness, self.blur] != [0.0; 4]
    }
}

fn linear(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn encoded(v: f32) -> f32 {
    if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// Exposition, température et teinte : une courbe par couleur.
fn channels(t: &Tune) -> [[f32; 256]; 3] {
    let (warm, magenta) = (t.temperature / 100.0, t.tint / 100.0);
    let balance = [1.0 + 0.4 * warm + 0.08 * magenta, 1.0 - 0.2 * magenta, 1.0 - 0.4 * warm + 0.08 * magenta];
    // La balance ne change pas la luminosité d'un gris.
    let level = luma(balance);
    balance.map(|b| {
        let gain = 2f32.powf(t.exposure) * b / level;
        std::array::from_fn(|i| {
            let v = linear(i as f32 / 255.0);
            // En éclaircissant, les blancs s'arrondissent au lieu de brûler.
            let v = if gain > 1.0 { v * gain / (1.0 + (gain - 1.0) * v) } else { v * gain };
            encoded(v) * 255.0
        })
    })
}

/// La courbe de luminosité. Chaque étape monte toujours ; seuls les blancs et
/// les noirs déplacent les extrémités.
fn tone(t: &Tune) -> [f32; 256] {
    let contrast = 0.8 * t.contrast / 100.0;
    let shadows = t.shadows / 100.0 * if t.shadows > 0.0 { 0.25 } else { 0.14 };
    let highlights = t.highlights / 100.0 * if t.highlights < 0.0 { 0.25 } else { 0.14 };
    let (whites, blacks) = (0.15 * t.whites / 100.0, 0.12 * t.blacks / 100.0);
    std::array::from_fn(|i| {
        let y = i as f32 / 255.0;
        let y = y + contrast * y * (1.0 - y) * (2.0 * y - 1.0);
        let y = y + 6.75 * (shadows * y * (1.0 - y) * (1.0 - y) + highlights * y * y * (1.0 - y));
        let y = (y + whites * y.powi(4)).clamp(0.0, 1.0);
        (y + blacks * (1.0 - y).powi(4)).clamp(0.0, 1.0) * 255.0
    })
}

/// Tout ce qui se calcule pixel par pixel.
struct Point {
    channels: [[f32; 256]; 3],
    tone: Option<[f32; 256]>,
    hue: Option<[[f32; 3]; 3]>,
    saturation: f32,
}

impl Point {
    fn new(t: &Tune) -> Point {
        let toned = [t.contrast, t.highlights, t.shadows, t.whites, t.blacks] != [0.0; 5];
        // Une rotation des couleurs autour du gris, à luminosité égale.
        let hue = (t.hue != 0.0).then(|| {
            let (sin, cos) = t.hue.to_radians().sin_cos();
            let weights = [0.2126, 0.7152, 0.0722];
            let across = [[0.787, -0.715, -0.072], [-0.213, 0.285, -0.072], [-0.213, -0.715, 0.928]];
            let around = [[-0.213, -0.715, 0.928], [0.143, 0.140, -0.283], [-0.787, 0.715, 0.072]];
            std::array::from_fn(|i| std::array::from_fn(|j| weights[j] + cos * across[i][j] + sin * around[i][j]))
        });
        Point { channels: channels(t), tone: toned.then(|| tone(t)), hue, saturation: 1.0 + t.color / 100.0 }
    }

    fn of(&self, pixel: &[u8]) -> [f32; 3] {
        let mut c = [0, 1, 2].map(|i| self.channels[i][pixel[i] as usize]);
        if let Some(tone) = &self.tone {
            let y = luma(c).clamp(0.0, 255.0).round();
            let to = tone[y as usize];
            // Proportionnel garde la couleur ; près du noir on ajoute.
            c = if y < 8.0 { c.map(|v| v + to - y) } else { c.map(|v| v * to / y) };
        }
        if let Some(m) = &self.hue {
            c = std::array::from_fn(|i| m[i][0] * c[0] + m[i][1] * c[1] + m[i][2] * c[2]);
        }
        if self.saturation != 1.0 {
            let y = luma(c);
            c = c.map(|v| y + (v - y) * self.saturation);
        }
        c.map(|v| v.clamp(0.0, 255.0))
    }
}

/// En bandes de lignes, une par cœur : la photo entière fait 26 millions de
/// pixels. `each` reçoit l'indice du premier élément de sa bande.
fn in_rows<T: Send>(data: &mut [T], row: usize, each: impl Fn(usize, &mut [T]) + Sync) {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let band = (data.len() / row).div_ceil(threads).max(1) * row;
    std::thread::scope(|scope| {
        for (i, chunk) in data.chunks_mut(band).enumerate() {
            let each = &each;
            scope.spawn(move || each(i * band, chunk));
        }
    });
}

/// Moyenne glissante de chaque ligne, les bords répétés.
fn box_rows(data: &mut [f32], width: usize, radius: usize) {
    in_rows(data, width, |_, band| {
        let mut before = vec![0.0; width];
        for line in band.chunks_mut(width) {
            before.copy_from_slice(line);
            let at = |i: isize| before[i.clamp(0, width as isize - 1) as usize];
            let r = radius as isize;
            let mut sum: f32 = (-r..=r).map(at).sum();
            for (i, out) in line.iter_mut().enumerate() {
                *out = sum / (2 * radius + 1) as f32;
                sum += at(i as isize + r + 1) - at(i as isize - r);
            }
        }
    });
}

fn turned(data: &[f32], width: usize, height: usize) -> Vec<f32> {
    let mut out = vec![0.0; data.len()];
    in_rows(&mut out, height, |first, band| {
        for (i, v) in band.iter_mut().enumerate() {
            let (x, y) = ((first + i) / height, (first + i) % height);
            *v = data[y * width + x];
        }
    });
    out
}

/// Un flou proche d'un flou gaussien. Les grands rayons se calculent sur une
/// copie réduite, puis agrandie.
fn blurred(plane: &[f32], width: usize, height: usize, radius: f32) -> Vec<f32> {
    let factor = ((radius / 4.0).floor() as usize).max(1);
    let (w, h) = (width.div_ceil(factor), height.div_ceil(factor));
    let mut small = if factor == 1 {
        plane.to_vec()
    } else {
        let mut small = vec![0.0; w * h];
        in_rows(&mut small, w, |first, band| {
            for (i, v) in band.iter_mut().enumerate() {
                let (x, y) = ((first + i) % w, (first + i) / w);
                let (xs, ys) = (x * factor..((x + 1) * factor).min(width), y * factor..((y + 1) * factor).min(height));
                let count = (xs.len() * ys.len()) as f32;
                *v = ys.map(|y| plane[y * width + xs.start..y * width + xs.end].iter().sum::<f32>()).sum::<f32>() / count;
            }
        });
        small
    };
    let r = ((radius / factor as f32 / 1.7).round() as usize).max(1);
    for _ in 0..3 {
        box_rows(&mut small, w, r);
    }
    let mut across = turned(&small, w, h);
    for _ in 0..3 {
        box_rows(&mut across, h, r);
    }
    let small = turned(&across, h, w);
    if factor == 1 {
        return small;
    }
    let mut full = vec![0.0; width * height];
    in_rows(&mut full, width, |first, band| {
        for (i, v) in band.iter_mut().enumerate() {
            let (x, y) = ((first + i) % width, (first + i) / width);
            let sx = ((x as f32 + 0.5) / factor as f32 - 0.5).clamp(0.0, (w - 1) as f32);
            let sy = ((y as f32 + 0.5) / factor as f32 - 0.5).clamp(0.0, (h - 1) as f32);
            let (x0, y0) = (sx as usize, sy as usize);
            let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
            let (fx, fy) = (sx - x0 as f32, sy - y0 as f32);
            let top = small[y0 * w + x0] * (1.0 - fx) + small[y0 * w + x1] * fx;
            let bottom = small[y1 * w + x0] * (1.0 - fx) + small[y1 * w + x1] * fx;
            *v = top * (1.0 - fy) + bottom * fy;
        }
    });
    full
}

fn mix(before: &mut [u8], after: [f32; 3], weight: u8) {
    let w = weight as f32 / 255.0;
    for (b, a) in before.iter_mut().zip(after) {
        *b = (*b as f32 + (a.clamp(0.0, 255.0) - *b as f32) * w).round() as u8;
    }
}

/// Applique un réglage là où le masque le demande.
pub fn apply(image: &mut RgbImage, tune: &Tune, mask: &GrayImage) {
    if *tune == Tune::default() || image.dimensions() != mask.dimensions() {
        return;
    }
    let point = Point::new(tune);
    let (w, h) = (image.width() as usize, image.height() as usize);
    let weights: &[u8] = mask;
    if !tune.spatial() {
        in_rows(image, w * 3, |first, band| {
            for (pixel, &weight) in band.as_chunks_mut::<3>().0.iter_mut().zip(&weights[first / 3..]) {
                if weight > 0 {
                    let toned = point.of(pixel);
                    mix(pixel, toned, weight);
                }
            }
        });
        return;
    }

    // Les voisins comptent : toute l'image est réglée, puis fondue.
    let source: &[u8] = image;
    let mut out = vec![[0.0f32; 3]; w * h];
    in_rows(&mut out, w, |first, band| {
        for (i, v) in band.iter_mut().enumerate() {
            *v = point.of(&source[(first + i) * 3..(first + i) * 3 + 3]);
        }
    });
    let long = w.max(h) as f32;

    if tune.dehaze != 0.0 {
        let amount = tune.dehaze / 100.0;
        // Le voile : ce que les trois couleurs ont en commun, à grande échelle.
        let veil = (amount > 0.0).then(|| {
            let dark: Vec<f32> = out.iter().map(|c| c[0].min(c[1]).min(c[2])).collect();
            blurred(&dark, w, h, long / 40.0)
        });
        in_rows(&mut out, w, |first, band| {
            for (i, c) in band.iter_mut().enumerate() {
                *c = match &veil {
                    Some(veil) => {
                        let a = (amount * 0.8 * veil[first + i] / 255.0).min(0.75);
                        c.map(|v| ((v - 255.0 * a) / (1.0 - a)).clamp(0.0, 255.0))
                    }
                    None => c.map(|v| v + (255.0 - v) * -amount * 0.5),
                };
            }
        });
    }

    if tune.clarity != 0.0 || tune.sharpness != 0.0 {
        let y: Vec<f32> = out.iter().map(|&c| luma(c)).collect();
        // Le contraste local, à grande échelle puis au pixel près.
        let wide = (tune.clarity != 0.0).then(|| blurred(&y, w, h, long / 60.0));
        let fine = (tune.sharpness != 0.0).then(|| blurred(&y, w, h, (long / 2500.0).max(0.8)));
        let clarity = 0.7 * tune.clarity / 100.0;
        let sharpness = tune.sharpness / 100.0 * if tune.sharpness > 0.0 { 1.5 } else { 1.0 };
        in_rows(&mut out, w, |first, band| {
            for (i, c) in band.iter_mut().enumerate() {
                let at = first + i;
                let mut delta = 0.0;
                if let Some(wide) = &wide {
                    // Surtout dans les tons moyens.
                    let middle = 1.0 - (y[at] / 127.5 - 1.0).powi(2);
                    delta += clarity * (y[at] - wide[at]) * middle;
                }
                if let Some(fine) = &fine {
                    delta += sharpness * (y[at] - fine[at]);
                }
                *c = c.map(|v| (v + delta).clamp(0.0, 255.0));
            }
        });
    }

    if tune.blur > 0.0 {
        let radius = long / 80.0 * tune.blur / 100.0;
        // Seule la zone est mélangée : le sujet ne bave pas sur le fond flou.
        let inside: Vec<f32> = weights.iter().map(|&m| m as f32 / 255.0).collect();
        let total = blurred(&inside, w, h, radius);
        for channel in 0..3 {
            let plane: Vec<f32> = out.iter().zip(&inside).map(|(c, m)| c[channel] * m).collect();
            let soft = blurred(&plane, w, h, radius);
            for ((c, soft), total) in out.iter_mut().zip(&soft).zip(&total) {
                if *total > 0.001 {
                    c[channel] = soft / total;
                }
            }
        }
    }

    in_rows(image, w * 3, |first, band| {
        for (i, pixel) in band.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            let at = first / 3 + i;
            if weights[at] > 0 {
                mix(pixel, out[at], weights[at]);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Luma, Rgb};

    fn change(tune: Tune, pixel: [u8; 3]) -> [u8; 3] {
        let mut image = RgbImage::from_pixel(9, 7, Rgb(pixel));
        apply(&mut image, &tune, &GrayImage::from_pixel(9, 7, Luma([255])));
        image.get_pixel(4, 3).0
    }

    #[test]
    fn curves_never_go_backwards() {
        for sign in [-100.0, 100.0] {
            let all = Tune { contrast: sign, highlights: sign, shadows: sign, whites: sign, blacks: sign, ..Default::default() };
            assert!(tone(&all).windows(2).all(|w| w[1] >= w[0]), "{sign}");
            // Sans blancs ni noirs, le noir et le blanc restent.
            let ends = tone(&Tune { whites: 0.0, blacks: 0.0, ..all });
            assert!(ends[0].abs() < 0.01 && (ends[255] - 255.0).abs() < 0.01);
        }
    }

    #[test]
    fn light_and_color_move_the_right_way() {
        let t = Tune::default;
        let darker = change(Tune { exposure: -1.0, ..t() }, [200, 100, 50]);
        assert!(darker[0] < 160 && darker[1] < 80, "{darker:?}");
        // Éclaircir ne brûle pas ce qui ne l'était pas.
        assert!(change(Tune { exposure: 3.0, ..t() }, [240; 3])[0] < 255);
        let grey = change(Tune { color: -100.0, ..t() }, [200, 100, 50]);
        assert!(grey[0] == grey[1] && grey[1] == grey[2]);
        let warm = change(Tune { temperature: 100.0, ..t() }, [128; 3]);
        assert!(warm[0] > 140 && warm[2] < 110, "{warm:?}");
        let turned = change(Tune { hue: 120.0, ..t() }, [200, 60, 60]);
        assert!(turned[1] > turned[0], "{turned:?}");
        // Une rotation de teinte laisse un gris gris.
        assert_eq!(change(Tune { hue: 90.0, ..t() }, [128; 3]), [128; 3]);
        assert!(change(Tune { dehaze: 100.0, ..t() }, [180, 170, 160])[2] < 120);
    }

    #[test]
    fn detail_looks_at_neighbours_without_bleeding() {
        // Moitié noire hors de la zone, moitié claire dedans.
        let split = |x: u32| if x < 100 { 0 } else { 255 };
        let mut image = RgbImage::from_fn(200, 40, |x, _| Rgb([split(x) / 2 + 40; 3]));
        let mask = GrayImage::from_fn(200, 40, |x, _| Luma([split(x)]));
        apply(&mut image, &Tune { blur: 100.0, ..Default::default() }, &mask);
        assert_eq!((image.get_pixel(99, 20).0[0], image.get_pixel(100, 20).0[0]), (40, 167));
        // La netteté creuse le bord.
        let mut image = RgbImage::from_fn(200, 40, |x, _| Rgb([split(x) / 2 + 40; 3]));
        apply(&mut image, &Tune { sharpness: 100.0, ..Default::default() }, &GrayImage::from_pixel(200, 40, Luma([255])));
        assert!(image.get_pixel(99, 20).0[0] < 40 && image.get_pixel(100, 20).0[0] > 167);
    }
}
