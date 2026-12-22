use std::sync::Arc;

use super::h264::Picture;
use super::light::{Light, rgb, ycc};
use super::wide_picture::WidePicture;

#[derive(Clone)]
pub(super) struct Grade {
    pub luma: Option<Box<[u8; 256]>>,
    pub chroma: Option<Box<[u8; 256]>>,
    brightness: f64,
    contrast: f64,
    saturation: f64,
    gamma: f64,
    light: Option<Arc<Light>>,
}

fn curve(map: impl Fn(f64) -> f64) -> Box<[u8; 256]> {
    Box::new(std::array::from_fn(|level| {
        map(level as f64).round().clamp(0.0, 255.0) as u8
    }))
}

impl Grade {
    pub(super) fn new(brightness: f64, contrast: f64, saturation: f64, gamma: f64) -> Option<Self> {
        let mut grade = Self {
            luma: None,
            chroma: None,
            brightness,
            contrast,
            saturation,
            gamma,
            light: None,
        };
        grade.luma = (brightness != 0.0 || contrast != 1.0 || gamma != 1.0)
            .then(|| curve(|level| grade.lift(level)));
        grade.chroma = (saturation != 1.0).then(|| curve(|level| grade.saturate(level)));
        (grade.luma.is_some() || grade.chroma.is_some()).then_some(grade)
    }

    pub(super) fn in_light(&self, light: &Arc<Light>) -> Self {
        Self {
            light: Some(light.clone()),
            ..self.clone()
        }
    }

    pub(super) const fn is_lit(&self) -> bool {
        self.light.is_some()
    }

    fn lift(&self, level: f64) -> f64 {
        self.lift_to(level, 1.0)
    }

    fn lift_to(&self, level: f64, top: f64) -> f64 {
        let lifted = self.contrast * (level / 255.0 - 0.5) + 0.5 + self.brightness;
        255.0 * lifted.clamp(0.0, top).powf(1.0 / self.gamma)
    }

    fn apply_lit(&self, light: &Light, picture: &mut WidePicture) {
        let area = (0, 0, picture.width, picture.height);
        light.edit(picture, area, |_, _, levels| {
            let [luma, cb, cr] = ycc(levels);
            let level = self.lift_to(f64::from(16.0 + 219.0 * luma), f64::INFINITY);
            let saturation = self.saturation as f32;
            Some(rgb([
                (level as f32 - 16.0) / 219.0,
                cb * saturation,
                cr * saturation,
            ]))
        });
    }

    fn saturate(&self, level: f64) -> f64 {
        128.0 + (level - 128.0) * self.saturation
    }

    pub(super) fn apply(&self, picture: &mut Picture) {
        if let Some(table) = &self.luma {
            picture
                .y
                .iter_mut()
                .for_each(|value| *value = table[usize::from(*value)]);
        }
        if let Some(table) = &self.chroma {
            picture
                .u
                .iter_mut()
                .chain(picture.v.iter_mut())
                .for_each(|value| *value = table[usize::from(*value)]);
        }
    }

    pub(super) fn apply_wide(&self, picture: &mut WidePicture) {
        if let Some(light) = &self.light {
            self.apply_lit(light, picture);
            return;
        }
        let scale = f64::from(1u32 << (picture.depth - 8));
        let max = picture.max();
        let limit = f64::from(max);
        let table = |map: &dyn Fn(f64) -> f64| -> Vec<u16> {
            (0..=max)
                .map(|level| {
                    (map(f64::from(level) / scale) * scale)
                        .round()
                        .clamp(0.0, limit) as u16
                })
                .collect()
        };
        if self.luma.is_some() {
            let table = table(&|level| self.lift(level));
            for value in &mut picture.y {
                *value = table[usize::from(*value).min(table.len() - 1)];
            }
        }
        if self.chroma.is_some() {
            let table = table(&|level| self.saturate(level));
            for value in picture.u.iter_mut().chain(picture.v.iter_mut()) {
                *value = table[usize::from(*value).min(table.len() - 1)];
            }
        }
    }
}
