use super::tonemap::{HLG, PEAK_NITS, REFERENCE_NITS, hlg_scene, is_hdr, pq_nits};
use super::wide_picture::WidePicture;

const STEPS: usize = 4096;
const KR: f32 = 0.2627;
const KB: f32 = 0.0593;
const KG: f32 = 1.0 - KR - KB;
const DARKEST: f32 = 1e-6;
const TO_2020: [[f64; 3]; 3] = [
    [0.6274, 0.3293, 0.0433],
    [0.0691, 0.9195, 0.0114],
    [0.0164, 0.0880, 0.8956],
];

struct Curve {
    top: f32,
    values: Vec<f32>,
}

impl Curve {
    fn new(top: f64, map: impl Fn(f64) -> f64) -> Self {
        Self {
            top: top as f32,
            values: (0..=STEPS)
                .map(|step| map(top * (step as f64 / STEPS as f64).powi(2)) as f32)
                .collect(),
        }
    }

    fn at(&self, value: f32) -> f32 {
        let place = (value.max(0.0) / self.top).min(1.0).sqrt() * STEPS as f32;
        let index = (place as usize).min(STEPS - 1);
        let (low, high) = (self.values[index], self.values[index + 1]);
        low + (high - low) * (place - index as f32)
    }
}

fn pq_code(nits: f64) -> f64 {
    let power = (nits.max(0.0) / 10_000.0).powf(0.159_301_758_125);
    ((0.835_937_5 + 18.851_562_5 * power) / (1.0 + 18.6875 * power)).powf(78.843_75)
}

fn hlg_code(scene: f64) -> f64 {
    let light = 12.0 * scene.max(0.0);
    if light <= 1.0 {
        0.5 * light.sqrt()
    } else {
        0.178_832_77 * (light - 0.284_668_92).ln() + 0.559_910_73
    }
}

fn srgb_level(light: f64) -> f64 {
    if light <= 0.003_130_8 {
        light * 12.92
    } else {
        1.055 * light.powf(1.0 / 2.4) - 0.055
    }
}

fn srgb_light(level: f64) -> f64 {
    if level <= 0.040_45 {
        level / 12.92
    } else {
        ((level + 0.055) / 1.055).powf(2.4)
    }
}

fn luminance([red, green, blue]: [f32; 3]) -> f32 {
    KR * red + KG * green + KB * blue
}

pub fn wide_gamut([red, green, blue]: [u8; 3]) -> [f32; 3] {
    let light = [red, green, blue].map(|value| srgb_light(f64::from(value) / 255.0));
    TO_2020.map(|row| srgb_level(row[0] * light[0] + row[1] * light[1] + row[2] * light[2]) as f32)
}

pub struct Light {
    hlg: bool,
    decode: Curve,
    encode: Curve,
    show: Curve,
    linear: Curve,
}

impl Light {
    pub fn of(transfer: u8) -> Option<Self> {
        if !is_hdr(transfer) {
            return None;
        }
        let hlg = transfer == HLG;
        let nits = if hlg { PEAK_NITS } else { 10_000.0 };
        let peak = nits / REFERENCE_NITS;
        Some(Self {
            hlg,
            decode: Curve::new(1.0, |code| {
                if hlg {
                    hlg_scene(code)
                } else {
                    pq_nits(code) / REFERENCE_NITS
                }
            }),
            encode: if hlg {
                Curve::new(1.0, hlg_code)
            } else {
                Curve::new(peak, |light| pq_code(light * REFERENCE_NITS))
            },
            show: Curve::new(peak, srgb_level),
            linear: Curve::new(srgb_level(peak), srgb_light),
        })
    }

    pub fn levels(&self, codes: [f32; 3]) -> [f32; 3] {
        let mut light = codes.map(|code| self.decode.at(code));
        if self.hlg {
            let gain =
                luminance(light).max(DARKEST).powf(0.2) * (PEAK_NITS / REFERENCE_NITS) as f32;
            light = light.map(|value| value * gain);
        }
        light.map(|value| self.show.at(value))
    }

    pub fn codes(&self, levels: [f32; 3]) -> [f32; 3] {
        let mut light = levels.map(|level| self.linear.at(level));
        if self.hlg {
            let shown = light.map(|value| value * (REFERENCE_NITS / PEAK_NITS) as f32);
            let gain = luminance(shown).max(DARKEST.powf(1.2)).powf(-1.0 / 6.0);
            light = shown.map(|value| value * gain);
        }
        light.map(|value| self.encode.at(value))
    }

    pub fn edit(
        &self,
        picture: &mut WidePicture,
        (left, top, width, height): (usize, usize, usize, usize),
        change: impl Fn(usize, usize, [f32; 3]) -> Option<[f32; 3]>,
    ) {
        let scale = f32::from(1u16 << (picture.depth - 8));
        let max = f32::from(picture.max());
        let (step_x, step_y) = picture.subsampling.factors();
        let (chroma_width, _) = picture.chroma();
        let right = (left + width).min(picture.width);
        let bottom = (top + height).min(picture.height);
        let write = |value: f32| (value * scale).round().clamp(0.0, max) as u16;
        for row in (top..bottom).step_by(step_y) {
            for column in (left..right).step_by(step_x) {
                let at = row / step_y * chroma_width + column / step_x;
                let cb = (f32::from(picture.u[at]) / scale - 128.0) / 224.0;
                let cr = (f32::from(picture.v[at]) / scale - 128.0) / 224.0;
                let (mut sum, mut count, mut changed) = ([0.0f32; 2], 0.0f32, false);
                for y in row..(row + step_y).min(picture.height) {
                    for x in column..(column + step_x).min(picture.width) {
                        let index = y * picture.width + x;
                        let luma = (f32::from(picture.y[index]) / scale - 16.0) / 219.0;
                        let made = (x < right && y < bottom)
                            .then(|| change(x, y, self.levels(rgb([luma, cb, cr]))))
                            .flatten();
                        let made = made.map_or([luma, cb, cr], |levels| {
                            changed = true;
                            let made = ycc(self.codes(levels));
                            picture.y[index] = write(16.0 + 219.0 * made[0]);
                            made
                        });
                        sum[0] += made[1];
                        sum[1] += made[2];
                        count += 1.0;
                    }
                }
                if changed {
                    picture.u[at] = write(128.0 + 224.0 * sum[0] / count);
                    picture.v[at] = write(128.0 + 224.0 * sum[1] / count);
                }
            }
        }
    }
}

pub fn rgb([luma, cb, cr]: [f32; 3]) -> [f32; 3] {
    let red = luma + 2.0 * (1.0 - KR) * cr;
    let blue = luma + 2.0 * (1.0 - KB) * cb;
    [red, (luma - KR * red - KB * blue) / KG, blue]
}

pub fn ycc(colour: [f32; 3]) -> [f32; 3] {
    let luma = luminance(colour);
    [
        luma,
        (colour[2] - luma) / (2.0 * (1.0 - KB)),
        (colour[0] - luma) / (2.0 * (1.0 - KR)),
    ]
}

#[cfg(test)]
#[path = "light_tests.rs"]
mod tests;
