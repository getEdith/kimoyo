use crate::dpb::{ChromaRef, DecodedPicture};
use crate::pixel::Pixel;

struct LumaView<'a> {
    y: &'a [u8],
    width: u32,
    height: u32,
}

#[inline]
fn ref_luma(pic: &LumaView<'_>, x: i32, y: i32) -> i32 {
    let cx = x.clamp(0, pic.width as i32 - 1) as usize;
    let cy = y.clamp(0, pic.height as i32 - 1) as usize;
    pic.y[cy * pic.width as usize + cx] as i32
}

#[inline]
fn ref_chroma(plane: &[u8], stride: usize, width: usize, height: usize, x: i32, y: i32) -> i32 {
    if width == 0 || height == 0 {
        return 0;
    }
    let cx = x.clamp(0, width as i32 - 1) as usize;
    let cy = y.clamp(0, height as i32 - 1) as usize;
    let idx = cy * stride + cx;
    if idx >= plane.len() {
        return 0;
    }
    plane[idx] as i32
}

#[inline(always)]
pub(crate) fn copy_row(dst: &mut [u8], src: &[u8]) {
    match src.len() {
        16 => dst[..16].copy_from_slice(&src[..16]),
        8 => dst[..8].copy_from_slice(&src[..8]),
        4 => dst[..4].copy_from_slice(&src[..4]),
        2 => dst[..2].copy_from_slice(&src[..2]),
        n => dst[..n].copy_from_slice(src),
    }
}

#[inline]
pub(crate) fn clip_u8(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

#[inline]
pub(crate) fn avg(a: u8, b: u8) -> u8 {
    ((a as u16 + b as u16 + 1) >> 1) as u8
}

#[inline(always)]
pub(crate) fn fir6(s: &[u8], i: usize) -> i32 {
    s[i] as i32 - 5 * s[i + 1] as i32 + 20 * s[i + 2] as i32 + 20 * s[i + 3] as i32
        - 5 * s[i + 4] as i32
        + s[i + 5] as i32
}

#[inline(always)]
pub(crate) fn fir6_i32(s0: i32, s1: i32, s2: i32, s3: i32, s4: i32, s5: i32) -> i32 {
    s0 - 5 * s1 + 20 * s2 + 20 * s3 - 5 * s4 + s5
}

fn half_pel_h(pic: &LumaView<'_>, x: i32, y: i32) -> u8 {
    let s = |dx: i32| ref_luma(pic, x + dx, y);
    clip_u8((s(-2) - 5 * s(-1) + 20 * s(0) + 20 * s(1) - 5 * s(2) + s(3) + 16) >> 5)
}

fn half_pel_v(pic: &LumaView<'_>, x: i32, y: i32) -> u8 {
    let s = |dy: i32| ref_luma(pic, x, y + dy);
    clip_u8((s(-2) - 5 * s(-1) + 20 * s(0) + 20 * s(1) - 5 * s(2) + s(3) + 16) >> 5)
}

fn half_pel_hv(pic: &LumaView<'_>, x: i32, y: i32) -> u8 {
    let mut h = [0i32; 6];
    for (i, dy) in (-2..=3).enumerate() {
        let s = |dx: i32| ref_luma(pic, x + dx, y + dy);
        h[i] = s(-2) - 5 * s(-1) + 20 * s(0) + 20 * s(1) - 5 * s(2) + s(3);
    }
    let val = h[0] - 5 * h[1] + 20 * h[2] + 20 * h[3] - 5 * h[4] + h[5];
    clip_u8((val + 512) >> 10)
}

fn luma_interp(pic: &LumaView<'_>, x: i32, y: i32, frac_x: i32, frac_y: i32) -> u8 {
    match (frac_x, frac_y) {
        (0, 0) => ref_luma(pic, x, y) as u8,
        (2, 0) => half_pel_h(pic, x, y),
        (0, 2) => half_pel_v(pic, x, y),
        (2, 2) => half_pel_hv(pic, x, y),
        (1, 0) => avg(ref_luma(pic, x, y) as u8, half_pel_h(pic, x, y)),
        (3, 0) => avg(half_pel_h(pic, x, y), ref_luma(pic, x + 1, y) as u8),
        (0, 1) => avg(ref_luma(pic, x, y) as u8, half_pel_v(pic, x, y)),
        (0, 3) => avg(half_pel_v(pic, x, y), ref_luma(pic, x, y + 1) as u8),
        (2, 1) => avg(half_pel_h(pic, x, y), half_pel_hv(pic, x, y)),
        (2, 3) => avg(half_pel_hv(pic, x, y), half_pel_h(pic, x, y + 1)),
        (1, 2) => avg(half_pel_v(pic, x, y), half_pel_hv(pic, x, y)),
        (3, 2) => avg(half_pel_hv(pic, x, y), half_pel_v(pic, x + 1, y)),
        (1, 1) => avg(half_pel_h(pic, x, y), half_pel_v(pic, x, y)),
        (3, 1) => avg(half_pel_h(pic, x, y), half_pel_v(pic, x + 1, y)),
        (1, 3) => avg(half_pel_v(pic, x, y), half_pel_h(pic, x, y + 1)),
        (3, 3) => avg(half_pel_v(pic, x + 1, y), half_pel_h(pic, x, y + 1)),
        _ => unreachable!(),
    }
}

#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn block_in_bounds(
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    pic_w: i32,
    pic_h: i32,
    margin_left: i32,
    margin_top: i32,
    margin_right: i32,
    margin_bottom: i32,
) -> bool {
    x - margin_left >= 0
        && y - margin_top >= 0
        && x + w + margin_right <= pic_w
        && y + h + margin_bottom <= pic_h
}

#[allow(clippy::too_many_arguments)]
pub fn luma_mc_stride(
    plane: usize,
    ref_pic: &DecodedPicture,
    x: i32,
    y: i32,
    dx: i32,
    dy: i32,
    block_w: usize,
    block_h: usize,
    output: &mut [u8],
    ref_stride: usize,
    ref_y_offset: usize,
) {
    if block_w == 0 || block_h == 0 || block_w * block_h > output.len() {
        return;
    }
    let frac_x = dx.rem_euclid(4);
    let frac_y = dy.rem_euclid(4);
    let x_int = x + (dx >> 2);
    let y_int = y + (dy >> 2);

    let pic_w = ref_pic.width as i32;
    let pic_h = if ref_stride == ref_pic.width as usize {
        ref_pic.height as i32
    } else {
        (ref_pic.height / 2) as i32
    };
    let stride = ref_stride;
    let bw = block_w as i32;
    let bh = block_h as i32;
    let last_row = (y_int + bh + 4).clamp(0, (pic_h - 1).max(0)) as usize;
    ref_pic.wait_luma(ref_y_offset + (last_row + 1) * ref_stride);
    let view = LumaView {
        y: ref_pic.sample_plane(plane),
        width: ref_pic.width,
        height: ref_pic.height,
    };
    let ref_y = &view.y[ref_y_offset..];

    let needs_h = frac_x != 0;
    let needs_v = frac_y != 0;
    let margin_l = if needs_h { 2 } else { 0 };
    let margin_r = if needs_h { 3 } else { 0 };
    let margin_t = if needs_v { 2 } else { 0 };
    let margin_b = if needs_v { 3 } else { 0 };

    let extra_r: i32 = match frac_x {
        3 => 1,
        _ => 0,
    };
    let extra_b: i32 = match frac_y {
        3 => 1,
        _ => 0,
    };

    if block_in_bounds(
        x_int,
        y_int,
        bw + extra_r,
        bh + extra_b,
        pic_w,
        pic_h,
        margin_l,
        margin_t,
        margin_r,
        margin_b,
    ) {
        luma_mc_inner(
            ref_y,
            stride,
            x_int as usize,
            y_int as usize,
            block_w,
            block_h,
            frac_x,
            frac_y,
            output,
        );
    } else if ref_y_offset > 0 || stride != ref_pic.width as usize {
        ref_pic.wait_complete();
        let full = ref_pic.sample_plane(plane);
        let field_h = pic_h as usize;
        let field_w = pic_w as usize;
        let mut field_buf = vec![0u8; field_w * field_h];
        for r in 0..field_h {
            let src_off = ref_y_offset + r * stride;
            let dst_off = r * field_w;
            for c in 0..field_w {
                if src_off + c < full.len() {
                    field_buf[dst_off + c] = full[src_off + c];
                }
            }
        }
        let field_pic = LumaView {
            y: &field_buf,
            width: field_w as u32,
            height: field_h as u32,
        };
        for row in 0..block_h {
            for col in 0..block_w {
                output[row * block_w + col] = luma_interp(
                    &field_pic,
                    x_int + col as i32,
                    y_int + row as i32,
                    frac_x,
                    frac_y,
                );
            }
        }
    } else {
        for row in 0..block_h {
            for col in 0..block_w {
                output[row * block_w + col] = luma_interp(
                    &view,
                    x_int + col as i32,
                    y_int + row as i32,
                    frac_x,
                    frac_y,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn luma_mc_inner(
    ref_y: &[u8],
    stride: usize,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    frac_x: i32,
    frac_y: i32,
    output: &mut [u8],
) {
    let row = |dy: isize, dx: isize, len: usize| -> &[u8] {
        let off = (y as isize + dy) as usize * stride + (x as isize + dx) as usize;
        &ref_y[off..off + len]
    };

    let vrows = |dx: isize, dy_base: isize, len: usize| -> [&[u8]; 6] {
        [
            row(dy_base - 2, dx, len),
            row(dy_base - 1, dx, len),
            row(dy_base, dx, len),
            row(dy_base + 1, dx, len),
            row(dy_base + 2, dx, len),
            row(dy_base + 3, dx, len),
        ]
    };

    match (frac_x, frac_y) {
        (0, 0) => {
            for r in 0..h {
                let src = row(r as isize, 0, w);
                copy_row(&mut output[r * w..(r + 1) * w], src);
            }
        }
        (2, 0) => {
            for r in 0..h {
                let src = row(r as isize, -2, w + 5);
                crate::simd::row_half_pel_h(src, &mut output[r * w..], w);
            }
        }
        (0, 2) => {
            for r in 0..h {
                let rows = vrows(0, r as isize, w);
                crate::simd::row_half_pel_v(rows, &mut output[r * w..], w);
            }
        }
        (2, 2) => {
            for r in 0..h {
                let rows = vrows(-2, r as isize, w + 5);
                crate::simd::row_half_pel_hv(rows, &mut output[r * w..], w);
            }
        }
        (1, 0) => {
            for r in 0..h {
                let int_row = row(r as isize, 0, w);
                let src_h = row(r as isize, -2, w + 5);
                crate::simd::row_avg_int_h(int_row, src_h, &mut output[r * w..], w);
            }
        }
        (3, 0) => {
            for r in 0..h {
                let int_row = row(r as isize, 1, w);
                let src_h = row(r as isize, -2, w + 5);
                crate::simd::row_avg_h_int(src_h, int_row, &mut output[r * w..], w);
            }
        }
        (0, 1) => {
            for r in 0..h {
                let int_row = row(r as isize, 0, w);
                let rows = vrows(0, r as isize, w);
                crate::simd::row_avg_int_v(int_row, rows, &mut output[r * w..], w);
            }
        }
        (0, 3) => {
            for r in 0..h {
                let int_row = row(r as isize + 1, 0, w);
                let rows = vrows(0, r as isize, w);
                crate::simd::row_avg_int_v(int_row, rows, &mut output[r * w..], w);
            }
        }
        (2, 1) => {
            for r in 0..h {
                let src_h = row(r as isize, -2, w + 5);
                let rows_hv = vrows(-2, r as isize, w + 5);
                crate::simd::row_avg_h_hv(src_h, rows_hv, &mut output[r * w..], w);
            }
        }
        (2, 3) => {
            for r in 0..h {
                let src_h = row(r as isize + 1, -2, w + 5);
                let rows_hv = vrows(-2, r as isize, w + 5);
                crate::simd::row_avg_h_hv(src_h, rows_hv, &mut output[r * w..], w);
            }
        }
        (1, 2) => {
            for r in 0..h {
                let rows_v = vrows(0, r as isize, w);
                let rows_hv = vrows(-2, r as isize, w + 5);
                crate::simd::row_avg_v_hv(rows_v, rows_hv, &mut output[r * w..], w);
            }
        }
        (3, 2) => {
            for r in 0..h {
                let rows_v = vrows(1, r as isize, w);
                let rows_hv = vrows(-2, r as isize, w + 5);
                crate::simd::row_avg_v_hv(rows_v, rows_hv, &mut output[r * w..], w);
            }
        }
        (1, 1) => {
            for r in 0..h {
                let src_h = row(r as isize, -2, w + 5);
                let rows_v = vrows(0, r as isize, w);
                crate::simd::row_avg_h_v(src_h, rows_v, &mut output[r * w..], w);
            }
        }
        (3, 1) => {
            for r in 0..h {
                let src_h = row(r as isize, -2, w + 5);
                let rows_v = vrows(1, r as isize, w);
                crate::simd::row_avg_h_v(src_h, rows_v, &mut output[r * w..], w);
            }
        }
        (1, 3) => {
            for r in 0..h {
                let src_h = row(r as isize + 1, -2, w + 5);
                let rows_v = vrows(0, r as isize, w);
                crate::simd::row_avg_h_v(src_h, rows_v, &mut output[r * w..], w);
            }
        }
        (3, 3) => {
            for r in 0..h {
                let src_h = row(r as isize + 1, -2, w + 5);
                let rows_v = vrows(1, r as isize, w);
                crate::simd::row_avg_h_v(src_h, rows_v, &mut output[r * w..], w);
            }
        }
        _ => unreachable!(),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn chroma_mc(
    ref_plane: ChromaRef<'_>,
    ref_width: usize,
    ref_height: usize,
    x: i32,
    y: i32,
    dx: i32,
    dy: i32,
    block_w: usize,
    block_h: usize,
    output: &mut [u8],
) {
    let ChromaRef { pic, plane, offset } = ref_plane;
    if ref_width > 0 && block_w > 0 && block_h > 0 {
        let pic_width = (pic.width / 2) as usize;
        let avail_rows = (pic.chroma_len().saturating_sub(offset)
            + ref_width.saturating_sub(pic_width))
            / ref_width;
        let eff_h = ref_height.min(avail_rows).max(1) as i32;
        let y_int = y + (dy >> 3);
        let last_row = (y_int + block_h as i32 + 2).clamp(0, eff_h - 1) as usize;
        pic.wait_chroma(offset + (last_row + 1) * ref_width);
    }
    let data = pic.chroma(plane);
    let data = data.get(offset..).unwrap_or(&[]);
    let pic_width = (pic.width / 2) as usize;
    chroma_mc_strided(
        data, ref_width, pic_width, ref_height, x, y, dx, dy, block_w, block_h, output,
    );
}

#[allow(clippy::too_many_arguments)]
fn chroma_mc_strided(
    ref_plane: &[u8],
    ref_width: usize,
    pic_width: usize,
    ref_height: usize,
    x: i32,
    y: i32,
    dx: i32,
    dy: i32,
    block_w: usize,
    block_h: usize,
    output: &mut [u8],
) {
    if block_w == 0 || block_h == 0 || block_w * block_h > output.len() {
        return;
    }
    let ref_height =
        match (ref_plane.len() + ref_width.saturating_sub(pic_width)).checked_div(ref_width) {
            Some(rows) => ref_height.min(rows),
            None => ref_height,
        };
    let frac_x = dx.rem_euclid(8);
    let frac_y = dy.rem_euclid(8);
    let x_int = x + (dx >> 3);
    let y_int = y + (dy >> 3);

    if frac_x == 0 && frac_y == 0 {
        let w = pic_width as i32;
        let h = ref_height as i32;
        if x_int >= 0
            && y_int >= 0
            && x_int + block_w as i32 <= w
            && y_int + block_h as i32 <= h
            && (y_int as usize + block_h) * ref_width <= ref_plane.len()
        {
            let mut src_off = y_int as usize * ref_width + x_int as usize;
            for row in 0..block_h {
                if src_off + block_w > ref_plane.len() {
                    return;
                }
                copy_row(
                    &mut output[row * block_w..(row + 1) * block_w],
                    &ref_plane[src_off..src_off + block_w],
                );
                src_off += ref_width;
            }
        } else {
            for row in 0..block_h {
                for col in 0..block_w {
                    output[row * block_w + col] = ref_chroma(
                        ref_plane,
                        ref_width,
                        pic_width,
                        ref_height,
                        x_int + col as i32,
                        y_int + row as i32,
                    ) as u8;
                }
            }
        }
        return;
    }

    let w_i32 = pic_width as i32;
    let h_i32 = ref_height as i32;
    let in_bounds = x_int >= 0
        && y_int >= 0
        && (x_int + block_w as i32) < w_i32
        && (y_int + block_h as i32) < h_i32;

    if in_bounds {
        let c00 = ((8 - frac_x) * (8 - frac_y)) as u8;
        let c01 = (frac_x * (8 - frac_y)) as u8;
        let c10 = ((8 - frac_x) * frac_y) as u8;
        let c11 = (frac_x * frac_y) as u8;

        let x_u = x_int as usize;
        let y_u = y_int as usize;
        let top_off = y_u * ref_width + x_u;

        let last_idx = top_off + block_h * ref_width + block_w;
        if last_idx >= ref_plane.len() {
            return;
        }

        crate::simd::chroma_bilinear_block(
            ref_plane, top_off, ref_width, block_w, block_h, output, c00, c01, c10, c11,
        );
        return;
    }

    for row in 0..block_h {
        for col in 0..block_w {
            let xf = x_int + col as i32;
            let yf = y_int + row as i32;
            let a = ref_chroma(ref_plane, ref_width, pic_width, ref_height, xf, yf);
            let b = ref_chroma(ref_plane, ref_width, pic_width, ref_height, xf + 1, yf);
            let c = ref_chroma(ref_plane, ref_width, pic_width, ref_height, xf, yf + 1);
            let d = ref_chroma(ref_plane, ref_width, pic_width, ref_height, xf + 1, yf + 1);

            let val = (8 - frac_x) * (8 - frac_y) * a
                + frac_x * (8 - frac_y) * b
                + (8 - frac_x) * frac_y * c
                + frac_x * frac_y * d;
            output[row * block_w + col] = ((val + 32) >> 6) as u8;
        }
    }
}

pub fn bi_pred_avg(pred_l0: &[u8], pred_l1: &[u8], output: &mut [u8]) {
    crate::simd::bi_pred_avg(pred_l0, pred_l1, output);
}

pub fn weighted_uni(pred: &mut [u8], log2_denom: u32, weight: i32, offset: i32) {
    crate::simd::weighted_uni(pred, log2_denom, weight, offset);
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
    crate::simd::weighted_bi(pred_l0, pred_l1, output, log2_denom, w0, o0, w1, o1);
}

pub fn weighted_bi_implicit(pred_l0: &[u8], pred_l1: &[u8], output: &mut [u8], w0: i32, w1: i32) {
    crate::simd::weighted_bi_implicit(pred_l0, pred_l1, output, w0, w1);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn luma_mc_px<P: Pixel>(
    plane: usize,
    ref_pic: &DecodedPicture,
    x: i32,
    y: i32,
    dx: i32,
    dy: i32,
    block_w: usize,
    block_h: usize,
    output: &mut [P],
    ref_stride: usize,
    ref_y_offset: usize,
) {
    const WN: usize = 21;
    if block_w == 0 || block_h == 0 || block_w > 16 || block_h > 16 {
        return;
    }
    if block_w * block_h > output.len() {
        return;
    }
    let (fx, fy) = (dx & 3, dy & 3);
    let (xi, yi) = (x + (dx >> 2), y + (dy >> 2));
    let pic_w = ref_pic.width as i32;
    let pic_h = if ref_stride == ref_pic.width as usize {
        ref_pic.height as i32
    } else {
        (ref_pic.height / 2) as i32
    };
    let last_row = (yi + block_h as i32 + 3).clamp(0, (pic_h - 1).max(0)) as usize;
    ref_pic.wait_luma((ref_y_offset + (last_row + 1) * ref_stride) * P::BYTES);
    let plane = ref_pic.sample_plane(plane);
    let (ww, wh) = (block_w + 5, block_h + 5);
    let mut win = [0i32; WN * WN];
    let (x0, y0) = (xi - 2, yi - 2);
    let inside = x0 >= 0 && y0 >= 0 && x0 + ww as i32 <= pic_w && y0 + wh as i32 <= pic_h;
    let end = ref_y_offset
        + (y0 + wh as i32 - 1).max(0) as usize * ref_stride
        + (x0 + ww as i32).max(0) as usize;
    if inside && end * P::BYTES <= plane.len() {
        let mut row = [P::default(); WN];
        for r in 0..wh {
            let o = ref_y_offset + (y0 as usize + r) * ref_stride + x0 as usize;
            P::load_row(plane, o, &mut row[..ww]);
            for c in 0..ww {
                win[r * WN + c] = row[c].to_i32();
            }
        }
    } else {
        for r in 0..wh {
            let yy = (y0 + r as i32).clamp(0, pic_h - 1) as usize;
            for c in 0..ww {
                let xx = (x0 + c as i32).clamp(0, pic_w - 1) as usize;
                let i = ref_y_offset + yy * ref_stride + xx;
                win[r * WN + c] = if (i + 1) * P::BYTES <= plane.len() {
                    P::load(plane, i).to_i32()
                } else {
                    0
                };
            }
        }
    }
    let tap =
        |a: i32, b: i32, c: i32, d: i32, e: i32, f: i32| a - 5 * b + 20 * c + 20 * d - 5 * e + f;
    let clip = |v: i32| v.clamp(0, P::MAX);
    let avg = |a: i32, b: i32| (a + b + 1) >> 1;
    let g = |c: usize, r: usize| win[(r + 2) * WN + c + 2];
    let mut h1 = [0i32; WN * 16];
    if fx != 0 {
        for r in 0..wh {
            let w = &win[r * WN..];
            for c in 0..block_w {
                h1[r * 16 + c] = tap(w[c], w[c + 1], w[c + 2], w[c + 3], w[c + 4], w[c + 5]);
            }
        }
    }
    let mut hv = [0i32; 16 * 17];
    if fy != 0 && fx != 2 {
        for r in 0..block_h {
            for c in 0..=block_w {
                let k = |rr: usize| win[(r + rr) * WN + c + 2];
                hv[r * 17 + c] = clip((tap(k(0), k(1), k(2), k(3), k(4), k(5)) + 16) >> 5);
            }
        }
    }
    let b = |c: usize, r: usize| clip((h1[(r + 2) * 16 + c] + 16) >> 5);
    let h = |c: usize, r: usize| hv[r * 17 + c];
    let j = |c: usize, r: usize| {
        let k = |rr: usize| h1[(r + rr) * 16 + c];
        clip((tap(k(0), k(1), k(2), k(3), k(4), k(5)) + 512) >> 10)
    };
    for r in 0..block_h {
        let out = &mut output[r * block_w..(r + 1) * block_w];
        for (c, o) in out.iter_mut().enumerate() {
            let v = match (fx, fy) {
                (0, 0) => g(c, r),
                (1, 0) => avg(g(c, r), b(c, r)),
                (2, 0) => b(c, r),
                (3, 0) => avg(g(c + 1, r), b(c, r)),
                (0, 1) => avg(g(c, r), h(c, r)),
                (0, 2) => h(c, r),
                (0, 3) => avg(g(c, r + 1), h(c, r)),
                (1, 1) => avg(b(c, r), h(c, r)),
                (3, 1) => avg(b(c, r), h(c + 1, r)),
                (1, 3) => avg(h(c, r), b(c, r + 1)),
                (3, 3) => avg(h(c + 1, r), b(c, r + 1)),
                (2, 1) => avg(b(c, r), j(c, r)),
                (2, 3) => avg(j(c, r), b(c, r + 1)),
                (1, 2) => avg(h(c, r), j(c, r)),
                (3, 2) => avg(j(c, r), h(c + 1, r)),
                _ => j(c, r),
            };
            *o = P::from_i32(v);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn chroma_mc_px<P: Pixel>(
    ref_plane: ChromaRef<'_>,
    ref_width: usize,
    ref_height: usize,
    x: i32,
    y: i32,
    dx: i32,
    dy: i32,
    block_w: usize,
    block_h: usize,
    output: &mut [P],
) {
    let ChromaRef { pic, plane, offset } = ref_plane;
    if ref_width == 0 || block_w == 0 || block_h == 0 || block_w * block_h > output.len() {
        return;
    }
    let pic_width = (pic.width / 2) as usize;
    let len = pic.chroma_len() / P::BYTES;
    let avail_rows = (len.saturating_sub(offset) + ref_width.saturating_sub(pic_width)) / ref_width;
    let eff_h = ref_height.min(avail_rows).max(1) as i32;
    let (fx, fy) = (dx & 7, dy & 7);
    let (xi, yi) = (x + (dx >> 3), y + (dy >> 3));
    let last_row = (yi + block_h as i32 + 2).clamp(0, eff_h - 1) as usize;
    pic.wait_chroma((offset + (last_row + 1) * ref_width) * P::BYTES);
    let data = pic.chroma(plane);
    let g = |xx: i32, yy: i32| -> i32 {
        let xx = xx.clamp(0, pic_width as i32 - 1) as usize;
        let yy = yy.clamp(0, eff_h - 1) as usize;
        let i = offset + yy * ref_width + xx;
        if (i + 1) * P::BYTES <= data.len() {
            P::load(data, i).to_i32()
        } else {
            0
        }
    };
    let (w00, w01, w10, w11) = ((8 - fx) * (8 - fy), fx * (8 - fy), (8 - fx) * fy, fx * fy);
    for r in 0..block_h {
        for c in 0..block_w {
            let (x, y) = (xi + c as i32, yi + r as i32);
            let v = w00 * g(x, y) + w01 * g(x + 1, y) + w10 * g(x, y + 1) + w11 * g(x + 1, y + 1);
            output[r * block_w + c] = P::from_i32((v + 32) >> 6);
        }
    }
}

pub(crate) fn weighted_uni_px<P: Pixel>(pred: &mut [P], log2_denom: u32, weight: i32, offset: i32) {
    let o = offset << (P::BIT_DEPTH - 8);
    for p in pred.iter_mut() {
        let v = p.to_i32() * weight;
        let v = if log2_denom >= 1 {
            ((v + (1 << (log2_denom - 1))) >> log2_denom) + o
        } else {
            v + o
        };
        *p = P::clip(v);
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn weighted_bi_px<P: Pixel>(
    a: &[P],
    b: &[P],
    out: &mut [P],
    log2_denom: u32,
    w0: i32,
    o0: i32,
    w1: i32,
    o1: i32,
) {
    let shift = P::BIT_DEPTH - 8;
    let o = ((o0 << shift) + (o1 << shift) + 1) >> 1;
    for (r, (&p, &q)) in out.iter_mut().zip(a.iter().zip(b)) {
        let v = (p.to_i32() * w0 + q.to_i32() * w1 + (1 << log2_denom)) >> (log2_denom + 1);
        *r = P::clip(v + o);
    }
}

pub(crate) fn weighted_bi_implicit_px<P: Pixel>(a: &[P], b: &[P], out: &mut [P], w0: i32, w1: i32) {
    for (r, (&p, &q)) in out.iter_mut().zip(a.iter().zip(b)) {
        *r = P::clip((p.to_i32() * w0 + q.to_i32() * w1 + 32) >> 6);
    }
}

pub(crate) fn bi_pred_avg_px<P: Pixel>(a: &[P], b: &[P], out: &mut [P]) {
    for (r, (&p, &q)) in out.iter_mut().zip(a.iter().zip(b)) {
        *r = P::from_i32((p.to_i32() + q.to_i32() + 1) >> 1);
    }
}
