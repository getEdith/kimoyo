const CABAC_BITS: u32 = 16;
const CABAC_MASK: u32 = (1 << CABAC_BITS) - 1;

#[rustfmt::skip]
static NORM_SHIFT: [u8; 512] = [
    9,8,7,7,6,6,6,6,5,5,5,5,5,5,5,5,
    4,4,4,4,4,4,4,4,4,4,4,4,4,4,4,4,
    3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,
    3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,
    2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,
    2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,
    2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,
    2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,
    1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,
    1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,
    1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,
    1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,
    1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,
    1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,
    1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,
    1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
];

#[rustfmt::skip]
static LPS_RANGE: [u8; 512] = [
    128, 128, 128, 128, 128, 128, 123, 123,
    116, 116, 111, 111, 105, 105, 100, 100,
     95,  95,  90,  90,  85,  85,  81,  81,
     77,  77,  73,  73,  69,  69,  66,  66,
     62,  62,  59,  59,  56,  56,  53,  53,
     51,  51,  48,  48,  46,  46,  43,  43,
     41,  41,  39,  39,  37,  37,  35,  35,
     33,  33,  32,  32,  30,  30,  29,  29,
     27,  27,  26,  26,  24,  24,  23,  23,
     22,  22,  21,  21,  20,  20,  19,  19,
     18,  18,  17,  17,  16,  16,  15,  15,
     14,  14,  14,  14,  13,  13,  12,  12,
     12,  12,  11,  11,  11,  11,  10,  10,
     10,  10,   9,   9,   9,   9,   8,   8,
      8,   8,   7,   7,   7,   7,   7,   7,
      6,   6,   6,   6,   6,   6,   2,   2,
    176, 176, 167, 167, 158, 158, 150, 150,
    142, 142, 135, 135, 128, 128, 122, 122,
    116, 116, 110, 110, 104, 104,  99,  99,
     94,  94,  89,  89,  85,  85,  80,  80,
     76,  76,  72,  72,  69,  69,  65,  65,
     62,  62,  59,  59,  56,  56,  53,  53,
     50,  50,  48,  48,  45,  45,  43,  43,
     41,  41,  39,  39,  37,  37,  35,  35,
     33,  33,  31,  31,  30,  30,  28,  28,
     27,  27,  26,  26,  24,  24,  23,  23,
     22,  22,  21,  21,  20,  20,  19,  19,
     18,  18,  17,  17,  16,  16,  15,  15,
     14,  14,  14,  14,  13,  13,  12,  12,
     12,  12,  11,  11,  11,  11,  10,  10,
      9,   9,   9,   9,   9,   9,   8,   8,
      8,   8,   7,   7,   7,   7,   2,   2,
    208, 208, 197, 197, 187, 187, 178, 178,
    169, 169, 160, 160, 152, 152, 144, 144,
    137, 137, 130, 130, 123, 123, 117, 117,
    111, 111, 105, 105, 100, 100,  95,  95,
     90,  90,  86,  86,  81,  81,  77,  77,
     73,  73,  69,  69,  66,  66,  63,  63,
     59,  59,  56,  56,  54,  54,  51,  51,
     48,  48,  46,  46,  43,  43,  41,  41,
     39,  39,  37,  37,  35,  35,  33,  33,
     32,  32,  30,  30,  29,  29,  27,  27,
     26,  26,  25,  25,  23,  23,  22,  22,
     21,  21,  20,  20,  19,  19,  18,  18,
     17,  17,  16,  16,  15,  15,  15,  15,
     14,  14,  13,  13,  12,  12,  12,  12,
     11,  11,  11,  11,  10,  10,  10,  10,
      9,   9,   9,   9,   8,   8,   2,   2,
    240, 240, 227, 227, 216, 216, 205, 205,
    195, 195, 185, 185, 175, 175, 166, 166,
    158, 158, 150, 150, 142, 142, 135, 135,
    128, 128, 122, 122, 116, 116, 110, 110,
    104, 104,  99,  99,  94,  94,  89,  89,
     85,  85,  80,  80,  76,  76,  72,  72,
     69,  69,  65,  65,  62,  62,  59,  59,
     56,  56,  53,  53,  50,  50,  48,  48,
     45,  45,  43,  43,  41,  41,  39,  39,
     37,  37,  35,  35,  33,  33,  31,  31,
     30,  30,  28,  28,  27,  27,  25,  25,
     24,  24,  23,  23,  22,  22,  21,  21,
     20,  20,  19,  19,  18,  18,  17,  17,
     16,  16,  15,  15,  14,  14,  14,  14,
     13,  13,  12,  12,  12,  12,  11,  11,
     11,  11,  10,  10,   9,   9,   2,   2,
];

#[rustfmt::skip]
static MLPS_STATE: [u8; 256] = [
    127, 126,  77,  76,  77,  76,  75,  74,
     75,  74,  75,  74,  73,  72,  73,  72,
     73,  72,  71,  70,  71,  70,  71,  70,
     69,  68,  69,  68,  67,  66,  67,  66,
     67,  66,  65,  64,  65,  64,  63,  62,
     61,  60,  61,  60,  61,  60,  59,  58,
     59,  58,  57,  56,  55,  54,  55,  54,
     53,  52,  53,  52,  51,  50,  49,  48,
     49,  48,  47,  46,  45,  44,  45,  44,
     43,  42,  43,  42,  39,  38,  39,  38,
     37,  36,  37,  36,  33,  32,  33,  32,
     31,  30,  31,  30,  27,  26,  27,  26,
     25,  24,  23,  22,  23,  22,  19,  18,
     19,  18,  17,  16,  15,  14,  13,  12,
     11,  10,   9,   8,   9,   8,   5,   4,
      5,   4,   3,   2,   1,   0,   0,   1,
      2,   3,   4,   5,   6,   7,   8,   9,
     10,  11,  12,  13,  14,  15,  16,  17,
     18,  19,  20,  21,  22,  23,  24,  25,
     26,  27,  28,  29,  30,  31,  32,  33,
     34,  35,  36,  37,  38,  39,  40,  41,
     42,  43,  44,  45,  46,  47,  48,  49,
     50,  51,  52,  53,  54,  55,  56,  57,
     58,  59,  60,  61,  62,  63,  64,  65,
     66,  67,  68,  69,  70,  71,  72,  73,
     74,  75,  76,  77,  78,  79,  80,  81,
     82,  83,  84,  85,  86,  87,  88,  89,
     90,  91,  92,  93,  94,  95,  96,  97,
     98,  99, 100, 101, 102, 103, 104, 105,
    106, 107, 108, 109, 110, 111, 112, 113,
    114, 115, 116, 117, 118, 119, 120, 121,
    122, 123, 124, 125, 124, 125, 126, 127,
];

#[inline]
fn norm_shift(range: u32) -> u32 {
    debug_assert_eq!(
        range.leading_zeros().saturating_sub(23),
        NORM_SHIFT[range as usize & 511] as u32
    );
    range.leading_zeros().saturating_sub(23)
}

#[inline]
fn lps_range_lookup(range: u32, state: u8) -> u32 {
    LPS_RANGE[2 * (range & 0xC0) as usize + (state & 0x7F) as usize] as u32
}

pub struct CabacReader<'a> {
    low: u32,
    range: u32,
    data: &'a [u8],
    pos: usize,
    residual: [(usize, i32); MAX_RESIDUAL_COEFFS],
}

impl<'a> CabacReader<'a> {
    pub fn new(data: &'a [u8], byte_offset: usize) -> Self {
        let b0 = data.get(byte_offset).copied().unwrap_or(0) as u32;
        let b1 = data.get(byte_offset + 1).copied().unwrap_or(0) as u32;
        let mut low: u32 = b0 << 18;
        low = low.wrapping_add(b1 << 10);
        let pos = byte_offset + 2;
        low = low.wrapping_add(1 << 9);
        CabacReader {
            low,
            range: 0x1FE,
            data,
            pos,
            residual: [(0, 0); MAX_RESIDUAL_COEFFS],
        }
    }

    pub fn overread(&self) -> bool {
        self.pos > self.data.len() + 2
    }

    pub fn pcm_byte_position(&self) -> usize {
        let mut ptr = self.pos;
        if self.low & 0x1 != 0 {
            ptr -= 1;
        }
        if self.low & 0x1FF != 0 {
            ptr -= 1;
        }
        ptr
    }

    pub fn reinit(&mut self, byte_offset: usize) {
        let b0 = if byte_offset < self.data.len() {
            self.data[byte_offset]
        } else {
            0
        };
        let b1 = if byte_offset + 1 < self.data.len() {
            self.data[byte_offset + 1]
        } else {
            0
        };
        self.low = (b0 as u32) << 18;
        self.low = self.low.wrapping_add((b1 as u32) << 10);
        self.low = self.low.wrapping_add(1 << 9);
        self.range = 0x1FE;
        self.pos = byte_offset + 2;
    }

    #[inline]
    fn refill(&mut self) {
        let b0 = if self.pos < self.data.len() {
            self.data[self.pos]
        } else {
            0
        };
        let b1 = if self.pos + 1 < self.data.len() {
            self.data[self.pos + 1]
        } else {
            0
        };
        self.low = self.low.wrapping_add((b0 as u32) << 9);
        self.low = self.low.wrapping_add((b1 as u32) << 1);
        self.low = self.low.wrapping_sub(CABAC_MASK);
        self.pos += 2;
    }

    #[inline]
    fn refill2(&mut self) {
        let i = self.low.trailing_zeros().wrapping_sub(CABAC_BITS);

        let b0 = if self.pos < self.data.len() {
            self.data[self.pos]
        } else {
            0
        };
        let b1 = if self.pos + 1 < self.data.len() {
            self.data[self.pos + 1]
        } else {
            0
        };
        let x = (b0 as u32) << 9 | (b1 as u32) << 1;
        let x = x.wrapping_sub(CABAC_MASK);
        self.low = self.low.wrapping_add(x << i);
        self.pos += 2;
    }

    #[inline]
    pub fn get_cabac(&mut self, state: &mut u8) -> u32 {
        let s = *state;
        let range_lps = lps_range_lookup(self.range, s);

        self.range -= range_lps;
        let lps_mask =
            (((self.range << (CABAC_BITS + 1)).wrapping_sub(self.low)) as i32 >> 31) as u32;

        self.low = self
            .low
            .wrapping_sub((self.range << (CABAC_BITS + 1)) & lps_mask);
        self.range = self
            .range
            .wrapping_add(range_lps.wrapping_sub(self.range) & lps_mask);

        let s = (s as i32) ^ (lps_mask as i32);
        *state = MLPS_STATE[(128 + s) as usize & 0xFF];
        let bit = (s & 1) as u32;

        let shift = norm_shift(self.range);
        self.range <<= shift;
        self.low = self.low.wrapping_shl(shift);
        if self.low & CABAC_MASK == 0 {
            self.refill2();
        }
        bit
    }

    #[inline]
    pub fn get_cabac_bypass(&mut self) -> u32 {
        self.low = self.low.wrapping_add(self.low);
        if self.low & CABAC_MASK == 0 {
            self.refill();
        }
        let range = self.range << (CABAC_BITS + 1);
        if self.low < range {
            0
        } else {
            self.low = self.low.wrapping_sub(range);
            1
        }
    }

    #[inline]
    pub fn get_cabac_bypass_sign(&mut self, val: i32) -> i32 {
        self.low = self.low.wrapping_add(self.low);
        if self.low & CABAC_MASK == 0 {
            self.refill();
        }
        let range = self.range << (CABAC_BITS + 1);
        self.low = self.low.wrapping_sub(range);
        let mask = (self.low as i32) >> 31;
        self.low = self.low.wrapping_add(range & mask as u32);
        (val ^ mask) - mask
    }

    pub fn get_cabac_terminate(&mut self) -> u32 {
        self.range -= 2;
        if self.low < self.range << (CABAC_BITS + 1) {
            let shift = (self.range.wrapping_sub(0x100)) >> 31;
            self.range <<= shift;
            self.low = self.low.wrapping_shl(shift);
            if self.low & CABAC_MASK == 0 {
                self.refill();
            }
            0
        } else {
            self.pos as u32
        }
    }
}

pub fn init_cabac_states(slice_qp: i32, is_i_slice: bool, cabac_init_idc: u32) -> [u8; 1024] {
    let qp = slice_qp.clamp(0, 51);
    let idc = (cabac_init_idc as usize).min(2);
    let tab: &[[i8; 2]; 1024] = if is_i_slice {
        &CABAC_CONTEXT_INIT_I
    } else {
        &CABAC_CONTEXT_INIT_PB[idc]
    };

    let mut states = [0u8; 1024];
    for i in 0..1024 {
        let m = tab[i][0] as i32;
        let n = tab[i][1] as i32;
        let mut pre = 2 * (((m * qp) >> 4) + n) - 127;
        pre ^= pre >> 31;
        if pre > 124 {
            pre = 124 + (pre & 1);
        }
        states[i] = pre as u8;
    }
    states
}

use crate::cabac_tables::{CABAC_CONTEXT_INIT_I, CABAC_CONTEXT_INIT_PB};

#[rustfmt::skip]
const SIGNIFICANT_COEFF_FLAG_OFFSET: [usize; 14] = [
    105, 105 + 15, 105 + 29, 105 + 44, 105 + 47, 402,
    484, 484 + 15, 484 + 29, 660,
    528, 528 + 15, 528 + 29, 718,
];

#[rustfmt::skip]
const SIGNIFICANT_COEFF_FLAG_FIELD_OFFSET: [usize; 14] = [
    277, 277 + 15, 277 + 29, 277 + 44, 277 + 47, 436,
    776, 776 + 15, 776 + 29, 675,
    820, 820 + 15, 820 + 29, 733,
];

#[rustfmt::skip]
const LAST_COEFF_FLAG_OFFSET: [usize; 14] = [
    166, 166 + 15, 166 + 29, 166 + 44, 166 + 47, 417,
    572, 572 + 15, 572 + 29, 690,
    616, 616 + 15, 616 + 29, 748,
];

#[rustfmt::skip]
const LAST_COEFF_FLAG_FIELD_OFFSET: [usize; 14] = [
    338, 338 + 15, 338 + 29, 338 + 44, 338 + 47, 451,
    864, 864 + 15, 864 + 29, 699,
    908, 908 + 15, 908 + 29, 757,
];

#[rustfmt::skip]
const COEFF_ABS_LEVEL_M1_OFFSET: [usize; 14] = [
    227, 227 + 10, 227 + 20, 227 + 30, 227 + 39, 426,
    952, 952 + 10, 952 + 20, 708,
    982, 982 + 10, 982 + 20, 766,
];

#[rustfmt::skip]
const SIGNIFICANT_COEFF_FLAG_OFFSET_8X8: [u8; 64] = [
    0, 1, 2, 3, 4, 5, 5, 4, 4, 3, 3, 4, 4, 4, 5, 5,
    4, 4, 4, 4, 3, 3, 6, 7, 7, 7, 8, 9,10, 9, 8, 7,
    7, 6,11,12,13,11, 6, 7, 8, 9,14,10, 9, 8, 6,11,
   12,13,11, 6, 9,14,10, 9,11,12,13,11,14,10,12, 0,
];

#[rustfmt::skip]
const SIGNIFICANT_COEFF_FLAG_OFFSET_8X8_FIELD: [u8; 64] = [
    0, 1, 1, 2, 2, 3, 3, 4, 5, 6, 7, 7, 7, 8, 4, 5,
    6, 9,10,10, 8,11,12,11, 9, 9,10,10, 8,11,12,11,
    9, 9,10,10, 8,11,12,11, 9, 9,10,10, 8,13,13, 9,
    9,10,10, 8,13,13, 9, 9,10,10,14,14,14,14,14, 0,
];

#[rustfmt::skip]
const LAST_COEFF_FLAG_OFFSET_8X8: [u8; 64] = [
    0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
    3, 3, 3, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4,
    5, 5, 5, 5, 6, 6, 6, 6, 7, 7, 7, 7, 8, 8, 8, 0,
];

const CTX_INC_POS: [u8; 64] = {
    let mut t = [0u8; 64];
    let mut i = 0;
    while i < 64 {
        t[i] = i as u8;
        i += 1;
    }
    t
};

const CTX_INC_DC_420: [u8; 64] = {
    let mut t = [2u8; 64];
    t[0] = 0;
    t[1] = 1;
    t
};

const CTX_INC_DC_422: [u8; 64] = {
    let mut t = [2u8; 64];
    t[0] = 0;
    t[1] = 0;
    t[2] = 1;
    t[3] = 1;
    t
};

const COEFF_ABS_LEVEL1_CTX: [u8; 8] = [1, 2, 3, 4, 0, 0, 0, 0];

const COEFF_ABS_LEVELGT1_CTX: [u8; 8] = [5, 5, 5, 5, 6, 7, 8, 9];

const LEVEL_TRANSITION_1: [u8; 8] = [1, 2, 3, 3, 4, 5, 6, 7];

const LEVEL_TRANSITION_GT1: [u8; 8] = [4, 4, 4, 4, 5, 6, 7, 7];

impl CabacReader<'_> {
    pub fn decode_residual_cabac_field(
        &mut self,
        state: &mut [u8; 1024],
        cat: usize,
        max_coeff: usize,
        field_coded: bool,
    ) -> (&[(usize, i32)], u8) {
        debug_assert!(max_coeff <= MAX_RESIDUAL_COEFFS);
        let sig_base = if field_coded {
            SIGNIFICANT_COEFF_FLAG_FIELD_OFFSET[cat]
        } else {
            SIGNIFICANT_COEFF_FLAG_OFFSET[cat]
        };
        let last_base = if field_coded {
            LAST_COEFF_FLAG_FIELD_OFFSET[cat]
        } else {
            LAST_COEFF_FLAG_OFFSET[cat]
        };
        let abs_base = COEFF_ABS_LEVEL_M1_OFFSET[cat];
        let (sig_inc, last_inc) = match (cat, max_coeff) {
            (5 | 9 | 13, _) if field_coded => (
                &SIGNIFICANT_COEFF_FLAG_OFFSET_8X8_FIELD,
                &LAST_COEFF_FLAG_OFFSET_8X8,
            ),
            (5 | 9 | 13, _) => (
                &SIGNIFICANT_COEFF_FLAG_OFFSET_8X8,
                &LAST_COEFF_FLAG_OFFSET_8X8,
            ),
            (3, 8) => (&CTX_INC_DC_422, &CTX_INC_DC_422),
            (3, _) => (&CTX_INC_DC_420, &CTX_INC_DC_420),
            _ => (&CTX_INC_POS, &CTX_INC_POS),
        };

        let mut sig_positions = [0u8; MAX_RESIDUAL_COEFFS];
        let mut sig_count = 0usize;
        let mut found_last = false;

        for pos in 0..max_coeff - 1 {
            let sig_ctx = sig_base + sig_inc[pos & 63] as usize;
            let sig = self.get_cabac(&mut state[sig_ctx & 1023]);
            if sig != 0 {
                sig_positions[sig_count] = pos as u8;
                sig_count += 1;
                let last_ctx = last_base + last_inc[pos & 63] as usize;
                let last = self.get_cabac(&mut state[last_ctx & 1023]);
                if last != 0 {
                    found_last = true;
                    break;
                }
            }
        }
        if !found_last {
            sig_positions[sig_count] = (max_coeff - 1) as u8;
            sig_count += 1;
        }

        let coeff_count = sig_count as u8;

        let mut node_ctx = 0usize;

        for i in (0..sig_count).rev() {
            let pos = sig_positions[i] as usize;
            let level1_ctx = abs_base + COEFF_ABS_LEVEL1_CTX[node_ctx] as usize;

            let abs_level = if self.get_cabac(&mut state[level1_ctx & 1023]) == 0 {
                node_ctx = LEVEL_TRANSITION_1[node_ctx] as usize;
                1i32
            } else {
                let gt1_ctx = abs_base
                    + if cat == 3 {
                        COEFF_ABS_LEVELGT1_CTX[node_ctx].min(8)
                    } else {
                        COEFF_ABS_LEVELGT1_CTX[node_ctx]
                    } as usize;
                node_ctx = LEVEL_TRANSITION_GT1[node_ctx] as usize;

                let mut abs_val = 2u32;
                while abs_val < 15 && self.get_cabac(&mut state[gt1_ctx & 1023]) != 0 {
                    abs_val += 1;
                }

                if abs_val >= 15 {
                    let mut k = 0u32;
                    while self.get_cabac_bypass() != 0 && k < 23 {
                        k += 1;
                    }
                    let mut val = 1u32;
                    while k > 0 {
                        k -= 1;
                        val = (val << 1) | self.get_cabac_bypass();
                    }
                    abs_val += val - 1;
                }

                abs_val as i32
            };

            let level = self.get_cabac_bypass_sign(-(abs_level));
            self.residual[i] = (pos, level);
        }

        (&self.residual[..sig_count], coeff_count)
    }
}

pub const MAX_RESIDUAL_COEFFS: usize = 64;

impl CabacReader<'_> {
    pub fn decode_mb_skip(
        &mut self,
        state: &mut [u8; 1024],
        left_skip: bool,
        top_skip: bool,
        is_b_slice: bool,
    ) -> bool {
        let mut ctx = 0u32;
        if !left_skip {
            ctx += 1;
        }
        if !top_skip {
            ctx += 1;
        }
        let base = if is_b_slice { 24 } else { 11 };
        self.get_cabac(&mut state[(base + ctx) as usize]) != 0
    }

    pub fn decode_intra_mb_type(
        &mut self,
        state: &mut [u8; 1024],
        ctx_base: usize,
        left_is_intra16: bool,
        top_is_intra16: bool,
        intra_slice: bool,
    ) -> u32 {
        let mut ctx = 0usize;
        if left_is_intra16 {
            ctx += 1;
        }
        if top_is_intra16 {
            ctx += 1;
        }

        if self.get_cabac(&mut state[ctx_base + ctx]) == 0 {
            return 0;
        }

        if self.get_cabac_terminate() != 0 {
            return 25;
        }

        let is = if intra_slice { 1usize } else { 0 };
        let base = if intra_slice { ctx_base + 2 } else { ctx_base };

        let cbp_luma_nz = self.get_cabac(&mut state[base + 1]);
        let cbp_chroma_bit0 = self.get_cabac(&mut state[base + 2]);
        let cbp_chroma = if cbp_chroma_bit0 != 0 {
            1 + self.get_cabac(&mut state[base + 2 + is])
        } else {
            0
        };
        let pred_mode_bit0 = self.get_cabac(&mut state[base + 3 + is]);
        let pred_mode = (pred_mode_bit0 << 1) | self.get_cabac(&mut state[base + 3 + 2 * is]);

        1 + 12 * cbp_luma_nz + 4 * cbp_chroma + pred_mode
    }

    pub fn decode_p_mb_type(&mut self, state: &mut [u8; 1024]) -> u32 {
        if self.get_cabac(&mut state[14]) == 0 {
            if self.get_cabac(&mut state[15]) == 0 {
                3 * self.get_cabac(&mut state[16])
            } else {
                2 - self.get_cabac(&mut state[17])
            }
        } else {
            5 + self.decode_intra_mb_type(state, 17, false, false, false)
        }
    }

    pub fn decode_b_mb_type(
        &mut self,
        state: &mut [u8; 1024],
        left_not_direct: bool,
        top_not_direct: bool,
    ) -> u32 {
        let mut ctx = 27usize;
        if left_not_direct {
            ctx += 1;
        }
        if top_not_direct {
            ctx += 1;
        }

        if self.get_cabac(&mut state[ctx]) == 0 {
            return 0;
        }

        if self.get_cabac(&mut state[30]) == 0 {
            return 1 + self.get_cabac(&mut state[32]);
        }

        let mut bits = self.get_cabac(&mut state[31]) << 3;
        bits |= self.get_cabac(&mut state[32]) << 2;
        bits |= self.get_cabac(&mut state[32]) << 1;
        bits |= self.get_cabac(&mut state[32]);

        if bits < 8 {
            bits + 3
        } else if bits == 13 {
            23 + self.decode_intra_mb_type(state, 32, false, false, false)
        } else if bits == 14 {
            11
        } else if bits == 15 {
            22
        } else {
            let extra = self.get_cabac(&mut state[32]);
            (bits << 1 | extra) - 4
        }
    }

    pub fn decode_p_sub_mb_type(&mut self, state: &mut [u8; 1024]) -> u32 {
        if self.get_cabac(&mut state[21]) != 0 {
            0
        } else if self.get_cabac(&mut state[22]) == 0 {
            1
        } else if self.get_cabac(&mut state[23]) != 0 {
            2
        } else {
            3
        }
    }

    pub fn decode_b_sub_mb_type(&mut self, state: &mut [u8; 1024]) -> u32 {
        if self.get_cabac(&mut state[36]) == 0 {
            return 0;
        }
        if self.get_cabac(&mut state[37]) == 0 {
            return 1 + self.get_cabac(&mut state[39]);
        }
        let mut t = 3u32;
        if self.get_cabac(&mut state[38]) != 0 {
            if self.get_cabac(&mut state[39]) != 0 {
                return 11 + self.get_cabac(&mut state[39]);
            }
            t += 4;
        }
        t += 2 * self.get_cabac(&mut state[39]);
        t += self.get_cabac(&mut state[39]);
        t
    }

    pub fn decode_intra4x4_pred_mode(&mut self, state: &mut [u8; 1024], pred_mode: u8) -> u8 {
        if self.get_cabac(&mut state[68]) != 0 {
            return pred_mode;
        }
        let mut mode = self.get_cabac(&mut state[69]) as u8;
        mode |= (self.get_cabac(&mut state[69]) as u8) << 1;
        mode |= (self.get_cabac(&mut state[69]) as u8) << 2;
        if mode >= pred_mode {
            mode + 1
        } else {
            mode
        }
    }

    pub fn decode_chroma_pred_mode(
        &mut self,
        state: &mut [u8; 1024],
        left_mode: u8,
        top_mode: u8,
    ) -> u8 {
        let mut ctx = 64usize;
        if left_mode != 0 {
            ctx += 1;
        }
        if top_mode != 0 {
            ctx += 1;
        }
        let ctx_offset = ctx - 64;

        if self.get_cabac(&mut state[64 + ctx_offset]) == 0 {
            return 0;
        }
        if self.get_cabac(&mut state[67]) == 0 {
            return 1;
        }
        if self.get_cabac(&mut state[67]) == 0 {
            return 2;
        }
        3
    }

    pub fn decode_cbp_luma(&mut self, state: &mut [u8; 1024], left_cbp: u8, top_cbp: u8) -> u8 {
        let mut cbp = 0u8;
        let ctx0 = (((left_cbp >> 1) & 1) == 0) as usize + 2 * (((top_cbp >> 2) & 1) == 0) as usize;
        cbp |= self.get_cabac(&mut state[73 + ctx0]) as u8;
        let ctx1 = ((cbp & 1) == 0) as usize + 2 * (((top_cbp >> 3) & 1) == 0) as usize;
        cbp |= (self.get_cabac(&mut state[73 + ctx1]) as u8) << 1;
        let ctx2 = (((left_cbp >> 3) & 1) == 0) as usize + 2 * ((cbp & 1) == 0) as usize;
        cbp |= (self.get_cabac(&mut state[73 + ctx2]) as u8) << 2;
        let ctx3 = (((cbp >> 2) & 1) == 0) as usize + 2 * (((cbp >> 1) & 1) == 0) as usize;
        cbp |= (self.get_cabac(&mut state[73 + ctx3]) as u8) << 3;
        cbp
    }

    pub fn decode_cbp_chroma(
        &mut self,
        state: &mut [u8; 1024],
        left_cbp_chroma: u8,
        top_cbp_chroma: u8,
    ) -> u8 {
        let ctx0 = (left_cbp_chroma > 0) as usize + 2 * (top_cbp_chroma > 0) as usize;
        if self.get_cabac(&mut state[77 + ctx0]) == 0 {
            return 0;
        }
        let ctx1 = 4 + (left_cbp_chroma == 2) as usize + 2 * (top_cbp_chroma == 2) as usize;
        1 + self.get_cabac(&mut state[77 + ctx1]) as u8
    }

    pub fn decode_ref_idx(&mut self, state: &mut [u8; 1024], left_ref: i8, top_ref: i8) -> i8 {
        let mut ctx = 54usize;
        if left_ref > 0 {
            ctx += 1;
        }
        if top_ref > 0 {
            ctx += 2;
        }

        if self.get_cabac(&mut state[ctx]) == 0 {
            return 0;
        }
        let mut ref_idx = 1i8;
        ctx = 58;
        while self.get_cabac(&mut state[ctx]) != 0 {
            ref_idx += 1;
            ctx = 59;
            if ref_idx >= 32 {
                break;
            }
        }
        ref_idx
    }

    pub fn decode_mvd_comp(&mut self, state: &mut [u8; 1024], ctx_base: usize, amvd: u32) -> i32 {
        let ctx_offset = if amvd < 3 {
            0
        } else if amvd <= 32 {
            1
        } else {
            2
        };
        let ctx = ctx_base + ctx_offset;

        if self.get_cabac(&mut state[ctx]) == 0 {
            return 0;
        }

        let mut abs_mvd = 1u32;
        let mut uctx = ctx_base + 3;
        while abs_mvd < 9 && self.get_cabac(&mut state[uctx]) != 0 {
            if abs_mvd < 4 {
                uctx += 1;
            }
            abs_mvd += 1;
        }

        if abs_mvd >= 9 {
            let mut k = 3u32;
            while self.get_cabac_bypass() != 0 {
                abs_mvd += 1 << k;
                k += 1;
            }
            while k > 0 {
                k -= 1;
                abs_mvd += self.get_cabac_bypass() << k;
            }
        }

        self.get_cabac_bypass_sign(-(abs_mvd as i32))
    }

    pub fn decode_mb_qp_delta(
        &mut self,
        state: &mut [u8; 1024],
        last_qp_delta_nonzero: bool,
    ) -> i32 {
        let ctx = 60 + last_qp_delta_nonzero as usize;
        if self.get_cabac(&mut state[ctx]) == 0 {
            return 0;
        }

        let mut val = 1u32;
        let mut uctx = 62usize;
        while self.get_cabac(&mut state[uctx]) != 0 {
            uctx = 63;
            val += 1;
            if val > 128 {
                break;
            }
        }

        if val & 1 != 0 {
            ((val + 1) >> 1) as i32
        } else {
            -(((val + 1) >> 1) as i32)
        }
    }

    pub fn decode_coded_block_flag(
        &mut self,
        state: &mut [u8; 1024],
        cat: usize,
        left_nz: bool,
        top_nz: bool,
    ) -> bool {
        const CBF_BASE: [usize; 14] = [
            85, 89, 93, 97, 101, 1012, 460, 464, 468, 1016, 472, 476, 480, 1020,
        ];
        let ctx = CBF_BASE[cat] + left_nz as usize + 2 * top_nz as usize;
        self.get_cabac(&mut state[ctx]) != 0
    }
}
