use anyhow::Result;

use super::clip_effects::TO_DISPLAY_P3;
use super::h264::{Picture, Signal, assumed_colors};
use super::linear::{Output, Planes, chroma_at};
use super::tonemap::is_hdr;
use super::wide_picture::{Subsampling, WidePicture};

type Matrix = [[f32; 3]; 3];

const PAL_TO_BT709: Matrix = [
    [1.044_043_2, -0.044_043_2, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, 0.011_793_4, 0.988_206_6],
];

const SMPTE_C_TO_BT709: Matrix = [
    [0.939_542_1, 0.050_181_4, 0.010_276_6],
    [0.017_772_2, 0.965_792_9, 0.016_434_9],
    [-0.001_621_6, -0.004_369_7, 1.005_991_3],
];

const UNKNOWN: u8 = 2;
const ROWS_PER_THREAD: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SourceColors {
    kr: f32,
    kb: f32,
    to_bt709: Option<Matrix>,
    full_range: bool,
}

impl SourceColors {
    pub fn unless_bt709(labels: Signal, size: (usize, usize)) -> Option<Self> {
        let (primaries, matrix) = match (labels.primaries, labels.matrix) {
            (UNKNOWN, UNKNOWN) if is_hdr(labels.transfer) => return None,
            (UNKNOWN, UNKNOWN) => assumed_colors(size),
            (primaries @ 5..=7, UNKNOWN) => (primaries, 6),
            labeled => labeled,
        };
        let to_bt709 = match primaries {
            5 => Some(PAL_TO_BT709),
            6 | 7 => Some(SMPTE_C_TO_BT709),
            _ => None,
        };
        let coefficients = match matrix {
            4 => Some((0.30, 0.11)),
            5 | 6 => Some((0.299, 0.114)),
            7 => Some((0.212, 0.087)),
            _ => None,
        };
        if to_bt709.is_none() && coefficients.is_none() {
            return None;
        }
        let (kr, kb) = coefficients.unwrap_or((0.2126, 0.0722));
        Some(Self {
            kr,
            kb,
            to_bt709,
            full_range: labels.full_range,
        })
    }

    pub fn rgb(&self, samples: [f32; 3]) -> [f32; 3] {
        self.rgb_in(Output::Rec709, samples)
    }

    fn rgb_in(&self, space: Output, [luma, blue, red]: [f32; 3]) -> [f32; 3] {
        let (luma, blue, red) = if self.full_range {
            (luma / 255.0, (blue - 128.0) / 255.0, (red - 128.0) / 255.0)
        } else {
            (
                (luma - 16.0) / 219.0,
                (blue - 128.0) / 224.0,
                (red - 128.0) / 224.0,
            )
        };
        let r = luma + 2.0 * (1.0 - self.kr) * red;
        let b = luma + 2.0 * (1.0 - self.kb) * blue;
        let g = (luma - self.kr * r - self.kb * b) / (1.0 - self.kr - self.kb);
        let encoded = [r, g, b].map(|value| value.clamp(0.0, 1.0));
        if self.to_bt709.is_none() && space == Output::Rec709 {
            return encoded;
        }
        let linear = encoded.map(|value| Output::Rec709.to_linear_quickly(value));
        let bt709 = self.to_bt709.map_or(linear, |matrix| apply(matrix, linear));
        let bt709 = bt709.map(|value| value.clamp(0.0, 1.0));
        let shown = match space {
            Output::Rec709 => bt709,
            Output::DisplayP3 => apply(TO_DISPLAY_P3, bt709),
        };
        shown.map(|value| space.encode_quickly(value))
    }

    pub fn picture_in(self, space: Output, threads: usize, picture: &Picture) -> Picture {
        let rgb = |samples| self.rgb_in(space, samples);
        let (width, height) = (picture.width, picture.height);
        let (chroma_width, chroma_height) = picture.chroma();
        let mut out = Picture {
            width,
            height,
            y: vec![0; width * height],
            u: vec![0; chroma_width * chroma_height],
            v: vec![0; chroma_width * chroma_height],
        };
        if width == 0 || height == 0 {
            return out;
        }
        let pairs = chroma_height
            .div_ceil(threads.max(1))
            .max(ROWS_PER_THREAD / 2);
        std::thread::scope(|scope| {
            for (band, ((y, u), v)) in out
                .y
                .chunks_mut(pairs * 2 * width)
                .zip(out.u.chunks_mut(pairs * chroma_width))
                .zip(out.v.chunks_mut(pairs * chroma_width))
                .enumerate()
            {
                let rgb = &rgb;
                scope.spawn(move || {
                    convert_luma(rgb, picture, band * pairs * 2, y);
                    convert_chroma(rgb, picture, band * pairs, u, v);
                });
            }
        });
        out
    }

    pub fn wide_in(self, threads: usize, picture: &WidePicture, depth: u8) -> Result<WidePicture> {
        let (width, height) = (picture.width, picture.height);
        let mut planes = [(); 3].map(|()| vec![0u16; width * height]);
        if width > 0 && height > 0 {
            let rows = height.div_ceil(threads.max(1)).max(ROWS_PER_THREAD);
            let [y, u, v] = planes
                .each_mut()
                .map(|plane| plane.chunks_mut(rows * width));
            std::thread::scope(|scope| {
                for (band, ((y, u), v)) in y.zip(u).zip(v).enumerate() {
                    scope.spawn(move || {
                        self.convert_wide(picture, depth, band * rows, [y, u, v]);
                    });
                }
            });
        }
        WidePicture::new((width, height), depth, Subsampling::Yuv444, planes)
    }

    fn convert_wide(
        self,
        picture: &WidePicture,
        depth: u8,
        first: usize,
        [ys, us, vs]: [&mut [u16]; 3],
    ) {
        let unit = f32::from(1u16 << (depth - 8));
        let wide = |value: f32| (value * unit).round() as u16;
        let chroma = picture.chroma_size();
        let (across, down) = picture.chroma_steps();
        for (index, ((y, u), v)) in ys.iter_mut().zip(us).zip(vs).enumerate() {
            let (column, row) = (index % picture.width, first + index / picture.width);
            let x = (column as f32 + 0.5) / across - 0.5;
            let below = (row as f32 + 0.5) / down - 0.5;
            let [r, g, b] = self.rgb([
                picture.luma(row * picture.width + column),
                chroma_at(|at| picture.blue(at), chroma, x, below),
                chroma_at(|at| picture.red(at), chroma, x, below),
            ]);
            let luma = luma_of(r, g, b);
            *y = wide(16.0 + 219.0 * luma);
            *u = wide(128.0 + 224.0 * (b - luma) / 1.8556);
            *v = wide(128.0 + 224.0 * (r - luma) / 1.5748);
        }
    }
}

fn convert_luma(
    rgb: &impl Fn([f32; 3]) -> [f32; 3],
    picture: &Picture,
    first: usize,
    out: &mut [u8],
) {
    let chroma = picture.chroma();
    for (index, value) in out.iter_mut().enumerate() {
        let (column, row) = (index % picture.width, first + index / picture.width);
        let (x, y) = (column as f32 / 2.0 - 0.25, row as f32 / 2.0 - 0.25);
        let [r, g, b] = rgb([
            f32::from(picture.y[row * picture.width + column]),
            chroma_at(|at| f32::from(picture.u[at]), chroma, x, y),
            chroma_at(|at| f32::from(picture.v[at]), chroma, x, y),
        ]);
        *value = code(16.0 + 219.0 * luma_of(r, g, b));
    }
}

fn convert_chroma(
    rgb: &impl Fn([f32; 3]) -> [f32; 3],
    picture: &Picture,
    first: usize,
    us: &mut [u8],
    vs: &mut [u8],
) {
    let width = picture.chroma().0;
    for (index, (u, v)) in us.iter_mut().zip(vs).enumerate() {
        let (column, row) = (index % width, first + index / width);
        let at = row * width + column;
        let [r, g, b] = rgb([
            average_luma(picture, column, row),
            f32::from(picture.u[at]),
            f32::from(picture.v[at]),
        ]);
        let luma = luma_of(r, g, b);
        *u = code(128.0 + 224.0 * (b - luma) / 1.8556);
        *v = code(128.0 + 224.0 * (r - luma) / 1.5748);
    }
}

fn apply(matrix: Matrix, [r, g, b]: [f32; 3]) -> [f32; 3] {
    matrix.map(|row| row[0] * r + row[1] * g + row[2] * b)
}

fn average_luma(picture: &Picture, column: usize, row: usize) -> f32 {
    let right = (column * 2 + 1).min(picture.width - 1);
    let below = (row * 2 + 1).min(picture.height - 1);
    let luma = |x: usize, y: usize| f32::from(picture.y[y * picture.width + x]);
    (luma(column * 2, row * 2)
        + luma(right, row * 2)
        + luma(column * 2, below)
        + luma(right, below))
        / 4.0
}

fn luma_of(r: f32, g: f32, b: f32) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn code(value: f32) -> u8 {
    value.round().clamp(1.0, 254.0) as u8
}
