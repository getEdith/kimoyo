pub mod audio;
mod hd;
mod idct;
mod vlc;

use anyhow::{Result, bail};
use vlc::{Symbol, TABLE};

pub use hd::Hd;

const WIDTH: usize = 720;
const BLOCK: usize = 80;
const SEQUENCE: usize = 150 * BLOCK;
const AREAS: [(usize, usize); 6] = [(4, 14), (18, 14), (32, 14), (46, 14), (60, 10), (70, 10)];
const SEGMENT_ROWS: [usize; 5] = [2, 6, 8, 0, 4];
const SEGMENT_COLUMNS: [usize; 5] = [2, 1, 3, 0, 4];
const FOUR_ONE_ONE_COLUMNS: [usize; 5] = [0, 4, 9, 13, 18];

const FRAME_SCAN: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

const FIELD_SCAN: [u8; 64] = [
    0, 32, 1, 33, 8, 40, 2, 34, 9, 41, 16, 48, 24, 56, 17, 49, 10, 42, 3, 35, 4, 36, 11, 43, 18,
    50, 25, 57, 26, 58, 19, 51, 12, 44, 5, 37, 6, 38, 13, 45, 20, 52, 27, 59, 28, 60, 21, 53, 14,
    46, 7, 39, 15, 47, 22, 54, 29, 61, 30, 62, 23, 55, 31, 63,
];

const STEPS: [[u8; 4]; 22] = [
    [1, 1, 1, 1],
    [1, 1, 1, 1],
    [1, 1, 1, 1],
    [1, 1, 1, 1],
    [1, 1, 1, 1],
    [1, 1, 1, 1],
    [1, 1, 1, 1],
    [1, 1, 1, 2],
    [1, 1, 2, 2],
    [1, 1, 2, 2],
    [1, 2, 2, 4],
    [1, 2, 2, 4],
    [2, 2, 4, 4],
    [2, 2, 4, 4],
    [2, 4, 4, 8],
    [2, 4, 4, 8],
    [4, 4, 8, 8],
    [4, 4, 8, 8],
    [4, 8, 8, 16],
    [4, 8, 8, 16],
    [8, 8, 16, 16],
    [8, 8, 16, 16],
];

const CLASS_OFFSET: [usize; 4] = [0, 3, 6, 5];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sampling {
    Yuv411,
    Yuv420,
    Yuv422,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    pub width: usize,
    pub height: usize,
    pub sequences: usize,
    pub channels: usize,
    pub sampling: Sampling,
    pub hd: Option<Hd>,
}

impl Format {
    pub fn frame_size(&self) -> usize {
        self.sequences * self.channels * SEQUENCE
    }

    pub fn chroma_width(&self) -> usize {
        match self.sampling {
            Sampling::Yuv411 => self.width / 4,
            Sampling::Yuv420 | Sampling::Yuv422 => self.width / 2,
        }
    }

    pub fn chroma_height(&self) -> usize {
        match self.sampling {
            Sampling::Yuv420 => self.height / 2,
            Sampling::Yuv411 | Sampling::Yuv422 => self.height,
        }
    }

    pub fn fourcc(&self) -> [u8; 4] {
        match (self.hd, self.sequences) {
            (None, _) => *b"dvsd",
            (Some(Hd::Interlaced), 10) => *b"dvh6",
            (Some(Hd::Interlaced), _) => *b"dvh5",
            (Some(Hd::Progressive), 10) => *b"dvhp",
            (Some(Hd::Progressive), _) => *b"dvhq",
        }
    }

    pub fn frame_rate(&self) -> (u32, u32) {
        match (self.hd, self.sequences) {
            (Some(Hd::Progressive), 10) => (60_000, 1001),
            (Some(Hd::Progressive), _) => (50, 1),
            (_, 10) => (30_000, 1001),
            _ => (25, 1),
        }
    }

    pub fn name(&self) -> &'static str {
        if self.hd.is_some() {
            return "DVCPRO HD";
        }
        match (self.sampling, self.sequences) {
            (Sampling::Yuv422, _) => "DVCPRO 50",
            (Sampling::Yuv411, 10) | (Sampling::Yuv420, _) => "DV",
            (Sampling::Yuv411, _) => "DVCPRO",
        }
    }
}

pub struct Plane {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

pub struct Image {
    pub width: usize,
    pub height: usize,
    pub planes: [Plane; 3],
}

fn signal_type(frame: &[u8]) -> Option<u8> {
    (3..6)
        .filter_map(|index| frame.get(index * BLOCK..(index + 1) * BLOCK))
        .flat_map(|block| block[3..78].as_chunks::<5>().0)
        .find(|pack| pack[0] == 0x60)
        .map(|pack| pack[3] & 0x1f)
}

pub fn format(frame: &[u8]) -> Result<Format> {
    if frame.len() < BLOCK || frame[0] >> 5 != 0 {
        bail!("the DV frame does not start with a header block");
    }
    let (sequences, height) = if frame[3] & 0x80 == 0 {
        (10, 480)
    } else {
        (12, 576)
    };
    let channel = sequences * SEQUENCE;
    let second_channel = frame
        .get(channel..channel + 2)
        .is_some_and(|id| id[0] >> 5 == 0 && id[1] & 8 != 0);
    let sampling = match signal_type(frame) {
        Some(4) => Sampling::Yuv422,
        Some(0) | None if second_channel => Sampling::Yuv422,
        Some(0) | None => Sampling::Yuv411,
        Some(kind) => return hd::format(kind, sequences),
    };
    let sampling =
        if sampling == Sampling::Yuv411 && sequences == 12 && frame[4].trailing_zeros() >= 3 {
            Sampling::Yuv420
        } else {
            sampling
        };
    let channels = match sampling {
        Sampling::Yuv411 | Sampling::Yuv420 => 1,
        Sampling::Yuv422 => 2,
    };
    Ok(Format {
        width: WIDTH,
        height,
        sequences,
        channels,
        sampling,
        hd: None,
    })
}

struct Block {
    quantized: [i16; 64],
    position: usize,
    done: bool,
    pending: u32,
    pending_length: u32,
    dc: i16,
    interlaced: bool,
    class: usize,
}

fn peek(data: &[u8], at: usize, end: usize, count: u32) -> u32 {
    let mut value = 0u32;
    let mut taken = 0u32;
    let mut position = at;
    while taken < count && position < end {
        let byte = data[position / 8];
        let offset = (position % 8) as u32;
        let available = (8 - offset).min(count - taken).min((end - position) as u32);
        let bits = (u32::from(byte) >> (8 - offset - available)) & ((1 << available) - 1);
        value = (value << available) | bits;
        taken += available;
        position += available as usize;
    }
    value << (count - taken)
}

impl Block {
    fn new(data: &[u8], start: usize) -> Self {
        let header = peek(data, start * 8, start * 8 + 12, 12);
        let dc = ((header >> 3) as i16) << 7 >> 7;
        Self {
            quantized: [0; 64],
            position: 1,
            done: false,
            pending: 0,
            pending_length: 0,
            dc,
            interlaced: header & 4 != 0,
            class: (header & 3) as usize,
        }
    }

    fn feed(&mut self, data: &[u8], mut at: usize, end: usize) -> usize {
        while !self.done {
            let available = self.pending_length + (end - at) as u32;
            if available == 0 {
                return at;
            }
            let fresh = vlc::PEEK - self.pending_length;
            let window = (self.pending << fresh) | peek(data, at, end, fresh);
            let entry = TABLE[window as usize];
            let length = u32::from(entry.length);
            if entry.symbol == Symbol::Invalid || length > available {
                if available >= vlc::PEEK {
                    self.done = true;
                    return at;
                }
                let rest = (end - at) as u32;
                self.pending = (self.pending << rest) | (peek(data, at, end, rest));
                self.pending_length = available;
                return end;
            }
            at += (length - self.pending_length) as usize;
            self.pending = 0;
            self.pending_length = 0;
            match entry.symbol {
                Symbol::End => self.done = true,
                Symbol::Run { skip, amplitude } => {
                    self.position += usize::from(skip);
                    if amplitude != 0 {
                        if self.position > 63 {
                            self.done = true;
                        } else {
                            self.quantized[self.position] = amplitude;
                            self.position += 1;
                        }
                    } else if self.position > 64 {
                        self.done = true;
                    }
                }
                Symbol::Invalid => {}
            }
        }
        at
    }

    fn coefficients(&self, quantizer: usize) -> [f32; 64] {
        let scan = if self.interlaced {
            &FIELD_SCAN
        } else {
            &FRAME_SCAN
        };
        let row = (15 - quantizer.min(15)) + CLASS_OFFSET[self.class];
        let shift = i32::from(self.class == 3);
        let mut out = [0f32; 64];
        out[0] = idct::unweight(f32::from(self.dc), 0, self.interlaced);
        for (position, value) in self.quantized.iter().enumerate().skip(1) {
            if *value == 0 {
                continue;
            }
            let area = match position {
                1..=5 => 0,
                6..=20 => 1,
                21..=42 => 2,
                _ => 3,
            };
            let step = i32::from(STEPS[row.min(21)][area]);
            let weighted = (i32::from(*value) * step) << shift;
            let index = usize::from(scan[position]);
            out[index] = idct::unweight(weighted as f32, index, self.interlaced).round();
        }
        out
    }
}

struct Range {
    start: usize,
    end: usize,
}

fn feed_ranges(block: &mut Block, data: &[u8], ranges: &mut [Range], cursor: &mut usize) {
    while !block.done && *cursor < ranges.len() {
        let range = &mut ranges[*cursor];
        range.start = block.feed(data, range.start, range.end);
        if range.start >= range.end {
            *cursor += 1;
        }
    }
}

struct Target {
    row: usize,
    column: usize,
    k: usize,
}

fn decode_segment(
    data: &[u8],
    offsets: &[usize; 5],
    layout: &[(usize, usize)],
    areas: &[usize],
) -> Vec<(usize, Vec<(usize, Block)>)> {
    let mut macroblocks: Vec<(usize, Vec<(usize, Block)>)> = offsets
        .iter()
        .map(|offset| {
            let quantizer = usize::from(data[offset + 3] & 15);
            let blocks = areas
                .iter()
                .map(|area| (*area, Block::new(data, offset + layout[*area].0)))
                .collect();
            (quantizer, blocks)
        })
        .collect();
    let mut segment_free: Vec<Range> = Vec::new();
    let mut leftovers: Vec<Vec<Range>> = Vec::with_capacity(5);
    for ((_, blocks), offset) in macroblocks.iter_mut().zip(offsets) {
        let mut free = Vec::new();
        let mut real = blocks.iter_mut().peekable();
        for (area, (start, size)) in layout.iter().enumerate() {
            let begin = (offset + start) * 8;
            let end = begin + size * 8;
            match real.peek_mut() {
                Some((at, block)) if *at == area => {
                    let stop = block.feed(data, begin + 12, end);
                    if block.done {
                        free.push(Range { start: stop, end });
                    }
                    real.next();
                }
                _ => free.push(Range {
                    start: begin + 16,
                    end,
                }),
            }
        }
        let mut cursor = 0;
        for (_, block) in blocks.iter_mut().filter(|(_, block)| !block.done) {
            feed_ranges(block, data, &mut free, &mut cursor);
        }
        leftovers.push(free.into_iter().skip(cursor).collect());
    }
    for free in leftovers {
        segment_free.extend(free.into_iter().filter(|range| range.start < range.end));
    }
    let mut cursor = 0;
    for (_, blocks) in &mut macroblocks {
        for (_, block) in blocks.iter_mut().filter(|(_, block)| !block.done) {
            feed_ranges(block, data, &mut segment_free, &mut cursor);
        }
    }
    macroblocks
}

fn put(plane: &mut Plane, x: usize, y: usize, samples: &[f32; 64]) {
    for row in 0..8 {
        let line = y + row;
        if line >= plane.height {
            break;
        }
        let start = line * plane.width + x;
        for (column, value) in samples[row * 8..row * 8 + 8].iter().enumerate() {
            if x + column < plane.width {
                plane.data[start + column] = idct::sample(*value);
            }
        }
    }
}

fn put_strip(plane: &mut Plane, x: usize, y: usize, samples: &[f32; 64]) {
    for row in 0..16 {
        let line = y + row;
        if line >= plane.height {
            break;
        }
        for column in 0..4 {
            let source = (row % 8) * 8 + column + if row >= 8 { 4 } else { 0 };
            if x + column < plane.width {
                plane.data[line * plane.width + x + column] = idct::sample(samples[source]);
            }
        }
    }
}

fn place(
    planes: &mut [Plane; 3],
    sampling: Sampling,
    target: &Target,
    quantizer: usize,
    blocks: &[(usize, Block)],
) {
    let pixels: Vec<[f32; 64]> = blocks
        .iter()
        .map(|(_, block)| idct::inverse(&block.coefficients(quantizer), block.interlaced))
        .collect();
    match sampling {
        Sampling::Yuv422 => {
            let column = target.k / 3;
            let row = if column.is_multiple_of(2) {
                target.k % 3
            } else {
                2 - target.k % 3
            };
            let x = target.column * 144 + column * 16;
            let y = target.row * 24 + row * 8;
            put(&mut planes[0], x, y, &pixels[0]);
            put(&mut planes[0], x + 8, y, &pixels[1]);
            put(&mut planes[2], x / 2, y, &pixels[2]);
            put(&mut planes[1], x / 2, y, &pixels[3]);
        }
        Sampling::Yuv420 => {
            let column = target.k / 3;
            let row = if column.is_multiple_of(2) {
                target.k % 3
            } else {
                2 - target.k % 3
            };
            let x = (target.column * 9 + column) * 16;
            let y = (target.row * 3 + row) * 16;
            put(&mut planes[0], x, y, &pixels[0]);
            put(&mut planes[0], x + 8, y, &pixels[1]);
            put(&mut planes[0], x, y + 8, &pixels[2]);
            put(&mut planes[0], x + 8, y + 8, &pixels[3]);
            put(&mut planes[2], x / 2, y / 2, &pixels[4]);
            put(&mut planes[1], x / 2, y / 2, &pixels[5]);
        }
        Sampling::Yuv411 if target.column == 4 && target.k >= 24 => {
            let (x, y) = (704, target.row * 48 + (target.k - 24) * 16);
            put(&mut planes[0], x, y, &pixels[0]);
            put(&mut planes[0], x + 8, y, &pixels[1]);
            put(&mut planes[0], x, y + 8, &pixels[2]);
            put(&mut planes[0], x + 8, y + 8, &pixels[3]);
            put_strip(&mut planes[2], x / 4, y, &pixels[4]);
            put_strip(&mut planes[1], x / 4, y, &pixels[5]);
        }
        Sampling::Yuv411 => {
            let (column, row) = if target.column % 2 == 1 && target.k < 3 {
                (0, 3 + target.k)
            } else {
                let k = if target.column % 2 == 1 {
                    target.k - 3
                } else {
                    target.k
                };
                let column = k / 6 + usize::from(target.column % 2 == 1);
                let row = if column % 2 == 1 { 5 - k % 6 } else { k % 6 };
                (column, row)
            };
            let x = (FOUR_ONE_ONE_COLUMNS[target.column] + column) * 32;
            let y = target.row * 48 + row * 8;
            for (index, block) in pixels.iter().take(4).enumerate() {
                put(&mut planes[0], x + index * 8, y, block);
            }
            put(&mut planes[2], x / 4, y, &pixels[4]);
            put(&mut planes[1], x / 4, y, &pixels[5]);
        }
    }
}

pub fn decode(frame: &[u8]) -> Result<Image> {
    let format = format(frame)?;
    if frame.len() < format.frame_size() {
        bail!("the DV frame is truncated");
    }
    if let Some(hd) = format.hd {
        return Ok(hd::decode(frame, &format, hd));
    }
    let height = format.height;
    let (chroma, chroma_height) = (format.chroma_width(), format.chroma_height());
    let plane = |width: usize, height: usize, fill: u8| Plane {
        width,
        height,
        data: vec![fill; width * height],
    };
    let mut planes = [
        plane(WIDTH, height, 16),
        plane(chroma, chroma_height, 128),
        plane(chroma, chroma_height, 128),
    ];
    let scale = match format.sampling {
        Sampling::Yuv411 | Sampling::Yuv420 => 1,
        Sampling::Yuv422 => 2,
    };
    let rows = format.sequences * scale;
    for channel in 0..format.channels {
        for sequence in 0..format.sequences {
            let start = (channel * format.sequences + sequence) * SEQUENCE;
            let base = sequence * scale + channel;
            for k in 0..27 {
                let offsets: [usize; 5] = std::array::from_fn(|t| {
                    let video = 5 * k + t;
                    start + BLOCK * (6 + (video / 15) * 16 + 1 + video % 15)
                });
                if offsets.iter().any(|offset| frame[*offset] >> 5 != 4) {
                    continue;
                }
                let areas: &[usize] = match format.sampling {
                    Sampling::Yuv411 | Sampling::Yuv420 => &[0, 1, 2, 3, 4, 5],
                    Sampling::Yuv422 => &[0, 2, 4, 5],
                };
                let macroblocks = decode_segment(frame, &offsets, &AREAS, areas);
                for (t, (quantizer, blocks)) in macroblocks.iter().enumerate() {
                    let target = Target {
                        row: (base + SEGMENT_ROWS[t] * scale) % rows,
                        column: SEGMENT_COLUMNS[t],
                        k,
                    };
                    place(&mut planes, format.sampling, &target, *quantizer, blocks);
                }
            }
        }
    }
    Ok(Image {
        width: WIDTH,
        height,
        planes,
    })
}
