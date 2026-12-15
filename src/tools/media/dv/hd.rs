use anyhow::{Result, bail};

use super::{
    BLOCK, Block, FRAME_SCAN, Format, Image, Plane, SEGMENT_COLUMNS, SEGMENT_ROWS, SEQUENCE,
    Sampling, decode_segment, idct, put,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hd {
    Interlaced,
    Progressive,
}

const AREAS: [(usize, usize); 8] = [
    (4, 10),
    (14, 10),
    (24, 10),
    (34, 10),
    (44, 10),
    (54, 10),
    (64, 8),
    (72, 8),
];
const ALL_AREAS: [usize; 8] = [0, 1, 2, 3, 4, 5, 6, 7];
const STEPS: [i32; 16] = [1, 1, 2, 3, 4, 5, 6, 7, 8, 16, 18, 20, 22, 24, 28, 52];
const BOTTOM_LINE: usize = 1072;

const LUMA_1080: [u16; 64] = [
    128, 16, 17, 18, 18, 19, 42, 44, 16, 17, 18, 18, 19, 38, 43, 45, 17, 18, 19, 19, 40, 41, 45,
    48, 18, 18, 19, 40, 41, 42, 46, 49, 18, 19, 40, 41, 42, 43, 48, 101, 19, 38, 41, 42, 43, 44,
    98, 104, 42, 43, 45, 46, 48, 98, 109, 116, 44, 45, 48, 49, 101, 104, 116, 123,
];
const CHROMA_1080: [u16; 64] = [
    128, 16, 17, 25, 26, 26, 42, 44, 16, 17, 25, 25, 26, 38, 43, 91, 17, 25, 26, 27, 40, 41, 91,
    96, 25, 25, 27, 40, 41, 84, 93, 197, 26, 26, 40, 41, 84, 86, 191, 203, 26, 38, 41, 84, 86, 177,
    197, 209, 42, 43, 91, 93, 191, 197, 219, 232, 44, 91, 96, 197, 203, 209, 232, 246,
];
const LUMA_720: [u16; 64] = [
    128, 16, 17, 18, 18, 19, 42, 44, 16, 17, 18, 18, 19, 38, 43, 68, 17, 18, 19, 19, 40, 41, 68,
    96, 18, 18, 19, 40, 41, 63, 92, 98, 18, 19, 40, 41, 63, 86, 96, 202, 19, 38, 41, 63, 86, 88,
    196, 208, 42, 43, 68, 92, 96, 196, 218, 232, 44, 68, 96, 98, 202, 208, 232, 246,
];
const CHROMA_720: [u16; 64] = [
    128, 24, 26, 36, 36, 38, 84, 88, 24, 26, 36, 36, 38, 76, 86, 182, 26, 36, 38, 38, 80, 82, 182,
    192, 36, 36, 38, 80, 82, 168, 186, 394, 36, 38, 80, 82, 168, 192, 382, 406, 38, 76, 82, 168,
    172, 354, 394, 418, 84, 86, 182, 186, 382, 394, 438, 464, 88, 182, 192, 394, 406, 418, 464,
    492,
];

pub fn format(kind: u8, sequences: usize) -> Result<Format> {
    let fifty = sequences == 12;
    let (hd, width, height, channels) = match kind {
        0x14 | 0x15 => (Hd::Interlaced, if fifty { 1440 } else { 1280 }, 1080, 4),
        0x18 => (Hd::Progressive, 960, 720, 2),
        _ => bail!("the DV video uses signal type {kind:#04x}, which Kimoyo does not decode"),
    };
    Ok(Format {
        width,
        height,
        sequences,
        channels,
        sampling: Sampling::Yuv422,
        hd: Some(hd),
    })
}

#[derive(Clone, Copy)]
struct Macroblock {
    h: usize,
    i: usize,
    j: usize,
    k: usize,
}

enum Spot {
    Square { x: usize, y: usize },
    Strip { x: usize, y: usize },
}

fn channel(id: u8) -> usize {
    usize::from(id >> 3 & 1) + 2 * usize::from(id >> 2 & 1 == 0)
}

fn edge_unit(format: &Format, hd: Hd) -> bool {
    hd == Hd::Interlaced && format.sequences == 12
}

fn segment(
    format: &Format,
    hd: Hd,
    h: usize,
    sequence: usize,
    first: usize,
) -> Option<[Macroblock; 5]> {
    if edge_unit(format, hd) {
        if sequence == 11 {
            return (h == 0).then(|| {
                std::array::from_fn(|t| Macroblock {
                    h: 0,
                    i: 11,
                    j: t,
                    k: first / 5,
                })
            });
        }
        let linear = sequence * 135 + first;
        let (k, i) = (linear / 55, linear % 55 / 5);
        return Some(std::array::from_fn(|t| Macroblock {
            h,
            i: (4 * h + i + SEGMENT_ROWS[t]) % 11,
            j: SEGMENT_COLUMNS[t],
            k,
        }));
    }
    if sequence >= 10 {
        return None;
    }
    let linear = sequence * 135 + first;
    let (s, k, t) = (linear / 675, linear % 675 / 25, linear % 25 / 5);
    Some(std::array::from_fn(|index| Macroblock {
        h,
        i: (4 * h + s + 2 * t + SEGMENT_ROWS[index]) % 10,
        j: SEGMENT_COLUMNS[index],
        k,
    }))
}

fn spot(format: &Format, hd: Hd, block: Macroblock) -> Spot {
    let Macroblock { h, i, j, k } = block;
    if hd == Hd::Progressive {
        let order = 27 * (i % 2) + k;
        let row = 9 * (i / 2) + order / 6;
        let column = 6 * (2 * j + (h & 1)) + order % 6;
        return Spot::Square {
            x: 16 * column,
            y: 16 * row,
        };
    }
    if i == 11 {
        let order = 27 * j + k;
        return if order < 90 {
            Spot::Square {
                x: 16 * order,
                y: 0,
            }
        } else {
            Spot::Strip {
                x: 32 * (order - 90),
                y: BOTTOM_LINE,
            }
        };
    }
    let row = 2 * (3 * i + k / 9) + (h >> 1);
    let column = 9 * (2 * j + (h & 1)) + k % 9;
    if edge_unit(format, hd) {
        return Spot::Square {
            x: 16 * column,
            y: 16 * (row + 1),
        };
    }
    if column < 80 {
        return Spot::Square {
            x: 16 * column,
            y: 16 * (row + 4),
        };
    }
    let column = column - 80;
    match row {
        0..32 => Spot::Square {
            x: 16 * (10 * (row / 4) + column),
            y: 16 * (row % 4),
        },
        32..56 => Spot::Square {
            x: 16 * (10 * ((row - 32) / 3) + column),
            y: 16 * (64 + (row - 32) % 3),
        },
        _ => Spot::Strip {
            x: 32 * (10 * (row - 56) + column),
            y: BOTTOM_LINE,
        },
    }
}

fn coefficients(block: &Block, quantizer: usize, matrix: &[u16; 64]) -> [f32; 64] {
    let step = STEPS[quantizer] << block.class;
    let mut out = [0f32; 64];
    out[0] = f32::from(block.dc) * f32::from(matrix[0]) / 32.0;
    for (position, value) in block.quantized.iter().enumerate().skip(1) {
        if *value == 0 {
            continue;
        }
        let index = usize::from(FRAME_SCAN[position]);
        out[index] = ((i32::from(*value) * step * i32::from(matrix[index])) as f32 / 32.0).round();
    }
    out
}

fn put_fields(plane: &mut Plane, x: usize, y: usize, top: &[f32; 64], bottom: &[f32; 64]) {
    for row in 0..16 {
        let line = y + row;
        if line >= plane.height {
            break;
        }
        let source = if row % 2 == 0 { top } else { bottom };
        let start = line * plane.width + x;
        for (column, value) in source[(row / 2) * 8..(row / 2) * 8 + 8].iter().enumerate() {
            if x + column < plane.width {
                plane.data[start + column] = idct::sample(*value);
            }
        }
    }
}

fn put_pair(
    plane: &mut Plane,
    x: usize,
    y: usize,
    top: &[f32; 64],
    bottom: &[f32; 64],
    fields: bool,
) {
    if fields {
        put_fields(plane, x, y, top, bottom);
    } else {
        put(plane, x, y, top);
        put(plane, x, y + 8, bottom);
    }
}

fn place(
    planes: &mut [Plane; 3],
    hd: Hd,
    spot: &Spot,
    quantizer: usize,
    blocks: &[(usize, Block)],
) {
    let (luma, chroma) = match hd {
        Hd::Interlaced => (&LUMA_1080, &CHROMA_1080),
        Hd::Progressive => (&LUMA_720, &CHROMA_720),
    };
    let fields = blocks[0].1.interlaced;
    let pixels: Vec<[f32; 64]> = blocks
        .iter()
        .map(|(area, block)| {
            let matrix = if *area < 4 { luma } else { chroma };
            idct::inverse(&coefficients(block, quantizer, matrix), false)
        })
        .collect();
    match *spot {
        Spot::Square { x, y } => {
            put_pair(&mut planes[0], x, y, &pixels[0], &pixels[2], fields);
            put_pair(&mut planes[0], x + 8, y, &pixels[1], &pixels[3], fields);
            put_pair(&mut planes[2], x / 2, y, &pixels[4], &pixels[5], fields);
            put_pair(&mut planes[1], x / 2, y, &pixels[6], &pixels[7], fields);
        }
        Spot::Strip { x, y } => {
            for (index, block) in pixels.iter().take(4).enumerate() {
                put(&mut planes[0], x + 8 * index, y, block);
            }
            put(&mut planes[2], x / 2, y, &pixels[4]);
            put(&mut planes[2], x / 2 + 8, y, &pixels[5]);
            put(&mut planes[1], x / 2, y, &pixels[6]);
            put(&mut planes[1], x / 2 + 8, y, &pixels[7]);
        }
    }
}

pub fn decode(frame: &[u8], format: &Format, hd: Hd) -> Image {
    let plane = |width: usize, height: usize, fill: u8| Plane {
        width,
        height,
        data: vec![fill; width * height],
    };
    let chroma = format.chroma_width();
    let mut planes = [
        plane(format.width, format.height, 16),
        plane(chroma, format.height, 128),
        plane(chroma, format.height, 128),
    ];
    for index in 0..format.channels * format.sequences {
        let start = index * SEQUENCE;
        let h = channel(frame[start + 1]);
        let sequence = usize::from(frame[start + 1] >> 4);
        for first in (0..135).step_by(5) {
            let Some(targets) = segment(format, hd, h, sequence, first) else {
                continue;
            };
            let offsets: [usize; 5] = std::array::from_fn(|t| {
                let video = first + t;
                start + BLOCK * (6 + (video / 15) * 16 + 1 + video % 15)
            });
            if offsets.iter().any(|offset| frame[*offset] >> 5 != 4) {
                continue;
            }
            let macroblocks = decode_segment(frame, &offsets, &AREAS, &ALL_AREAS);
            for (target, (quantizer, blocks)) in targets.iter().zip(&macroblocks) {
                place(
                    &mut planes,
                    hd,
                    &spot(format, hd, *target),
                    *quantizer,
                    blocks,
                );
            }
        }
    }
    Image {
        width: format.width,
        height: format.height,
        planes,
    }
}
