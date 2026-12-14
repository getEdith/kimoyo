use alloc::sync::Arc;
use alloc::vec::Vec;

use crate::dpb::{DecodedPicture, Motion, PictureStructure, ViewSource};
use crate::pixel::Pixel;
use crate::residual::OFFSET_TO_BLOCK;
use crate::slice::PredWeightTable;

pub(crate) type DirectMvResult = ([i16; 2], [i16; 2], i8, i8, bool, bool);

#[derive(Clone, Copy)]
pub(crate) struct MbaffCtx<'a> {
    pub mbaff: bool,
    pub mb_field_decoding: &'a [bool],
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn predict_mv_sub(
    mv_store_l0: &[[i16; 2]],
    ref_idx_store_l0: &[i8],
    mb_idx: usize,
    mb_width: usize,
    px: usize,
    py: usize,
    spw: usize,
    _sph: usize,
    ref_idx: i8,
    mb_slice_id: &[u16],
    cur_slice_id: u16,
    mctx: MbaffCtx,
) -> (i16, i16) {
    let a = get_mv_neighbor_left_mbaff(
        mv_store_l0,
        ref_idx_store_l0,
        mb_idx,
        mb_width,
        py,
        px,
        mb_slice_id,
        cur_slice_id,
        mctx.mbaff,
        mctx.mb_field_decoding,
    );
    let b = get_mv_neighbor_above_mbaff(
        mv_store_l0,
        ref_idx_store_l0,
        mb_idx,
        mb_width,
        py,
        px,
        mb_slice_id,
        cur_slice_id,
        mctx.mbaff,
        mctx.mb_field_decoding,
    );
    let c = get_mv_neighbor_above_right_mbaff(
        mv_store_l0,
        ref_idx_store_l0,
        mb_idx,
        mb_width,
        py,
        px,
        spw,
        mb_slice_id,
        cur_slice_id,
        mctx.mbaff,
        mctx.mb_field_decoding,
    )
    .or_else(|| {
        get_mv_neighbor_above_left_mbaff(
            mv_store_l0,
            ref_idx_store_l0,
            mb_idx,
            mb_width,
            py,
            px,
            mb_slice_id,
            cur_slice_id,
            mctx.mbaff,
            mctx.mb_field_decoding,
        )
    });

    let ref_a = a.map(|(_, r)| r).unwrap_or(-1);
    let ref_b = b.map(|(_, r)| r).unwrap_or(-1);
    let ref_c = c.map(|(_, r)| r).unwrap_or(-1);
    let match_count =
        (ref_a == ref_idx) as u8 + (ref_b == ref_idx) as u8 + (ref_c == ref_idx) as u8;

    if match_count == 1 {
        if ref_a == ref_idx {
            if let Some((mv, _)) = a {
                return (mv[0], mv[1]);
            }
        }
        if ref_b == ref_idx {
            if let Some((mv, _)) = b {
                return (mv[0], mv[1]);
            }
        }
        if ref_c == ref_idx {
            if let Some((mv, _)) = c {
                return (mv[0], mv[1]);
            }
        }
    }

    if let (None, None, Some((mv, _))) = (b, c, a) {
        return (mv[0], mv[1]);
    }

    let mv_a = a.map(|(mv, _)| mv).unwrap_or([0, 0]);
    let mv_b = b.map(|(mv, _)| mv).unwrap_or([0, 0]);
    let mv_c = c.map(|(mv, _)| mv).unwrap_or([0, 0]);

    let mut xs = [mv_a[0], mv_b[0], mv_c[0]];
    let mut ys = [mv_a[1], mv_b[1], mv_c[1]];
    xs.sort();
    ys.sort();
    (xs[1], ys[1])
}

#[inline]
pub(crate) fn ref_pic_safe(list: &[Arc<DecodedPicture>], idx: i8) -> Option<&Arc<DecodedPicture>> {
    if list.is_empty() {
        return None;
    }
    Some(&list[(idx.max(0) as usize).min(list.len() - 1)])
}

pub(crate) struct WeightContext<'a> {
    pub(crate) use_weight: u8,
    pub(crate) wt: Option<&'a PredWeightTable>,
    pub(crate) implicit_weights: &'a [Vec<i32>],
    pub(crate) implicit_weights_field: &'a [Vec<Vec<i32>>; 2],
}

#[derive(Clone, Copy)]
pub(crate) struct MbWeights<'a> {
    ctx: &'a WeightContext<'a>,
    field: Option<usize>,
}

impl<'a> WeightContext<'a> {
    pub(crate) fn mb(&'a self, field_mb: bool, mb_idx: usize) -> MbWeights<'a> {
        MbWeights {
            ctx: self,
            field: field_mb.then_some(mb_idx % 2),
        }
    }
}

impl MbWeights<'_> {
    #[inline]
    fn wp_idx(&self, ref_idx: usize) -> usize {
        if self.field.is_some() {
            ref_idx >> 1
        } else {
            ref_idx
        }
    }

    #[inline]
    pub(crate) fn apply_uni<P: Pixel>(
        &self,
        pred: &mut [P],
        list: usize,
        ref_idx: usize,
        is_chroma: bool,
        chroma_comp: usize,
    ) {
        self.ctx
            .apply_uni(pred, list, self.wp_idx(ref_idx), is_chroma, chroma_comp);
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub(crate) fn apply_bi<P: Pixel>(
        &self,
        pred_l0: &[P],
        pred_l1: &[P],
        output: &mut [P],
        ref_idx_l0: usize,
        ref_idx_l1: usize,
        is_chroma: bool,
        chroma_comp: usize,
    ) {
        match (self.ctx.use_weight, self.field) {
            (2, Some(p)) => {
                let w0 = self.ctx.implicit_weights_field[p]
                    .get(ref_idx_l0)
                    .and_then(|row| row.get(ref_idx_l1));
                match w0 {
                    Some(&w0) => P::weighted_bi_implicit(pred_l0, pred_l1, output, w0, 64 - w0),
                    None => P::bi_pred_avg(pred_l0, pred_l1, output),
                }
            }
            _ => self.ctx.apply_bi(
                pred_l0,
                pred_l1,
                output,
                self.wp_idx(ref_idx_l0),
                self.wp_idx(ref_idx_l1),
                is_chroma,
                chroma_comp,
            ),
        }
    }
}

impl WeightContext<'_> {
    fn apply_uni<P: Pixel>(
        &self,
        pred: &mut [P],
        list: usize,
        ref_idx: usize,
        is_chroma: bool,
        chroma_comp: usize,
    ) {
        if self.use_weight != 1 {
            return;
        }
        let wt = match self.wt {
            Some(w) => w,
            None => return,
        };
        let refs = if list == 0 { &wt.l0 } else { &wt.l1 };
        if ref_idx >= refs.len() {
            return;
        }
        let rw = &refs[ref_idx];
        if is_chroma {
            P::weighted_uni(
                pred,
                wt.chroma_log2_weight_denom,
                rw.chroma_weight[chroma_comp],
                rw.chroma_offset[chroma_comp],
            );
        } else {
            P::weighted_uni(
                pred,
                wt.luma_log2_weight_denom,
                rw.luma_weight,
                rw.luma_offset,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_bi<P: Pixel>(
        &self,
        pred_l0: &[P],
        pred_l1: &[P],
        output: &mut [P],
        ref_idx_l0: usize,
        ref_idx_l1: usize,
        is_chroma: bool,
        chroma_comp: usize,
    ) {
        match self.use_weight {
            1 => {
                let wt = match self.wt {
                    Some(w) => w,
                    None => {
                        P::bi_pred_avg(pred_l0, pred_l1, output);
                        return;
                    }
                };
                let rw0 = wt.l0.get(ref_idx_l0);
                let rw1 = wt.l1.get(ref_idx_l1);
                match (rw0, rw1) {
                    (Some(w0), Some(w1)) if is_chroma => {
                        P::weighted_bi(
                            pred_l0,
                            pred_l1,
                            output,
                            wt.chroma_log2_weight_denom,
                            w0.chroma_weight[chroma_comp],
                            w0.chroma_offset[chroma_comp],
                            w1.chroma_weight[chroma_comp],
                            w1.chroma_offset[chroma_comp],
                        );
                    }
                    (Some(w0), Some(w1)) => {
                        P::weighted_bi(
                            pred_l0,
                            pred_l1,
                            output,
                            wt.luma_log2_weight_denom,
                            w0.luma_weight,
                            w0.luma_offset,
                            w1.luma_weight,
                            w1.luma_offset,
                        );
                    }
                    _ => P::bi_pred_avg(pred_l0, pred_l1, output),
                }
            }
            2 => {
                if ref_idx_l0 < self.implicit_weights.len()
                    && ref_idx_l1 < self.implicit_weights[ref_idx_l0].len()
                {
                    let w0 = self.implicit_weights[ref_idx_l0][ref_idx_l1];
                    P::weighted_bi_implicit(pred_l0, pred_l1, output, w0, 64 - w0);
                } else {
                    P::bi_pred_avg(pred_l0, pred_l1, output);
                }
            }
            _ => P::bi_pred_avg(pred_l0, pred_l1, output),
        }
    }
}

pub(crate) fn predict_mv_skip(
    mv_store_l0: &[[i16; 2]],
    ref_idx_store_l0: &[i8],
    mb_idx: usize,
    mb_width: usize,
    mb_slice_id: &[u16],
    cur_slice_id: u16,
    mctx: MbaffCtx,
) -> (i16, i16) {
    let a = get_mv_neighbor_left_mbaff(
        mv_store_l0,
        ref_idx_store_l0,
        mb_idx,
        mb_width,
        0,
        0,
        mb_slice_id,
        cur_slice_id,
        mctx.mbaff,
        mctx.mb_field_decoding,
    );
    let b = get_mv_neighbor_above_mbaff(
        mv_store_l0,
        ref_idx_store_l0,
        mb_idx,
        mb_width,
        0,
        0,
        mb_slice_id,
        cur_slice_id,
        mctx.mbaff,
        mctx.mb_field_decoding,
    );

    let a_zero = match a {
        None => true,
        Some((mv, ri)) => ri == 0 && mv[0] == 0 && mv[1] == 0,
    };
    let b_zero = match b {
        None => true,
        Some((mv, ri)) => ri == 0 && mv[0] == 0 && mv[1] == 0,
    };
    if a_zero || b_zero {
        return (0, 0);
    }

    predict_mv(
        mv_store_l0,
        ref_idx_store_l0,
        mb_idx,
        mb_width,
        0,
        16,
        16,
        0,
        mb_slice_id,
        cur_slice_id,
        mctx,
    )
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(crate) fn derive_spatial_direct_blk(
    mv_store_l0: &[[i16; 2]],
    ref_idx_store_l0: &[i8],
    mv_store_l1: &[[i16; 2]],
    ref_idx_store_l1: &[i8],
    mb_idx: usize,
    mb_width: usize,
    col_pic: Option<&DecodedPicture>,
    col_blk: usize,
    mb_slice_id: &[u16],
    cur_slice_id: u16,
    direct_8x8_inference_flag: bool,
    mctx: MbaffCtx,
    cur_poc: i32,
    cur_bottom: bool,
) -> DirectMvResult {
    let base = derive_spatial_direct_base(
        [
            (mv_store_l0, ref_idx_store_l0),
            (mv_store_l1, ref_idx_store_l1),
        ],
        mb_idx,
        mb_width,
        mb_slice_id,
        cur_slice_id,
        mctx,
    );
    apply_spatial_direct_col_zero(
        base,
        col_pic,
        mb_idx,
        col_blk,
        direct_8x8_inference_flag,
        mctx,
        cur_poc,
        cur_bottom,
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColKind {
    Same,
    FrameFromField,
    FieldFromFrame,
    MbaffFieldFromField,
    FieldFromMbaffField,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn locate_colocated<'a>(
    col_pic: &'a DecodedPicture,
    mb_idx: usize,
    blk: usize,
    direct_8x8_inference_flag: bool,
    mctx: MbaffCtx,
    cur_poc: i32,
    cur_bottom: bool,
) -> (&'a DecodedPicture, usize, ColKind) {
    let w = (col_pic.mb_width as usize).max(1);
    let (mb_x, mb_y) = (mb_idx % w, mb_idx / w);
    let (x8, y8) = ((blk / 4) & 1, blk / 8);
    match &col_pic.view_source {
        Some(ViewSource::Pair(fields)) if mctx.mbaff => {
            let pair = mb_idx / 2;
            let bottom = mb_idx % 2;
            if mctx.mb_field_decoding[pair] {
                const INFERENCE_MAP: [usize; 4] = [0, 5, 10, 15];
                let b = if direct_8x8_inference_flag {
                    INFERENCE_MAP[blk / 4]
                } else {
                    blk
                };
                return (&fields[bottom], pair * 16 + b, ColKind::MbaffFieldFromField);
            }
            let [top, bot] = fields;
            let parity = ((top.pic_order_cnt as i64 - cur_poc as i64).abs()
                >= (bot.pic_order_cnt as i64 - cur_poc as i64).abs())
                as usize;
            let row = 2 * bottom + y8;
            (
                &fields[parity],
                pair * 16 + OFFSET_TO_BLOCK[row][3 * x8],
                ColKind::FrameFromField,
            )
        }
        Some(ViewSource::Pair(fields)) => {
            let [top, bottom] = fields;
            let parity = ((top.pic_order_cnt as i64 - cur_poc as i64).abs()
                >= (bottom.pic_order_cnt as i64 - cur_poc as i64).abs())
                as usize;
            let col_mb = w * (mb_y / 2) + mb_x;
            let row = 2 * (mb_y % 2) + y8;
            (
                &fields[parity],
                col_mb * 16 + OFFSET_TO_BLOCK[row][3 * x8],
                ColKind::FrameFromField,
            )
        }
        Some(ViewSource::FieldOf(frame)) => {
            let mb_field = &frame.motion().mb_field;
            if !mb_field.is_empty() {
                let pair = mb_idx;
                if mb_field.get(pair).copied().unwrap_or(false) {
                    let col_mb = 2 * pair + cur_bottom as usize;
                    const INFERENCE_MAP: [usize; 4] = [0, 5, 10, 15];
                    let b = if direct_8x8_inference_flag {
                        INFERENCE_MAP[blk / 4]
                    } else {
                        blk
                    };
                    return (frame, col_mb * 16 + b, ColKind::FieldFromMbaffField);
                }
                let col_mb = 2 * pair + y8;
                return (
                    frame,
                    col_mb * 16 + OFFSET_TO_BLOCK[2 * y8][3 * x8],
                    ColKind::FieldFromFrame,
                );
            }
            let col_mb = 2 * w * mb_y + mb_x + w * y8;
            (
                frame,
                col_mb * 16 + OFFSET_TO_BLOCK[2 * y8][3 * x8],
                ColKind::FieldFromFrame,
            )
        }
        _ => (
            col_pic,
            colocated_pos(
                col_pic.field_poc,
                col_pic.motion(),
                mb_idx,
                blk,
                direct_8x8_inference_flag,
                mctx,
                cur_poc,
            ),
            ColKind::Same,
        ),
    }
}

pub(crate) fn colocated_pos(
    col_field_poc: [i32; 2],
    col_motion: &Motion,
    mb_idx: usize,
    blk: usize,
    direct_8x8_inference_flag: bool,
    mctx: MbaffCtx,
    cur_poc: i32,
) -> usize {
    const INFERENCE_MAP: [usize; 4] = [0, 5, 10, 15];
    let pair = mb_idx / 2;
    if mctx.mbaff && direct_8x8_inference_flag && pair < col_motion.mb_field.len() {
        let cur_field = mctx.mb_field_decoding[pair];
        if cur_field != col_motion.mb_field[pair] {
            let (x8, y8) = ((blk / 4) & 1, blk / 8);
            let (col_mb, row) = if cur_field {
                (pair * 2 + y8, 2 * y8)
            } else {
                let [top, bottom] = col_field_poc;
                let parity = ((top as i64 - cur_poc as i64).abs()
                    >= (bottom as i64 - cur_poc as i64).abs())
                    as usize;
                (pair * 2 + parity, 2 * (mb_idx % 2) + y8)
            };
            return col_mb * 16 + OFFSET_TO_BLOCK[row][3 * x8];
        }
    }
    let effective_blk = if direct_8x8_inference_flag {
        INFERENCE_MAP[blk / 4]
    } else {
        blk
    };
    mb_idx * 16 + effective_blk
}

pub(crate) fn derive_spatial_direct_base(
    stores: [(&[[i16; 2]], &[i8]); 2],
    mb_idx: usize,
    mb_width: usize,
    mb_slice_id: &[u16],
    cur_slice_id: u16,
    mctx: MbaffCtx,
) -> DirectMvResult {
    let mut ref_idx = [-1i8; 2];
    let mut mv = [[0i16; 2]; 2];
    let mut pred_flag = [false; 2];

    for list in 0..2 {
        let (mv_s, ref_s) = stores[list];

        let a = get_mv_neighbor_left_mbaff(
            mv_s,
            ref_s,
            mb_idx,
            mb_width,
            0,
            0,
            mb_slice_id,
            cur_slice_id,
            mctx.mbaff,
            mctx.mb_field_decoding,
        );
        let b = get_mv_neighbor_above_mbaff(
            mv_s,
            ref_s,
            mb_idx,
            mb_width,
            0,
            0,
            mb_slice_id,
            cur_slice_id,
            mctx.mbaff,
            mctx.mb_field_decoding,
        );
        let c = get_mv_neighbor_above_right_mbaff(
            mv_s,
            ref_s,
            mb_idx,
            mb_width,
            0,
            0,
            16,
            mb_slice_id,
            cur_slice_id,
            mctx.mbaff,
            mctx.mb_field_decoding,
        )
        .or_else(|| {
            get_mv_neighbor_above_left_mbaff(
                mv_s,
                ref_s,
                mb_idx,
                mb_width,
                0,
                0,
                mb_slice_id,
                cur_slice_id,
                mctx.mbaff,
                mctx.mb_field_decoding,
            )
        });

        let ref_a = a.map(|(_, r)| r).unwrap_or(-1);
        let ref_b = b.map(|(_, r)| r).unwrap_or(-1);
        let ref_c = c.map(|(_, r)| r).unwrap_or(-1);

        let min_ref = [ref_a, ref_b, ref_c]
            .iter()
            .filter(|&&r| r >= 0)
            .min()
            .copied()
            .unwrap_or(-1);

        ref_idx[list] = min_ref;

        if min_ref >= 0 {
            pred_flag[list] = true;

            let match_count =
                (ref_a == min_ref) as u8 + (ref_b == min_ref) as u8 + (ref_c == min_ref) as u8;

            if match_count == 1 {
                if ref_a == min_ref {
                    if let Some((m, _)) = a {
                        mv[list] = m;
                        continue;
                    }
                }
                if ref_b == min_ref {
                    if let Some((m, _)) = b {
                        mv[list] = m;
                        continue;
                    }
                }
                if ref_c == min_ref {
                    if let Some((m, _)) = c {
                        mv[list] = m;
                        continue;
                    }
                }
            }

            if let (None, None, Some((m, _))) = (b, c, a) {
                mv[list] = m;
                continue;
            }

            let mv_a = a.map(|(m, _)| m).unwrap_or([0, 0]);
            let mv_b = b.map(|(m, _)| m).unwrap_or([0, 0]);
            let mv_c = c.map(|(m, _)| m).unwrap_or([0, 0]);
            let mut xs = [mv_a[0], mv_b[0], mv_c[0]];
            let mut ys = [mv_a[1], mv_b[1], mv_c[1]];
            xs.sort();
            ys.sort();
            mv[list] = [xs[1], ys[1]];
        }
    }

    if ref_idx[0] < 0 && ref_idx[1] < 0 {
        ref_idx = [0, 0];
        pred_flag = [true, true];
        mv = [[0, 0], [0, 0]];
    }

    (
        mv[0],
        mv[1],
        ref_idx[0],
        ref_idx[1],
        pred_flag[0],
        pred_flag[1],
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_spatial_direct_col_zero(
    base: DirectMvResult,
    col_pic: Option<&DecodedPicture>,
    mb_idx: usize,
    col_blk: usize,
    direct_8x8_inference_flag: bool,
    mctx: MbaffCtx,
    cur_poc: i32,
    cur_bottom: bool,
) -> DirectMvResult {
    let (mut mv_l0, mut mv_l1, ref_idx_l0, ref_idx_l1, pred_l0, pred_l1) = base;

    if let Some(col_pic) = col_pic {
        let (col, col_pos, _) = locate_colocated(
            col_pic,
            mb_idx,
            col_blk,
            direct_8x8_inference_flag,
            mctx,
            cur_poc,
            cur_bottom,
        );
        let col_motion = col.motion();
        if col_pos < col_motion.ref_idx_l0.len() && !col.is_intra {
            let col_ref_l0 = col_motion.ref_idx_l0[col_pos];
            let col_zero = if col_ref_l0 == 0 {
                let col_mv = if col_pos < col_motion.mv_l0.len() {
                    col_motion.mv_l0[col_pos]
                } else {
                    [0, 0]
                };
                col_mv[0].abs() <= 1 && col_mv[1].abs() <= 1
            } else if col_ref_l0 < 0
                && col_pos < col_motion.ref_idx_l1.len()
                && col_motion.ref_idx_l1[col_pos] == 0
            {
                let col_mv_l1 = if col_pos < col_motion.mv_l1.len() {
                    col_motion.mv_l1[col_pos]
                } else {
                    [0, 0]
                };
                col_mv_l1[0].abs() <= 1 && col_mv_l1[1].abs() <= 1
            } else {
                false
            };

            if col_zero {
                if ref_idx_l0 == 0 {
                    mv_l0 = [0, 0];
                }
                if ref_idx_l1 == 0 {
                    mv_l1 = [0, 0];
                }
            }
        }
    }

    (mv_l0, mv_l1, ref_idx_l0, ref_idx_l1, pred_l0, pred_l1)
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(crate) fn derive_temporal_direct_blk(
    col_pic: &DecodedPicture,
    ref_pic_list_l0: &[Arc<DecodedPicture>],
    long_term_l0: &[bool],
    (current_poc, current_field_poc): (i32, [i32; 2]),
    mb_idx: usize,
    blk: usize,
    direct_8x8_inference_flag: bool,
    mctx: MbaffCtx,
    cur_bottom: bool,
) -> ([i16; 2], [i16; 2], i8, i8, bool, bool) {
    const INTRA: ([i16; 2], [i16; 2], i8, i8, bool, bool) = ([0, 0], [0, 0], 0, 0, true, true);
    let (col, col_pos, kind) = locate_colocated(
        col_pic,
        mb_idx,
        blk,
        direct_8x8_inference_flag,
        mctx,
        current_poc,
        cur_bottom,
    );
    let col_motion = col.motion();
    if col.is_intra || col_pos >= col_motion.ref_idx_l0.len() {
        return INTRA;
    }
    let (col_mv, col_ref, col_ref_poc) = if col_motion.ref_idx_l0[col_pos] >= 0 {
        (
            col_motion.mv_l0[col_pos],
            col_motion.ref_idx_l0[col_pos],
            col_motion.ref_poc_l0[col_pos],
        )
    } else if col_motion.ref_idx_l1.get(col_pos).is_some_and(|&r| r >= 0) {
        (
            col_motion.mv_l1[col_pos],
            col_motion.ref_idx_l1[col_pos],
            col_motion.ref_poc_l1.get(col_pos).copied().unwrap_or(-1),
        )
    } else {
        return INTRA;
    };

    let col_is_field = col.structure != PictureStructure::Frame;
    let frame_idx = ref_pic_list_l0
        .iter()
        .position(|p| {
            if col_is_field {
                field_ref_key(p) == col_ref_poc
            } else {
                p.pic_order_cnt == col_ref_poc
            }
        })
        .unwrap_or(0);
    let (cur_field, col_field) = match kind {
        ColKind::MbaffFieldFromField | ColKind::FieldFromMbaffField => (true, true),
        ColKind::FrameFromField => (false, true),
        ColKind::FieldFromFrame => (true, false),
        ColKind::Same => (
            mctx.mbaff && mctx.mb_field_decoding[mb_idx / 2],
            mctx.mbaff
                && col_motion
                    .mb_field
                    .get(col_pos / 32)
                    .copied()
                    .unwrap_or(false),
        ),
    };
    let (ref0, poc, poc0, poc1) = if kind == ColKind::FieldFromMbaffField {
        let parity = if cur_bottom ^ (col_ref & 1 != 0) {
            PictureStructure::BottomField
        } else {
            PictureStructure::TopField
        };
        let ref0 = ref_pic_list_l0
            .iter()
            .position(|p| p.structure == parity && frame_poc_of(p, ref_pic_list_l0) == col_ref_poc)
            .unwrap_or(0);
        let poc0 = ref_pic_list_l0.get(ref0).map_or(0, |p| p.pic_order_cnt);
        (ref0, current_poc, poc0, col_pic.pic_order_cnt)
    } else if kind == ColKind::MbaffFieldFromField {
        let (field_poc, ref_bottom) = (col_ref_poc >> 1, (col_ref_poc & 1) as usize);
        let parity = mb_idx % 2;
        let i = ref_pic_list_l0
            .iter()
            .position(|p| p.field_poc[ref_bottom] == field_poc)
            .unwrap_or(0);
        let k = 2 * i + (ref_bottom != parity) as usize;
        let poc0 = ref_pic_list_l0
            .get(i)
            .map_or(0, |p| p.field_poc[ref_bottom]);
        (
            k,
            current_field_poc[parity],
            poc0,
            col_pic.field_poc[parity],
        )
    } else if kind == ColKind::FrameFromField {
        let (field_poc, bottom) = (col_ref_poc >> 1, (col_ref_poc & 1) as usize);
        let ref0 = ref_pic_list_l0
            .iter()
            .position(|p| p.field_poc[bottom] == field_poc)
            .unwrap_or(0);
        let poc0 = ref_pic_list_l0.get(ref0).map_or(0, |p| p.pic_order_cnt);
        (ref0, current_poc, poc0, col_pic.pic_order_cnt)
    } else if kind == ColKind::FieldFromFrame && !mctx.mbaff {
        let frame_num = ref_pic_list_l0
            .iter()
            .find(|p| frame_poc_of(p, ref_pic_list_l0) == col_ref_poc)
            .map(|p| p.frame_num);
        let parity = if cur_bottom {
            PictureStructure::BottomField
        } else {
            PictureStructure::TopField
        };
        let ref0 = frame_num
            .and_then(|f| {
                ref_pic_list_l0
                    .iter()
                    .position(|p| p.frame_num == f && p.structure == parity)
            })
            .unwrap_or(0);
        let poc0 = ref_pic_list_l0.get(ref0).map_or(0, |p| p.pic_order_cnt);
        (ref0, current_poc, poc0, col_pic.pic_order_cnt)
    } else if cur_field {
        let parity = mb_idx % 2;
        let k = 2 * frame_idx + if col_field { (col_ref & 1) as usize } else { 0 };
        let poc0 = ref_pic_list_l0
            .get(k / 2)
            .map_or(0, |p| p.field_poc[parity ^ (k & 1)]);
        (
            k,
            current_field_poc[parity],
            poc0,
            col_pic.field_poc[parity],
        )
    } else {
        let poc0 = ref_pic_list_l0
            .get(frame_idx)
            .map_or(0, |p| p.pic_order_cnt);
        (frame_idx, current_poc, poc0, col_pic.pic_order_cnt)
    };

    let td = (poc1 - poc0).clamp(-128, 127);
    let list_idx = if mctx.mbaff && cur_field {
        ref0 / 2
    } else {
        ref0
    };
    let long_term = long_term_l0.get(list_idx).copied().unwrap_or(false);
    let scale = if td == 0 || long_term {
        256
    } else {
        let tb = (poc - poc0).clamp(-128, 127);
        let tx = (16384 + (td.abs() >> 1)) / td;
        ((tb * tx + 32) >> 6).clamp(-1024, 1023)
    };
    let mvx = col_mv[0] as i32;
    let mvy = match (cur_field, col_field) {
        (true, false) => col_mv[1] as i32 / 2,
        (false, true) => col_mv[1] as i32 * 2,
        _ => col_mv[1] as i32,
    };
    let mx = (scale * mvx + 128) >> 8;
    let my = (scale * mvy + 128) >> 8;
    (
        [mx as i16, my as i16],
        [(mx - mvx) as i16, (my - mvy) as i16],
        ref0 as i8,
        0,
        true,
        true,
    )
}

pub(crate) fn field_ref_key(p: &DecodedPicture) -> i32 {
    p.pic_order_cnt
        .wrapping_mul(2)
        .wrapping_add((p.structure == PictureStructure::BottomField) as i32)
}

fn frame_poc_of(p: &DecodedPicture, list: &[Arc<DecodedPicture>]) -> i32 {
    if let Some(ViewSource::FieldOf(frame)) = &p.view_source {
        return frame.pic_order_cnt;
    }
    list.iter()
        .filter(|q| q.frame_num == p.frame_num && q.structure != p.structure)
        .map(|q| q.pic_order_cnt)
        .fold(p.pic_order_cnt, i32::min)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn predict_mv(
    mv_store_l0: &[[i16; 2]],
    ref_idx_store_l0: &[i8],
    mb_idx: usize,
    mb_width: usize,
    part_idx: usize,
    part_w: usize,
    part_h: usize,
    ref_idx: i8,
    mb_slice_id: &[u16],
    cur_slice_id: u16,
    mctx: MbaffCtx,
) -> (i16, i16) {
    let py_off = if part_h == 8 && part_w == 16 {
        part_idx * 8
    } else {
        0
    };
    let px_off = if part_w == 8 && part_h == 16 {
        part_idx * 8
    } else {
        0
    };

    let a = get_mv_neighbor_left_mbaff(
        mv_store_l0,
        ref_idx_store_l0,
        mb_idx,
        mb_width,
        py_off,
        px_off,
        mb_slice_id,
        cur_slice_id,
        mctx.mbaff,
        mctx.mb_field_decoding,
    );

    let b = get_mv_neighbor_above_mbaff(
        mv_store_l0,
        ref_idx_store_l0,
        mb_idx,
        mb_width,
        py_off,
        px_off,
        mb_slice_id,
        cur_slice_id,
        mctx.mbaff,
        mctx.mb_field_decoding,
    );

    let c = get_mv_neighbor_above_right_mbaff(
        mv_store_l0,
        ref_idx_store_l0,
        mb_idx,
        mb_width,
        py_off,
        px_off,
        part_w,
        mb_slice_id,
        cur_slice_id,
        mctx.mbaff,
        mctx.mb_field_decoding,
    )
    .or_else(|| {
        get_mv_neighbor_above_left_mbaff(
            mv_store_l0,
            ref_idx_store_l0,
            mb_idx,
            mb_width,
            py_off,
            px_off,
            mb_slice_id,
            cur_slice_id,
            mctx.mbaff,
            mctx.mb_field_decoding,
        )
    });

    if part_w == 16 && part_h == 8 {
        if part_idx == 0 {
            if let Some((mv, ri)) = b {
                if ri == ref_idx {
                    return (mv[0], mv[1]);
                }
            }
        } else if let Some((mv, ri)) = a {
            if ri == ref_idx {
                return (mv[0], mv[1]);
            }
        }
    }
    if part_w == 8 && part_h == 16 {
        if part_idx == 0 {
            if let Some((mv, ri)) = a {
                if ri == ref_idx {
                    return (mv[0], mv[1]);
                }
            }
        } else if let Some((mv, ri)) = c {
            if ri == ref_idx {
                return (mv[0], mv[1]);
            }
        }
    }

    let ref_a = a.map(|(_, r)| r).unwrap_or(-1);
    let ref_b = b.map(|(_, r)| r).unwrap_or(-1);
    let ref_c = c.map(|(_, r)| r).unwrap_or(-1);
    let match_count =
        (ref_a == ref_idx) as u8 + (ref_b == ref_idx) as u8 + (ref_c == ref_idx) as u8;

    if match_count == 1 {
        if ref_a == ref_idx {
            if let Some((mv, _)) = a {
                return (mv[0], mv[1]);
            }
        }
        if ref_b == ref_idx {
            if let Some((mv, _)) = b {
                return (mv[0], mv[1]);
            }
        }
        if ref_c == ref_idx {
            if let Some((mv, _)) = c {
                return (mv[0], mv[1]);
            }
        }
    }

    if let (None, None, Some((mv, _))) = (b, c, a) {
        return (mv[0], mv[1]);
    }

    let mv_a = a.map(|(mv, _)| mv).unwrap_or([0, 0]);
    let mv_b = b.map(|(mv, _)| mv).unwrap_or([0, 0]);
    let mv_c = c.map(|(mv, _)| mv).unwrap_or([0, 0]);

    let mut xs = [mv_a[0], mv_b[0], mv_c[0]];
    let mut ys = [mv_a[1], mv_b[1], mv_c[1]];
    xs.sort();
    ys.sort();
    (xs[1], ys[1])
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn mbaff_mv_at(
    mv_store: &[[i16; 2]],
    ref_idx_store: &[i8],
    mb_idx: usize,
    mb_width: usize,
    xn: i32,
    yn: i32,
    mb_slice_id: &[u16],
    cur_slice_id: u16,
    mb_field_decoding: &[bool],
) -> Option<([i16; 2], i8)> {
    let (mb_n, xw, yw) =
        crate::neighbor::mbaff_neighbor_loc(mb_idx, mb_width, mb_field_decoding, xn, yn, 16, 16)?;
    if mb_slice_id[mb_n] != cur_slice_id {
        return None;
    }
    let blk = OFFSET_TO_BLOCK[yw / 4][xw / 4];
    let mut mv = mv_store[mb_n * 16 + blk];
    let mut ref_idx = ref_idx_store[mb_n * 16 + blk];
    let cur_field = mb_field_decoding[mb_idx / 2];
    let n_field = mb_field_decoding[mb_n / 2];
    if cur_field && !n_field {
        mv[1] /= 2;
        if ref_idx >= 0 {
            ref_idx = ref_idx.saturating_mul(2);
        }
    } else if !cur_field && n_field {
        mv[1] = mv[1].saturating_mul(2);
        if ref_idx >= 0 {
            ref_idx >>= 1;
        }
    }
    Some((mv, ref_idx))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn get_mv_neighbor_left_mbaff(
    mv_store_l0: &[[i16; 2]],
    ref_idx_store_l0: &[i8],
    mb_idx: usize,
    mb_width: usize,
    py_off: usize,
    px_off: usize,
    mb_slice_id: &[u16],
    cur_slice_id: u16,
    mbaff: bool,
    mb_field_decoding: &[bool],
) -> Option<([i16; 2], i8)> {
    if px_off > 0 {
        let lr = py_off / 4;
        let lc = (px_off - 4) / 4;
        let blk = OFFSET_TO_BLOCK[lr][lc];
        Some((
            mv_store_l0[mb_idx * 16 + blk],
            ref_idx_store_l0[mb_idx * 16 + blk],
        ))
    } else if !mbaff {
        let mb_col = mb_idx % mb_width;
        if mb_col == 0 {
            return None;
        }
        let left_mb = mb_idx - 1;
        if mb_slice_id[left_mb] != cur_slice_id {
            return None;
        }
        let blk = OFFSET_TO_BLOCK[py_off / 4][3];
        Some((
            mv_store_l0[left_mb * 16 + blk],
            ref_idx_store_l0[left_mb * 16 + blk],
        ))
    } else {
        mbaff_mv_at(
            mv_store_l0,
            ref_idx_store_l0,
            mb_idx,
            mb_width,
            -1,
            py_off as i32,
            mb_slice_id,
            cur_slice_id,
            mb_field_decoding,
        )
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn get_mv_neighbor_above_mbaff(
    mv_store_l0: &[[i16; 2]],
    ref_idx_store_l0: &[i8],
    mb_idx: usize,
    mb_width: usize,
    py_off: usize,
    px_off: usize,
    mb_slice_id: &[u16],
    cur_slice_id: u16,
    mbaff: bool,
    mb_field_decoding: &[bool],
) -> Option<([i16; 2], i8)> {
    if py_off > 0 {
        let lr = (py_off - 4) / 4;
        let lc = px_off / 4;
        let blk = OFFSET_TO_BLOCK[lr][lc];
        Some((
            mv_store_l0[mb_idx * 16 + blk],
            ref_idx_store_l0[mb_idx * 16 + blk],
        ))
    } else if !mbaff {
        let mb_row = mb_idx / mb_width;
        if mb_row == 0 {
            return None;
        }
        let above_mb = mb_idx - mb_width;
        if mb_slice_id[above_mb] != cur_slice_id {
            return None;
        }
        let blk = OFFSET_TO_BLOCK[3][px_off / 4];
        Some((
            mv_store_l0[above_mb * 16 + blk],
            ref_idx_store_l0[above_mb * 16 + blk],
        ))
    } else {
        mbaff_mv_at(
            mv_store_l0,
            ref_idx_store_l0,
            mb_idx,
            mb_width,
            px_off as i32,
            -1,
            mb_slice_id,
            cur_slice_id,
            mb_field_decoding,
        )
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn get_mv_neighbor_above_right_mbaff(
    mv_store_l0: &[[i16; 2]],
    ref_idx_store_l0: &[i8],
    mb_idx: usize,
    mb_width: usize,
    py_off: usize,
    px_off: usize,
    part_w: usize,
    mb_slice_id: &[u16],
    cur_slice_id: u16,
    mbaff: bool,
    mb_field_decoding: &[bool],
) -> Option<([i16; 2], i8)> {
    let right_col = px_off + part_w;

    if py_off > 0 {
        if right_col < 16 {
            let cur_8x8_col = px_off / 8;
            let tgt_col = right_col;
            let tgt_8x8_col = tgt_col / 8;
            let tgt_8x8_row = (py_off - 4) / 8;
            let cur_8x8_row = py_off / 8;
            let cur_8x8 = cur_8x8_row * 2 + cur_8x8_col;
            let tgt_8x8 = tgt_8x8_row * 2 + tgt_8x8_col;
            if tgt_8x8 > cur_8x8 {
                return None;
            }
            let lr = (py_off - 4) / 4;
            let lc = right_col / 4;
            let blk = OFFSET_TO_BLOCK[lr][lc];
            Some((
                mv_store_l0[mb_idx * 16 + blk],
                ref_idx_store_l0[mb_idx * 16 + blk],
            ))
        } else {
            None
        }
    } else if !mbaff && mb_idx / mb_width > 0 {
        if right_col < 16 {
            let above_mb = mb_idx - mb_width;
            if mb_slice_id[above_mb] != cur_slice_id {
                return None;
            }
            let blk = OFFSET_TO_BLOCK[3][right_col / 4];
            Some((
                mv_store_l0[above_mb * 16 + blk],
                ref_idx_store_l0[above_mb * 16 + blk],
            ))
        } else if mb_idx % mb_width + 1 < mb_width {
            let above_right_mb = mb_idx - mb_width + 1;
            if mb_slice_id[above_right_mb] != cur_slice_id {
                return None;
            }
            let blk = OFFSET_TO_BLOCK[3][0];
            Some((
                mv_store_l0[above_right_mb * 16 + blk],
                ref_idx_store_l0[above_right_mb * 16 + blk],
            ))
        } else {
            None
        }
    } else if mbaff {
        mbaff_mv_at(
            mv_store_l0,
            ref_idx_store_l0,
            mb_idx,
            mb_width,
            right_col as i32,
            -1,
            mb_slice_id,
            cur_slice_id,
            mb_field_decoding,
        )
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn get_mv_neighbor_above_left_mbaff(
    mv_store_l0: &[[i16; 2]],
    ref_idx_store_l0: &[i8],
    mb_idx: usize,
    mb_width: usize,
    py_off: usize,
    px_off: usize,
    mb_slice_id: &[u16],
    cur_slice_id: u16,
    mbaff: bool,
    mb_field_decoding: &[bool],
) -> Option<([i16; 2], i8)> {
    if py_off > 0 && px_off > 0 {
        let blk = OFFSET_TO_BLOCK[(py_off - 4) / 4][(px_off - 4) / 4];
        return Some((
            mv_store_l0[mb_idx * 16 + blk],
            ref_idx_store_l0[mb_idx * 16 + blk],
        ));
    }

    if mbaff {
        return mbaff_mv_at(
            mv_store_l0,
            ref_idx_store_l0,
            mb_idx,
            mb_width,
            px_off as i32 - 1,
            py_off as i32 - 1,
            mb_slice_id,
            cur_slice_id,
            mb_field_decoding,
        );
    }

    let (mb_col, mb_row) = (mb_idx % mb_width, mb_idx / mb_width);
    let (n_mb, n_blk) = if py_off == 0 && px_off == 0 {
        if mb_row == 0 || mb_col == 0 {
            return None;
        }
        (mb_idx - mb_width - 1, OFFSET_TO_BLOCK[3][3])
    } else if py_off == 0 {
        if mb_row == 0 {
            return None;
        }
        (mb_idx - mb_width, OFFSET_TO_BLOCK[3][(px_off - 4) / 4])
    } else if px_off == 0 {
        if mb_col == 0 {
            return None;
        }
        (mb_idx - 1, OFFSET_TO_BLOCK[(py_off - 4) / 4][3])
    } else {
        return None;
    };
    if mb_slice_id[n_mb] != cur_slice_id {
        return None;
    }
    Some((
        mv_store_l0[n_mb * 16 + n_blk],
        ref_idx_store_l0[n_mb * 16 + n_blk],
    ))
}
