use super::decoder::Frame;
use super::pixel::Pixel;
use super::slice::SliceHeader;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum MbType {
    #[default]
    Intra,
    Ipcm,
    Inter,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SliceDeblock {
    pub disable_deblocking_filter_idc: u32,
    pub slice_alpha_c0_offset_div2: i32,
    pub slice_beta_offset_div2: i32,
}

#[derive(Clone, Default)]
pub struct MbInfo {
    pub mb_type: MbType,
    pub qp_y: i32,
    pub mv_l0: [[i16; 2]; 16],
    pub mv_l1: [[i16; 2]; 16],
    pub ref_idx_l0: [i8; 16],
    pub ref_idx_l1: [i8; 16],
    pub ref_poc_l0: [i32; 16],
    pub ref_poc_l1: [i32; 16],
    pub nnz: [bool; 16],
    pub list_count: u8,
    pub is_8x8dct: bool,
    pub uniform_motion: bool,
}

#[rustfmt::skip]
const ALPHA_TABLE: [i32; 52] = [
     0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,
     4,  4,  5,  6,  7,  8,  9, 10, 12, 13, 15, 17, 20, 22, 25, 28,
    32, 36, 40, 45, 50, 56, 63, 71, 80, 90,101,113,127,144,162,182,
   203,226,255,255,
];

#[rustfmt::skip]
const BETA_TABLE: [i32; 52] = [
     0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,
     2,  2,  2,  3,  3,  3,  3,  4,  4,  4,  6,  6,  7,  7,  8,  8,
     9,  9, 10, 10, 11, 11, 12, 12, 13, 13, 14, 14, 15, 15, 16, 16,
    17, 17, 18, 18,
];

#[rustfmt::skip]
const TC0_TABLE: [[i32; 3]; 52] = [
    [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 0],
    [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 0],
    [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 1],
    [ 0, 0, 1], [ 0, 0, 1], [ 0, 0, 1], [ 0, 1, 1], [ 0, 1, 1], [ 1, 1, 1],
    [ 1, 1, 1], [ 1, 1, 1], [ 1, 1, 1], [ 1, 1, 2], [ 1, 1, 2], [ 1, 1, 2],
    [ 1, 1, 2], [ 1, 2, 3], [ 1, 2, 3], [ 2, 2, 3], [ 2, 2, 4], [ 2, 3, 4],
    [ 2, 3, 4], [ 3, 3, 5], [ 3, 4, 6], [ 3, 4, 6], [ 4, 5, 7], [ 4, 5, 8],
    [ 4, 6, 9], [ 5, 7,10], [ 6, 8,11], [ 6, 8,13], [ 7,10,14], [ 8,11,16],
    [ 9,12,18], [10,13,20], [11,15,23], [13,17,25],
];

pub fn filter_frame(
    frame: &mut Frame,
    mb_info: &[MbInfo],
    mb_width: usize,
    _mb_height: usize,
    header: &SliceHeader,
    chroma_qp_index_offset: i32,
) {
    filter_frame_params(
        frame,
        mb_info,
        mb_width,
        header.disable_deblocking_filter_idc,
        header.slice_alpha_c0_offset_div2,
        header.slice_beta_offset_div2,
        chroma_qp_index_offset,
    );
}

#[allow(clippy::needless_range_loop)]
pub fn filter_frame_params(
    frame: &mut Frame,
    mb_info: &[MbInfo],
    mb_width: usize,
    disable_deblocking_filter_idc: u32,
    slice_alpha_c0_offset_div2: i32,
    slice_beta_offset_div2: i32,
    chroma_qp_index_offset: i32,
) {
    filter_frame_inner(
        frame,
        mb_info,
        mb_width,
        &vec![0; mb_info.len()],
        &[SliceDeblock {
            disable_deblocking_filter_idc,
            slice_alpha_c0_offset_div2,
            slice_beta_offset_div2,
        }],
        chroma_qp_index_offset,
        chroma_qp_index_offset,
        Interlace::default(),
        0..mb_info.len(),
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn filter_frame_mbaff(
    frame: &mut Frame,
    mb_info: &[MbInfo],
    mb_width: usize,
    mb_slice_id: &[u16],
    slices: &[SliceDeblock],
    chroma_qp_index_offset: i32,
    second_chroma_qp_index_offset: i32,
    interlace: Interlace,
) {
    filter_frame_inner(
        frame,
        mb_info,
        mb_width,
        mb_slice_id,
        slices,
        chroma_qp_index_offset,
        second_chroma_qp_index_offset,
        interlace,
        0..mb_info.len(),
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn filter_mb_range(
    frame: &mut Frame,
    mb_info: &[MbInfo],
    mb_width: usize,
    mb_slice_id: &[u16],
    slices: &[SliceDeblock],
    chroma_qp_index_offset: i32,
    second_chroma_qp_index_offset: i32,
    interlace: Interlace,
    mbs: core::ops::Range<usize>,
) {
    filter_frame_inner(
        frame,
        mb_info,
        mb_width,
        mb_slice_id,
        slices,
        chroma_qp_index_offset,
        second_chroma_qp_index_offset,
        interlace,
        mbs,
    );
}

#[allow(clippy::too_many_arguments)]
fn filter_frame_inner(
    frame: &mut Frame,
    mb_info: &[MbInfo],
    mb_width: usize,
    mb_slice_id: &[u16],
    slices: &[SliceDeblock],
    chroma_qp_index_offset: i32,
    second_chroma_qp_index_offset: i32,
    interlace: Interlace,
    mbs: core::ops::Range<usize>,
) {
    if frame.bit_depth > 8 {
        filter_frame_inner_px::<u16>(
            frame,
            mb_info,
            mb_width,
            mb_slice_id,
            slices,
            chroma_qp_index_offset,
            second_chroma_qp_index_offset,
            interlace,
            mbs,
        )
    } else {
        filter_frame_inner_px::<u8>(
            frame,
            mb_info,
            mb_width,
            mb_slice_id,
            slices,
            chroma_qp_index_offset,
            second_chroma_qp_index_offset,
            interlace,
            mbs,
        )
    }
}

#[allow(clippy::needless_range_loop, clippy::too_many_arguments)]
fn filter_frame_inner_px<P: Pixel>(
    frame: &mut Frame,
    mb_info: &[MbInfo],
    mb_width: usize,
    mb_slice_id: &[u16],
    slices: &[SliceDeblock],
    chroma_qp_index_offset: i32,
    second_chroma_qp_index_offset: i32,
    interlace: Interlace,
    mbs: core::ops::Range<usize>,
) {
    if let Some(mb_field) = interlace.mbaff_field {
        for m in mbs.start..mbs.end.min(mb_info.len()) {
            filter_mb_mbaff::<P>(
                frame,
                mb_info,
                mb_width,
                mb_slice_id,
                slices,
                [chroma_qp_index_offset, second_chroma_qp_index_offset],
                mb_field,
                m,
            );
        }
        return;
    }
    let mvy_limit = if interlace.field_pic { 2 } else { 4 };
    let stride_y = mb_width * 16;
    let stride_c = mb_width * 8;
    let c422 = frame.chroma_format == super::decoder::ChromaFormat::Yuv422;
    let c444 = frame.chroma_format == super::decoder::ChromaFormat::Yuv444;
    let sy = frame.chroma_format.shift_y() as usize;

    for mb_idx in mbs.start..mbs.end.min(mb_info.len()) {
        let (mb_col, mb_row) = (mb_idx % mb_width, mb_idx / mb_width);
        let (mb_x, mb_y) = (mb_col * 16, mb_row * 16);
        let mb_q = &mb_info[mb_idx];

        let slice_id = mb_slice_id.get(mb_idx).copied().unwrap_or(0);
        let slice = slices
            .get(usize::from(slice_id))
            .or(slices.last())
            .copied()
            .unwrap_or_default();
        if slice.disable_deblocking_filter_idc == 1 {
            continue;
        }
        let filter_offset_a = slice.slice_alpha_c0_offset_div2.wrapping_mul(2);
        let filter_offset_b = slice.slice_beta_offset_div2.wrapping_mul(2);
        let other_slice = |neighbour: usize| {
            slice.disable_deblocking_filter_idc == 2
                && mb_slice_id.get(neighbour).copied().unwrap_or(slice_id) != slice_id
        };

        for edge in 0..4 {
            let edge_x = mb_x + edge * 4;
            if edge == 0 && mb_col == 0 {
                continue;
            }

            let is_mb_edge = edge == 0;

            if !is_mb_edge && (edge & 1) != 0 && mb_q.is_8x8dct {
                continue;
            }

            let left_mb_idx = if is_mb_edge { mb_idx - 1 } else { mb_idx };
            if is_mb_edge && other_slice(left_mb_idx) {
                continue;
            }
            let mb_p = &mb_info[left_mb_idx];
            let mut seg_bs = [0i32; 4];
            for seg in 0..4 {
                let blk_q = blk_idx(edge, seg);
                let blk_p = if is_mb_edge {
                    blk_idx(3, seg)
                } else {
                    blk_idx(edge - 1, seg)
                };
                let intra_bs = if is_mb_edge { 4 } else { 3 };
                seg_bs[seg] = if !is_mb_edge && mb_q.uniform_motion {
                    derive_bs_same_motion(mb_q, blk_p, blk_q, intra_bs)
                } else {
                    derive_bs(mb_p, mb_q, blk_p, blk_q, intra_bs, mvy_limit)
                };
            }
            if seg_bs == [0; 4] {
                continue;
            }

            let qp_q = mb_q.qp_y;
            let qp_p = mb_p.qp_y;
            let qp_avg = (qp_p.wrapping_add(qp_q).wrapping_add(1)) >> 1;
            let index_a = (qp_avg + filter_offset_a).clamp(0, 51) as usize;
            let index_b = (qp_avg + filter_offset_b).clamp(0, 51) as usize;
            let alpha = scaled_alpha::<P>(index_a);
            let beta = scaled_beta::<P>(index_b);

            let chroma_params = |offset: i32| {
                let qp_c_avg = (super::residual::chroma_qp_bd(qp_p, offset, P::QP_BD_OFFSET)
                    + super::residual::chroma_qp_bd(qp_q, offset, P::QP_BD_OFFSET)
                    + 1)
                    >> 1;
                let c_index_a = (qp_c_avg + filter_offset_a).clamp(0, 51) as usize;
                let c_index_b = (qp_c_avg + filter_offset_b).clamp(0, 51) as usize;
                (
                    c_index_a,
                    scaled_alpha::<P>(c_index_a),
                    scaled_beta::<P>(c_index_b),
                )
            };
            let cb = chroma_params(chroma_qp_index_offset);
            let cr = chroma_params(second_chroma_qp_index_offset);

            let lp = LineParams::new::<P>(16, index_a, |i| seg_bs[i / 4]);
            filter_v_lines::<P>(
                &mut frame.y,
                stride_y,
                edge_x,
                mb_y,
                16,
                &lp,
                (alpha, beta),
                true,
            );

            if c444 {
                for (plane, (c_index_a, c_alpha, c_beta)) in
                    [(&mut frame.u, cb), (&mut frame.v, cr)]
                {
                    let lp = LineParams::new::<P>(16, c_index_a, |i| seg_bs[i / 4]);
                    filter_v_lines::<P>(
                        plane,
                        stride_y,
                        edge_x,
                        mb_y,
                        16,
                        &lp,
                        (c_alpha, c_beta),
                        true,
                    );
                }
            } else if edge % 2 == 0 {
                let c_edge_x = mb_col * 8 + (edge / 2) * 4;
                let rows = 16 >> sy;
                for (plane, (c_index_a, c_alpha, c_beta)) in
                    [(&mut frame.u, cb), (&mut frame.v, cr)]
                {
                    let lp = LineParams::new::<P>(rows, c_index_a, |i| seg_bs[(i << sy) / 4]);
                    filter_v_lines::<P>(
                        plane,
                        stride_c,
                        c_edge_x,
                        mb_y >> sy,
                        rows,
                        &lp,
                        (c_alpha, c_beta),
                        false,
                    );
                }
            }
        }

        for edge in 0..4 {
            let edge_y = mb_y + edge * 4;

            let is_mb_edge = edge == 0;

            if is_mb_edge && mb_row == 0 {
                continue;
            }

            let skip_luma = !is_mb_edge && (edge & 1) != 0 && mb_q.is_8x8dct;
            if skip_luma && !c422 {
                continue;
            }

            let above_mb_idx = if is_mb_edge {
                mb_idx - mb_width
            } else {
                mb_idx
            };
            if is_mb_edge && other_slice(above_mb_idx) {
                continue;
            }
            let mb_p = &mb_info[above_mb_idx];
            let mut seg_bs = [0i32; 4];
            for seg in 0..4 {
                let blk_q = blk_idx(seg, edge);
                let blk_p = if is_mb_edge {
                    blk_idx(seg, 3)
                } else {
                    blk_idx(seg, edge - 1)
                };
                let intra_bs = if is_mb_edge && !interlace.field_pic {
                    4
                } else {
                    3
                };
                seg_bs[seg] = if !is_mb_edge && mb_q.uniform_motion {
                    derive_bs_same_motion(mb_q, blk_p, blk_q, intra_bs)
                } else {
                    derive_bs(mb_p, mb_q, blk_p, blk_q, intra_bs, mvy_limit)
                };
            }

            if seg_bs == [0; 4] {
                continue;
            }

            let qp_q = mb_q.qp_y;
            let qp_p = mb_p.qp_y;
            let qp_avg = (qp_p.wrapping_add(qp_q).wrapping_add(1)) >> 1;
            let index_a = (qp_avg + filter_offset_a).clamp(0, 51) as usize;
            let index_b = (qp_avg + filter_offset_b).clamp(0, 51) as usize;
            let alpha = scaled_alpha::<P>(index_a);
            let beta = scaled_beta::<P>(index_b);

            let chroma_params = |offset: i32| {
                let qp_c_avg = (super::residual::chroma_qp_bd(qp_p, offset, P::QP_BD_OFFSET)
                    + super::residual::chroma_qp_bd(qp_q, offset, P::QP_BD_OFFSET)
                    + 1)
                    >> 1;
                let c_index_a = (qp_c_avg + filter_offset_a).clamp(0, 51) as usize;
                let c_index_b = (qp_c_avg + filter_offset_b).clamp(0, 51) as usize;
                (
                    c_index_a,
                    scaled_alpha::<P>(c_index_a),
                    scaled_beta::<P>(c_index_b),
                )
            };
            let cb = chroma_params(chroma_qp_index_offset);
            let cr = chroma_params(second_chroma_qp_index_offset);

            if !skip_luma {
                let lp = LineParams::new::<P>(16, index_a, |i| seg_bs[i / 4]);
                let off = edge_y * stride_y + mb_x;
                filter_h_lines::<P>(&mut frame.y, off, stride_y, 16, &lp, (alpha, beta), true);
            }

            if c444 {
                let off = edge_y * stride_y + mb_x;
                for (plane, (c_index_a, c_alpha, c_beta)) in
                    [(&mut frame.u, cb), (&mut frame.v, cr)]
                {
                    let lp = LineParams::new::<P>(16, c_index_a, |i| seg_bs[i / 4]);
                    filter_h_lines::<P>(plane, off, stride_y, 16, &lp, (c_alpha, c_beta), true);
                }
            } else if c422 || edge % 2 == 0 {
                let c_edge_y = (mb_y >> sy) + (edge >> sy) * 4;
                let off = c_edge_y * stride_c + mb_x / 2;
                for (plane, (c_index_a, c_alpha, c_beta)) in
                    [(&mut frame.u, cb), (&mut frame.v, cr)]
                {
                    let lp = LineParams::new::<P>(8, c_index_a, |i| seg_bs[i / 2]);
                    filter_h_lines::<P>(plane, off, stride_c, 8, &lp, (c_alpha, c_beta), false);
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Interlace<'a> {
    pub(crate) mbaff_field: Option<&'a [bool]>,
    pub(crate) field_pic: bool,
}

#[inline(always)]
fn scaled_alpha<P: Pixel>(index_a: usize) -> i32 {
    ALPHA_TABLE[index_a] << (P::BIT_DEPTH - 8)
}

#[inline(always)]
fn scaled_beta<P: Pixel>(index_b: usize) -> i32 {
    BETA_TABLE[index_b] << (P::BIT_DEPTH - 8)
}

#[inline(always)]
fn scaled_tc0<P: Pixel>(index_a: usize, bs_minus1: usize) -> i32 {
    TC0_TABLE[index_a][bs_minus1] << (P::BIT_DEPTH - 8)
}

#[inline]
fn is_intra(mb: &MbInfo) -> bool {
    mb.mb_type == MbType::Intra || mb.mb_type == MbType::Ipcm
}

#[derive(Clone, Copy)]
struct MbGeom {
    x0: usize,
    y0: usize,
    ls: usize,
    cx0: usize,
    cy0: usize,
    cls: usize,
}

impl MbGeom {
    fn mbaff(mb_idx: usize, mb_width: usize, field: bool, (sx, sy): (usize, usize)) -> Self {
        let (stride_y, stride_c) = (mb_width * 16, (mb_width * 16) >> sx);
        let (cw, ch) = (16 >> sx, 16 >> sy);
        let pair = mb_idx / 2;
        let (col, prow, bottom) = (pair % mb_width, pair / mb_width, mb_idx % 2);
        if field {
            MbGeom {
                x0: bottom * stride_y + col * 16,
                y0: prow * 16,
                ls: 2 * stride_y,
                cx0: bottom * stride_c + col * cw,
                cy0: prow * ch,
                cls: 2 * stride_c,
            }
        } else {
            MbGeom {
                x0: col * 16,
                y0: prow * 32 + 16 * bottom,
                ls: stride_y,
                cx0: col * cw,
                cy0: prow * 2 * ch + ch * bottom,
                cls: stride_c,
            }
        }
    }
}

#[derive(Clone, Copy)]
struct EdgeQp {
    luma: (usize, i32, i32),
    chroma: [(usize, i32, i32); 2],
}

impl EdgeQp {
    fn new<P: Pixel>(qp_p: i32, qp_q: i32, off_a: i32, off_b: i32, cqp_offset: [i32; 2]) -> Self {
        let params = |qp: i32| {
            let index_a = (qp + off_a).clamp(0, 51) as usize;
            let index_b = (qp + off_b).clamp(0, 51) as usize;
            (
                index_a,
                scaled_alpha::<P>(index_a),
                scaled_beta::<P>(index_b),
            )
        };
        let chroma = cqp_offset.map(|o| {
            params(
                (super::residual::chroma_qp_bd(qp_p, o, P::QP_BD_OFFSET)
                    + super::residual::chroma_qp_bd(qp_q, o, P::QP_BD_OFFSET)
                    + 1)
                    >> 1,
            )
        });
        EdgeQp {
            luma: params((qp_p.wrapping_add(qp_q).wrapping_add(1)) >> 1),
            chroma,
        }
    }
}

#[inline]
fn tc0_for<P: Pixel>(index_a: usize, bs: i32) -> i32 {
    if bs < 4 {
        scaled_tc0::<P>(index_a, (bs - 1) as usize)
    } else {
        0
    }
}

fn filter_v_edge<P: Pixel>(frame: &mut Frame, g: MbGeom, ex: usize, bs: [i32; 4], qp: EdgeQp) {
    let (index_a, alpha, beta) = qp.luma;
    for (seg, &b) in bs.iter().enumerate() {
        if b != 0 {
            let tc0 = tc0_for::<P>(index_a, b);
            filter_edge_v::<P>(
                &mut frame.y,
                g.ls,
                g.x0 + ex,
                g.y0 + seg * 4,
                4,
                b,
                alpha,
                beta,
                tc0,
            );
        }
    }
    if frame.chroma_format == super::decoder::ChromaFormat::Yuv444 {
        for (plane, (c_index_a, c_alpha, c_beta)) in
            [(&mut frame.u, qp.chroma[0]), (&mut frame.v, qp.chroma[1])]
        {
            for (seg, &b) in bs.iter().enumerate() {
                if b != 0 {
                    filter_edge_v::<P>(
                        plane,
                        g.cls,
                        g.cx0 + ex,
                        g.cy0 + seg * 4,
                        4,
                        b,
                        c_alpha,
                        c_beta,
                        tc0_for::<P>(c_index_a, b),
                    );
                }
            }
        }
    } else if ex.is_multiple_of(8) {
        let sy = frame.chroma_format.shift_y() as usize;
        for (plane, (c_index_a, c_alpha, c_beta)) in
            [(&mut frame.u, qp.chroma[0]), (&mut frame.v, qp.chroma[1])]
        {
            for cy in 0..(16 >> sy) {
                let b = bs[(cy << sy) / 4];
                if b != 0 {
                    let tc0 = tc0_for::<P>(c_index_a, b);
                    filter_edge_v_chroma::<P>(
                        plane,
                        g.cls,
                        g.cx0 + ex / 2,
                        g.cy0 + cy,
                        1,
                        b,
                        c_alpha,
                        c_beta,
                        tc0,
                    );
                }
            }
        }
    }
}

fn filter_h_edge<P: Pixel>(
    frame: &mut Frame,
    g: MbGeom,
    ey: usize,
    bs: [i32; 4],
    qp: EdgeQp,
    luma: bool,
) {
    let (index_a, alpha, beta) = qp.luma;
    let sy = frame.chroma_format.shift_y() as usize;
    for (seg, &b) in bs.iter().enumerate() {
        if b != 0 && luma {
            let tc0 = tc0_for::<P>(index_a, b);
            filter_edge_h::<P>(
                &mut frame.y,
                g.ls,
                g.x0 + seg * 4,
                g.y0 + ey,
                4,
                b,
                alpha,
                beta,
                tc0,
            );
        }
    }
    if frame.chroma_format == super::decoder::ChromaFormat::Yuv444 {
        if !luma {
            return;
        }
        for (plane, (c_index_a, c_alpha, c_beta)) in
            [(&mut frame.u, qp.chroma[0]), (&mut frame.v, qp.chroma[1])]
        {
            for (seg, &b) in bs.iter().enumerate() {
                if b != 0 {
                    filter_edge_h::<P>(
                        plane,
                        g.cls,
                        g.cx0 + seg * 4,
                        g.cy0 + ey,
                        4,
                        b,
                        c_alpha,
                        c_beta,
                        tc0_for::<P>(c_index_a, b),
                    );
                }
            }
        }
    } else if sy == 0 || ey.is_multiple_of(8) {
        for (plane, (c_index_a, c_alpha, c_beta)) in
            [(&mut frame.u, qp.chroma[0]), (&mut frame.v, qp.chroma[1])]
        {
            for cx in 0..8 {
                let b = bs[cx / 2];
                if b != 0 {
                    let tc0 = tc0_for::<P>(c_index_a, b);
                    filter_edge_h_chroma::<P>(
                        plane,
                        g.cls,
                        g.cx0 + cx,
                        g.cy0 + (ey >> sy),
                        1,
                        b,
                        c_alpha,
                        c_beta,
                        tc0,
                    );
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn edge_bs(
    p: &MbInfo,
    q: &MbInfo,
    blk_p: impl Fn(usize) -> usize,
    blk_q: impl Fn(usize) -> usize,
    intra_bs: i32,
    mixed: bool,
    mvy_limit: i32,
) -> [i32; 4] {
    if is_intra(p) || is_intra(q) {
        return [intra_bs; 4];
    }
    core::array::from_fn(|seg| {
        let (bp, bq) = (blk_p(seg), blk_q(seg));
        if p.nnz[bp] || q.nnz[bq] {
            2
        } else if mixed || check_mv_diff(p, q, bp, bq, mvy_limit) {
            1
        } else {
            0
        }
    })
}

#[allow(clippy::too_many_arguments)]
fn filter_mb_mbaff<P: Pixel>(
    frame: &mut Frame,
    mb_info: &[MbInfo],
    mb_width: usize,
    mb_slice_id: &[u16],
    slices: &[SliceDeblock],
    cqp_offset: [i32; 2],
    mb_field: &[bool],
    m: usize,
) {
    let pair = m / 2;
    let (col, prow, bottom) = (pair % mb_width, pair / mb_width, m % 2 == 1);
    let Some(&field) = mb_field.get(pair) else {
        return;
    };
    let sy = frame.chroma_format.shift_y() as usize;
    let sx = frame.chroma_format.shift_x() as usize;
    let g = MbGeom::mbaff(m, mb_width, field, (sx, sy));
    let q = &mb_info[m];
    let slice_id = mb_slice_id.get(m).copied().unwrap_or(0);
    let slice = slices
        .get(usize::from(slice_id))
        .or(slices.last())
        .copied()
        .unwrap_or_default();
    if slice.disable_deblocking_filter_idc == 1 {
        return;
    }
    let off_a = slice.slice_alpha_c0_offset_div2.wrapping_mul(2);
    let off_b = slice.slice_beta_offset_div2.wrapping_mul(2);
    let other_slice = |n: usize| {
        slice.disable_deblocking_filter_idc == 2
            && mb_slice_id.get(n).copied().unwrap_or(slice_id) != slice_id
    };
    let mvy_limit = if field { 2 } else { 4 };
    let pair_field = |mb: usize| mb_field.get(mb / 2).copied().unwrap_or(false);

    if col > 0 && !other_slice((pair - 1) * 2) {
        let lp = pair - 1;
        if pair_field(lp * 2) == field {
            let p = &mb_info[lp * 2 + bottom as usize];
            let bs = edge_bs(
                p,
                q,
                |s| blk_idx(3, s),
                |s| blk_idx(0, s),
                4,
                false,
                mvy_limit,
            );
            filter_v_edge::<P>(
                frame,
                g,
                0,
                bs,
                EdgeQp::new::<P>(p.qp_y, q.qp_y, off_a, off_b, cqp_offset),
            );
        } else {
            filter_mixed_left_edge::<P>(
                frame, mb_info, g, q, lp, field, bottom, off_a, off_b, cqp_offset,
            );
        }
    }
    for edge in 1..4 {
        if (edge & 1) != 0 && q.is_8x8dct {
            continue;
        }
        let bs = edge_bs(
            q,
            q,
            |s| blk_idx(edge - 1, s),
            |s| blk_idx(edge, s),
            3,
            false,
            mvy_limit,
        );
        filter_v_edge::<P>(
            frame,
            g,
            edge * 4,
            bs,
            EdgeQp::new::<P>(q.qp_y, q.qp_y, off_a, off_b, cqp_offset),
        );
    }

    let above = if !field && bottom {
        Some(m - 1)
    } else if prow > 0 {
        let ap = pair - mb_width;
        Some(if field && !bottom && pair_field(ap * 2) {
            ap * 2
        } else {
            ap * 2 + 1
        })
    } else {
        None
    };
    if let Some(pm) = above.filter(|&pm| !other_slice(pm)) {
        if !field && !bottom && pair_field(pm) {
            let ap = pm / 2;
            for j in 0..2 {
                let p = &mb_info[ap * 2 + j];
                let bs = if is_intra(p) || is_intra(q) {
                    [3; 4]
                } else {
                    core::array::from_fn(|s| {
                        1 + (q.nnz[blk_idx(s, 0)] || p.nnz[blk_idx(s, 3)]) as i32
                    })
                };
                let gj = MbGeom {
                    x0: j * g.ls + g.x0,
                    y0: g.y0 / 2,
                    ls: 2 * g.ls,
                    cx0: j * g.cls + g.cx0,
                    cy0: g.cy0 / 2,
                    cls: 2 * g.cls,
                };
                filter_h_edge::<P>(
                    frame,
                    gj,
                    0,
                    bs,
                    EdgeQp::new::<P>(p.qp_y, q.qp_y, off_a, off_b, cqp_offset),
                    true,
                );
            }
        } else {
            let p = &mb_info[pm];
            let p_field = pair_field(pm);
            let intra_bs = if field || p_field { 3 } else { 4 };
            let bs = edge_bs(
                p,
                q,
                |s| blk_idx(s, 3),
                |s| blk_idx(s, 0),
                intra_bs,
                p_field != field,
                mvy_limit,
            );
            filter_h_edge::<P>(
                frame,
                g,
                0,
                bs,
                EdgeQp::new::<P>(p.qp_y, q.qp_y, off_a, off_b, cqp_offset),
                true,
            );
        }
    }
    for edge in 1..4 {
        let luma = (edge & 1) == 0 || !q.is_8x8dct;
        if !luma && sy != 0 {
            continue;
        }
        let bs = edge_bs(
            q,
            q,
            |s| blk_idx(s, edge - 1),
            |s| blk_idx(s, edge),
            3,
            false,
            mvy_limit,
        );
        filter_h_edge::<P>(
            frame,
            g,
            edge * 4,
            bs,
            EdgeQp::new::<P>(q.qp_y, q.qp_y, off_a, off_b, cqp_offset),
            luma,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn filter_mixed_left_edge<P: Pixel>(
    frame: &mut Frame,
    mb_info: &[MbInfo],
    g: MbGeom,
    q: &MbInfo,
    lp: usize,
    field: bool,
    bottom: bool,
    off_a: i32,
    off_b: i32,
    cqp_offset: [i32; 2],
) {
    let left = [&mb_info[lp * 2], &mb_info[lp * 2 + 1]];
    let bs8: [i32; 8] = core::array::from_fn(|i| {
        let l = left[if field { i >> 2 } else { i & 1 }];
        if is_intra(q) || is_intra(l) {
            return 4;
        }
        let l_row = if field {
            i & 3
        } else {
            (i >> 2) + if bottom { 2 } else { 0 }
        };
        1 + (q.nnz[blk_idx(0, i >> 1)] || l.nnz[blk_idx(3, l_row)]) as i32
    });
    let qps = left.map(|l| EdgeQp::new::<P>(l.qp_y, q.qp_y, off_a, off_b, cqp_offset));
    for r in 0..16 {
        let (i, j) = if field {
            (r >> 1, r >> 3)
        } else {
            (2 * (r >> 2) + (r & 1), r & 1)
        };
        let (index_a, alpha, beta) = qps[j].luma;
        let b = bs8[i];
        filter_edge_v::<P>(
            &mut frame.y,
            g.ls,
            g.x0,
            g.y0 + r,
            1,
            b,
            alpha,
            beta,
            tc0_for::<P>(index_a, b),
        );
    }
    if frame.chroma_format == super::decoder::ChromaFormat::Yuv444 {
        for (c, plane) in [&mut frame.u, &mut frame.v].into_iter().enumerate() {
            for r in 0..16 {
                let (i, j) = if field {
                    (r >> 1, r >> 3)
                } else {
                    (2 * (r >> 2) + (r & 1), r & 1)
                };
                let (c_index_a, c_alpha, c_beta) = qps[j].chroma[c];
                let b = bs8[i];
                filter_edge_v::<P>(
                    plane,
                    g.cls,
                    g.cx0,
                    g.cy0 + r,
                    1,
                    b,
                    c_alpha,
                    c_beta,
                    tc0_for::<P>(c_index_a, b),
                );
            }
        }
        return;
    }
    let c422 = frame.chroma_format == super::decoder::ChromaFormat::Yuv422;
    for (c, plane) in [&mut frame.u, &mut frame.v].into_iter().enumerate() {
        for cy in 0..if c422 { 16 } else { 8 } {
            let (i, j) = match (c422, field) {
                (false, true) => (cy, cy >> 2),
                (false, false) => (cy, cy & 1),
                (true, true) => (cy >> 1, cy >> 3),
                (true, false) => (2 * (cy >> 2) + (cy & 1), cy & 1),
            };
            let b = bs8[i];
            let (c_index_a, c_alpha, c_beta) = qps[j].chroma[c];
            filter_edge_v_chroma::<P>(
                plane,
                g.cls,
                g.cx0,
                g.cy0 + cy,
                1,
                b,
                c_alpha,
                c_beta,
                tc0_for::<P>(c_index_a, b),
            );
        }
    }
}

fn blk_idx(col: usize, row: usize) -> usize {
    let x8 = col / 2;
    let y8 = row / 2;
    let x4 = col % 2;
    let y4 = row % 2;
    (y8 * 2 + x8) * 4 + y4 * 2 + x4
}

fn derive_bs(
    mb_p: &MbInfo,
    mb_q: &MbInfo,
    blk_p: usize,
    blk_q: usize,
    intra_bs: i32,
    mvy_limit: i32,
) -> i32 {
    if is_intra(mb_p) || is_intra(mb_q) {
        return intra_bs;
    }

    if mb_p.nnz[blk_p] || mb_q.nnz[blk_q] {
        return 2;
    }

    if check_mv_diff(mb_p, mb_q, blk_p, blk_q, mvy_limit) {
        return 1;
    }

    0
}

#[inline]
fn derive_bs_same_motion(mb: &MbInfo, blk_p: usize, blk_q: usize, intra_bs: i32) -> i32 {
    if is_intra(mb) {
        intra_bs
    } else if mb.nnz[blk_p] || mb.nnz[blk_q] {
        2
    } else {
        0
    }
}

fn check_mv_diff(mb_p: &MbInfo, mb_q: &MbInfo, blk_p: usize, blk_q: usize, mvy_limit: i32) -> bool {
    let list_count = mb_p.list_count.max(mb_q.list_count);

    if list_count <= 1 {
        let rp = mb_p.ref_idx_l0[blk_p];
        let rq = mb_q.ref_idx_l0[blk_q];
        if rp < 0 && rq < 0 {
            return false;
        }
        if (rp < 0) != (rq < 0) {
            return true;
        }
        if mb_p.ref_poc_l0[blk_p] != mb_q.ref_poc_l0[blk_q] {
            return true;
        }
        if mv_differs(mb_p.mv_l0[blk_p], mb_q.mv_l0[blk_q], mvy_limit) {
            return true;
        }
        return false;
    }

    let straight_match = refs_and_mvs_match(
        mb_p.ref_idx_l0[blk_p],
        mb_p.ref_poc_l0[blk_p],
        mb_p.mv_l0[blk_p],
        mb_q.ref_idx_l0[blk_q],
        mb_q.ref_poc_l0[blk_q],
        mb_q.mv_l0[blk_q],
        mvy_limit,
    ) && refs_and_mvs_match(
        mb_p.ref_idx_l1[blk_p],
        mb_p.ref_poc_l1[blk_p],
        mb_p.mv_l1[blk_p],
        mb_q.ref_idx_l1[blk_q],
        mb_q.ref_poc_l1[blk_q],
        mb_q.mv_l1[blk_q],
        mvy_limit,
    );

    if straight_match {
        return false;
    }

    let swapped_match = refs_and_mvs_match(
        mb_p.ref_idx_l0[blk_p],
        mb_p.ref_poc_l0[blk_p],
        mb_p.mv_l0[blk_p],
        mb_q.ref_idx_l1[blk_q],
        mb_q.ref_poc_l1[blk_q],
        mb_q.mv_l1[blk_q],
        mvy_limit,
    ) && refs_and_mvs_match(
        mb_p.ref_idx_l1[blk_p],
        mb_p.ref_poc_l1[blk_p],
        mb_p.mv_l1[blk_p],
        mb_q.ref_idx_l0[blk_q],
        mb_q.ref_poc_l0[blk_q],
        mb_q.mv_l0[blk_q],
        mvy_limit,
    );

    !swapped_match
}

fn refs_and_mvs_match(
    ref_a: i8,
    poc_a: i32,
    mv_a: [i16; 2],
    ref_b: i8,
    poc_b: i32,
    mv_b: [i16; 2],
    mvy_limit: i32,
) -> bool {
    if ref_a < 0 && ref_b < 0 {
        return true;
    }
    if ref_a < 0 || ref_b < 0 {
        return false;
    }
    if poc_a != poc_b {
        return false;
    }
    !mv_differs(mv_a, mv_b, mvy_limit)
}

#[inline]
fn mv_differs(mv_a: [i16; 2], mv_b: [i16; 2], mvy_limit: i32) -> bool {
    (mv_a[0] as i32 - mv_b[0] as i32).abs() >= 4
        || (mv_a[1] as i32 - mv_b[1] as i32).abs() >= mvy_limit
}

#[allow(clippy::too_many_arguments)]
fn filter_edge_v<P: Pixel>(
    plane: &mut [u8],
    stride: usize,
    x: usize,
    y: usize,
    count: usize,
    bs: i32,
    alpha: i32,
    beta: i32,
    tc0: i32,
) {
    filter_edge_v_inner::<P>(plane, stride, x, y, count, bs, alpha, beta, tc0, false);
}

#[allow(clippy::too_many_arguments)]
fn filter_edge_v_chroma<P: Pixel>(
    plane: &mut [u8],
    stride: usize,
    x: usize,
    y: usize,
    count: usize,
    bs: i32,
    alpha: i32,
    beta: i32,
    tc0: i32,
) {
    filter_edge_v_inner::<P>(plane, stride, x, y, count, bs, alpha, beta, tc0, true);
}

#[allow(clippy::too_many_arguments)]
fn filter_edge_v_inner<P: Pixel>(
    plane: &mut [u8],
    stride: usize,
    x: usize,
    y: usize,
    count: usize,
    bs: i32,
    alpha: i32,
    beta: i32,
    tc0: i32,
    is_chroma: bool,
) {
    for i in 0..count {
        let row = y + i;
        let idx_q0 = row * stride + x;
        if x < 3 || idx_q0 + 3 >= plane.len() / P::BYTES {
            continue;
        }
        let idx_p0 = idx_q0 - 1;

        let p0 = P::load(plane, idx_p0).to_i32();
        let p1 = P::load(plane, idx_p0 - 1).to_i32();
        let q0 = P::load(plane, idx_q0).to_i32();
        let q1 = P::load(plane, idx_q0 + 1).to_i32();

        if !should_filter(p0, p1, q0, q1, alpha, beta) {
            continue;
        }

        let p2 = P::load(plane, idx_p0 - 2).to_i32();
        let q2 = P::load(plane, idx_q0 + 2).to_i32();

        if bs == 4 {
            if is_chroma {
                P::store(plane, idx_p0, P::from_i32((2 * p1 + p0 + q1 + 2) >> 2));
                P::store(plane, idx_q0, P::from_i32((2 * q1 + q0 + p1 + 2) >> 2));
            } else {
                let (np0, np1, np2, nq0, nq1, nq2) = strong_filter::<P>(
                    p0,
                    p1,
                    p2,
                    P::load(plane, idx_p0 - 3).to_i32(),
                    q0,
                    q1,
                    q2,
                    P::load(plane, idx_q0 + 3).to_i32(),
                    alpha,
                    beta,
                );
                P::store(plane, idx_p0, P::from_i32(np0));
                P::store(plane, idx_p0 - 1, P::from_i32(np1));
                P::store(plane, idx_p0 - 2, P::from_i32(np2));
                P::store(plane, idx_q0, P::from_i32(nq0));
                P::store(plane, idx_q0 + 1, P::from_i32(nq1));
                P::store(plane, idx_q0 + 2, P::from_i32(nq2));
            }
        } else if is_chroma {
            let tc = tc0 + 1;
            let delta = ((((q0 - p0) << 2) + (p1 - q1) + 4) >> 3).clamp(-tc, tc);
            P::store(plane, idx_p0, P::from_i32((p0 + delta).clamp(0, P::MAX)));
            P::store(plane, idx_q0, P::from_i32((q0 - delta).clamp(0, P::MAX)));
        } else {
            let (np0, np1, nq0, nq1) = normal_filter::<P>(p0, p1, p2, q0, q1, q2, tc0, beta);
            P::store(plane, idx_p0, P::from_i32(np0));
            P::store(plane, idx_p0 - 1, P::from_i32(np1));
            P::store(plane, idx_q0, P::from_i32(nq0));
            P::store(plane, idx_q0 + 1, P::from_i32(nq1));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn filter_edge_h<P: Pixel>(
    plane: &mut [u8],
    stride: usize,
    x: usize,
    y: usize,
    count: usize,
    bs: i32,
    alpha: i32,
    beta: i32,
    tc0: i32,
) {
    filter_edge_h_inner::<P>(plane, stride, x, y, count, bs, alpha, beta, tc0, false);
}

#[allow(clippy::too_many_arguments)]
fn filter_edge_h_chroma<P: Pixel>(
    plane: &mut [u8],
    stride: usize,
    x: usize,
    y: usize,
    count: usize,
    bs: i32,
    alpha: i32,
    beta: i32,
    tc0: i32,
) {
    filter_edge_h_inner::<P>(plane, stride, x, y, count, bs, alpha, beta, tc0, true);
}

#[allow(clippy::too_many_arguments)]
fn filter_edge_h_inner<P: Pixel>(
    plane: &mut [u8],
    stride: usize,
    x: usize,
    y: usize,
    count: usize,
    bs: i32,
    alpha: i32,
    beta: i32,
    tc0: i32,
    is_chroma: bool,
) {
    for i in 0..count {
        let col = x + i;
        let idx_q0 = y * stride + col;
        if y < 3 || idx_q0 + 3 * stride >= plane.len() / P::BYTES {
            continue;
        }
        let idx_p0 = idx_q0 - stride;

        let p0 = P::load(plane, idx_p0).to_i32();
        let p1 = P::load(plane, idx_p0 - stride).to_i32();
        let q0 = P::load(plane, idx_q0).to_i32();
        let q1 = P::load(plane, idx_q0 + stride).to_i32();

        if !should_filter(p0, p1, q0, q1, alpha, beta) {
            continue;
        }

        let p2 = P::load(plane, idx_p0 - 2 * stride).to_i32();
        let q2 = P::load(plane, idx_q0 + 2 * stride).to_i32();

        if bs == 4 {
            if is_chroma {
                P::store(plane, idx_p0, P::from_i32((2 * p1 + p0 + q1 + 2) >> 2));
                P::store(plane, idx_q0, P::from_i32((2 * q1 + q0 + p1 + 2) >> 2));
            } else {
                let (np0, np1, np2, nq0, nq1, nq2) = strong_filter::<P>(
                    p0,
                    p1,
                    p2,
                    P::load(plane, idx_p0 - 3 * stride).to_i32(),
                    q0,
                    q1,
                    q2,
                    P::load(plane, idx_q0 + 3 * stride).to_i32(),
                    alpha,
                    beta,
                );
                P::store(plane, idx_p0, P::from_i32(np0));
                P::store(plane, idx_p0 - stride, P::from_i32(np1));
                P::store(plane, idx_p0 - 2 * stride, P::from_i32(np2));
                P::store(plane, idx_q0, P::from_i32(nq0));
                P::store(plane, idx_q0 + stride, P::from_i32(nq1));
                P::store(plane, idx_q0 + 2 * stride, P::from_i32(nq2));
            }
        } else if is_chroma {
            let tc = tc0 + 1;
            let delta = ((((q0 - p0) << 2) + (p1 - q1) + 4) >> 3).clamp(-tc, tc);
            P::store(plane, idx_p0, P::from_i32((p0 + delta).clamp(0, P::MAX)));
            P::store(plane, idx_q0, P::from_i32((q0 - delta).clamp(0, P::MAX)));
        } else {
            let (np0, np1, nq0, nq1) = normal_filter::<P>(p0, p1, p2, q0, q1, q2, tc0, beta);
            P::store(plane, idx_p0, P::from_i32(np0));
            P::store(plane, idx_p0 - stride, P::from_i32(np1));
            P::store(plane, idx_q0, P::from_i32(nq0));
            P::store(plane, idx_q0 + stride, P::from_i32(nq1));
        }
    }
}

#[inline]
fn should_filter(p0: i32, p1: i32, q0: i32, q1: i32, alpha: i32, beta: i32) -> bool {
    (p0 - q0).abs() < alpha && (p1 - p0).abs() < beta && (q1 - q0).abs() < beta
}

#[inline]
fn clip<P: Pixel>(v: i32) -> i32 {
    v.clamp(0, P::MAX)
}

type EdgeLines<P> = [[P; 16]; 8];

#[derive(Clone, Copy)]
struct LineParams {
    bs: [i8; 16],
    tc0: [i8; 16],
}

impl LineParams {
    fn new<P: Pixel>(n: usize, index_a: usize, bs: impl Fn(usize) -> i32) -> Self {
        let mut p = LineParams {
            bs: [0; 16],
            tc0: [0; 16],
        };
        for i in 0..n {
            let b = bs(i);
            p.bs[i] = b as i8;
            if (1..4).contains(&b) {
                p.tc0[i] = scaled_tc0::<P>(index_a, (b - 1) as usize) as i8;
            }
        }
        p
    }
}

fn luma_edge_lines<P: Pixel>(s: &mut EdgeLines<P>, lp: &LineParams, alpha: i32, beta: i32) {
    P::deblock_luma_lines(s, &lp.bs, &lp.tc0, alpha, beta);
}

fn chroma_edge_lines<P: Pixel>(s: &mut EdgeLines<P>, lp: &LineParams, alpha: i32, beta: i32) {
    P::deblock_chroma_lines(s, &lp.bs, &lp.tc0, alpha, beta);
}

#[allow(clippy::too_many_arguments)]
#[allow(clippy::needless_range_loop)]
fn filter_h_lines<P: Pixel>(
    plane: &mut [u8],
    off: usize,
    stride: usize,
    n: usize,
    lp: &LineParams,
    (alpha, beta): (i32, i32),
    luma: bool,
) {
    let (first, last) = if luma { (0, 8) } else { (2, 6) };
    let Some(top) = off.checked_sub(4 * stride) else {
        return;
    };
    if top + 7 * stride + n > plane.len() / P::BYTES {
        return;
    }
    let mut s: EdgeLines<P> = [[P::default(); 16]; 8];
    for k in first..last {
        let o = top + k * stride;
        P::load_row(plane, o, &mut s[k][..n]);
    }
    if luma {
        luma_edge_lines::<P>(&mut s, lp, alpha, beta);
    } else {
        chroma_edge_lines::<P>(&mut s, lp, alpha, beta);
    }
    let (first, last) = if luma { (1, 7) } else { (3, 5) };
    for k in first..last {
        let o = top + k * stride;
        P::store_row(plane, o, &s[k][..n]);
    }
}

#[allow(clippy::too_many_arguments)]
#[allow(clippy::needless_range_loop)]
fn filter_v_lines<P: Pixel>(
    plane: &mut [u8],
    stride: usize,
    x: usize,
    y: usize,
    n: usize,
    lp: &LineParams,
    (alpha, beta): (i32, i32),
    luma: bool,
) {
    let (reach, first, last) = if luma { (4, 0, 8) } else { (2, 2, 6) };
    if x < reach || (y + n - 1) * stride + x + reach > plane.len() / P::BYTES {
        return;
    }
    if n == 16 && x >= 4 && (y + 15) * stride + x + 4 <= plane.len() / P::BYTES {
        let base = y * stride + x - 4;
        let mut s = P::load_edge_lines_v(plane, base, stride);
        if luma {
            luma_edge_lines::<P>(&mut s, lp, alpha, beta);
        } else {
            chroma_edge_lines::<P>(&mut s, lp, alpha, beta);
        }
        P::store_edge_lines_v(plane, base, stride, &s);
        return;
    }
    let mut s: EdgeLines<P> = [[P::default(); 16]; 8];
    for i in 0..n {
        let o = (y + i) * stride + x - 4;
        for k in first..last {
            s[k][i] = P::load(plane, o + k);
        }
    }
    if luma {
        luma_edge_lines::<P>(&mut s, lp, alpha, beta);
    } else {
        chroma_edge_lines::<P>(&mut s, lp, alpha, beta);
    }
    let (first, last) = if luma { (1, 7) } else { (3, 5) };
    for i in 0..n {
        let o = (y + i) * stride + x - 4;
        for k in first..last {
            P::store(plane, o + k, s[k][i]);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn normal_filter<P: Pixel>(
    p0: i32,
    p1: i32,
    p2: i32,
    q0: i32,
    q1: i32,
    q2: i32,
    tc0: i32,
    beta: i32,
) -> (i32, i32, i32, i32) {
    let ap = (p2 - p0).abs();
    let aq = (q2 - q0).abs();
    let avg = (p0 + q0 + 1) >> 1;

    let mut tc = tc0;

    let new_p1 = if ap < beta {
        tc += 1;
        if tc0 != 0 {
            p1 + (((p2 + avg) >> 1) - p1).clamp(-tc0, tc0)
        } else {
            p1
        }
    } else {
        p1
    };

    let new_q1 = if aq < beta {
        tc += 1;
        if tc0 != 0 {
            q1 + (((q2 + avg) >> 1) - q1).clamp(-tc0, tc0)
        } else {
            q1
        }
    } else {
        q1
    };

    let delta = ((((q0 - p0) << 2) + (p1 - q1) + 4) >> 3).clamp(-tc, tc);
    let new_p0 = clip::<P>(p0 + delta);
    let new_q0 = clip::<P>(q0 - delta);

    (new_p0, new_p1, new_q0, new_q1)
}

#[allow(clippy::too_many_arguments)]
fn strong_filter<P: Pixel>(
    p0: i32,
    p1: i32,
    p2: i32,
    p3: i32,
    q0: i32,
    q1: i32,
    q2: i32,
    q3: i32,
    alpha: i32,
    beta: i32,
) -> (i32, i32, i32, i32, i32, i32) {
    let ap = (p2 - p0).abs();
    let aq = (q2 - q0).abs();
    let small_gap = (p0 - q0).abs() < ((alpha >> 2) + 2);

    let (np0, np1, np2) = if small_gap && ap < beta {
        (
            (p2 + 2 * p1 + 2 * p0 + 2 * q0 + q1 + 4) >> 3,
            (p2 + p1 + p0 + q0 + 2) >> 2,
            (2 * p3 + 3 * p2 + p1 + p0 + q0 + 4) >> 3,
        )
    } else {
        ((2 * p1 + p0 + q1 + 2) >> 2, p1, p2)
    };

    let (nq0, nq1, nq2) = if small_gap && aq < beta {
        (
            (q2 + 2 * q1 + 2 * q0 + 2 * p0 + p1 + 4) >> 3,
            (q2 + q1 + q0 + p0 + 2) >> 2,
            (2 * q3 + 3 * q2 + q1 + q0 + p0 + 4) >> 3,
        )
    } else {
        ((2 * q1 + q0 + p1 + 2) >> 2, q1, q2)
    };

    (np0, np1, np2, nq0, nq1, nq2)
}
