use av1oxide::ChromaFormat;
use av1oxide::avif::{AvifPlane, ColorInfo};

const PARALLEL_PIXELS: usize = 262_144;

pub struct Planes<'a> {
    pub width: usize,
    pub height: usize,
    pub chroma_width: usize,
    pub chroma_height: usize,
    pub bits: u32,
    pub layout: ChromaFormat,
    pub color: ColorInfo,
    pub premultiplied: bool,
    pub y: AvifPlane<'a>,
    pub u: AvifPlane<'a>,
    pub v: AvifPlane<'a>,
    pub alpha: Option<AvifPlane<'a>>,
}

impl Planes<'_> {
    pub fn channels(&self) -> usize {
        if self.alpha.is_some() { 4 } else { 3 }
    }

    fn are_consistent(&self) -> bool {
        let fits = |plane: AvifPlane<'_>, area: usize| {
            matches!(plane, AvifPlane::U8(_)) == (self.bits == 8) && plane.len() >= area
        };
        let area = self.width * self.height;
        let chroma = self.chroma_width * self.chroma_height;
        matches!(self.bits, 8 | 10 | 12)
            && fits(self.y, area)
            && self.alpha.is_none_or(|plane| fits(plane, area))
            && (self.layout == ChromaFormat::Monochrome
                || (fits(self.u, chroma) && fits(self.v, chroma)))
    }
}

#[derive(Clone, Copy)]
enum Matrix {
    Linear(Linear),
    Identity,
    YCgCo,
    Reversible { most: i32 },
    ConstantLuminance(ConstantLuminance),
    ICtCp { hlg: bool },
}

#[derive(Clone, Copy)]
struct Linear {
    red: f32,
    blue: f32,
    green_red: f32,
    green_blue: f32,
    green: f32,
    per_green: f32,
}

#[derive(Clone, Copy)]
struct ConstantLuminance {
    pq: bool,
    blue_below: f64,
    blue_above: f64,
    red_below: f64,
    red_above: f64,
}

#[derive(Clone, Copy)]
struct Scale {
    bias: f32,
    coarse: f32,
    fine: f32,
    most: u16,
}

impl Scale {
    fn new(bias: f32, range: f32, most: u16) -> Self {
        let coarse = f32::from_bits((1.0 / range).to_bits() & 0xffff_f000);
        Self {
            bias,
            coarse,
            fine: (1.0 / f64::from(range) - f64::from(coarse)) as f32,
            most,
        }
    }

    fn level(self, sample: u16) -> f32 {
        let steps = f32::from(sample) - self.bias;
        steps * self.coarse + steps * self.fine
    }

    fn fill(self, plane: AvifPlane<'_>, start: usize, out: &mut [f32]) {
        let end = start + out.len();
        match plane {
            AvifPlane::U8(samples) => {
                for (slot, &sample) in out.iter_mut().zip(&samples[start..end]) {
                    *slot = self.level(u16::from(sample));
                }
            }
            AvifPlane::U16(samples) => {
                for (slot, &sample) in out.iter_mut().zip(&samples[start..end]) {
                    *slot = self.level(sample.min(self.most));
                }
            }
        }
    }
}

struct Converter<'a> {
    planes: &'a Planes<'a>,
    matrix: Matrix,
    luma: Scale,
    chroma: Scale,
    most: u16,
    limited: [u8; 256],
}

#[derive(Default)]
struct Rows {
    first: Vec<f32>,
    second: Vec<f32>,
    third: Vec<f32>,
    levels: [Vec<u8>; 3],
    blue: [ChromaRow; 2],
    red: [ChromaRow; 2],
}

#[derive(Default)]
struct ChromaRow {
    index: Option<usize>,
    samples: Vec<f32>,
}

pub fn convert(planes: &Planes<'_>, out: &mut [u8]) -> Result<(), String> {
    let threads = if planes.width * planes.height < PARALLEL_PIXELS {
        1
    } else {
        std::thread::available_parallelism().map_or(1, std::num::NonZero::get)
    };
    convert_with(planes, threads, out)
}

pub fn convert_with(planes: &Planes<'_>, threads: usize, out: &mut [u8]) -> Result<(), String> {
    if !planes.are_consistent() {
        return Err("the picture's planes do not match its size".to_owned());
    }
    let converter = Converter::new(planes)?;
    let sample_bytes = if planes.bits == 8 { 1 } else { 2 };
    let row_bytes = planes.width * planes.channels() * sample_bytes;
    if out.len() != row_bytes * planes.height {
        return Err("the picture does not fit its buffer".to_owned());
    }
    if out.is_empty() {
        return Ok(());
    }
    let strip = planes.height.div_ceil(threads);
    std::thread::scope(|scope| {
        let mut strips = out.chunks_mut(strip * row_bytes).enumerate();
        let own = strips.next();
        for (index, part) in strips {
            let converter = &converter;
            scope.spawn(move || converter.strip(index * strip, part, row_bytes));
        }
        if let Some((_, part)) = own {
            converter.strip(0, part, row_bytes);
        }
    });
    Ok(())
}

impl<'a> Converter<'a> {
    fn new(planes: &'a Planes<'a>) -> Result<Self, String> {
        let color = planes.color;
        let subsampled = matches!(planes.layout, ChromaFormat::C420 | ChromaFormat::C422);
        let matrix = match color.matrix_coefficients {
            0 if subsampled => {
                return Err("RGB pictures cannot have reduced color planes".to_owned());
            }
            8 | 16 | 17 if !color.full_range => {
                return Err("YCgCo pictures must use the full range".to_owned());
            }
            16 | 17 if planes.bits == 8 => {
                return Err("reversible YCgCo needs more than 8 bits".to_owned());
            }
            0 => Matrix::Identity,
            8 => Matrix::YCgCo,
            10 => Matrix::ConstantLuminance(ConstantLuminance::new(
                color.transfer_characteristics == 16,
            )),
            14 => Matrix::ICtCp {
                hlg: color.transfer_characteristics == 18,
            },
            code @ (16 | 17) => Matrix::Reversible {
                most: (1 << (planes.bits - if code == 16 { 2 } else { 1 })) - 1,
            },
            1 => Matrix::Linear(Linear::new(0.2126, 0.0722)),
            2 | 5 | 6 => Matrix::Linear(Linear::new(0.299, 0.114)),
            4 => Matrix::Linear(Linear::new(0.30, 0.11)),
            7 => Matrix::Linear(Linear::new(0.212, 0.087)),
            9 => Matrix::Linear(Linear::new(0.2627, 0.0593)),
            12 => {
                let (red, blue) = weights_of(color.color_primaries);
                Matrix::Linear(Linear::new(red, blue))
            }
            other => return Err(format!("color matrix {other} is not supported")),
        };
        let shift = planes.bits - 8;
        let most = (1u16 << planes.bits) - 1;
        let full = f32::from(most);
        let ranged = |bias: u16, range: u16| {
            if color.full_range {
                (0.0, full)
            } else {
                (f32::from(bias << shift), f32::from(range << shift))
            }
        };
        let (bias, range) = ranged(16, 219);
        let luma = Scale::new(bias, range, most);
        let chroma = if matches!(matrix, Matrix::Identity) {
            luma
        } else {
            Scale::new(f32::from(1u16 << (planes.bits - 1)), ranged(0, 224).1, most)
        };
        Ok(Self {
            planes,
            matrix,
            luma,
            chroma,
            most,
            limited: std::array::from_fn(|sample| narrow((sample as f32 - 16.0) / 219.0)),
        })
    }

    fn strip(&self, top: usize, out: &mut [u8], row_bytes: usize) {
        let width = self.planes.width;
        let mut rows = Rows {
            first: vec![0.0; width],
            second: vec![0.0; width],
            third: vec![0.0; width],
            levels: std::array::from_fn(|_| vec![0; width]),
            ..Rows::default()
        };
        for (offset, line) in out.chunks_exact_mut(row_bytes).enumerate() {
            let row = top + offset;
            if self.planes.bits == 8 {
                self.narrow_line(row, &mut rows, line);
                continue;
            }
            self.luma.fill(self.planes.y, row * width, &mut rows.first);
            let alpha = self.planes.alpha.map(|plane| (plane, row * width));
            if self.planes.layout == ChromaFormat::Monochrome {
                self.settle_gray(&mut rows.first);
                self.write(rows.first.iter().map(|&gray| [gray; 3]), alpha, line);
                continue;
            }
            self.spread_chroma(row, &mut rows);
            self.to_rgb(&mut rows);
            let [red, green, blue] = if matches!(self.matrix, Matrix::Identity) {
                [&rows.third, &rows.first, &rows.second]
            } else {
                [&rows.first, &rows.second, &rows.third]
            };
            let pixels = red
                .iter()
                .zip(green)
                .zip(blue)
                .map(|((&red, &green), &blue)| [red, green, blue]);
            self.write(pixels, alpha, line);
        }
    }

    fn narrow_line(&self, row: usize, rows: &mut Rows, line: &mut [u8]) {
        let planes = self.planes;
        let start = row * planes.width;
        let part = |plane| &narrow_samples(plane)[start..start + planes.width];
        let alpha = planes.alpha.map(part);
        let straight = !(planes.premultiplied && alpha.is_some());
        let gray = planes.layout == ChromaFormat::Monochrome;
        let whole = planes.chroma_width == planes.width && planes.chroma_height == planes.height;
        let direct = straight && (gray || (matches!(self.matrix, Matrix::Identity) && whole));
        if direct {
            let levels = if gray {
                [part(planes.y); 3]
            } else {
                [part(planes.v), part(planes.y), part(planes.u)]
            };
            if planes.color.full_range {
                interleave(levels, alpha, line);
                return;
            }
            let count = if gray { 1 } else { 3 };
            for (out, samples) in rows.levels.iter_mut().zip(levels).take(count) {
                for (out, &sample) in out.iter_mut().zip(samples) {
                    *out = self.limited[usize::from(sample)];
                }
            }
            let [first, second, third] = &rows.levels;
            let levels = if gray {
                [first; 3]
            } else {
                [first, second, third]
            };
            interleave(levels.map(Vec::as_slice), alpha, line);
            return;
        }
        self.luma.fill(planes.y, start, &mut rows.first);
        if gray {
            rows.second.copy_from_slice(&rows.first);
            rows.third.copy_from_slice(&rows.first);
        } else {
            self.spread_chroma(row, rows);
            self.to_rgb(rows);
        }
        let colors = if matches!(self.matrix, Matrix::Identity) && !gray {
            [&mut rows.third, &mut rows.first, &mut rows.second]
        } else {
            [&mut rows.first, &mut rows.second, &mut rows.third]
        };
        for (color, out) in colors.into_iter().zip(&mut rows.levels) {
            if let Some(alpha) = alpha.filter(|_| planes.premultiplied) {
                for (value, &alpha) in color.iter_mut().zip(alpha) {
                    *value = if alpha == 0 {
                        0.0
                    } else {
                        straighten(*value, f32::from(alpha) / 255.0)
                    };
                }
            }
            for (out, &value) in out.iter_mut().zip(color.iter()) {
                *out = narrow(value);
            }
        }
        let [red, green, blue] = &rows.levels;
        interleave([red, green, blue], alpha, line);
    }

    fn settle_gray(&self, row: &mut [f32]) {
        if let Matrix::Reversible { most } = self.matrix {
            let full = f32::from(self.most);
            for value in row {
                *value = reversible(*value, 0.0, 0.0, full, most).0;
            }
        }
    }

    fn spread_chroma(&self, row: usize, rows: &mut Rows) {
        let (across, down) = (self.planes.chroma_width, self.planes.chroma_height);
        if across == 0 || down == 0 {
            rows.second.fill(0.0);
            rows.third.fill(0.0);
            return;
        }
        let (near, far) = if self.planes.layout == ChromaFormat::C420 {
            neighbors(row, self.planes.height, down)
        } else {
            (row.min(down - 1), row.min(down - 1))
        };
        for (plane, held, out) in [
            (self.planes.u, &mut rows.blue, &mut rows.second),
            (self.planes.v, &mut rows.red, &mut rows.third),
        ] {
            if self.planes.layout == ChromaFormat::C444 {
                let shared = across.min(out.len());
                self.chroma.fill(plane, near * across, &mut out[..shared]);
                let last = out[shared - 1];
                out[shared..].fill(last);
                continue;
            }
            if held[1].index == Some(near) {
                held.swap(0, 1);
            }
            let needed = if near == far { 1 } else { 2 };
            for (slot, wanted) in held.iter_mut().zip([near, far]).take(needed) {
                if slot.index != Some(wanted) {
                    slot.samples.resize(across, 0.0);
                    self.chroma.fill(plane, wanted * across, &mut slot.samples);
                    slot.index = Some(wanted);
                }
            }
            widen(&held[0].samples, &held[needed - 1].samples, out);
        }
    }

    fn to_rgb(&self, rows: &mut Rows) {
        let full = f32::from(self.most);
        match self.matrix {
            Matrix::Identity => {}
            Matrix::Linear(linear) => rows.convert(|y, cb, cr| {
                (
                    y + linear.red * cr,
                    y - linear
                        .green_share(2.0 * ((linear.green_red * cr) + (linear.green_blue * cb))),
                    y + linear.blue * cb,
                )
            }),
            Matrix::YCgCo => rows.convert(|y, cb, cr| {
                let rest = y - cb;
                (rest + cr, y + cb, rest - cr)
            }),
            Matrix::Reversible { most } => {
                rows.convert(|y, cb, cr| reversible(y, cb, cr, full, most));
            }
            Matrix::ConstantLuminance(constant) => {
                rows.convert(|y, cb, cr| constant.to_rgb(y, cb, cr));
            }
            Matrix::ICtCp { hlg: true } => {
                rows.convert(|y, cb, cr| ictcp(y, cb, cr, &LMS_HLG, from_hlg, to_hlg));
            }
            Matrix::ICtCp { hlg: false } => {
                rows.convert(|y, cb, cr| ictcp(y, cb, cr, &LMS_PQ, from_pq, to_pq));
            }
        }
    }

    fn write(
        &self,
        pixels: impl Iterator<Item = [f32; 3]>,
        alpha: Option<(AvifPlane<'_>, usize)>,
        line: &mut [u8],
    ) {
        let premultiplied = self.planes.premultiplied;
        match (self.matrix, self.planes.bits) {
            (Matrix::Reversible { .. }, 10) => {
                write_wide::<1023>(pixels, alpha, premultiplied, widest, line);
            }
            (Matrix::Reversible { .. }, _) => {
                write_wide::<4095>(pixels, alpha, premultiplied, widest, line);
            }
            (_, 10) => write_wide::<1023>(pixels, alpha, premultiplied, wide::<1023>, line),
            _ => write_wide::<4095>(pixels, alpha, premultiplied, wide::<4095>, line),
        }
    }
}

impl Rows {
    fn convert(&mut self, rule: impl Fn(f32, f32, f32) -> (f32, f32, f32)) {
        let pixels = self.first.iter_mut().zip(&mut self.second);
        for ((first, second), third) in pixels.zip(&mut self.third) {
            (*first, *second, *third) = rule(*first, *second, *third);
        }
    }
}

fn neighbors(at: usize, length: usize, halved: usize) -> (usize, usize) {
    let near = (at >> 1).min(halved - 1);
    let odd = at & 1 == 1;
    let far = if at == 0 || (at == length - 1 && odd) {
        near
    } else if odd {
        (near + 1).min(halved - 1)
    } else {
        near.saturating_sub(1)
    };
    (near, far)
}

fn mix(near: f32, side: f32, below: f32, corner: f32) -> f32 {
    (near * (9.0 / 16.0)) + (side * (3.0 / 16.0)) + (below * (3.0 / 16.0)) + (corner * (1.0 / 16.0))
}

fn widen(near: &[f32], far: &[f32], out: &mut [f32]) {
    let width = out.len();
    let across = near.len();
    let pairs = if width >= 3 {
        ((width - 1) / 2).min(across - 1)
    } else {
        0
    };
    out[0] = mix(near[0], near[0], far[0], far[0]);
    for ((pair, near), far) in out[1..=pairs * 2]
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .zip(near.array_windows::<2>())
        .zip(far.array_windows::<2>())
    {
        *pair = [
            mix(near[0], near[1], far[0], far[1]),
            mix(near[1], near[0], far[1], far[0]),
        ];
    }
    for (offset, slot) in out[1 + pairs * 2..].iter_mut().enumerate() {
        let (close, side) = neighbors(1 + pairs * 2 + offset, width, across);
        *slot = mix(near[close], near[side], far[close], far[side]);
    }
}

fn narrow_samples(plane: AvifPlane<'_>) -> &[u8] {
    match plane {
        AvifPlane::U8(samples) => samples,
        AvifPlane::U16(_) => &[],
    }
}

fn interleave([red, green, blue]: [&[u8]; 3], alpha: Option<&[u8]>, line: &mut [u8]) {
    let colors = red.iter().zip(green).zip(blue);
    if let Some(alpha) = alpha {
        let pixels = line.as_chunks_mut::<4>().0.iter_mut().zip(colors);
        for ((out, ((red, green), blue)), alpha) in pixels.zip(alpha) {
            out[0] = *red;
            out[1] = *green;
            out[2] = *blue;
            out[3] = *alpha;
        }
    } else {
        for (out, ((red, green), blue)) in line.as_chunks_mut::<3>().0.iter_mut().zip(colors) {
            out[0] = *red;
            out[1] = *green;
            out[2] = *blue;
        }
    }
}

fn narrow(value: f32) -> u8 {
    (0.5 + (value * 255.0)) as u8
}

fn straighten(value: f32, opacity: f32) -> f32 {
    (value / opacity).min(1.0)
}

fn stretch<const MOST: u32>(value: u16) -> u16 {
    ((u32::from(value).min(MOST) * 65_535 + MOST / 2) / MOST) as u16
}

fn wide<const MOST: u32>(value: f32) -> u16 {
    stretch::<MOST>((0.5 + (value * MOST as f32)) as u16)
}

fn widest(value: f32) -> u16 {
    (0.5 + (value * 65_535.0)) as u16
}

fn write_wide<const MOST: u32>(
    pixels: impl Iterator<Item = [f32; 3]>,
    alpha: Option<(AvifPlane<'_>, usize)>,
    premultiplied: bool,
    level: impl Fn(f32) -> u16,
    line: &mut [u8],
) {
    let line = line.as_chunks_mut::<2>().0;
    let Some((AvifPlane::U16(alpha), start)) = alpha else {
        for (out, color) in line.as_chunks_mut::<3>().0.iter_mut().zip(pixels) {
            *out = color.map(|value| level(value).to_ne_bytes());
        }
        return;
    };
    let pixels = line
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(pixels)
        .zip(&alpha[start..]);
    for ((out, color), &alpha) in pixels {
        let alpha = u32::from(alpha).min(MOST);
        let [red, green, blue] = if !premultiplied || alpha == MOST {
            color.map(&level)
        } else if alpha == 0 {
            [0; 3]
        } else {
            let opacity = alpha as f32 / MOST as f32;
            color.map(|value| widest(straighten(value, opacity)))
        };
        *out = [red, green, blue, stretch::<MOST>(alpha as u16)].map(u16::to_ne_bytes);
    }
}

impl Linear {
    fn green_share(self, value: f32) -> f32 {
        if cfg!(target_arch = "aarch64") {
            let near = value * self.per_green;
            let missing = (-near).mul_add(self.green, value);
            missing.mul_add(self.per_green, near)
        } else {
            value / self.green
        }
    }

    fn new(red: f32, blue: f32) -> Self {
        let green = 1.0 - red - blue;
        Self {
            red: 2.0 * (1.0 - red),
            blue: 2.0 * (1.0 - blue),
            green_red: red * (1.0 - red),
            green_blue: blue * (1.0 - blue),
            green,
            per_green: 1.0 / green,
        }
    }
}

fn weights_of(primaries: u16) -> (f32, f32) {
    let [rx, ry, gx, gy, bx, by, wx, wy]: [f32; 8] = match primaries {
        4 => [0.67, 0.33, 0.21, 0.71, 0.14, 0.08, 0.310, 0.316],
        5 => [0.64, 0.33, 0.29, 0.60, 0.15, 0.06, 0.3127, 0.3290],
        6 | 7 => [0.630, 0.340, 0.310, 0.595, 0.155, 0.070, 0.3127, 0.3290],
        8 => [0.681, 0.319, 0.243, 0.692, 0.145, 0.049, 0.310, 0.316],
        9 => [0.708, 0.292, 0.170, 0.797, 0.131, 0.046, 0.3127, 0.3290],
        10 => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.3333, 0.3333],
        11 => [0.680, 0.320, 0.265, 0.690, 0.150, 0.060, 0.314, 0.351],
        12 => [0.680, 0.320, 0.265, 0.690, 0.150, 0.060, 0.3127, 0.3290],
        22 => [0.630, 0.340, 0.295, 0.605, 0.155, 0.077, 0.3127, 0.3290],
        _ => [0.64, 0.33, 0.30, 0.60, 0.15, 0.06, 0.3127, 0.3290],
    };
    let rz = 1.0 - (rx + ry);
    let gz = 1.0 - (gx + gy);
    let bz = 1.0 - (bx + by);
    let wz = 1.0 - (wx + wy);
    let whole =
        wy * (rx * (gy * bz - by * gz) + gx * (by * rz - ry * bz) + bx * (ry * gz - gy * rz));
    let red = ry * (wx * (gy * bz - by * gz) + wy * (bx * gz - gx * bz) + wz * (gx * by - bx * gy));
    let blue =
        by * (wx * (ry * gz - gy * rz) + wy * (gx * rz - rx * gz) + wz * (rx * gy - gx * ry));
    (red / whole, blue / whole)
}

fn reversible(y: f32, cb: f32, cr: f32, full: f32, most: i32) -> (f32, f32, f32) {
    let whole = |value: f32| {
        let scaled = value * full;
        let near = scaled as i32;
        let rest = scaled - near as f32;
        near + i32::from(rest >= 0.5) - i32::from(rest <= -0.5)
    };
    let (luma, green, orange) = (whole(y), whole(cb), whole(cr));
    let rest = luma - (green >> 1);
    let green = (rest + green).clamp(0, most);
    let blue = (rest - (orange >> 1)).clamp(0, most);
    let red = (blue + orange).clamp(0, most);
    let share = |value: i32| value as f32 / most as f32;
    (share(red), share(green), share(blue))
}

type Curve = fn(f64) -> f64;

const RED_2020: f64 = 0.2627;
const BLUE_2020: f64 = 0.0593;
const GREEN_2020: f64 = 0.6780;

impl ConstantLuminance {
    fn new(pq: bool) -> Self {
        let curve = if pq { to_pq } else { to_bt2020 };
        Self {
            pq,
            blue_below: 2.0 * curve(1.0 - BLUE_2020),
            blue_above: 2.0 * (1.0 - curve(BLUE_2020)),
            red_below: 2.0 * curve(1.0 - RED_2020),
            red_above: 2.0 * (1.0 - curve(RED_2020)),
        }
    }

    fn to_rgb(self, y: f32, cb: f32, cr: f32) -> (f32, f32, f32) {
        let (y, cb, cr) = (f64::from(y), f64::from(cb), f64::from(cr));
        let side = |chroma: f64, below: f64, above: f64| {
            let slope = if chroma <= 0.0 { below } else { above };
            (chroma * slope + y).clamp(0.0, 1.0)
        };
        let blue = side(cb, self.blue_below, self.blue_above);
        let red = side(cr, self.red_below, self.red_above);
        let (linear, curve): (Curve, Curve) = if self.pq {
            (from_pq, to_pq)
        } else {
            (from_bt2020, to_bt2020)
        };
        let green = ((linear(y) - RED_2020 * linear(red) - BLUE_2020 * linear(blue)) / GREEN_2020)
            .clamp(0.0, 1.0);
        (red as f32, curve(green) as f32, blue as f32)
    }
}

const LMS_HLG: [f64; 4] = [
    0.015_718_580_108_730_4,
    0.209_581_068_116_405_5,
    1.021_271_079_842_234_2,
    0.605_274_490_992_431_5,
];
const LMS_PQ: [f64; 4] = [
    0.008_609_037_037_932_8,
    0.111_029_625_003_026,
    0.560_031_335_710_679_1,
    0.320_627_174_987_318_9,
];

fn ictcp(
    y: f32,
    cb: f32,
    cr: f32,
    &[lt, lp, st, sp]: &[f64; 4],
    linear: impl Fn(f64) -> f64,
    curve: impl Fn(f64) -> f64,
) -> (f32, f32, f32) {
    let (i, t, p) = (f64::from(y), f64::from(cb), f64::from(cr));
    let l = linear(i + lt * t + lp * p);
    let m = linear(i - lt * t - lp * p);
    let s = linear(i + st * t - sp * p);
    let red = 3.436_606_694_333_078_4 * l - 2.506_452_118_656_27 * m + 0.069_845_424_323_191_5 * s;
    let green =
        -0.791_329_555_598_928_7 * l + 1.983_600_451_792_290_7 * m - 0.192_270_896_193_362 * s;
    let blue =
        -0.025_949_899_690_592_7 * l - 0.098_913_714_711_726_4 * m + 1.124_863_614_402_319_2 * s;
    let shown = |value: f64| curve(value.clamp(0.0, 1.0)) as f32;
    (shown(red), shown(green), shown(blue))
}

const PQ_M1: f64 = 2610.0 / 16384.0;
const PQ_M2: f64 = (2523.0 / 4096.0) * 128.0;
const PQ_C1: f64 = 3424.0 / 4096.0;
const PQ_C2: f64 = (2413.0 / 4096.0) * 32.0;
const PQ_C3: f64 = (2392.0 / 4096.0) * 32.0;

fn from_pq(value: f64) -> f64 {
    let value = value.clamp(0.0, 1.0);
    if value == 0.0 {
        return 0.0;
    }
    let power = value.powf(1.0 / PQ_M2);
    let below = PQ_C2 - PQ_C3 * power;
    if below <= 0.0 {
        return 1.0;
    }
    ((power - PQ_C1).max(0.0) / below)
        .powf(1.0 / PQ_M1)
        .clamp(0.0, 1.0)
}

fn to_pq(value: f64) -> f64 {
    let value = value.clamp(0.0, 1.0);
    if value == 0.0 {
        return 0.0;
    }
    let power = value.powf(PQ_M1);
    ((PQ_C1 + PQ_C2 * power) / (1.0 + PQ_C3 * power))
        .powf(PQ_M2)
        .clamp(0.0, 1.0)
}

const HLG_A: f64 = 0.17883277;
const HLG_B: f64 = 0.28466892;
const HLG_C: f64 = 0.55991073;

fn from_hlg(value: f64) -> f64 {
    let value = value.clamp(0.0, 1.0);
    if value <= 0.5 {
        return (value * value) / 3.0;
    }
    ((((value - HLG_C) / HLG_A).exp() + HLG_B) / 12.0).clamp(0.0, 1.0)
}

fn to_hlg(value: f64) -> f64 {
    let value = value.clamp(0.0, 1.0);
    if value <= 1.0 / 12.0 {
        return (3.0 * value).sqrt();
    }
    (HLG_A * (12.0 * value - HLG_B).ln() + HLG_C).clamp(0.0, 1.0)
}

const BT2020_ALPHA: f64 = 1.09929682680944;
const BT2020_BETA: f64 = 0.018053968510807;

fn from_bt2020(value: f64) -> f64 {
    let value = value.clamp(0.0, 1.0);
    if value < 4.5 * BT2020_BETA {
        return value / 4.5;
    }
    ((value + (BT2020_ALPHA - 1.0)) / BT2020_ALPHA)
        .powf(1.0 / 0.45)
        .clamp(0.0, 1.0)
}

fn to_bt2020(value: f64) -> f64 {
    let value = value.clamp(0.0, 1.0);
    if value < BT2020_BETA {
        return 4.5 * value;
    }
    (BT2020_ALPHA * value.powf(0.45) - (BT2020_ALPHA - 1.0)).clamp(0.0, 1.0)
}
