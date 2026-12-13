use super::h264::Picture;

#[derive(Clone)]
pub(super) struct Grade {
    pub luma: Option<Box<[u8; 256]>>,
    pub chroma: Option<Box<[u8; 256]>>,
}

fn curve(map: impl Fn(f64) -> f64) -> Box<[u8; 256]> {
    Box::new(std::array::from_fn(|level| {
        map(level as f64).round().clamp(0.0, 255.0) as u8
    }))
}

impl Grade {
    pub(super) fn new(brightness: f64, contrast: f64, saturation: f64, gamma: f64) -> Option<Self> {
        let luma = (brightness != 0.0 || contrast != 1.0 || gamma != 1.0).then(|| {
            curve(|level| {
                let lifted = contrast * (level / 255.0 - 0.5) + 0.5 + brightness;
                255.0 * lifted.clamp(0.0, 1.0).powf(1.0 / gamma)
            })
        });
        let chroma =
            (saturation != 1.0).then(|| curve(|level| 128.0 + (level - 128.0) * saturation));
        (luma.is_some() || chroma.is_some()).then_some(Self { luma, chroma })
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
}
