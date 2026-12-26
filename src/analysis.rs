//! Histogramme et zones brûlées ou bouchées d'une image affichée.

use egui::{Color32, ColorImage};

/// Une couche au moins à ce niveau : haute lumière perdue.
pub const BURNT: u8 = 254;
/// Les trois couches sous ce niveau : ombre bouchée.
pub const BLOCKED: u8 = 2;

fn burnt(c: Color32) -> bool {
    c.r().max(c.g()).max(c.b()) >= BURNT
}

fn blocked(c: Color32) -> bool {
    c.r().max(c.g()).max(c.b()) <= BLOCKED
}

/// Un calque transparent : rouge sur les zones brûlées, bleu sur les bouchées.
pub fn clip_mask(img: &ColorImage) -> Option<ColorImage> {
    if !img.pixels().iter().any(|&c| burnt(c) || blocked(c)) {
        return None;
    }
    let pixels = img
        .pixels()
        .iter()
        .map(|&c| match () {
            _ if burnt(c) => Color32::from_rgb(235, 50, 50),
            _ if blocked(c) => Color32::from_rgb(40, 110, 255),
            _ => Color32::TRANSPARENT,
        })
        .collect();
    Some(ColorImage::new(img.resolution(), pixels))
}

pub struct Histogram {
    pub channels: [[u32; 256]; 3],
    total: u32,
    burnt: u32,
    blocked: u32,
}

impl Default for Histogram {
    fn default() -> Self {
        Histogram { channels: [[0; 256]; 3], total: 0, burnt: 0, blocked: 0 }
    }
}

impl Histogram {
    pub fn add(&mut self, c: Color32) {
        for (channel, v) in self.channels.iter_mut().zip([c.r(), c.g(), c.b()]) {
            channel[v as usize] += 1;
        }
        self.total += 1;
        self.burnt += burnt(c) as u32;
        self.blocked += blocked(c) as u32;
    }

    /// Parts brûlée et bouchée, en pour cent.
    pub fn clipped(&self) -> (f32, f32) {
        let of = |n: u32| n as f32 * 100.0 / self.total.max(1) as f32;
        (of(self.burnt), of(self.blocked))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipped_areas_are_counted_and_marked() {
        let pixels = vec![Color32::WHITE, Color32::BLACK, Color32::from_gray(128), Color32::from_rgb(255, 10, 10)];
        let img = ColorImage::new([4, 1], pixels);
        let mask = clip_mask(&img).unwrap();
        assert_eq!(mask.pixels()[2], Color32::TRANSPARENT);
        assert!(mask.pixels()[0] != mask.pixels()[1]);
        let mut h = Histogram::default();
        img.pixels().iter().for_each(|&c| h.add(c));
        assert_eq!(h.clipped(), (50.0, 25.0));
        assert!(clip_mask(&ColorImage::filled([2, 2], Color32::from_gray(90))).is_none());
    }
}
