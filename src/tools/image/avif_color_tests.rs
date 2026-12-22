use av1oxide::ChromaFormat;
use av1oxide::avif::{AvifPlane, ColorInfo};

use super::avif_color::{Planes, convert, convert_with};

pub const DEPTHS: [u32; 3] = [8, 10, 12];
pub const EXACT_MATRICES: [u16; 12] = [0, 1, 2, 4, 5, 6, 7, 8, 9, 12, 16, 17];
pub const LAYOUTS: [ChromaFormat; 4] = [
    ChromaFormat::Monochrome,
    ChromaFormat::C420,
    ChromaFormat::C422,
    ChromaFormat::C444,
];
const SIZES: [(usize, usize); 11] = [
    (1, 1),
    (2, 1),
    (1, 2),
    (3, 1),
    (1, 3),
    (2, 2),
    (3, 4),
    (5, 3),
    (8, 8),
    (17, 9),
    (34, 19),
];

pub struct Noise(pub u64);

impl Noise {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    pub fn samples(&mut self, count: usize, bits: u32) -> Samples {
        let most = (1u64 << bits) - 1;
        if bits == 8 {
            return Samples::Narrow((0..count).map(|_| (self.next() >> 20) as u8).collect());
        }
        let level = |value: u64| match value % 16 {
            0 => 0,
            1 => most as u16,
            2 => (most + (value >> 40) % 9) as u16,
            _ => ((value >> 20) & most) as u16,
        };
        Samples::Wide((0..count).map(|_| level(self.next())).collect())
    }
}

pub enum Samples {
    Narrow(Vec<u8>),
    Wide(Vec<u16>),
}

impl Samples {
    pub fn plane(&self) -> AvifPlane<'_> {
        match self {
            Self::Narrow(samples) => AvifPlane::U8(samples),
            Self::Wide(samples) => AvifPlane::U16(samples),
        }
    }
}

pub fn chroma_size(layout: ChromaFormat, (width, height): (usize, usize)) -> (usize, usize) {
    match layout {
        ChromaFormat::Monochrome => (0, 0),
        ChromaFormat::C420 => (width.div_ceil(2), height.div_ceil(2)),
        ChromaFormat::C422 => (width.div_ceil(2), height),
        ChromaFormat::C444 => (width, height),
    }
}

pub fn digest(
    bits: u32,
    matrix: u16,
    render: impl Fn(&Planes<'_>) -> Result<Vec<u8>, String>,
) -> String {
    let mut noise = Noise(0x9e37_79b9_7f4a_7c15 ^ u64::from(matrix) << 8 ^ u64::from(bits));
    let mut hasher = blake3::Hasher::new();
    let primaries: &[u16] = if matrix == 12 {
        &[1, 4, 5, 6, 8, 9, 10, 11, 12, 22]
    } else {
        &[1]
    };
    for &color_primaries in primaries {
        for layout in LAYOUTS {
            for size in SIZES {
                for full_range in [true, false] {
                    let (chroma_width, chroma_height) = chroma_size(layout, size);
                    let area = size.0 * size.1;
                    let chroma = chroma_width * chroma_height;
                    let y = noise.samples(area, bits);
                    let u = noise.samples(chroma, bits);
                    let v = noise.samples(chroma, bits);
                    let opacity = noise.samples(area, bits);
                    for (alpha, premultiplied) in [(false, false), (true, false), (true, true)] {
                        let planes = Planes {
                            width: size.0,
                            height: size.1,
                            chroma_width,
                            chroma_height,
                            bits,
                            layout,
                            color: ColorInfo {
                                color_primaries,
                                transfer_characteristics: 13,
                                matrix_coefficients: matrix,
                                full_range,
                            },
                            premultiplied,
                            y: y.plane(),
                            u: u.plane(),
                            v: v.plane(),
                            alpha: alpha.then(|| opacity.plane()),
                        };
                        match render(&planes) {
                            Ok(pixels) if bits == 8 => {
                                hasher.update(&pixels);
                            }
                            Ok(pixels) => {
                                for level in pixels.as_chunks::<2>().0 {
                                    hasher.update(&u16::from_ne_bytes(*level).to_le_bytes());
                                }
                            }
                            Err(_) => {
                                hasher.update(b"refused");
                            }
                        }
                    }
                }
            }
        }
    }
    hasher.finalize().to_hex()[..16].to_owned()
}

const EXPECTED: [(u32, u16, &str); 36] = [
    (8, 0, "108a9f3c4de665e0"),
    (8, 1, "585902039ae88567"),
    (8, 2, "576c188dd1659ada"),
    (8, 4, "c45307e525c4aa62"),
    (8, 5, "6bfaaae5a05e2bc9"),
    (8, 6, "59281c50b6123941"),
    (8, 7, "ffbc3bdcedd8a4fa"),
    (8, 8, "1807bd9320f2af0d"),
    (8, 9, "f01c9e654e9bf51b"),
    (8, 12, "2fca44062d8fa2f9"),
    (8, 16, "8c51f3b0f27b3e1e"),
    (8, 17, "8c51f3b0f27b3e1e"),
    (10, 0, "ffb7b7e4b782f0f8"),
    (10, 1, "dd786b9fcf3cc687"),
    (10, 2, "74a4685b10de5583"),
    (10, 4, "73cec70d81836227"),
    (10, 5, "2a405f9948641aa4"),
    (10, 6, "857d763f8fd5c320"),
    (10, 7, "f4b4b843cb1bb431"),
    (10, 8, "dea207b1538ae4ee"),
    (10, 9, "b3c192ff0a3ec5cb"),
    (10, 12, "6e8763cc76c9e543"),
    (10, 16, "bb04a86e973accc0"),
    (10, 17, "ef1c806252f415bf"),
    (12, 0, "262758639923da7d"),
    (12, 1, "685a11dc15db2cb8"),
    (12, 2, "634a2b5b5f4f750f"),
    (12, 4, "fef53f19d70798f1"),
    (12, 5, "8e0bdfa10f8f9ee8"),
    (12, 6, "c0b6e0618d0e87b0"),
    (12, 7, "eaf2f52af38f1e62"),
    (12, 8, "8994361269a849cf"),
    (12, 9, "c57aef567387ffaf"),
    (12, 12, "45e00705787c9695"),
    (12, 16, "043130e64bd60dce"),
    (12, 17, "92e3c15967991b00"),
];

const HDR_SAMPLES: [[u8; 3]; 6] = [
    [128, 128, 128],
    [60, 128, 128],
    [150, 110, 150],
    [90, 150, 120],
    [200, 120, 135],
    [40, 135, 125],
];

type HdrColors = (u16, u16, [[u8; 3]; 6]);

const HDR_EXPECTED: [HdrColors; 4] = [
    (
        10,
        1,
        [
            [128, 128, 128],
            [60, 60, 60],
            [172, 143, 115],
            [76, 91, 125],
            [207, 199, 184],
            [35, 41, 51],
        ],
    ),
    (
        10,
        16,
        [
            [128, 128, 128],
            [60, 60, 60],
            [156, 149, 114],
            [75, 93, 103],
            [202, 200, 184],
            [34, 41, 44],
        ],
    ),
    (
        14,
        16,
        [
            [128, 128, 128],
            [60, 60, 60],
            [161, 146, 130],
            [87, 88, 106],
            [204, 199, 192],
            [39, 40, 45],
        ],
    ),
    (
        14,
        18,
        [
            [128, 128, 128],
            [60, 60, 60],
            [169, 142, 114],
            [84, 88, 120],
            [207, 198, 186],
            [38, 40, 50],
        ],
    ),
];

fn converted(planes: &Planes<'_>) -> Result<Vec<u8>, String> {
    let sample_bytes = if planes.bits == 8 { 1 } else { 2 };
    let mut out = vec![0; planes.width * planes.height * planes.channels() * sample_bytes];
    convert(planes, &mut out)?;
    Ok(out)
}

#[test]
fn colors_stay_the_same_for_every_depth_layout_and_matrix() {
    for (bits, matrix, expected) in EXPECTED {
        assert!(EXACT_MATRICES.contains(&matrix) && DEPTHS.contains(&bits));
        assert_eq!(
            digest(bits, matrix, converted),
            expected,
            "{bits} bit, matrix {matrix}"
        );
    }
}

#[test]
fn hdr_matrices_match_the_published_formulas() {
    for (matrix, transfer, expected) in HDR_EXPECTED {
        let [y, u, v] =
            [0, 1, 2].map(|part| HDR_SAMPLES.iter().map(|s| s[part]).collect::<Vec<u8>>());
        let planes = Planes {
            width: HDR_SAMPLES.len(),
            height: 1,
            chroma_width: HDR_SAMPLES.len(),
            chroma_height: 1,
            bits: 8,
            layout: ChromaFormat::C444,
            color: ColorInfo {
                color_primaries: 9,
                transfer_characteristics: transfer,
                matrix_coefficients: matrix,
                full_range: true,
            },
            premultiplied: false,
            y: AvifPlane::U8(&y),
            u: AvifPlane::U8(&u),
            v: AvifPlane::U8(&v),
            alpha: None,
        };
        let pixels = converted(&planes).unwrap();
        for (got, want) in pixels.iter().zip(expected.as_flattened()) {
            assert!(
                got.abs_diff(*want) <= 1,
                "matrix {matrix}, transfer {transfer}: {pixels:?} instead of {expected:?}"
            );
        }
    }
}

#[test]
fn pictures_match_when_split_over_threads() {
    let (width, height) = (70, 41);
    let mut noise = Noise(9);
    let (chroma_width, chroma_height) = chroma_size(ChromaFormat::C420, (width, height));
    let y = noise.samples(width * height, 8);
    let u = noise.samples(chroma_width * chroma_height, 8);
    let v = noise.samples(chroma_width * chroma_height, 8);
    let planes = Planes {
        width,
        height,
        chroma_width,
        chroma_height,
        bits: 8,
        layout: ChromaFormat::C420,
        color: ColorInfo {
            color_primaries: 1,
            transfer_characteristics: 13,
            matrix_coefficients: 1,
            full_range: true,
        },
        premultiplied: false,
        y: y.plane(),
        u: u.plane(),
        v: v.plane(),
        alpha: None,
    };
    let whole = converted(&planes).unwrap();
    for threads in [2, 7, 41, 64] {
        let mut split = vec![0; whole.len()];
        convert_with(&planes, threads, &mut split).unwrap();
        assert!(split == whole, "{threads} threads");
    }
}
