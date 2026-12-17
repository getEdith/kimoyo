use crate::layout::{self, Field, Run};
use std::f64::consts::PI;

include!("lsp_tables.rs");

pub const FRAME: usize = 160;
const HISTORY: usize = 152;
const MIN_SPACING: f64 = 0.02;
const ERASURE_INDEX: i32 = 44;

#[derive(Clone, Copy, Default, Debug)]
pub struct Knobs {
    pub variant: [u32; 16],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rate {
    Blank,
    Eighth,
    Quarter,
    Half,
    Full,
    Erasure,
}

impl Rate {
    fn payload(self) -> usize {
        match self {
            Rate::Full => 34,
            Rate::Half => 16,
            Rate::Quarter => 7,
            Rate::Eighth => 3,
            Rate::Blank | Rate::Erasure => 0,
        }
    }

    fn bits(self) -> usize {
        match self {
            Rate::Full => 266,
            Rate::Half => 124,
            Rate::Quarter => 54,
            Rate::Eighth => 20,
            Rate::Blank | Rate::Erasure => 0,
        }
    }

    fn from_octet(octet: u8) -> Option<Rate> {
        match octet {
            0 => Some(Rate::Blank),
            1 => Some(Rate::Eighth),
            2 => Some(Rate::Quarter),
            3 => Some(Rate::Half),
            4 => Some(Rate::Full),
            14 => Some(Rate::Erasure),
            _ => None,
        }
    }

    fn layout(self) -> &'static [Run] {
        match self {
            Rate::Full => layout::FULL,
            Rate::Half => layout::HALF,
            Rate::Quarter => layout::QUARTER,
            Rate::Eighth => layout::EIGHTH,
            Rate::Blank | Rate::Erasure => &[],
        }
    }
}

pub fn frame_len(octet: u8) -> Option<usize> {
    Rate::from_octet(octet).map(|rate| rate.payload() + 1)
}

pub fn split(packet: &[u8]) -> (Rate, &[u8]) {
    if let Some(&octet) = packet.first()
        && let Some(rate) = Rate::from_octet(octet)
        && packet.len() > rate.payload()
    {
        return (rate, &packet[1..=rate.payload()]);
    }
    for rate in [Rate::Full, Rate::Half, Rate::Quarter, Rate::Eighth] {
        if packet.len() == rate.payload() {
            return (rate, packet);
        }
    }
    (Rate::Erasure, &[])
}

#[derive(Default, Clone, Debug)]
struct Codes {
    lspv: [u16; 5],
    plag: [u16; 4],
    pfrac: [u16; 4],
    pgain: [u16; 4],
    cbindex: [u16; 16],
    cbgain: [u16; 16],
    cbsign: [u16; 16],
    lsp: [u16; 10],
    cbseed: u16,
    reserved: u16,
}

impl Codes {
    fn slot(&mut self, field: Field, index: usize) -> &mut u16 {
        match field {
            Field::Lspv => &mut self.lspv[index],
            Field::Plag => &mut self.plag[index],
            Field::Pfrac => &mut self.pfrac[index],
            Field::Pgain => &mut self.pgain[index],
            Field::Cbindex => &mut self.cbindex[index],
            Field::Cbgain => &mut self.cbgain[index],
            Field::Cbsign => &mut self.cbsign[index],
            Field::Lsp => &mut self.lsp[index],
            Field::Cbseed => &mut self.cbseed,
            Field::Reserved => &mut self.reserved,
        }
    }

    fn unpack(runs: &[Run], payload: &[u8]) -> Codes {
        let mut codes = Codes::default();
        let mut position = 0usize;
        for &(field, index, high, low) in runs {
            for bit in (low..=high).rev() {
                let value = (payload[position / 8] >> (7 - position % 8)) & 1;
                *codes.slot(field, usize::from(index)) |= u16::from(value) << bit;
                position += 1;
            }
        }
        codes
    }
}

fn spec_bit(payload: &[u8], total: usize, bit: usize) -> u16 {
    let position = total - 1 - bit;
    u16::from((payload[position / 8] >> (7 - position % 8)) & 1)
}

const GAIN_TABLE: [f64; 61] = [
    1.000, 1.125, 1.250, 1.375, 1.625, 1.750, 2.000, 2.250, 2.500, 2.875, 3.125, 3.500, 4.000,
    4.500, 5.000, 5.625, 6.250, 7.125, 8.000, 8.875, 10.000, 11.250, 12.625, 14.125, 15.875,
    17.750, 20.000, 22.375, 25.125, 28.125, 31.625, 35.500, 39.750, 44.625, 50.125, 56.250,
    63.125, 70.750, 79.375, 89.125, 100.000, 112.250, 125.875, 141.250, 158.500, 177.875,
    199.500, 223.875, 251.250, 281.875, 316.250, 354.875, 398.125, 446.625, 501.125, 562.375,
    631.000, 708.000, 794.375, 891.250, 1000.000,
];

const HALF_CODEBOOK: [f64; 128] = [
    0.0, -2.0, 0.0, -1.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.5,
    -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 2.5, 0.0, 0.0, 0.0, 0.0,
    0.0, 0.0, 2.0, 0.0, 0.0, 1.5, 1.0, 0.0, 1.5, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
    0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.5, 0.0, 0.0, -1.5, 1.5, 0.0, 0.0, -1.0, 0.0, 1.5, 0.0, 0.0,
    0.0, 0.0, 0.0, 0.0, 0.0, -2.5, 0.0, 0.0, 0.0, 0.0, 1.5, 0.0, 0.0, 0.0, 1.5, 0.0, 0.0, 0.0,
    0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.5, 3.0, -1.5, -2.0,
    0.0, -1.5, -1.5, 1.5, -1.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
    0.0,
];

const FULL_CODEBOOK: [f64; 128] = [
    0.10, -0.65, -0.59, 0.12, 1.10, 0.34, -1.34, 1.57, 1.04, -0.84, -0.34, -1.15, 0.23, -1.01,
    0.03, 0.45, -1.01, -0.16, -0.59, 0.28, -0.45, 1.34, -0.67, 0.22, 0.61, -0.29, 2.26, -0.26,
    -0.55, -1.79, 1.57, -0.51, -2.20, -0.93, -0.37, 0.60, 1.18, 0.74, -0.48, -0.95, -1.81, 1.11,
    0.36, -0.52, -2.15, 0.78, -1.12, 0.39, -0.17, -0.47, -2.23, 0.19, 0.12, -0.98, -1.42, 1.30,
    0.54, -1.27, 0.21, -0.12, 0.39, -0.48, 0.12, 1.28, 0.06, -1.67, 0.82, -1.02, -0.79, 0.55,
    -0.44, 0.48, -0.20, -0.53, 0.08, -0.61, 0.11, -0.70, -1.57, -1.68, 0.20, -0.56, -0.74, 0.78,
    0.33, -0.63, -1.73, -0.02, -0.75, -0.53, -1.46, 0.77, 0.66, -0.29, 0.09, -0.75, 0.65, 1.19,
    -0.43, 0.76, 2.33, 0.98, 1.25, -1.56, -0.27, 0.78, -0.09, 1.70, 1.76, 1.43, -1.48, -0.07,
    0.27, -1.36, 0.05, 0.27, 0.18, 1.39, 2.04, 0.07, -1.84, -1.97, 0.52, -0.03, 0.78, -1.89,
    0.08, -0.65,
];

const NOISE_FILTER: [f64; 21] = [
    -1.344519e-1, 1.735384e-2, -6.905826e-2, 2.434368e-2, -8.210701e-2, 3.041388e-2,
    -9.251384e-2, 3.501983e-2, -9.918777e-2, 3.749518e-2, 8.985137e-1, 3.749518e-2,
    -9.918777e-2, 3.501983e-2, -9.251384e-2, 3.041388e-2, -8.210701e-2, 2.434368e-2,
    -6.905826e-2, 1.735384e-2, -1.344519e-1,
];

fn bias(index: usize) -> f64 {
    (index + 1) as f64 / 11.0
}

fn hammsinc(x: f64) -> f64 {
    (PI * x).sin() / (PI * x) * (0.5 + 0.46 * (PI * x / 4.0).cos())
}

fn lpc_from_lsp(lsp: &[f64; 10]) -> [f64; 10] {
    let mut p = [0f64; 12];
    let mut q = [0f64; 12];
    p[0] = 1.0;
    p[1] = 1.0;
    q[0] = 1.0;
    q[1] = -1.0;
    let mut order = 1;
    for pair in 0..5 {
        let cp = -2.0 * (PI * lsp[2 * pair]).cos();
        let cq = -2.0 * (PI * lsp[2 * pair + 1]).cos();
        order += 2;
        for k in (0..=order).rev() {
            let p1 = if k >= 1 { p[k - 1] } else { 0.0 };
            let p2 = if k >= 2 { p[k - 2] } else { 0.0 };
            p[k] += cp * p1 + p2;
            let q1 = if k >= 1 { q[k - 1] } else { 0.0 };
            let q2 = if k >= 2 { q[k - 2] } else { 0.0 };
            q[k] += cq * q1 + q2;
        }
    }
    std::array::from_fn(|i| -(p[i + 1] + q[i + 1]) / 2.0)
}

fn expand(lpc: [f64; 10], factor: f64) -> [f64; 10] {
    let mut out = lpc;
    let mut power = factor;
    for value in &mut out {
        *value *= power;
        power *= factor;
    }
    out
}

fn table_gain(db: i32) -> f64 {
    GAIN_TABLE[db.clamp(0, 60) as usize]
}

pub struct Decoder {
    pub knobs: Knobs,
    smoothed_lsp: [f64; 10],
    predictor: [f64; 10],
    eighths: u32,
    erasures: u32,
    last_rate: Rate,
    pitch: Vec<f64>,
    prefilter: Vec<f64>,
    formant: [f64; 10],
    post_fir: [f64; 10],
    post_iir: [f64; 10],
    tilt: f64,
    post_gain: f64,
    history_db: [i32; 2],
    base_db: i32,
    last_gain: f64,
    noise: [f64; 20],
    last_lag: f64,
    last_pitch_gain: f64,
}

struct Gains {
    linear: Vec<f64>,
}

impl Decoder {
    pub fn new(knobs: Knobs) -> Self {
        Self {
            knobs,
            smoothed_lsp: std::array::from_fn(bias),
            predictor: [0.0; 10],
            eighths: 0,
            erasures: 0,
            last_rate: Rate::Blank,
            pitch: vec![0.0; HISTORY + FRAME],
            prefilter: vec![0.0; HISTORY + FRAME],
            formant: [0.0; 10],
            post_fir: [0.0; 10],
            post_iir: [0.0; 10],
            tilt: 0.0,
            post_gain: 0.0,
            history_db: [0; 2],
            base_db: 0,
            last_gain: 0.0,
            noise: [0.0; 20],
            last_lag: 0.0,
            last_pitch_gain: 0.0,
        }
    }

    fn vq_lsp(codes: &Codes) -> [f64; 10] {
        let books: [&[[f64; 2]]; 5] = [&LSPVQ1, &LSPVQ2, &LSPVQ3, &LSPVQ4, &LSPVQ5];
        let mut lsp = [0f64; 10];
        let mut last = 0.0;
        for (book, (&code, chunk)) in books.iter().zip(codes.lspv.iter().zip(lsp.chunks_mut(2))) {
            let entry = book[usize::from(code)];
            chunk[0] = last + entry[0];
            chunk[1] = chunk[0] + entry[1];
            last = chunk[1];
        }
        lsp
    }

    fn plausible(rate: Rate, lsp: &[f64; 10], codes: &Codes) -> bool {
        match rate {
            Rate::Full | Rate::Half => {
                if lsp[9] <= 0.66 || lsp[9] >= 0.985 {
                    return false;
                }
                (4..10).all(|n| (lsp[n] - lsp[n - 4]).abs() >= 0.0931)
            }
            Rate::Quarter => {
                if lsp[9] <= 0.70 || lsp[9] >= 0.97 {
                    return false;
                }
                if !(3..10).all(|n| (lsp[n] - lsp[n - 3]).abs() >= 0.08) {
                    return false;
                }
                let g: [i32; 5] = std::array::from_fn(|i| i32::from(codes.cbgain[i]) * 4);
                (0..4).all(|i| (g[i + 1] - g[i]).abs() <= 40)
                    && (0..3).all(|i| (g[i + 2] - 2 * g[i + 1] + g[i]).abs() <= 48)
            }
            _ => true,
        }
    }

    fn decode_gains(&mut self, rate: Rate, codes: &Codes) -> Gains {
        let mut db: Vec<i32> = Vec::new();
        match rate {
            Rate::Full => {
                for sub in 0..16 {
                    let code = i32::from(codes.cbgain[sub]);
                    let value = if sub % 4 == 3 {
                        let sum: i32 = db[sub - 3..sub].iter().sum();
                        code * 4 - 6 + sum.div_euclid(3).clamp(6, 38)
                    } else {
                        code * 4
                    };
                    db.push(value);
                }
            }
            Rate::Half => db.extend((0..4).map(|sub| i32::from(codes.cbgain[sub]) * 4)),
            Rate::Quarter => db.extend((0..5).map(|sub| i32::from(codes.cbgain[sub]) * 4)),
            Rate::Eighth => {
                let average = (f64::from(self.history_db[0] + self.history_db[1]) / 2.0).round() as i32;
                let predicted = if average <= 4 {
                    4
                } else if average >= 59 {
                    58
                } else {
                    average - 1
                };
                db.push((i32::from(codes.cbgain[0]) * 2 - 4 + predicted).clamp(0, 60));
            }
            _ => {}
        }
        for &value in &db {
            self.history_db = [value, self.history_db[0]];
        }
        if let Some(&last) = db.last() {
            self.base_db = last;
        }
        Gains { linear: db.iter().map(|&d| table_gain(d)).collect() }
    }

    pub fn decode(&mut self, packet: &[u8], out: &mut [f64; FRAME]) -> Rate {
        let (mut rate, payload) = split(packet);
        let mut codes = Codes::default();
        if rate.bits() > 0 {
            codes = Codes::unpack(rate.layout(), payload);
            if codes.reserved != 0 {
                rate = Rate::Erasure;
            }
        }
        if rate == Rate::Eighth && u16::from_be_bytes([payload[0], payload[1]]) == 0xFFFF {
            rate = Rate::Erasure;
        }
        if matches!(rate, Rate::Full | Rate::Half | Rate::Quarter) && payload.iter().all(|&b| b == 0) {
            rate = Rate::Erasure;
        }
        let mut gains = Gains { linear: Vec::new() };
        if rate != Rate::Erasure && rate != Rate::Blank {
            gains = self.decode_gains(rate, &codes);
        }
        let mut lsp = [0f64; 10];
        if matches!(rate, Rate::Full | Rate::Half | Rate::Quarter) {
            lsp = Self::vq_lsp(&codes);
            if !Self::plausible(rate, &lsp, &codes) {
                if let Some(&last) = gains.linear.last() {
                    self.last_gain = last;
                }
                rate = Rate::Erasure;
            }
        }
        if matches!(rate, Rate::Full | Rate::Half)
            && (0..4).any(|i| codes.pfrac[i] == 1 && codes.plag[i] >= 124)
        {
            rate = Rate::Erasure;
        }
        if std::env::var_os("QDEBUG").is_some() {
            eprintln!("{rate:?} {codes:?} lsp {lsp:?}");
        }
        self.synthesize(rate, &codes, &gains, payload, lsp, out);
        rate
    }

    fn synthesize(&mut self, rate: Rate, codes: &Codes, gains: &Gains, payload: &[u8], vq: [f64; 10], out: &mut [f64; FRAME]) {
        let mut excitation = [0f64; FRAME];
        let mut lags = [0f64; 4];
        let mut pitch_gains = [0f64; 4];
        let previous = self.smoothed_lsp;
        let subframe_lsp: [[f64; 10]; 4];

        if rate == Rate::Erasure {
            self.erasures += 1;
        }

        match rate {
            Rate::Full | Rate::Half | Rate::Quarter => {
                self.eighths = 0;
                for i in 0..10 {
                    self.predictor[i] = vq[i] - bias(i);
                }
                self.smoothed_lsp = vq;
            }
            Rate::Eighth => {
                self.eighths += 1;
                let mut wq = [0f64; 10];
                for i in 0..10 {
                    let step = if codes.lsp[i] == 1 { MIN_SPACING } else { -MIN_SPACING };
                    let value = step + 0.90625 * self.predictor[i];
                    self.predictor[i] = value;
                    wq[i] = value + bias(i);
                }
                stabilize(&mut wq);
                let sm = if self.eighths < 10 { 0.125 } else { 0.9 };
                for i in 0..10 {
                    self.smoothed_lsp[i] = sm * previous[i] + (1.0 - sm) * wq[i];
                }
            }
            Rate::Erasure => {
                let decay = match self.erasures {
                    1 => 1.0,
                    2 | 3 => 0.9,
                    _ => 0.7,
                };
                let mut wq = [0f64; 10];
                for i in 0..10 {
                    let value = decay * 0.90625 * self.predictor[i];
                    self.predictor[i] = value;
                    wq[i] = value + bias(i);
                }
                stabilize(&mut wq);
                for i in 0..10 {
                    self.smoothed_lsp[i] = 0.875 * previous[i] + 0.125 * wq[i];
                }
            }
            Rate::Blank => {}
        }

        match rate {
            Rate::Full | Rate::Half | Rate::Quarter => {
                let weights = [0.25f64, 0.5, 0.75, 1.0];
                subframe_lsp = std::array::from_fn(|s| {
                    std::array::from_fn(|i| (1.0 - weights[s]) * previous[i] + weights[s] * self.smoothed_lsp[i])
                });
            }
            Rate::Eighth => {
                let lsp: [f64; 10] = std::array::from_fn(|i| 0.375 * previous[i] + 0.625 * self.smoothed_lsp[i]);
                subframe_lsp = [lsp; 4];
            }
            Rate::Erasure | Rate::Blank => subframe_lsp = [previous; 4],
        }

        match rate {
            Rate::Full | Rate::Half => {
                let (count, length, book): (usize, usize, &[f64; 128]) = if rate == Rate::Full {
                    (16, 10, &FULL_CODEBOOK)
                } else {
                    (4, 40, &HALF_CODEBOOK)
                };
                for sub in 0..count {
                    let (sign, index) = if codes.cbsign[sub] == 1 {
                        (-1.0, (i32::from(codes.cbindex[sub]) - 89).rem_euclid(128))
                    } else {
                        (1.0, i32::from(codes.cbindex[sub]))
                    };
                    for n in 0..length {
                        let entry = book[(n as i32 - index).rem_euclid(128) as usize];
                        excitation[sub * length + n] = sign * gains.linear[sub] * entry;
                    }
                }
                self.last_gain = gains.linear[count - 1];
            }
            Rate::Quarter => {
                let g = &gains.linear;
                let seed = (24..=33).rev().chain((41..=46).rev()).fold(0u16, |acc, bit| {
                    (acc << 1) | spec_bit(payload, 54, bit)
                });
                let noise = random(seed);
                let mut filtered = [0f64; FRAME];
                for n in 0..FRAME {
                    let mut acc = NOISE_FILTER[0] * noise[n];
                    for t in 1..21 {
                        let sample = if n >= t { noise[n - t] } else { self.noise[20 + n - t] };
                        acc += NOISE_FILTER[t] * sample;
                    }
                    filtered[n] = acc;
                }
                self.noise.copy_from_slice(&noise[FRAME - 20..]);
                for n in 0..FRAME {
                    let value = match n / 20 {
                        0 => g[0],
                        1 => 0.6 * g[0] + 0.4 * g[1],
                        2 => g[1],
                        3 => 0.2 * g[1] + 0.8 * g[2],
                        4 => 0.8 * g[2] + 0.2 * g[3],
                        5 => g[3],
                        6 => 0.4 * g[3] + 0.6 * g[4],
                        _ => g[4],
                    };
                    excitation[n] = value * filtered[n];
                }
                self.last_gain = g[4];
            }
            Rate::Eighth => {
                let before = self.last_gain;
                let current = 0.5 * before + 0.5 * gains.linear[0];
                let noise = random(u16::from_be_bytes([payload[0], payload[1]]));
                for n in 0..FRAME {
                    let w = ((n / 20) + 1) as f64 / 8.0;
                    excitation[n] = ((1.0 - w) * before + w * current) * noise[n];
                }
                self.last_gain = current;
            }
            Rate::Erasure => {
                let drop = match self.erasures {
                    1 => 0,
                    2 => 1,
                    3 => 2,
                    _ => 6,
                };
                let before = self.last_gain;
                let current = 0.5 * before + 0.5 * table_gain((self.base_db - drop).max(0));
                for n in 0..FRAME {
                    let w = ((n / 40) + 1) as f64 / 4.0;
                    let entry = FULL_CODEBOOK[(n as i32 - ERASURE_INDEX).rem_euclid(128) as usize];
                    excitation[n] = ((1.0 - w) * before + w * current) * entry;
                }
            }
            Rate::Blank => {}
        }

        match rate {
            Rate::Full | Rate::Half => {
                for sub in 0..4 {
                    if codes.plag[sub] != 0 {
                        lags[sub] = f64::from(codes.plag[sub]) + 16.0 + 0.5 * f64::from(codes.pfrac[sub]);
                        pitch_gains[sub] = (f64::from(codes.pgain[sub]) + 1.0) / 4.0;
                    }
                }
                self.last_lag = lags[3];
                self.last_pitch_gain = pitch_gains[3];
            }
            Rate::Erasure => {
                if matches!(self.last_rate, Rate::Full | Rate::Half) {
                    let cap = match self.erasures {
                        1 => 0.9,
                        2 => 0.6,
                        3 => 0.3,
                        _ => 0.0,
                    };
                    let gain = self.last_pitch_gain.min(cap);
                    self.last_pitch_gain = gain;
                    lags = [self.last_lag; 4];
                    pitch_gains = [gain; 4];
                }
            }
            Rate::Blank => {
                lags = [self.last_lag; 4];
                pitch_gains = [self.last_pitch_gain.min(1.0); 4];
            }
            _ => {}
        }

        let mut pitch_out = [0f64; FRAME];
        for n in 0..FRAME {
            let sub = n / 40;
            let at = HISTORY + n;
            let mut value = excitation[n];
            if pitch_gains[sub] != 0.0 && lags[sub] != 0.0 {
                value += pitch_gains[sub] * delayed(&self.pitch, at, lags[sub]);
            }
            self.pitch[at] = value;
            pitch_out[n] = value;
        }
        let mut pre = [0f64; FRAME];
        for n in 0..FRAME {
            let sub = n / 40;
            let at = HISTORY + n;
            let gain = 0.5 * pitch_gains[sub].min(1.0);
            let mut value = pitch_out[n];
            if gain != 0.0 && lags[sub] != 0.0 {
                value += gain * delayed(&self.prefilter, at, lags[sub]);
            }
            self.prefilter[at] = value;
            pre[n] = value;
        }
        self.pitch.copy_within(FRAME.., 0);
        self.prefilter.copy_within(FRAME.., 0);
        if matches!(rate, Rate::Full | Rate::Half) || (self.knobs.variant[3] == 1 && rate == Rate::Erasure) {
            for sub in 0..4 {
                let range = sub * 40..sub * 40 + 40;
                let ein: f64 = pitch_out[range.clone()].iter().map(|v| v * v).sum();
                let eout: f64 = pre[range.clone()].iter().map(|v| v * v).sum();
                let g = if eout > 0.0 { (ein / eout).sqrt() } else { 1.0 };
                for v in &mut pre[range] {
                    *v *= g;
                }
            }
        }

        if let Some(path) = std::env::var_os("QDUMP") {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
            let lsps: Vec<Vec<f64>> = subframe_lsp.iter().map(|l| l.to_vec()).collect();
            let lpcs: Vec<Vec<f64>> = subframe_lsp.iter().map(|l| lpc_from_lsp(l).to_vec()).collect();
            writeln!(f, "{{\"rate\":\"{rate:?}\",\"cd\":{:?},\"pitch\":{:?},\"pre\":{:?},\"lags\":{:?},\"gains\":{:?},\"lsp\":{:?},\"lpc\":{:?},\"smoothed\":{:?}}}", excitation.to_vec(), pitch_out.to_vec(), pre.to_vec(), lags, pitch_gains, lsps, lpcs, self.smoothed_lsp.to_vec()).unwrap();
        }

        let mut speech = [0f64; FRAME];
        for sub in 0..4 {
            let lpc = expand(lpc_from_lsp(&subframe_lsp[sub]), 0.9883);
            for n in sub * 40..sub * 40 + 40 {
                let mut value = pre[n];
                for i in 0..10 {
                    value += lpc[i] * self.formant[i];
                }
                self.formant.copy_within(0..9, 1);
                self.formant[0] = value;
                speech[n] = value;
            }
        }

        let post_source = match rate {
            Rate::Erasure | Rate::Blank if self.knobs.variant[6] == 0 => previous,
            _ => self.smoothed_lsp,
        };
        let post_lpc = expand(lpc_from_lsp(&post_source), 0.9883);
        let zeros = expand(post_lpc, 0.625);
        let poles = expand(post_lpc, 0.775);
        let mut filtered = [0f64; FRAME];
        for n in 0..FRAME {
            let input = speech[n];
            let mut value = input;
            for i in 0..10 {
                value -= zeros[i] * self.post_fir[i];
            }
            self.post_fir.copy_within(0..9, 1);
            self.post_fir[0] = input;
            for i in 0..10 {
                value += poles[i] * self.post_iir[i];
            }
            self.post_iir.copy_within(0..9, 1);
            self.post_iir[0] = value;
            filtered[n] = value - 0.3 * self.tilt;
            self.tilt = value;
        }
        let ein: f64 = speech.iter().map(|v| v * v).sum();
        let eout: f64 = filtered.iter().map(|v| v * v).sum();
        let target = if eout > 0.0 { (ein / eout).sqrt() } else { 1.0 };
        for n in 0..FRAME {
            self.post_gain = 0.9375 * self.post_gain + 0.0625 * target;
            out[n] = self.post_gain * filtered[n] / 8192.0;
        }

        if rate != Rate::Erasure {
            self.erasures = 0;
            self.last_rate = rate;
        }
    }
}

fn delayed(memory: &[f64], at: usize, lag: f64) -> f64 {
    let whole = lag.floor() as usize;
    if lag == lag.floor() {
        return memory[at - whole];
    }
    let mut acc = 0.0;
    for i in -4i32..=3 {
        let index = (at as i32 + i - whole as i32) as usize;
        acc += hammsinc(f64::from(i) + 0.5) * memory[index];
    }
    acc
}

fn random(seed: u16) -> [f64; FRAME] {
    let mut state = u32::from(seed);
    std::array::from_fn(|_| {
        state = (521 * state + 259) & 0xFFFF;
        1.887 * f64::from(state as u16 as i16) / 32768.0
    })
}

fn stabilize(wq: &mut [f64; 10]) {
    let mut w = [0f64; 12];
    w[1..11].copy_from_slice(wq);
    for i in 0..10 {
        if w[i + 1] - w[i] < MIN_SPACING {
            w[i + 1] = w[i] + MIN_SPACING;
        }
    }
    w[11] = 1.0;
    for i in (1..=10).rev() {
        if w[i + 1] - w[i] < MIN_SPACING {
            w[i] = w[i + 1] - MIN_SPACING;
        }
    }
    wq.copy_from_slice(&w[1..11]);
}
