use anyhow::Result;
use image::RgbImage;

use super::h264::{Clip, Color, Picture};

const PQ: u8 = 16;
pub(super) const HLG: u8 = 18;
const STEPS: usize = 4096;
pub(super) const REFERENCE_NITS: f64 = 203.0;
pub(super) const PEAK_NITS: f64 = 1000.0;
const KR: f64 = 0.2627;
const KB: f64 = 0.0593;
const TO_709: [[f64; 3]; 3] = [
    [1.6605, -0.5876, -0.0728],
    [-0.1246, 1.1329, -0.0083],
    [-0.0182, -0.1006, 1.1187],
];

pub(super) const fn is_hdr(transfer: u8) -> bool {
    matches!(transfer, PQ | HLG)
}

pub(super) fn pq_nits(code: f64) -> f64 {
    let (m1, m2) = (0.159_301_758_125, 78.843_75);
    let (c1, c2, c3) = (0.835_937_5, 18.851_562_5, 18.6875);
    let power = code.clamp(0.0, 1.0).powf(1.0 / m2);
    ((power - c1).max(0.0) / (c2 - c3 * power)).powf(1.0 / m1) * 10_000.0
}

pub(super) fn hlg_scene(code: f64) -> f64 {
    let (a, b, c) = (0.178_832_77, 0.284_668_92, 0.559_910_73);
    let code = code.clamp(0.0, 1.0);
    if code <= 0.5 {
        code * code / 3.0
    } else {
        (((code - c) / a).exp() + b) / 12.0
    }
}

fn tone(relative: f64) -> f64 {
    let white = PEAK_NITS / REFERENCE_NITS;
    let x = relative.max(0.0);
    (x * (1.0 + x / (white * white)) / (1.0 + x)).min(1.0)
}

fn bt709_oetf(linear: f64) -> f64 {
    let linear = linear.clamp(0.0, 1.0);
    if linear < 0.018 {
        4.5 * linear
    } else {
        1.099 * linear.powf(0.45) - 0.099
    }
}

pub(super) struct ToSdr {
    hlg: bool,
    linear: Vec<f64>,
    output: Vec<f64>,
}

impl ToSdr {
    pub(super) fn new(transfer: u8) -> Self {
        let hlg = transfer == HLG;
        let linear = (0..STEPS)
            .map(|step| {
                let code = step as f64 / (STEPS - 1) as f64;
                if hlg {
                    hlg_scene(code)
                } else {
                    pq_nits(code) / REFERENCE_NITS
                }
            })
            .collect();
        let range = PEAK_NITS / REFERENCE_NITS;
        let output = (0..STEPS)
            .map(|step| bt709_oetf(tone(step as f64 / (STEPS - 1) as f64 * range)))
            .collect();
        Self {
            hlg,
            linear,
            output,
        }
    }

    fn linearize(&self, code: f64) -> f64 {
        self.linear[(code.clamp(0.0, 1.0) * (STEPS - 1) as f64).round() as usize]
    }

    fn encode(&self, relative: f64) -> f64 {
        let range = PEAK_NITS / REFERENCE_NITS;
        self.output[(relative.clamp(0.0, range) / range * (STEPS - 1) as f64).round() as usize]
    }

    fn pixel(&self, luma: u8, cb: u8, cr: u8) -> [f64; 3] {
        let y = (f64::from(luma) - 16.0) / 219.0;
        let cb = (f64::from(cb) - 128.0) / 224.0;
        let cr = (f64::from(cr) - 128.0) / 224.0;
        let kg = 1.0 - KR - KB;
        let red = y + 2.0 * (1.0 - KR) * cr;
        let blue = y + 2.0 * (1.0 - KB) * cb;
        let green = (y - KR * red - KB * blue) / kg;
        let mut linear = [red, green, blue].map(|code| self.linearize(code));
        if self.hlg {
            let luminance = KR * linear[0] + kg * linear[1] + KB * linear[2];
            let gain = luminance.max(1e-6).powf(0.2) * PEAK_NITS / REFERENCE_NITS;
            linear = linear.map(|value| value * gain);
        }
        let mapped: Vec<f64> = TO_709
            .iter()
            .map(|row| row[0] * linear[0] + row[1] * linear[1] + row[2] * linear[2])
            .collect();
        [mapped[0], mapped[1], mapped[2]].map(|value| self.encode(value))
    }

    pub(super) fn apply(&self, picture: &mut Picture) {
        let (width, height) = (picture.width, picture.height);
        let chroma_w = width.div_ceil(2);
        let limit =
            |value: f64, low: f64, span: f64| (low + value * span).round().clamp(16.0, 240.0) as u8;
        for row in (0..height).step_by(2) {
            for column in (0..width).step_by(2) {
                let at = row / 2 * chroma_w + column / 2;
                let (cb, cr) = (picture.u[at], picture.v[at]);
                let mut sum = [0.0f64; 3];
                let mut count = 0.0;
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (x, y) = (column + dx, row + dy);
                    if x >= width || y >= height {
                        continue;
                    }
                    let index = y * width + x;
                    let [red, green, blue] = self.pixel(picture.y[index], cb, cr);
                    let luma = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
                    picture.y[index] = limit(luma, 16.0, 219.0).min(235);
                    sum[0] += red;
                    sum[1] += green;
                    sum[2] += blue;
                    count += 1.0;
                }
                let [red, green, blue] = sum.map(|value| value / count);
                let luma = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
                picture.u[at] = limit((blue - luma) / 1.8556, 128.0, 224.0);
                picture.v[at] = limit((red - luma) / 1.5748, 128.0, 224.0);
            }
        }
    }
}

pub struct Sdr {
    source: Color,
    map: ToSdr,
}

impl Sdr {
    pub const COLOR: Color = Color::new(1, false, 0);

    pub fn new(clip: &Clip) -> Self {
        Self {
            source: clip.color,
            map: ToSdr::new(clip.signal.transfer),
        }
    }

    pub fn map(&self, picture: Picture) -> Picture {
        let mut picture = picture.limited(self.source);
        self.map.apply(&mut picture);
        picture
    }
}

pub(super) struct Stills {
    output: Color,
    sdr: Option<Sdr>,
}

impl Stills {
    pub(super) fn new(clip: &Clip) -> Self {
        let sdr = is_hdr(clip.signal.transfer).then(|| Sdr::new(clip));
        Self {
            output: if sdr.is_some() {
                Sdr::COLOR
            } else {
                clip.color
            },
            sdr,
        }
    }

    pub(super) fn rgb(&self, picture: Picture, width: usize, height: usize) -> Result<RgbImage> {
        let picture = match &self.sdr {
            Some(sdr) => sdr.map(picture),
            None => picture,
        };
        picture.rgb(self.output, width, height)
    }
}

#[cfg(test)]
mod tests {
    use super::{HLG, PQ, ToSdr, is_hdr};
    use crate::tools::media::h264::Picture;

    fn flat(luma: u8, cb: u8, cr: u8) -> Picture {
        Picture {
            width: 4,
            height: 4,
            y: vec![luma; 16],
            u: vec![cb; 4],
            v: vec![cr; 4],
        }
    }

    fn code(value: f64) -> u8 {
        (16.0 + value * 219.0).round() as u8
    }

    #[test]
    fn only_pq_and_hlg_count_as_hdr() {
        assert!(is_hdr(PQ) && is_hdr(HLG));
        assert!(!is_hdr(1) && !is_hdr(14));
    }

    #[test]
    fn black_stays_black_and_reference_white_lands_near_sdr_white() {
        for (transfer, white) in [(PQ, 0.58), (HLG, 0.75)] {
            let map = ToSdr::new(transfer);
            let mut black = flat(16, 128, 128);
            map.apply(&mut black);
            assert!(
                black.y.iter().all(|value| *value <= 18),
                "{transfer} {:?}",
                black.y
            );
            let mut grey = flat(code(white), 128, 128);
            map.apply(&mut grey);
            assert!(
                grey.y.iter().all(|value| (170..=235).contains(value)),
                "{transfer} {:?}",
                grey.y
            );
            assert!(
                grey.u
                    .iter()
                    .chain(&grey.v)
                    .all(|value| value.abs_diff(128) <= 3)
            );
        }
    }

    #[test]
    fn highlights_roll_off_instead_of_clipping_flat() {
        let map = ToSdr::new(PQ);
        let mut bright = flat(code(0.75), 128, 128);
        let mut brighter = flat(code(0.9), 128, 128);
        map.apply(&mut bright);
        map.apply(&mut brighter);
        assert!(
            bright.y[0] < brighter.y[0],
            "{} {}",
            bright.y[0],
            brighter.y[0]
        );
        assert!(brighter.y[0] <= 235);
    }
}
