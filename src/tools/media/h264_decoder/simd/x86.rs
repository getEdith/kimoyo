#![allow(unused_unsafe)]

use core::arch::x86_64::*;

use super::super::inter_pred::{avg, clip_u8, fir6};
use std::sync::OnceLock;

use super::scalar::{self, hv_sample, v_sample};

pub use super::scalar::{
    deblock_chroma_lines, deblock_luma_lines, load_edge_lines_v, store_edge_lines_v,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) enum SimdLevel {
    Scalar,
    Sse2,
    Ssse3,
    Sse41,
    Avx2,
    Avx512,
}

static LEVEL: OnceLock<SimdLevel> = OnceLock::new();

fn detect_level() -> SimdLevel {
    if std::arch::is_x86_feature_detected!("avx512bw")
        && std::arch::is_x86_feature_detected!("avx512vl")
        && std::arch::is_x86_feature_detected!("avx512f")
    {
        SimdLevel::Avx512
    } else if std::arch::is_x86_feature_detected!("avx2") {
        SimdLevel::Avx2
    } else if std::arch::is_x86_feature_detected!("sse4.1") {
        SimdLevel::Sse41
    } else if std::arch::is_x86_feature_detected!("ssse3") {
        SimdLevel::Ssse3
    } else {
        SimdLevel::Sse2
    }
}

#[inline]
pub(crate) fn level() -> SimdLevel {
    *LEVEL.get_or_init(detect_level)
}

#[inline(always)]
fn widen8(x: __m128i) -> __m128i {
    unsafe { _mm_unpacklo_epi8(x, _mm_setzero_si128()) }
}

#[inline(always)]
fn widen8_hi(x: __m128i) -> __m128i {
    unsafe { _mm_unpackhi_epi8(x, _mm_setzero_si128()) }
}

#[inline(always)]
unsafe fn fir6_acc_w(w: [__m128i; 6]) -> __m128i {
    let t05 = _mm_add_epi16(w[0], w[5]);
    let t14 = _mm_add_epi16(w[1], w[4]);
    let t23 = _mm_add_epi16(w[2], w[3]);
    let c20 = _mm_set1_epi16(20);
    let c5 = _mm_set1_epi16(5);
    _mm_add_epi16(
        t05,
        _mm_sub_epi16(_mm_mullo_epi16(t23, c20), _mm_mullo_epi16(t14, c5)),
    )
}

#[inline(always)]
unsafe fn round_pack5(acc: __m128i) -> __m128i {
    let r = _mm_srai_epi16(_mm_add_epi16(acc, _mm_set1_epi16(16)), 5);
    _mm_packus_epi16(r, r)
}

#[inline(always)]
unsafe fn round_pack5_x2(lo: __m128i, hi: __m128i) -> __m128i {
    _mm_packus_epi16(
        _mm_srai_epi16(_mm_add_epi16(lo, _mm_set1_epi16(16)), 5),
        _mm_srai_epi16(_mm_add_epi16(hi, _mm_set1_epi16(16)), 5),
    )
}

#[inline(always)]
unsafe fn load_h16(src: &[u8], i: usize) -> [__m128i; 6] {
    let p = src.as_ptr().add(i);
    [
        _mm_loadu_si128(p as *const __m128i),
        _mm_loadu_si128(p.add(1) as *const __m128i),
        _mm_loadu_si128(p.add(2) as *const __m128i),
        _mm_loadu_si128(p.add(3) as *const __m128i),
        _mm_loadu_si128(p.add(4) as *const __m128i),
        _mm_loadu_si128(p.add(5) as *const __m128i),
    ]
}

#[inline(always)]
unsafe fn load_v16(rows: [&[u8]; 6], i: usize) -> [__m128i; 6] {
    rows.map(|r| _mm_loadu_si128(r.as_ptr().add(i) as *const __m128i))
}

#[inline(always)]
unsafe fn fir6_h8(src: &[u8], i: usize) -> __m128i {
    let p = src.as_ptr().add(i);
    fir6_acc_w([
        widen8(_mm_loadl_epi64(p as *const __m128i)),
        widen8(_mm_loadl_epi64(p.add(1) as *const __m128i)),
        widen8(_mm_loadl_epi64(p.add(2) as *const __m128i)),
        widen8(_mm_loadl_epi64(p.add(3) as *const __m128i)),
        widen8(_mm_loadl_epi64(p.add(4) as *const __m128i)),
        widen8(_mm_loadl_epi64(p.add(5) as *const __m128i)),
    ])
}

#[inline(always)]
unsafe fn fir6_v8(rows: [&[u8]; 6], i: usize) -> __m128i {
    fir6_acc_w(rows.map(|r| widen8(_mm_loadl_epi64(r.as_ptr().add(i) as *const __m128i))))
}

#[inline(always)]
unsafe fn load8(src: &[u8], i: usize) -> __m128i {
    _mm_loadl_epi64(src.as_ptr().add(i) as *const __m128i)
}

#[inline(always)]
unsafe fn store8(out: &mut [u8], i: usize, x: __m128i) {
    _mm_storel_epi64(out.as_mut_ptr().add(i) as *mut __m128i, x);
}

#[inline(always)]
unsafe fn store16(out: &mut [u8], i: usize, x: __m128i) {
    _mm_storeu_si128(out.as_mut_ptr().add(i) as *mut __m128i, x);
}

#[inline(always)]
unsafe fn hv_stage1(rows_hv: &[&[u8]; 6], i: usize) -> [__m128i; 6] {
    [
        fir6_h8(rows_hv[0], i),
        fir6_h8(rows_hv[1], i),
        fir6_h8(rows_hv[2], i),
        fir6_h8(rows_hv[3], i),
        fir6_h8(rows_hv[4], i),
        fir6_h8(rows_hv[5], i),
    ]
}

#[inline(always)]
unsafe fn hv_vertical(h: &[__m128i; 6]) -> __m128i {
    let w01 = _mm_set1_epi32(1i32 | ((-5i32) << 16));
    let w23 = _mm_set1_epi32(20 | (20i32 << 16));
    let w45 = _mm_set1_epi32((-5i32 & 0xFFFF) | (1i32 << 16));
    let mut sum_lo = _mm_madd_epi16(_mm_unpacklo_epi16(h[0], h[1]), w01);
    let mut sum_hi = _mm_madd_epi16(_mm_unpackhi_epi16(h[0], h[1]), w01);
    sum_lo = _mm_add_epi32(sum_lo, _mm_madd_epi16(_mm_unpacklo_epi16(h[2], h[3]), w23));
    sum_hi = _mm_add_epi32(sum_hi, _mm_madd_epi16(_mm_unpackhi_epi16(h[2], h[3]), w23));
    sum_lo = _mm_add_epi32(sum_lo, _mm_madd_epi16(_mm_unpacklo_epi16(h[4], h[5]), w45));
    sum_hi = _mm_add_epi32(sum_hi, _mm_madd_epi16(_mm_unpackhi_epi16(h[4], h[5]), w45));
    let round = |s: __m128i| _mm_srai_epi32(_mm_add_epi32(s, _mm_set1_epi32(512)), 10);
    _mm_packus_epi16(
        _mm_packs_epi32(round(sum_lo), round(sum_hi)),
        _mm_setzero_si128(),
    )
}

#[inline(never)]
pub fn row_half_pel_h(src: &[u8], out: &mut [u8], w: usize) {
    if level() == SimdLevel::Scalar {
        return scalar::row_half_pel_h(src, out, w);
    }
    debug_assert!(src.len() >= w + 5 && out.len() >= w);
    let mut i = 0;
    unsafe {
        while i + 16 <= w {
            let l = load_h16(src, i);
            store16(
                out,
                i,
                round_pack5_x2(fir6_acc_w(l.map(widen8)), fir6_acc_w(l.map(widen8_hi))),
            );
            i += 16;
        }
        if i + 8 <= w {
            store8(out, i, round_pack5(fir6_h8(src, i)));
            i += 8;
        }
    }
    while i < w {
        out[i] = clip_u8((fir6(src, i) + 16) >> 5);
        i += 1;
    }
}

#[inline(never)]
pub fn row_half_pel_v(rows: [&[u8]; 6], out: &mut [u8], w: usize) {
    if level() == SimdLevel::Scalar {
        return scalar::row_half_pel_v(rows, out, w);
    }
    debug_assert!(rows.iter().all(|r| r.len() >= w) && out.len() >= w);
    let mut i = 0;
    unsafe {
        while i + 16 <= w {
            let l = load_v16(rows, i);
            store16(
                out,
                i,
                round_pack5_x2(fir6_acc_w(l.map(widen8)), fir6_acc_w(l.map(widen8_hi))),
            );
            i += 16;
        }
        if i + 8 <= w {
            store8(out, i, round_pack5(fir6_v8(rows, i)));
            i += 8;
        }
    }
    while i < w {
        out[i] = v_sample(&rows, i);
        i += 1;
    }
}

#[inline(never)]
pub fn row_half_pel_hv(rows: [&[u8]; 6], out: &mut [u8], w: usize) {
    if level() == SimdLevel::Scalar {
        return scalar::row_half_pel_hv(rows, out, w);
    }
    debug_assert!(rows.iter().all(|r| r.len() >= w + 5) && out.len() >= w);
    let mut i = 0;
    unsafe {
        while i + 8 <= w {
            store8(out, i, hv_vertical(&hv_stage1(&rows, i)));
            i += 8;
        }
    }
    while i < w {
        out[i] = hv_sample(&rows, i);
        i += 1;
    }
}

#[inline(never)]
pub fn row_avg_int_h(int_row: &[u8], src_h: &[u8], out: &mut [u8], w: usize) {
    if level() == SimdLevel::Scalar {
        return scalar::row_avg_int_h(int_row, src_h, out, w);
    }
    debug_assert!(int_row.len() >= w && src_h.len() >= w + 5 && out.len() >= w);
    let mut i = 0;
    unsafe {
        while i + 8 <= w {
            let hp = round_pack5(fir6_h8(src_h, i));
            store8(out, i, _mm_avg_epu8(load8(int_row, i), hp));
            i += 8;
        }
    }
    while i < w {
        let hp = clip_u8((fir6(src_h, i) + 16) >> 5);
        out[i] = avg(int_row[i], hp);
        i += 1;
    }
}

#[inline(never)]
pub fn row_avg_h_int(src_h: &[u8], int_row: &[u8], out: &mut [u8], w: usize) {
    row_avg_int_h(int_row, src_h, out, w);
}

#[inline(never)]
pub fn row_avg_int_v(int_row: &[u8], rows: [&[u8]; 6], out: &mut [u8], w: usize) {
    if level() == SimdLevel::Scalar {
        return scalar::row_avg_int_v(int_row, rows, out, w);
    }
    debug_assert!(int_row.len() >= w && rows.iter().all(|r| r.len() >= w) && out.len() >= w);
    let mut i = 0;
    unsafe {
        while i + 8 <= w {
            let vp = round_pack5(fir6_v8(rows, i));
            store8(out, i, _mm_avg_epu8(load8(int_row, i), vp));
            i += 8;
        }
    }
    while i < w {
        out[i] = avg(int_row[i], v_sample(&rows, i));
        i += 1;
    }
}

#[inline(never)]
pub fn row_avg_h_v(src_h: &[u8], rows_v: [&[u8]; 6], out: &mut [u8], w: usize) {
    if level() == SimdLevel::Scalar {
        return scalar::row_avg_h_v(src_h, rows_v, out, w);
    }
    debug_assert!(src_h.len() >= w + 5 && rows_v.iter().all(|r| r.len() >= w) && out.len() >= w);
    let mut i = 0;
    unsafe {
        while i + 8 <= w {
            let hp = round_pack5(fir6_h8(src_h, i));
            let vp = round_pack5(fir6_v8(rows_v, i));
            store8(out, i, _mm_avg_epu8(hp, vp));
            i += 8;
        }
    }
    while i < w {
        let hp = clip_u8((fir6(src_h, i) + 16) >> 5);
        out[i] = avg(hp, v_sample(&rows_v, i));
        i += 1;
    }
}

#[inline(never)]
pub fn row_avg_h_hv(src_h: &[u8], rows_hv: [&[u8]; 6], out: &mut [u8], w: usize) {
    if level() == SimdLevel::Scalar {
        return scalar::row_avg_h_hv(src_h, rows_hv, out, w);
    }
    debug_assert!(
        src_h.len() >= w + 5 && rows_hv.iter().all(|r| r.len() >= w + 5) && out.len() >= w
    );
    let mut i = 0;
    unsafe {
        while i + 8 <= w {
            let hp = round_pack5(fir6_h8(src_h, i));
            let hvp = hv_vertical(&hv_stage1(&rows_hv, i));
            store8(out, i, _mm_avg_epu8(hp, hvp));
            i += 8;
        }
    }
    while i < w {
        let hp = clip_u8((fir6(src_h, i) + 16) >> 5);
        out[i] = avg(hp, hv_sample(&rows_hv, i));
        i += 1;
    }
}

#[inline(never)]
pub fn row_avg_v_hv(rows_v: [&[u8]; 6], rows_hv: [&[u8]; 6], out: &mut [u8], w: usize) {
    if level() == SimdLevel::Scalar {
        return scalar::row_avg_v_hv(rows_v, rows_hv, out, w);
    }
    debug_assert!(
        rows_v.iter().all(|r| r.len() >= w)
            && rows_hv.iter().all(|r| r.len() >= w + 5)
            && out.len() >= w
    );
    let mut i = 0;
    unsafe {
        while i + 8 <= w {
            let vp = round_pack5(fir6_v8(rows_v, i));
            let hvp = hv_vertical(&hv_stage1(&rows_hv, i));
            store8(out, i, _mm_avg_epu8(vp, hvp));
            i += 8;
        }
    }
    while i < w {
        out[i] = avg(v_sample(&rows_v, i), hv_sample(&rows_hv, i));
        i += 1;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn chroma_bilinear_block(
    ref_plane: &[u8],
    top_off: usize,
    ref_width: usize,
    block_w: usize,
    block_h: usize,
    output: &mut [u8],
    c00: u8,
    c01: u8,
    c10: u8,
    c11: u8,
) {
    if level() >= SimdLevel::Ssse3 {
        debug_assert!(output.len() >= block_w * block_h);
        debug_assert!(ref_plane.len() > top_off + block_h * ref_width + block_w);
        unsafe {
            ssse3_chroma_bilinear_block(
                ref_plane, top_off, ref_width, block_w, block_h, output, c00, c01, c10, c11,
            )
        }
    } else {
        scalar::chroma_bilinear_block(
            ref_plane, top_off, ref_width, block_w, block_h, output, c00, c01, c10, c11,
        );
    }
}

#[allow(clippy::too_many_arguments)]
#[target_feature(enable = "ssse3")]
#[inline(never)]
unsafe fn ssse3_chroma_bilinear_block(
    ref_plane: &[u8],
    top_off: usize,
    ref_width: usize,
    block_w: usize,
    block_h: usize,
    output: &mut [u8],
    c00: u8,
    c01: u8,
    c10: u8,
    c11: u8,
) {
    let wa = _mm_set1_epi16(((c01 as i16) << 8) | c00 as i16);
    let wb = _mm_set1_epi16(((c11 as i16) << 8) | c10 as i16);
    for row in 0..block_h {
        let top_p = ref_plane.as_ptr().add(top_off + row * ref_width);
        let bot_p = top_p.add(ref_width);
        let out_p = output.as_mut_ptr().add(row * block_w);
        let mut i = 0;
        while i + 8 <= block_w {
            let t = _mm_loadl_epi64(top_p.add(i) as *const __m128i);
            let t1 = _mm_loadl_epi64(top_p.add(i + 1) as *const __m128i);
            let ta = _mm_unpacklo_epi8(t, t1);
            let b = _mm_loadl_epi64(bot_p.add(i) as *const __m128i);
            let b1 = _mm_loadl_epi64(bot_p.add(i + 1) as *const __m128i);
            let bb = _mm_unpacklo_epi8(b, b1);
            let acc = _mm_add_epi16(_mm_maddubs_epi16(ta, wa), _mm_maddubs_epi16(bb, wb));
            let res = _mm_srai_epi16(_mm_add_epi16(acc, _mm_set1_epi16(32)), 6);
            _mm_storel_epi64(out_p.add(i) as *mut __m128i, _mm_packus_epi16(res, res));
            i += 8;
        }
        while i < block_w {
            let val = c00 as i32 * *top_p.add(i) as i32
                + c01 as i32 * *top_p.add(i + 1) as i32
                + c10 as i32 * *bot_p.add(i) as i32
                + c11 as i32 * *bot_p.add(i + 1) as i32;
            *out_p.add(i) = ((val + 32) >> 6) as u8;
            i += 1;
        }
    }
}

pub fn bi_pred_avg(pred_l0: &[u8], pred_l1: &[u8], output: &mut [u8]) {
    let n = output.len().min(pred_l0.len()).min(pred_l1.len());
    let lvl = level();
    unsafe {
        if lvl >= SimdLevel::Avx512 {
            avx512_avg_bytes(pred_l0, pred_l1, output, n)
        } else if lvl >= SimdLevel::Avx2 {
            avx2_avg_bytes(pred_l0, pred_l1, output, n)
        } else if lvl >= SimdLevel::Sse2 {
            sse2_avg_bytes(pred_l0, pred_l1, output, n)
        } else {
            scalar::bi_pred_avg(pred_l0, pred_l1, output)
        }
    }
}

#[inline(always)]
unsafe fn sse_avg_tail(a: &[u8], b: &[u8], out: &mut [u8], mut i: usize, n: usize) {
    while i + 16 <= n {
        let va = _mm_loadu_si128(a.as_ptr().add(i) as *const __m128i);
        let vb = _mm_loadu_si128(b.as_ptr().add(i) as *const __m128i);
        store16(out, i, _mm_avg_epu8(va, vb));
        i += 16;
    }
    while i < n {
        out[i] = avg(a[i], b[i]);
        i += 1;
    }
}

#[target_feature(enable = "sse2")]
#[inline(never)]
unsafe fn sse2_avg_bytes(a: &[u8], b: &[u8], out: &mut [u8], n: usize) {
    sse_avg_tail(a, b, out, 0, n);
}

#[target_feature(enable = "avx2")]
#[inline(never)]
unsafe fn avx2_avg_bytes(a: &[u8], b: &[u8], out: &mut [u8], n: usize) {
    let mut i = 0;
    while i + 32 <= n {
        let va = _mm256_loadu_si256(a.as_ptr().add(i) as *const __m256i);
        let vb = _mm256_loadu_si256(b.as_ptr().add(i) as *const __m256i);
        _mm256_storeu_si256(
            out.as_mut_ptr().add(i) as *mut __m256i,
            _mm256_avg_epu8(va, vb),
        );
        i += 32;
    }
    sse_avg_tail(a, b, out, i, n);
}

#[target_feature(enable = "avx512bw,avx512vl,avx512f")]
#[inline(never)]
unsafe fn avx512_avg_bytes(a: &[u8], b: &[u8], out: &mut [u8], n: usize) {
    let mut i = 0;
    while i + 64 <= n {
        let va = _mm512_loadu_si512(a.as_ptr().add(i) as *const __m512i);
        let vb = _mm512_loadu_si512(b.as_ptr().add(i) as *const __m512i);
        _mm512_storeu_si512(
            out.as_mut_ptr().add(i) as *mut __m512i,
            _mm512_avg_epu8(va, vb),
        );
        i += 64;
    }
    sse_avg_tail(a, b, out, i, n);
}

struct Weights {
    first: i32,
    second: i32,
    round: i32,
    shift: u32,
    offset: i32,
}

impl Weights {
    fn fits(&self) -> bool {
        i16::try_from(self.first).is_ok() && i16::try_from(self.second).is_ok() && self.shift < 16
    }
}

#[inline(always)]
unsafe fn weigh8(
    first: __m128i,
    second: __m128i,
    pair: __m128i,
    round: __m128i,
    shift: __m128i,
    offset: __m128i,
) -> __m128i {
    let zero = _mm_setzero_si128();
    let first = _mm_unpacklo_epi8(first, zero);
    let second = _mm_unpacklo_epi8(second, zero);
    let low = _mm_madd_epi16(_mm_unpacklo_epi16(first, second), pair);
    let high = _mm_madd_epi16(_mm_unpackhi_epi16(first, second), pair);
    let low = _mm_add_epi32(_mm_sra_epi32(_mm_add_epi32(low, round), shift), offset);
    let high = _mm_add_epi32(_mm_sra_epi32(_mm_add_epi32(high, round), shift), offset);
    let narrow = _mm_packs_epi32(low, high);
    _mm_packus_epi16(narrow, narrow)
}

unsafe fn weigh_rows(
    first: *const u8,
    second: *const u8,
    output: *mut u8,
    count: usize,
    weights: &Weights,
) -> usize {
    if !weights.fits() || level() < SimdLevel::Sse2 {
        return 0;
    }
    let pair = _mm_set1_epi32(
        ((weights.second as i16 as u16 as i32) << 16) | (weights.first as i16 as u16 as i32),
    );
    let round = _mm_set1_epi32(weights.round);
    let shift = _mm_cvtsi32_si128(weights.shift as i32);
    let offset = _mm_set1_epi32(weights.offset);
    let mut done = 0;
    while done + 8 <= count {
        let mixed = weigh8(
            _mm_loadl_epi64(first.add(done) as *const __m128i),
            _mm_loadl_epi64(second.add(done) as *const __m128i),
            pair,
            round,
            shift,
            offset,
        );
        _mm_storel_epi64(output.add(done) as *mut __m128i, mixed);
        done += 8;
    }
    done
}

pub fn weighted_uni(pred: &mut [u8], log2_denom: u32, weight: i32, offset: i32) {
    let count = pred.len();
    let weights = Weights {
        first: weight,
        second: 0,
        round: if log2_denom > 0 && log2_denom < 16 {
            1 << (log2_denom - 1)
        } else {
            0
        },
        shift: log2_denom,
        offset,
    };
    let base = pred.as_mut_ptr();
    let done = unsafe { weigh_rows(base, base, base, count, &weights) };
    scalar::weighted_uni(&mut pred[done..], log2_denom, weight, offset);
}

#[allow(clippy::too_many_arguments)]
pub fn weighted_bi(
    pred_l0: &[u8],
    pred_l1: &[u8],
    output: &mut [u8],
    log2_denom: u32,
    w0: i32,
    o0: i32,
    w1: i32,
    o1: i32,
) {
    let count = output.len().min(pred_l0.len()).min(pred_l1.len());
    let weights = Weights {
        first: w0,
        second: w1,
        round: if log2_denom < 16 { 1 << log2_denom } else { 0 },
        shift: log2_denom.saturating_add(1),
        offset: (o0 + o1 + 1) >> 1,
    };
    let done = unsafe {
        weigh_rows(
            pred_l0.as_ptr(),
            pred_l1.as_ptr(),
            output.as_mut_ptr(),
            count,
            &weights,
        )
    };
    scalar::weighted_bi(
        &pred_l0[done..count],
        &pred_l1[done..count],
        &mut output[done..count],
        log2_denom,
        w0,
        o0,
        w1,
        o1,
    );
}

pub fn weighted_bi_implicit(pred_l0: &[u8], pred_l1: &[u8], output: &mut [u8], w0: i32, w1: i32) {
    let count = output.len().min(pred_l0.len()).min(pred_l1.len());
    let weights = Weights {
        first: w0,
        second: w1,
        round: 32,
        shift: 6,
        offset: 0,
    };
    let done = unsafe {
        weigh_rows(
            pred_l0.as_ptr(),
            pred_l1.as_ptr(),
            output.as_mut_ptr(),
            count,
            &weights,
        )
    };
    scalar::weighted_bi_implicit(
        &pred_l0[done..count],
        &pred_l1[done..count],
        &mut output[done..count],
        w0,
        w1,
    );
}
