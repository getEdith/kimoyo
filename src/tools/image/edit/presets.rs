use std::io::Read as _;
use std::sync::OnceLock;

use super::adjust::{Pixels, temperature, vignette};

use super::plan::Preset;

const LUTS: &[u8] = include_bytes!("../../../../assets/image-edit/photo-effects.lut.z");

pub const LOOKS: [Preset; 11] = [
    Preset::Mono,
    Preset::Noir,
    Preset::Chrome,
    Preset::Fade,
    Preset::Instant,
    Preset::Process,
    Preset::Tonal,
    Preset::Transfer,
    Preset::Sepia,
    Preset::Vivid,
    Preset::Vintage,
];

pub struct Lut {
    pub size: usize,
    pub data: Vec<[f32; 3]>,
}

impl Lut {
    pub fn sample(&self, rgb: [f32; 3]) -> [f32; 3] {
        let n = self.size;
        let last = (n - 1) as f32;
        let scaled = rgb.map(|value| value.clamp(0.0, 1.0) * last);
        let base = scaled.map(|value| (value.floor() as usize).min(n - 2));
        let f = [
            scaled[0] - base[0] as f32,
            scaled[1] - base[1] as f32,
            scaled[2] - base[2] as f32,
        ];
        let at = |r: usize, g: usize, b: usize| self.data[(b * n + g) * n + r];
        let corner = |dr: usize, dg: usize, db: usize| at(base[0] + dr, base[1] + dg, base[2] + db);
        let c000 = corner(0, 0, 0);
        let c111 = corner(1, 1, 1);
        let (fr, fg, fb) = (f[0], f[1], f[2]);
        let mix = |a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3], w: [f32; 4]| {
            [0, 1, 2].map(|k| a[k] * w[0] + b[k] * w[1] + c[k] * w[2] + d[k] * w[3])
        };
        if fr >= fg {
            if fg >= fb {
                mix(
                    c000,
                    corner(1, 0, 0),
                    corner(1, 1, 0),
                    c111,
                    [1.0 - fr, fr - fg, fg - fb, fb],
                )
            } else if fr >= fb {
                mix(
                    c000,
                    corner(1, 0, 0),
                    corner(1, 0, 1),
                    c111,
                    [1.0 - fr, fr - fb, fb - fg, fg],
                )
            } else {
                mix(
                    c000,
                    corner(0, 0, 1),
                    corner(1, 0, 1),
                    c111,
                    [1.0 - fb, fb - fr, fr - fg, fg],
                )
            }
        } else if fb > fg {
            mix(
                c000,
                corner(0, 0, 1),
                corner(0, 1, 1),
                c111,
                [1.0 - fb, fb - fg, fg - fr, fr],
            )
        } else if fb > fr {
            mix(
                c000,
                corner(0, 1, 0),
                corner(0, 1, 1),
                c111,
                [1.0 - fg, fg - fb, fb - fr, fr],
            )
        } else {
            mix(
                c000,
                corner(0, 1, 0),
                corner(1, 1, 0),
                c111,
                [1.0 - fg, fg - fr, fr - fb, fb],
            )
        }
    }
}

const CURVE_SAMPLES: usize = 256;
const HIGHLIGHTS: [f32; 3] = [0.2, 0.6, 1.0];

pub struct Tables {
    pub looks: Vec<Lut>,
    pub balance_steps: usize,
    pub balance: Vec<[f32; 9]>,
    pub curves: Vec<Vec<f32>>,
    pub vibrance: Vec<Lut>,
    pub highlight_steps: usize,
    pub shadow_steps: usize,
    pub highlight_shadow: Vec<Lut>,
}

fn read_cubes<'a>(
    bytes: &mut impl Iterator<Item = &'a u8>,
    size: usize,
    count: usize,
) -> Option<Vec<Lut>> {
    let cells = size * size * size;
    let mut cubes = Vec::with_capacity(count);
    for _ in 0..count {
        let mut data = Vec::with_capacity(cells);
        let mut previous = [0u8; 3];
        for cell in 0..cells {
            if cell % size == 0 {
                previous = [0; 3];
            }
            for value in &mut previous {
                *value = value.wrapping_add(*bytes.next()?);
            }
            data.push(previous.map(|value| f32::from(value) / 255.0));
        }
        cubes.push(Lut { size, data });
    }
    Some(cubes)
}

fn read_bytes<'a, const N: usize>(bytes: &mut impl Iterator<Item = &'a u8>) -> Option<[u8; N]> {
    let mut word = [0u8; N];
    for byte in &mut word {
        *byte = *bytes.next()?;
    }
    Some(word)
}

fn decode() -> Option<Tables> {
    let mut raw = Vec::new();
    flate2::read::DeflateDecoder::new(LUTS)
        .read_to_end(&mut raw)
        .ok()?;
    if raw.get(..4)? != b"KLUT" {
        return None;
    }
    let mut bytes = raw.get(4..)?.iter();
    let size = usize::from(*bytes.next()?);
    let count = usize::from(*bytes.next()?);
    let looks = read_cubes(&mut bytes, size, count)?;
    let balance_steps = usize::from(*bytes.next()?);
    let mut balance = Vec::with_capacity(balance_steps * balance_steps);
    for _ in 0..balance_steps * balance_steps {
        let mut matrix = [0.0; 9];
        for value in &mut matrix {
            *value = f32::from_le_bytes(read_bytes(&mut bytes)?);
        }
        balance.push(matrix);
    }
    let curve_count = usize::from(*bytes.next()?);
    let mut curves = Vec::with_capacity(curve_count);
    for _ in 0..curve_count {
        let mut curve = Vec::with_capacity(CURVE_SAMPLES);
        for _ in 0..CURVE_SAMPLES {
            curve.push(f32::from(u16::from_le_bytes(read_bytes(&mut bytes)?)) / 65535.0);
        }
        curves.push(curve);
    }
    let detail = usize::from(*bytes.next()?);
    let vibrance_count = usize::from(*bytes.next()?);
    let vibrance = read_cubes(&mut bytes, detail, vibrance_count)?;
    let highlight_steps = usize::from(*bytes.next()?);
    let shadow_steps = usize::from(*bytes.next()?);
    let highlight_shadow = read_cubes(&mut bytes, detail, highlight_steps * shadow_steps)?;
    Some(Tables {
        looks,
        balance_steps,
        balance,
        curves,
        vibrance,
        highlight_steps,
        shadow_steps,
        highlight_shadow,
    })
}

pub fn tables() -> Option<&'static Tables> {
    static TABLES: OnceLock<Option<Tables>> = OnceLock::new();
    TABLES.get_or_init(decode).as_ref()
}

pub fn look(preset: Preset) -> Option<&'static Lut> {
    let index = LOOKS.iter().position(|candidate| *candidate == preset)?;
    tables()?.looks.get(index)
}

fn bracket(value: f32, points: usize, low: f32, high: f32) -> (usize, f32) {
    let last = (points - 1) as f32;
    let position = ((value - low) / (high - low)).clamp(0.0, 1.0) * last;
    let index = (position.floor() as usize).min(points - 2);
    (index, position - index as f32)
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
}

pub fn tone_curve(highlights: f32) -> Option<impl Fn(f32) -> f32> {
    let curves = &tables()?.curves;
    if curves.is_empty() {
        return None;
    }
    let steps = curves.len() as f32;
    let position = (highlights.clamp(0.0, 1.0) * steps).max(0.0);
    let upper = (position.ceil() as usize).clamp(1, curves.len());
    let t = position - (upper - 1) as f32;
    let below: Option<&Vec<f32>> = upper.checked_sub(2).and_then(|index| curves.get(index));
    let above = &curves[upper - 1];
    Some(move |value: f32| {
        let x = value.clamp(0.0, 1.0) * (CURVE_SAMPLES - 1) as f32;
        let i = (x.floor() as usize).min(CURVE_SAMPLES - 2);
        let f = x - i as f32;
        let at = |curve: &[f32]| curve[i] + (curve[i + 1] - curve[i]) * f;
        let low = below.map_or(value.clamp(0.0, 1.0), |curve| at(curve));
        low + (at(above) - low) * t + (value - value.clamp(0.0, 1.0))
    })
}

fn scaled(rgb: [f32; 3], f: impl Fn([f32; 3]) -> [f32; 3]) -> [f32; 3] {
    let top = rgb[0].max(rgb[1]).max(rgb[2]);
    if top <= 1.0 {
        return f(rgb);
    }
    f(rgb.map(|value| value / top)).map(|value| value * top)
}

pub fn vibrance(amount: f32) -> Option<impl Fn([f32; 3]) -> [f32; 3] + Sync> {
    let cubes = &tables()?.vibrance;
    if cubes.len() < 2 {
        return None;
    }
    let (index, t) = bracket(amount, cubes.len(), -1.0, 1.0);
    let (low, high) = (&cubes[index], &cubes[index + 1]);
    Some(move |rgb: [f32; 3]| scaled(rgb, |rgb| lerp3(low.sample(rgb), high.sample(rgb), t)))
}

pub fn highlight_shadow(
    highlight: f32,
    shadow: f32,
) -> Option<impl Fn([f32; 3]) -> [f32; 3] + Sync> {
    let tables = tables()?;
    let (rows, columns) = (tables.highlight_steps, tables.shadow_steps);
    if rows != HIGHLIGHTS.len() || columns < 2 || tables.highlight_shadow.len() < rows * columns {
        return None;
    }
    let row = usize::from(highlight > HIGHLIGHTS[1]);
    let t_row =
        ((highlight - HIGHLIGHTS[row]) / (HIGHLIGHTS[row + 1] - HIGHLIGHTS[row])).clamp(0.0, 1.0);
    let (column, t_column) = bracket(shadow, columns, -1.0, 1.0);
    let cube = |r: usize, c: usize| &tables.highlight_shadow[r * columns + c];
    let corners = [
        cube(row, column),
        cube(row, column + 1),
        cube(row + 1, column),
        cube(row + 1, column + 1),
    ];
    Some(move |rgb: [f32; 3]| {
        let clamped = rgb.map(|value| value.clamp(0.0, 1.0));
        let low = lerp3(
            corners[0].sample(clamped),
            corners[1].sample(clamped),
            t_column,
        );
        let high = lerp3(
            corners[2].sample(clamped),
            corners[3].sample(clamped),
            t_column,
        );
        let adjusted = lerp3(low, high, t_row);
        [0, 1, 2].map(|k| adjusted[k] + rgb[k] - clamped[k])
    })
}

pub fn temperature_matrix(warmth: f32, tint: f32) -> [f32; 9] {
    const IDENTITY: [f32; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    let Some(tables) = tables() else {
        return IDENTITY;
    };
    let steps = tables.balance_steps;
    if steps < 2 || tables.balance.len() < steps * steps {
        return IDENTITY;
    }
    let last = (steps - 1) as f32;
    let x = f32::midpoint(warmth.clamp(-1.0, 1.0), 1.0) * last;
    let y = f32::midpoint(tint.clamp(-1.0, 1.0), 1.0) * last;
    let x0 = (x.floor() as usize).min(steps - 2);
    let y0 = (y.floor() as usize).min(steps - 2);
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let at = |column: usize, row: usize| tables.balance[row * steps + column];
    let (a, b, c, d) = (
        at(x0, y0),
        at(x0 + 1, y0),
        at(x0, y0 + 1),
        at(x0 + 1, y0 + 1),
    );
    std::array::from_fn(|k| {
        let top = a[k] + (b[k] - a[k]) * fx;
        let bottom = c[k] + (d[k] - c[k]) * fx;
        top + (bottom - top) * fy
    })
}

pub fn noise(x: u32, y: u32) -> f32 {
    let mut state = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77) ^ 0x27D4_EB2F;
    state ^= state >> 15;
    state = state.wrapping_mul(0x2C1B_3C6D);
    state ^= state >> 12;
    state = state.wrapping_mul(0x297A_2D39);
    state ^= state >> 15;
    let [red, green, alpha, _] = state.to_le_bytes();
    if alpha == 0 {
        return 0.0;
    }
    (f32::from(red) - f32::from(green)) / f32::from(alpha)
}

pub fn apply(pixels: &mut Pixels, preset: Preset, strength: f32) {
    if preset == Preset::None {
        return;
    }
    let original: Vec<[f32; 4]> = if strength < 0.999 {
        pixels.data.clone()
    } else {
        Vec::new()
    };
    match preset {
        Preset::None => return,
        Preset::Warm => temperature(pixels, 0.6, 0.1),
        Preset::Cool => temperature(pixels, -0.6, -0.05),
        other => {
            if let Some(lut) = look(other) {
                pixels_map(pixels, |rgb| lut.sample(rgb));
            }
            if other == Preset::Vintage {
                vignette(pixels, 0.8, 1.5);
            }
        }
    }
    if strength < 0.999 {
        let amount = strength.clamp(0.0, 1.0);
        for (pixel, before) in pixels.data.iter_mut().zip(original) {
            for k in 0..4 {
                pixel[k] = before[k] + (pixel[k] - before[k]) * amount;
            }
        }
    }
}

fn pixels_map(pixels: &mut Pixels, f: impl Fn([f32; 3]) -> [f32; 3] + Sync) {
    pixels.map(f);
}

#[cfg(test)]
pub const REFERENCE: &[(Preset, [u8; 3], [u8; 3])] = &[
    (Preset::Mono, [37, 201, 90], [187, 187, 187]),
    (Preset::Mono, [250, 10, 128], [138, 138, 138]),
    (Preset::Mono, [128, 128, 128], [130, 130, 130]),
    (Preset::Mono, [12, 34, 56], [26, 26, 26]),
    (Preset::Mono, [200, 180, 40], [190, 190, 190]),
    (Preset::Noir, [37, 201, 90], [26, 26, 26]),
    (Preset::Noir, [250, 10, 128], [185, 185, 185]),
    (Preset::Noir, [128, 128, 128], [120, 120, 120]),
    (Preset::Noir, [12, 34, 56], [5, 5, 5]),
    (Preset::Noir, [200, 180, 40], [127, 127, 127]),
    (Preset::Chrome, [37, 201, 90], [61, 208, 119]),
    (Preset::Chrome, [250, 10, 128], [255, 21, 153]),
    (Preset::Chrome, [128, 128, 128], [160, 162, 161]),
    (Preset::Chrome, [12, 34, 56], [7, 23, 53]),
    (Preset::Chrome, [200, 180, 40], [218, 207, 0]),
    (Preset::Fade, [37, 201, 90], [165, 197, 154]),
    (Preset::Fade, [250, 10, 128], [223, 20, 87]),
    (Preset::Fade, [128, 128, 128], [139, 139, 139]),
    (Preset::Fade, [12, 34, 56], [12, 27, 33]),
    (Preset::Fade, [200, 180, 40], [211, 178, 119]),
    (Preset::Instant, [37, 201, 90], [174, 199, 157]),
    (Preset::Instant, [250, 10, 128], [218, 119, 159]),
    (Preset::Instant, [128, 128, 128], [190, 165, 160]),
    (Preset::Instant, [12, 34, 56], [43, 37, 94]),
    (Preset::Instant, [200, 180, 40], [222, 199, 147]),
    (Preset::Process, [37, 201, 90], [0, 216, 124]),
    (Preset::Process, [250, 10, 128], [254, 59, 145]),
    (Preset::Process, [128, 128, 128], [86, 149, 143]),
    (Preset::Process, [12, 34, 56], [0, 33, 83]),
    (Preset::Process, [200, 180, 40], [203, 197, 104]),
    (Preset::Tonal, [37, 201, 90], [166, 166, 166]),
    (Preset::Tonal, [250, 10, 128], [121, 121, 121]),
    (Preset::Tonal, [128, 128, 128], [156, 156, 156]),
    (Preset::Tonal, [12, 34, 56], [52, 52, 52]),
    (Preset::Tonal, [200, 180, 40], [191, 191, 191]),
    (Preset::Transfer, [37, 201, 90], [35, 196, 77]),
    (Preset::Transfer, [250, 10, 128], [234, 43, 124]),
    (Preset::Transfer, [128, 128, 128], [165, 154, 126]),
    (Preset::Transfer, [12, 34, 56], [9, 23, 37]),
    (Preset::Transfer, [200, 180, 40], [218, 194, 46]),
    (Preset::Sepia, [37, 201, 90], [162, 156, 94]),
    (Preset::Sepia, [250, 10, 128], [108, 56, 30]),
    (Preset::Sepia, [128, 128, 128], [147, 120, 69]),
    (Preset::Sepia, [12, 34, 56], [45, 26, 9]),
    (Preset::Sepia, [200, 180, 40], [190, 168, 106]),
    (Preset::Vivid, [37, 201, 90], [0, 223, 61]),
    (Preset::Vivid, [250, 10, 128], [255, 0, 150]),
    (Preset::Vivid, [128, 128, 128], [128, 128, 128]),
    (Preset::Vivid, [12, 34, 56], [0, 28, 60]),
    (Preset::Vivid, [200, 180, 40], [216, 186, 0]),
    (Preset::Vintage, [37, 201, 90], [159, 185, 144]),
    (Preset::Vintage, [250, 10, 128], [169, 28, 60]),
    (Preset::Vintage, [128, 128, 128], [145, 131, 120]),
    (Preset::Vintage, [12, 34, 56], [18, 23, 22]),
    (Preset::Vintage, [200, 180, 40], [206, 177, 129]),
];
