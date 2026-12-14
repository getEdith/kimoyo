use alloc::vec::Vec;

use crate::bitstream::BitstreamReader;
use crate::cavlc::parse_residual_block_cavlc;
use crate::deblock::{MbInfo, MbType};
use crate::error::DecodeError;
use crate::mv_pred::{predict_mv, predict_mv_sub, ref_pic_safe, MbaffCtx};
use crate::neighbor::{compute_nc, dequant_4x4_ac_raster, predict_i4x4_mode};
use crate::pixel::Pixel;
use crate::residual::{
    dequant_4x4_full, dequant_8x8, dequant_luma_dc_i16x16, inverse_dct_4x4, inverse_dct_8x8,
    inverse_hadamard_4x4, BLOCK_INDEX_TO_OFFSET, OFFSET_TO_BLOCK, ZIGZAG_4X4, ZIGZAG_4X4_FIELD,
    ZIGZAG_8X8_CAVLC, ZIGZAG_8X8_CAVLC_FIELD,
};
use crate::slice_context::{SliceContext, SliceParams};

impl<P: Pixel> SliceContext<'_, P> {
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::needless_range_loop)]
    pub(crate) fn decode_cavlc_mb(
        &mut self,
        reader: &mut BitstreamReader,
        mb_idx: usize,
        mb_x: usize,
        mb_y: usize,
        sp: &SliceParams,
    ) -> Result<(), DecodeError> {
        let field_scan = self.is_field_scan(mb_idx);
        let zigzag_4x4 = if field_scan {
            &ZIGZAG_4X4_FIELD
        } else {
            &ZIGZAG_4X4
        };
        let zigzag_8x8_cavlc = if field_scan {
            &ZIGZAG_8X8_CAVLC_FIELD
        } else {
            &ZIGZAG_8X8_CAVLC
        };

        let raw_mb_type = reader.read_ue()?;
        let inter_limit = if sp.is_p_slice {
            5
        } else if sp.is_b_slice {
            23
        } else {
            0
        };
        let (mb_type, is_inter) = if (sp.is_p_slice || sp.is_b_slice) && raw_mb_type < inter_limit {
            (raw_mb_type, true)
        } else {
            (raw_mb_type - inter_limit, false)
        };
        if is_inter && sp.is_b_slice {
            let num_ref_l0 = self.effective_num_ref(mb_idx, sp.num_ref_idx_l0_active);
            let num_ref_l1 = self.effective_num_ref(mb_idx, sp.num_ref_idx_l1_active);
            let field_mb = self.mbaff && self.mb_field_decoding[mb_idx / 2];
            let fri = move |r: i8| if field_mb { r / 2 } else { r };
            let mut no_sub_less_8x8_b = true;
            struct SubPart {
                x: usize,
                y: usize,
                w: usize,
                h: usize,
                ref_idx_l0: i8,
                ref_idx_l1: i8,
                mv_l0: [i16; 2],
                mv_l1: [i16; 2],
                pred_l0: bool,
                pred_l1: bool,
            }
            let mut sub_parts: Vec<SubPart> = Vec::new();

            match mb_type {
                1 | 2 => {
                    let is_l0 = mb_type == 1;
                    let num_active = if is_l0 { num_ref_l0 } else { num_ref_l1 };

                    let ref_idx = if num_active > 1 {
                        reader.read_te(num_active - 1)? as i8
                    } else {
                        0
                    };
                    let mvd_x = reader.read_se()? as i16;
                    let mvd_y = reader.read_se()? as i16;

                    let (mv_store_ref, ref_store_ref): (&[[i16; 2]], &[i8]) = if is_l0 {
                        (self.mv_store_l0, self.ref_idx_store_l0)
                    } else {
                        (self.mv_store_l1, self.ref_idx_store_l1)
                    };
                    let (mvp_x, mvp_y) = predict_mv(
                        mv_store_ref,
                        ref_store_ref,
                        mb_idx,
                        self.mb_width as usize,
                        0,
                        16,
                        16,
                        ref_idx,
                        self.mb_slice_id,
                        self.this_slice_id,
                        MbaffCtx {
                            mbaff: self.mbaff,
                            mb_field_decoding: self.mb_field_decoding,
                        },
                    );
                    let mv = [mvp_x.wrapping_add(mvd_x), mvp_y.wrapping_add(mvd_y)];

                    for blk in 0..16 {
                        if is_l0 {
                            self.mv_store_l0[mb_idx * 16 + blk] = mv;
                            self.ref_idx_store_l0[mb_idx * 16 + blk] = ref_idx;
                        } else {
                            self.mv_store_l1[mb_idx * 16 + blk] = mv;
                            self.ref_idx_store_l1[mb_idx * 16 + blk] = ref_idx;
                        }
                    }

                    sub_parts.push(SubPart {
                        x: 0,
                        y: 0,
                        w: 16,
                        h: 16,
                        ref_idx_l0: if is_l0 { ref_idx } else { -1 },
                        ref_idx_l1: if is_l0 { -1 } else { ref_idx },
                        mv_l0: if is_l0 { mv } else { [0, 0] },
                        mv_l1: if is_l0 { [0, 0] } else { mv },
                        pred_l0: is_l0,
                        pred_l1: !is_l0,
                    });
                }
                0 => {
                    if !sp.direct_8x8_inference_flag {
                        no_sub_less_8x8_b = false;
                    }
                    self.derive_direct_mvs(mb_idx, 0, 16, sp);
                    let base = mb_idx * 16;
                    for i8x8 in 0..4 {
                        let blk0 = i8x8 * 4;
                        let mv0 = self.mv_store_l0[base + blk0];
                        let mv1 = self.mv_store_l1[base + blk0];
                        let r0 = self.ref_idx_store_l0[base + blk0];
                        let r1 = self.ref_idx_store_l1[base + blk0];
                        let uniform = (1..4).all(|sub| {
                            let b = blk0 + sub;
                            self.mv_store_l0[base + b] == mv0
                                && self.mv_store_l1[base + b] == mv1
                                && self.ref_idx_store_l0[base + b] == r0
                                && self.ref_idx_store_l1[base + b] == r1
                        });
                        let (blk_row, blk_col) = BLOCK_INDEX_TO_OFFSET[blk0];
                        if uniform {
                            sub_parts.push(SubPart {
                                x: blk_col,
                                y: blk_row,
                                w: 8,
                                h: 8,
                                ref_idx_l0: r0,
                                ref_idx_l1: r1,
                                mv_l0: mv0,
                                mv_l1: mv1,
                                pred_l0: r0 >= 0,
                                pred_l1: r1 >= 0,
                            });
                        } else {
                            for sub in 0..4 {
                                let b = blk0 + sub;
                                let (br, bc) = BLOCK_INDEX_TO_OFFSET[b];
                                let rl0 = self.ref_idx_store_l0[base + b];
                                let rl1 = self.ref_idx_store_l1[base + b];
                                sub_parts.push(SubPart {
                                    x: bc,
                                    y: br,
                                    w: 4,
                                    h: 4,
                                    ref_idx_l0: rl0,
                                    ref_idx_l1: rl1,
                                    mv_l0: self.mv_store_l0[base + b],
                                    mv_l1: self.mv_store_l1[base + b],
                                    pred_l0: rl0 >= 0,
                                    pred_l1: rl1 >= 0,
                                });
                            }
                        }
                    }
                }
                3 => {
                    let ref_idx_l0 = if num_ref_l0 > 1 {
                        reader.read_te(num_ref_l0 - 1)? as i8
                    } else {
                        0
                    };
                    let ref_idx_l1 = if num_ref_l1 > 1 {
                        reader.read_te(num_ref_l1 - 1)? as i8
                    } else {
                        0
                    };

                    let mvd_l0_x = reader.read_se()? as i16;
                    let mvd_l0_y = reader.read_se()? as i16;
                    let (mvp_l0_x, mvp_l0_y) = predict_mv(
                        self.mv_store_l0,
                        self.ref_idx_store_l0,
                        mb_idx,
                        self.mb_width as usize,
                        0,
                        16,
                        16,
                        ref_idx_l0,
                        self.mb_slice_id,
                        self.this_slice_id,
                        MbaffCtx {
                            mbaff: self.mbaff,
                            mb_field_decoding: self.mb_field_decoding,
                        },
                    );
                    let mv_l0 = [
                        mvp_l0_x.wrapping_add(mvd_l0_x),
                        mvp_l0_y.wrapping_add(mvd_l0_y),
                    ];

                    let mvd_l1_x = reader.read_se()? as i16;
                    let mvd_l1_y = reader.read_se()? as i16;
                    let (mvp_l1_x, mvp_l1_y) = predict_mv(
                        self.mv_store_l1,
                        self.ref_idx_store_l1,
                        mb_idx,
                        self.mb_width as usize,
                        0,
                        16,
                        16,
                        ref_idx_l1,
                        self.mb_slice_id,
                        self.this_slice_id,
                        MbaffCtx {
                            mbaff: self.mbaff,
                            mb_field_decoding: self.mb_field_decoding,
                        },
                    );
                    let mv_l1 = [
                        mvp_l1_x.wrapping_add(mvd_l1_x),
                        mvp_l1_y.wrapping_add(mvd_l1_y),
                    ];

                    for blk in 0..16 {
                        self.mv_store_l0[mb_idx * 16 + blk] = mv_l0;
                        self.ref_idx_store_l0[mb_idx * 16 + blk] = ref_idx_l0;
                        self.mv_store_l1[mb_idx * 16 + blk] = mv_l1;
                        self.ref_idx_store_l1[mb_idx * 16 + blk] = ref_idx_l1;
                    }

                    sub_parts.push(SubPart {
                        x: 0,
                        y: 0,
                        w: 16,
                        h: 16,
                        ref_idx_l0,
                        ref_idx_l1,
                        mv_l0,
                        mv_l1,
                        pred_l0: true,
                        pred_l1: true,
                    });
                }
                4..=21 => {
                    #[rustfmt::skip]
                        #[allow(clippy::type_complexity)]
                        const B_PART_TABLE: [(usize, usize, [(bool, bool); 2]); 18] = [
                            (16, 8, [(true,false),(true,false)]),
                            (8, 16, [(true,false),(true,false)]),
                            (16, 8, [(false,true),(false,true)]),
                            (8, 16, [(false,true),(false,true)]),
                            (16, 8, [(true,false),(false,true)]),
                            (8, 16, [(true,false),(false,true)]),
                            (16, 8, [(false,true),(true,false)]),
                            (8, 16, [(false,true),(true,false)]),
                            (16, 8, [(true,false),(true,true)]),
                            (8, 16, [(true,false),(true,true)]),
                            (16, 8, [(false,true),(true,true)]),
                            (8, 16, [(false,true),(true,true)]),
                            (16, 8, [(true,true),(true,false)]),
                            (8, 16, [(true,true),(true,false)]),
                            (16, 8, [(true,true),(false,true)]),
                            (8, 16, [(true,true),(false,true)]),
                            (16, 8, [(true,true),(true,true)]),
                            (8, 16, [(true,true),(true,true)]),
                        ];
                    let entry = B_PART_TABLE[(mb_type - 4) as usize];
                    let (part_w, part_h) = (entry.0, entry.1);
                    let pred_flags = entry.2;

                    let mut part_ref_l0 = [-1i8; 2];
                    let mut part_ref_l1 = [-1i8; 2];
                    for p in 0..2 {
                        if pred_flags[p].0 && num_ref_l0 > 1 {
                            part_ref_l0[p] = reader.read_te(num_ref_l0 - 1)? as i8;
                        } else if pred_flags[p].0 {
                            part_ref_l0[p] = 0;
                        }
                    }
                    for p in 0..2 {
                        if pred_flags[p].1 && num_ref_l1 > 1 {
                            part_ref_l1[p] = reader.read_te(num_ref_l1 - 1)? as i8;
                        } else if pred_flags[p].1 {
                            part_ref_l1[p] = 0;
                        }
                    }

                    let mut mv_l0_parts = [[0i16; 2]; 2];
                    let mut mv_l1_parts = [[0i16; 2]; 2];
                    for p in 0..2 {
                        if pred_flags[p].0 {
                            let (py_off, px_off) =
                                if part_h == 8 { (p * 8, 0) } else { (0, p * 8) };
                            for r in (0..part_h).step_by(4) {
                                for c in (0..part_w).step_by(4) {
                                    let lr = (py_off + r) / 4;
                                    let lc = (px_off + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    self.ref_idx_store_l0[mb_idx * 16 + blk] = part_ref_l0[p];
                                }
                            }
                            let mvd_x = reader.read_se()? as i16;
                            let mvd_y = reader.read_se()? as i16;
                            let (mvp_x, mvp_y) = predict_mv(
                                self.mv_store_l0,
                                self.ref_idx_store_l0,
                                mb_idx,
                                self.mb_width as usize,
                                p,
                                part_w,
                                part_h,
                                part_ref_l0[p],
                                self.mb_slice_id,
                                self.this_slice_id,
                                MbaffCtx {
                                    mbaff: self.mbaff,
                                    mb_field_decoding: self.mb_field_decoding,
                                },
                            );
                            mv_l0_parts[p] = [mvp_x.wrapping_add(mvd_x), mvp_y.wrapping_add(mvd_y)];
                            for r in (0..part_h).step_by(4) {
                                for c in (0..part_w).step_by(4) {
                                    let lr = (py_off + r) / 4;
                                    let lc = (px_off + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    self.mv_store_l0[mb_idx * 16 + blk] = mv_l0_parts[p];
                                }
                            }
                        }
                    }
                    for p in 0..2 {
                        if pred_flags[p].1 {
                            let (py_off, px_off) =
                                if part_h == 8 { (p * 8, 0) } else { (0, p * 8) };
                            for r in (0..part_h).step_by(4) {
                                for c in (0..part_w).step_by(4) {
                                    let lr = (py_off + r) / 4;
                                    let lc = (px_off + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    self.ref_idx_store_l1[mb_idx * 16 + blk] = part_ref_l1[p];
                                }
                            }
                            let mvd_x = reader.read_se()? as i16;
                            let mvd_y = reader.read_se()? as i16;
                            let (mvp_x, mvp_y) = predict_mv(
                                self.mv_store_l1,
                                self.ref_idx_store_l1,
                                mb_idx,
                                self.mb_width as usize,
                                p,
                                part_w,
                                part_h,
                                part_ref_l1[p],
                                self.mb_slice_id,
                                self.this_slice_id,
                                MbaffCtx {
                                    mbaff: self.mbaff,
                                    mb_field_decoding: self.mb_field_decoding,
                                },
                            );
                            mv_l1_parts[p] = [mvp_x.wrapping_add(mvd_x), mvp_y.wrapping_add(mvd_y)];
                            for r in (0..part_h).step_by(4) {
                                for c in (0..part_w).step_by(4) {
                                    let lr = (py_off + r) / 4;
                                    let lc = (px_off + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    self.mv_store_l1[mb_idx * 16 + blk] = mv_l1_parts[p];
                                }
                            }
                        }
                    }

                    for p in 0..2 {
                        let (py_off, px_off) = if part_h == 8 { (p * 8, 0) } else { (0, p * 8) };
                        sub_parts.push(SubPart {
                            x: px_off,
                            y: py_off,
                            w: part_w,
                            h: part_h,
                            ref_idx_l0: part_ref_l0[p],
                            ref_idx_l1: part_ref_l1[p],
                            mv_l0: mv_l0_parts[p],
                            mv_l1: mv_l1_parts[p],
                            pred_l0: pred_flags[p].0,
                            pred_l1: pred_flags[p].1,
                        });
                    }
                }
                22 => {
                    #[rustfmt::skip]
                        const B_SUB_TABLE: [(usize, usize, bool, bool); 13] = [
                            (8, 8, false, false),
                            (8, 8, true, false),
                            (8, 8, false, true),
                            (8, 8, true, true),
                            (8, 4, true, false),
                            (4, 8, true, false),
                            (8, 4, false, true),
                            (4, 8, false, true),
                            (8, 4, true, true),
                            (4, 8, true, true),
                            (4, 4, true, false),
                            (4, 4, false, true),
                            (4, 4, true, true),
                        ];

                    let sub_mb_origins = [(0, 0), (0, 8), (8, 0), (8, 8)];
                    let mut sub_mb_types = [0u32; 4];
                    for smt in &mut sub_mb_types {
                        let v = reader.read_ue()?;
                        if v > 12 {
                            return Err(DecodeError::InvalidSyntax("B sub_mb_type out of range"));
                        }
                        *smt = v;
                    }
                    if sub_mb_types
                        .iter()
                        .any(|&smt| smt > 3 || (smt == 0 && !sp.direct_8x8_inference_flag))
                    {
                        no_sub_less_8x8_b = false;
                    }

                    let mut sub_ref_l0 = [-1i8; 4];
                    let mut sub_ref_l1 = [-1i8; 4];
                    for smb in 0..4 {
                        if sub_mb_types[smb] == 0 {
                            continue;
                        }
                        let (_, _, pl0, _) = B_SUB_TABLE[sub_mb_types[smb] as usize];
                        if pl0 && num_ref_l0 > 1 {
                            sub_ref_l0[smb] = reader.read_te(num_ref_l0 - 1)? as i8;
                        } else if pl0 {
                            sub_ref_l0[smb] = 0;
                        }
                    }
                    for smb in 0..4 {
                        if sub_mb_types[smb] == 0 {
                            continue;
                        }
                        let (_, _, _, pl1) = B_SUB_TABLE[sub_mb_types[smb] as usize];
                        if pl1 && num_ref_l1 > 1 {
                            sub_ref_l1[smb] = reader.read_te(num_ref_l1 - 1)? as i8;
                        } else if pl1 {
                            sub_ref_l1[smb] = 0;
                        }
                    }

                    for list in 0..2 {
                        let ref_store = if list == 0 {
                            &mut self.ref_idx_store_l0
                        } else {
                            &mut self.ref_idx_store_l1
                        };
                        let sub_ref = if list == 0 { &sub_ref_l0 } else { &sub_ref_l1 };
                        for smb in 0..4 {
                            let (sy, sx) = sub_mb_origins[smb];
                            for r in (0..8).step_by(4) {
                                for c in (0..8).step_by(4) {
                                    let lr = (sy + r) / 4;
                                    let lc = (sx + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    ref_store[mb_idx * 16 + blk] = sub_ref[smb];
                                }
                            }
                        }
                    }

                    struct SubLayout {
                        smb: usize,
                        sx: usize,
                        sy: usize,
                        sub_w: usize,
                        sub_h: usize,
                        pl0: bool,
                        pl1: bool,
                        offsets: Vec<(usize, usize)>,
                    }
                    let mut layouts: Vec<SubLayout> = Vec::new();
                    for smb in 0..4 {
                        let (sy, sx) = sub_mb_origins[smb];
                        let smt = sub_mb_types[smb] as usize;
                        if smt == 0 {
                            layouts.push(SubLayout {
                                smb,
                                sx,
                                sy,
                                sub_w: 8,
                                sub_h: 8,
                                pl0: false,
                                pl1: false,
                                offsets: vec![(0, 0)],
                            });
                            continue;
                        }
                        let (sub_w, sub_h, pl0, pl1) = B_SUB_TABLE[smt];
                        let offsets = match (sub_w, sub_h) {
                            (8, 8) => vec![(0, 0)],
                            (8, 4) => vec![(0, 0), (0, 4)],
                            (4, 8) => vec![(0, 0), (4, 0)],
                            (4, 4) => vec![(0, 0), (4, 0), (0, 4), (4, 4)],
                            _ => unreachable!(),
                        };
                        layouts.push(SubLayout {
                            smb,
                            sx,
                            sy,
                            sub_w,
                            sub_h,
                            pl0,
                            pl1,
                            offsets,
                        });
                    }

                    for layout in &layouts {
                        if sub_mb_types[layout.smb] == 0 {
                            self.derive_direct_mvs(mb_idx, layout.smb * 4, 4, sp);
                        }
                    }

                    struct SubMv {
                        mv_l0: [i16; 2],
                        mv_l1: [i16; 2],
                    }
                    let mut sub_mvs: Vec<SubMv> = Vec::new();
                    for layout in &layouts {
                        for &(_dx, _dy) in &layout.offsets {
                            sub_mvs.push(SubMv {
                                mv_l0: [0; 2],
                                mv_l1: [0; 2],
                            });
                        }
                    }

                    let mut idx = 0;
                    for layout in &layouts {
                        if sub_mb_types[layout.smb] == 0 {
                            idx += 1;
                            continue;
                        }
                        for &(dx, dy) in &layout.offsets {
                            if layout.pl0 {
                                let px = layout.sx + dx;
                                let py = layout.sy + dy;
                                let mvd_x = reader.read_se()? as i16;
                                let mvd_y = reader.read_se()? as i16;
                                let (mvp_x, mvp_y) = predict_mv_sub(
                                    self.mv_store_l0,
                                    self.ref_idx_store_l0,
                                    mb_idx,
                                    self.mb_width as usize,
                                    px,
                                    py,
                                    layout.sub_w,
                                    layout.sub_h,
                                    sub_ref_l0[layout.smb],
                                    self.mb_slice_id,
                                    self.this_slice_id,
                                    MbaffCtx {
                                        mbaff: self.mbaff,
                                        mb_field_decoding: self.mb_field_decoding,
                                    },
                                );
                                let mv = [mvp_x.wrapping_add(mvd_x), mvp_y.wrapping_add(mvd_y)];
                                sub_mvs[idx].mv_l0 = mv;
                                for r in (0..layout.sub_h).step_by(4) {
                                    for c in (0..layout.sub_w).step_by(4) {
                                        let lr = (py + r) / 4;
                                        let lc = (px + c) / 4;
                                        let blk = OFFSET_TO_BLOCK[lr][lc];
                                        self.mv_store_l0[mb_idx * 16 + blk] = mv;
                                    }
                                }
                            }
                            idx += 1;
                        }
                    }

                    idx = 0;
                    for layout in &layouts {
                        if sub_mb_types[layout.smb] == 0 {
                            idx += 1;
                            continue;
                        }
                        for &(dx, dy) in &layout.offsets {
                            if layout.pl1 {
                                let px = layout.sx + dx;
                                let py = layout.sy + dy;
                                let mvd_x = reader.read_se()? as i16;
                                let mvd_y = reader.read_se()? as i16;
                                let (mvp_x, mvp_y) = predict_mv_sub(
                                    self.mv_store_l1,
                                    self.ref_idx_store_l1,
                                    mb_idx,
                                    self.mb_width as usize,
                                    px,
                                    py,
                                    layout.sub_w,
                                    layout.sub_h,
                                    sub_ref_l1[layout.smb],
                                    self.mb_slice_id,
                                    self.this_slice_id,
                                    MbaffCtx {
                                        mbaff: self.mbaff,
                                        mb_field_decoding: self.mb_field_decoding,
                                    },
                                );
                                let mv = [mvp_x.wrapping_add(mvd_x), mvp_y.wrapping_add(mvd_y)];
                                sub_mvs[idx].mv_l1 = mv;
                                for r in (0..layout.sub_h).step_by(4) {
                                    for c in (0..layout.sub_w).step_by(4) {
                                        let lr = (py + r) / 4;
                                        let lc = (px + c) / 4;
                                        let blk = OFFSET_TO_BLOCK[lr][lc];
                                        self.mv_store_l1[mb_idx * 16 + blk] = mv;
                                    }
                                }
                            }
                            idx += 1;
                        }
                    }

                    idx = 0;
                    for layout in &layouts {
                        if sub_mb_types[layout.smb] == 0 {
                            let base = mb_idx * 16;
                            let blk0 = OFFSET_TO_BLOCK[layout.sy / 4][layout.sx / 4];
                            let mv0 = self.mv_store_l0[base + blk0];
                            let mv1 = self.mv_store_l1[base + blk0];
                            let r0 = self.ref_idx_store_l0[base + blk0];
                            let r1 = self.ref_idx_store_l1[base + blk0];
                            let uniform = (1..4).all(|sub| {
                                let b = blk0 + sub;
                                self.mv_store_l0[base + b] == mv0
                                    && self.mv_store_l1[base + b] == mv1
                                    && self.ref_idx_store_l0[base + b] == r0
                                    && self.ref_idx_store_l1[base + b] == r1
                            });
                            if uniform {
                                sub_parts.push(SubPart {
                                    x: layout.sx,
                                    y: layout.sy,
                                    w: 8,
                                    h: 8,
                                    ref_idx_l0: r0,
                                    ref_idx_l1: r1,
                                    mv_l0: mv0,
                                    mv_l1: mv1,
                                    pred_l0: r0 >= 0,
                                    pred_l1: r1 >= 0,
                                });
                            } else {
                                for dr in (0..8).step_by(4) {
                                    for dc in (0..8).step_by(4) {
                                        let lr = (layout.sy + dr) / 4;
                                        let lc = (layout.sx + dc) / 4;
                                        let blk = OFFSET_TO_BLOCK[lr][lc];
                                        let mv_l0 = self.mv_store_l0[base + blk];
                                        let mv_l1 = self.mv_store_l1[base + blk];
                                        let ri_l0 = self.ref_idx_store_l0[base + blk];
                                        let ri_l1 = self.ref_idx_store_l1[base + blk];
                                        sub_parts.push(SubPart {
                                            x: layout.sx + dc,
                                            y: layout.sy + dr,
                                            w: 4,
                                            h: 4,
                                            ref_idx_l0: ri_l0,
                                            ref_idx_l1: ri_l1,
                                            mv_l0,
                                            mv_l1,
                                            pred_l0: ri_l0 >= 0,
                                            pred_l1: ri_l1 >= 0,
                                        });
                                    }
                                }
                            }
                            idx += 1;
                        } else {
                            let smt = sub_mb_types[layout.smb] as usize;
                            let (_, _, pl0, pl1) = B_SUB_TABLE[smt];
                            for &(dx, dy) in &layout.offsets {
                                sub_parts.push(SubPart {
                                    x: layout.sx + dx,
                                    y: layout.sy + dy,
                                    w: layout.sub_w,
                                    h: layout.sub_h,
                                    ref_idx_l0: sub_ref_l0[layout.smb],
                                    ref_idx_l1: sub_ref_l1[layout.smb],
                                    mv_l0: sub_mvs[idx].mv_l0,
                                    mv_l1: sub_mvs[idx].mv_l1,
                                    pred_l0: pl0,
                                    pred_l1: pl1,
                                });
                                idx += 1;
                            }
                        }
                    }
                }
                _ => return Err(DecodeError::InvalidSyntax("invalid B-slice mb_type")),
            }

            let cbp_code = reader.read_ue()? as usize;
            let cbp = crate::residual::map_cbp(cbp_code, false, sp.monochrome)
                .ok_or(DecodeError::from("invalid coded_block_pattern"))?;
            let cbp_luma = cbp & 0x0F;
            let cbp_chroma = cbp >> 4;

            let use_8x8_dct_b = sp.transform_8x8_mode_flag
                && cbp_luma != 0
                && no_sub_less_8x8_b
                && reader.read_bit()? != 0;
            self.mb_is_8x8dct[mb_idx] = use_8x8_dct_b;

            let qp_y = if cbp_luma != 0 || cbp_chroma != 0 {
                let mb_qp_delta = Self::read_mb_qp_delta(reader)?;
                self.next_qp(mb_qp_delta)
            } else {
                self.prev_mb_qp
            };
            self.prev_mb_qp = qp_y;

            let mut luma_residual = [0i32; 256];
            if use_8x8_dct_b {
                for i8x8 in 0..4 {
                    if cbp_luma & (1 << i8x8) == 0 {
                        for sub in 0..4 {
                            self.nc_luma[mb_idx * 16 + i8x8 * 4 + sub] = 0;
                        }
                        continue;
                    }
                    let mut block_8x8 = [0i32; 64];
                    for i4x4 in 0..4 {
                        let blk = i8x8 * 4 + i4x4;
                        let nc = compute_nc(
                            self.nc_luma,
                            mb_idx,
                            self.mb_width as usize,
                            blk,
                            16,
                            self.mb_slice_id,
                            self.this_slice_id,
                            self.mbaff,
                            self.mb_field_decoding,
                        );
                        let mut quad_coeffs = [0i32; 16];
                        let tc = parse_residual_block_cavlc(reader, &mut quad_coeffs, 16, nc)?;
                        self.nc_luma[mb_idx * 16 + blk] = tc;
                        let scan_base = i4x4 * 16;
                        for k in 0..16 {
                            if quad_coeffs[k] != 0 {
                                block_8x8[zigzag_8x8_cavlc[scan_base + k]] = quad_coeffs[k];
                            }
                        }
                    }
                    dequant_8x8(
                        &mut block_8x8,
                        qp_y + P::QP_BD_OFFSET,
                        &sp.scaling_list_8x8[1],
                    );
                    inverse_dct_8x8(&mut block_8x8);
                    let row_off = (i8x8 / 2) * 8;
                    let col_off = (i8x8 % 2) * 8;
                    for r in 0..8 {
                        for c in 0..8 {
                            luma_residual[(row_off + r) * 16 + col_off + c] = block_8x8[r * 8 + c];
                        }
                    }
                }
            } else {
                for blk in 0..16 {
                    if cbp_luma & (1 << (blk / 4)) != 0 {
                        let nc = compute_nc(
                            self.nc_luma,
                            mb_idx,
                            self.mb_width as usize,
                            blk,
                            16,
                            self.mb_slice_id,
                            self.this_slice_id,
                            self.mbaff,
                            self.mb_field_decoding,
                        );
                        let mut block_coeffs = [0i32; 16];
                        let tc = parse_residual_block_cavlc(reader, &mut block_coeffs, 16, nc)?;
                        self.nc_luma[mb_idx * 16 + blk] = tc;

                        let mut raster = [0i32; 16];
                        for i in 0..16 {
                            let (r, c) = zigzag_4x4[i];
                            raster[r * 4 + c] = block_coeffs[i];
                        }
                        dequant_4x4_full(
                            &mut raster,
                            qp_y + P::QP_BD_OFFSET,
                            &sp.scaling_list_4x4[3],
                        );
                        inverse_dct_4x4(&mut raster);

                        let (blk_row, blk_col) = BLOCK_INDEX_TO_OFFSET[blk];
                        for r in 0..4 {
                            for c in 0..4 {
                                luma_residual[(blk_row + r) * 16 + blk_col + c] = raster[r * 4 + c];
                            }
                        }
                    }
                }
            }

            for sub_part in &sub_parts {
                let mut luma_pred = [P::default(); 256];

                if sub_part.pred_l0 && sub_part.pred_l1 {
                    let mut pred_l0 = vec![P::default(); sub_part.w * sub_part.h];
                    let mut pred_l1 = vec![P::default(); sub_part.w * sub_part.h];
                    let ref_l0 = ref_pic_safe(sp.ref_pic_list_l0, fri(sub_part.ref_idx_l0))
                        .ok_or(DecodeError::InvalidSyntax("empty ref list"))?;
                    let (
                        mc_y_l0,
                        ref_stride_l0,
                        ref_y_off_l0,
                        _mc_cy_l0,
                        _c_ref_stride_l0,
                        _c_ref_off_l0,
                    ) = self.mc_params(mb_idx, mb_y, ref_l0.width as usize, sub_part.ref_idx_l0);
                    P::luma_mc(
                        ref_l0,
                        (mb_x + sub_part.x) as i32,
                        mc_y_l0 + sub_part.y as i32,
                        sub_part.mv_l0[0] as i32,
                        sub_part.mv_l0[1] as i32,
                        sub_part.w,
                        sub_part.h,
                        &mut pred_l0,
                        ref_stride_l0,
                        ref_y_off_l0,
                    );
                    let ref_l1 = ref_pic_safe(sp.ref_pic_list_l1, fri(sub_part.ref_idx_l1))
                        .ok_or(DecodeError::InvalidSyntax("empty ref list"))?;
                    let (
                        mc_y_l1,
                        ref_stride_l1,
                        ref_y_off_l1,
                        _mc_cy_l1,
                        _c_ref_stride_l1,
                        _c_ref_off_l1,
                    ) = self.mc_params(mb_idx, mb_y, ref_l1.width as usize, sub_part.ref_idx_l1);
                    P::luma_mc(
                        ref_l1,
                        (mb_x + sub_part.x) as i32,
                        mc_y_l1 + sub_part.y as i32,
                        sub_part.mv_l1[0] as i32,
                        sub_part.mv_l1[1] as i32,
                        sub_part.w,
                        sub_part.h,
                        &mut pred_l1,
                        ref_stride_l1,
                        ref_y_off_l1,
                    );
                    sp.wctx
                        .mb(self.mbaff && self.mb_field_decoding[mb_idx / 2], mb_idx)
                        .apply_bi(
                            &pred_l0,
                            &pred_l1,
                            &mut luma_pred,
                            sub_part.ref_idx_l0 as usize,
                            sub_part.ref_idx_l1 as usize,
                            false,
                            0,
                        );
                } else if sub_part.pred_l0 {
                    let ref_pic = ref_pic_safe(sp.ref_pic_list_l0, fri(sub_part.ref_idx_l0))
                        .ok_or(DecodeError::InvalidSyntax("empty ref list"))?;
                    let (mc_y, ref_stride, ref_y_off, _mc_cy, _c_ref_stride, _c_ref_off) =
                        self.mc_params(mb_idx, mb_y, ref_pic.width as usize, sub_part.ref_idx_l0);
                    P::luma_mc(
                        ref_pic,
                        (mb_x + sub_part.x) as i32,
                        mc_y + sub_part.y as i32,
                        sub_part.mv_l0[0] as i32,
                        sub_part.mv_l0[1] as i32,
                        sub_part.w,
                        sub_part.h,
                        &mut luma_pred,
                        ref_stride,
                        ref_y_off,
                    );
                    if sp.use_weight == 1 {
                        sp.wctx
                            .mb(self.mbaff && self.mb_field_decoding[mb_idx / 2], mb_idx)
                            .apply_uni(&mut luma_pred, 0, sub_part.ref_idx_l0 as usize, false, 0);
                    }
                } else if sub_part.pred_l1 {
                    let ref_pic = ref_pic_safe(sp.ref_pic_list_l1, fri(sub_part.ref_idx_l1))
                        .ok_or(DecodeError::InvalidSyntax("empty ref list"))?;
                    let (mc_y, ref_stride, ref_y_off, _mc_cy, _c_ref_stride, _c_ref_off) =
                        self.mc_params(mb_idx, mb_y, ref_pic.width as usize, sub_part.ref_idx_l1);
                    P::luma_mc(
                        ref_pic,
                        (mb_x + sub_part.x) as i32,
                        mc_y + sub_part.y as i32,
                        sub_part.mv_l1[0] as i32,
                        sub_part.mv_l1[1] as i32,
                        sub_part.w,
                        sub_part.h,
                        &mut luma_pred,
                        ref_stride,
                        ref_y_off,
                    );
                    if sp.use_weight == 1 {
                        sp.wctx
                            .mb(self.mbaff && self.mb_field_decoding[mb_idx / 2], mb_idx)
                            .apply_uni(&mut luma_pred, 1, sub_part.ref_idx_l1 as usize, false, 0);
                    }
                }

                crate::residual::put_pred_residual(
                    &mut self.frame.y,
                    self.ly_offset + sub_part.y * self.ly_stride + mb_x + sub_part.x,
                    self.ly_stride,
                    &luma_pred,
                    sub_part.w,
                    &luma_residual[sub_part.y * 16 + sub_part.x..],
                    16,
                    (sub_part.w, sub_part.h),
                );
            }

            for sub_part in sub_parts.iter() {
                let m0 = if sub_part.pred_l0 {
                    let pic = ref_pic_safe(sp.ref_pic_list_l0, fri(sub_part.ref_idx_l0))
                        .ok_or(DecodeError::InvalidSyntax("empty ref list"))?;
                    Some((&**pic, sub_part.ref_idx_l0, sub_part.mv_l0))
                } else {
                    None
                };
                let m1 = if sub_part.pred_l1 {
                    let pic = ref_pic_safe(sp.ref_pic_list_l1, fri(sub_part.ref_idx_l1))
                        .ok_or(DecodeError::InvalidSyntax("empty ref list"))?;
                    Some((&**pic, sub_part.ref_idx_l1, sub_part.mv_l1))
                } else {
                    None
                };
                self.predict_chroma_part(
                    mb_idx,
                    mb_x,
                    mb_y,
                    sp,
                    (sub_part.x, sub_part.y, sub_part.w, sub_part.h),
                    m0,
                    m1,
                );
            }
            self.decode_chroma_residual_cavlc(reader, mb_idx, mb_x, cbp_chroma, qp_y, false, sp)?;

            self.mb_info[mb_idx] = MbInfo {
                mb_type: MbType::Inter,
                qp_y,
                ..Default::default()
            };
            return Ok(());
        } else if is_inter {
            let is_p8x8 = mb_type == 3 || mb_type == 4;

            let mut sub_mb_types = [0u32; 4];
            if is_p8x8 {
                for smt in &mut sub_mb_types {
                    *smt = reader.read_ue()?;
                }
            }

            #[derive(Clone, Copy, Default)]
            struct SubPart {
                x: usize,
                y: usize,
                w: usize,
                h: usize,
                ref_idx: i8,
                mv: [i16; 2],
            }
            let mut sub_parts = [SubPart::default(); 16];
            let mut sub_part_count = 0usize;

            if is_p8x8 {
                let sub_mb_origins = [(0, 0), (0, 8), (8, 0), (8, 8)];

                let eff_num_ref_l0 = self.effective_num_ref(mb_idx, sp.num_ref_idx_l0_active);
                let mut sub_ref = [0i8; 4];
                if mb_type == 3 {
                    for sr in &mut sub_ref {
                        if eff_num_ref_l0 > 1 {
                            *sr = reader.read_te(eff_num_ref_l0 - 1)? as i8;
                        }
                    }
                }
                for smb in 0..4 {
                    let (sy, sx) = sub_mb_origins[smb];
                    let ref_idx = sub_ref[smb];

                    let sub_parts_layout = match sub_mb_types[smb] {
                        0 => [(0, 0, 8, 8), (0, 0, 0, 0), (0, 0, 0, 0), (0, 0, 0, 0)],
                        1 => [(0, 0, 8, 4), (0, 4, 8, 4), (0, 0, 0, 0), (0, 0, 0, 0)],
                        2 => [(0, 0, 4, 8), (4, 0, 4, 8), (0, 0, 0, 0), (0, 0, 0, 0)],
                        3 => [(0, 0, 4, 4), (4, 0, 4, 4), (0, 4, 4, 4), (4, 4, 4, 4)],
                        _ => return Err(DecodeError::from("invalid sub_mb_type")),
                    };
                    let layout_count = match sub_mb_types[smb] {
                        0 => 1,
                        1 | 2 => 2,
                        3 => 4,
                        _ => unreachable!(),
                    };

                    for &(dx, dy, spw, sph) in sub_parts_layout.iter().take(layout_count) {
                        let px = sx + dx;
                        let py = sy + dy;
                        let mvd_x = reader.read_se()? as i16;
                        let mvd_y = reader.read_se()? as i16;
                        let (mvp_x, mvp_y) = predict_mv_sub(
                            self.mv_store_l0,
                            self.ref_idx_store_l0,
                            mb_idx,
                            self.mb_width as usize,
                            px,
                            py,
                            spw,
                            sph,
                            ref_idx,
                            self.mb_slice_id,
                            self.this_slice_id,
                            MbaffCtx {
                                mbaff: self.mbaff,
                                mb_field_decoding: self.mb_field_decoding,
                            },
                        );
                        let mv = [mvp_x.wrapping_add(mvd_x), mvp_y.wrapping_add(mvd_y)];
                        for r in (0..sph).step_by(4) {
                            for c in (0..spw).step_by(4) {
                                let lr = (py + r) / 4;
                                let lc = (px + c) / 4;
                                let blk = OFFSET_TO_BLOCK[lr][lc];
                                self.mv_store_l0[mb_idx * 16 + blk] = mv;
                                self.ref_idx_store_l0[mb_idx * 16 + blk] = ref_idx;
                            }
                        }

                        sub_parts[sub_part_count] = SubPart {
                            x: px,
                            y: py,
                            w: spw,
                            h: sph,
                            ref_idx,
                            mv,
                        };
                        sub_part_count += 1;
                    }
                }
            } else {
                let (part_w, part_h, num_parts) = match mb_type {
                    0 => (16usize, 16usize, 1usize),
                    1 => (16, 8, 2),
                    2 => (8, 16, 2),
                    _ => unreachable!(),
                };

                let eff_num_ref_l0 = self.effective_num_ref(mb_idx, sp.num_ref_idx_l0_active);
                let mut part_ref = [0i8; 2];
                for ref_entry in part_ref.iter_mut().take(num_parts) {
                    if eff_num_ref_l0 > 1 {
                        *ref_entry = reader.read_te(eff_num_ref_l0 - 1)? as i8;
                    }
                }

                #[allow(clippy::needless_range_loop)]
                for p in 0..num_parts {
                    let mvd_x = reader.read_se()? as i16;
                    let mvd_y = reader.read_se()? as i16;
                    let (mvp_x, mvp_y) = predict_mv(
                        self.mv_store_l0,
                        self.ref_idx_store_l0,
                        mb_idx,
                        self.mb_width as usize,
                        p,
                        part_w,
                        part_h,
                        part_ref[p],
                        self.mb_slice_id,
                        self.this_slice_id,
                        MbaffCtx {
                            mbaff: self.mbaff,
                            mb_field_decoding: self.mb_field_decoding,
                        },
                    );
                    let mv = [mvp_x.wrapping_add(mvd_x), mvp_y.wrapping_add(mvd_y)];
                    let (py_off, px_off) = match mb_type {
                        1 => (p * 8, 0),
                        2 => (0, p * 8),
                        _ => (0, 0),
                    };

                    for r in (0..part_h).step_by(4) {
                        for c in (0..part_w).step_by(4) {
                            let lr = (py_off + r) / 4;
                            let lc = (px_off + c) / 4;
                            let blk = OFFSET_TO_BLOCK[lr][lc];
                            self.mv_store_l0[mb_idx * 16 + blk] = mv;
                            self.ref_idx_store_l0[mb_idx * 16 + blk] = part_ref[p];
                        }
                    }

                    sub_parts[sub_part_count] = SubPart {
                        x: px_off,
                        y: py_off,
                        w: part_w,
                        h: part_h,
                        ref_idx: part_ref[p],
                        mv,
                    };
                    sub_part_count += 1;
                }
            }

            let cbp_code = reader.read_ue()? as usize;
            let cbp = crate::residual::map_cbp(cbp_code, false, sp.monochrome)
                .ok_or(DecodeError::from("invalid coded_block_pattern"))?;
            let cbp_luma = cbp & 0x0F;
            let cbp_chroma = cbp >> 4;
            let no_sub_less_8x8 = if is_p8x8 {
                sub_mb_types.iter().all(|&smt| smt == 0)
            } else {
                true
            };
            let use_8x8_dct = sp.transform_8x8_mode_flag
                && cbp_luma != 0
                && no_sub_less_8x8
                && reader.read_bit()? != 0;
            self.mb_is_8x8dct[mb_idx] = use_8x8_dct;

            let qp_y = if cbp_luma != 0 || cbp_chroma != 0 {
                let mb_qp_delta = Self::read_mb_qp_delta(reader)?;
                self.next_qp(mb_qp_delta)
            } else {
                self.prev_mb_qp
            };
            self.prev_mb_qp = qp_y;
            let mut luma_residual = [0i32; 256];
            if use_8x8_dct {
                let scale_8x8 = if is_inter {
                    &sp.scaling_list_8x8[1]
                } else {
                    &sp.scaling_list_8x8[0]
                };
                for i8x8 in 0..4 {
                    if cbp_luma & (1 << i8x8) == 0 {
                        continue;
                    }
                    let mut block_8x8 = [0i32; 64];
                    for i4x4 in 0..4 {
                        let blk = i8x8 * 4 + i4x4;
                        let nc = compute_nc(
                            self.nc_luma,
                            mb_idx,
                            self.mb_width as usize,
                            blk,
                            16,
                            self.mb_slice_id,
                            self.this_slice_id,
                            self.mbaff,
                            self.mb_field_decoding,
                        );
                        let mut quad_coeffs = [0i32; 16];
                        let tc = parse_residual_block_cavlc(reader, &mut quad_coeffs, 16, nc)?;
                        self.nc_luma[mb_idx * 16 + blk] = tc;
                        let scan_base = i4x4 * 16;
                        for k in 0..16 {
                            if quad_coeffs[k] != 0 {
                                block_8x8[zigzag_8x8_cavlc[scan_base + k]] = quad_coeffs[k];
                            }
                        }
                    }
                    dequant_8x8(&mut block_8x8, qp_y + P::QP_BD_OFFSET, scale_8x8);
                    inverse_dct_8x8(&mut block_8x8);
                    let row_off = (i8x8 / 2) * 8;
                    let col_off = (i8x8 % 2) * 8;
                    for r in 0..8 {
                        for c in 0..8 {
                            luma_residual[(row_off + r) * 16 + col_off + c] = block_8x8[r * 8 + c];
                        }
                    }
                }
            } else {
                for blk in 0..16 {
                    if cbp_luma & (1 << (blk / 4)) != 0 {
                        let nc = compute_nc(
                            self.nc_luma,
                            mb_idx,
                            self.mb_width as usize,
                            blk,
                            16,
                            self.mb_slice_id,
                            self.this_slice_id,
                            self.mbaff,
                            self.mb_field_decoding,
                        );
                        let mut block_coeffs = [0i32; 16];
                        let tc = parse_residual_block_cavlc(reader, &mut block_coeffs, 16, nc)?;
                        self.nc_luma[mb_idx * 16 + blk] = tc;

                        let mut raster = [0i32; 16];
                        for i in 0..16 {
                            let (r, c) = zigzag_4x4[i];
                            raster[r * 4 + c] = block_coeffs[i];
                        }
                        dequant_4x4_full(
                            &mut raster,
                            qp_y + P::QP_BD_OFFSET,
                            &sp.scaling_list_4x4[3],
                        );
                        inverse_dct_4x4(&mut raster);

                        let (blk_row, blk_col) = BLOCK_INDEX_TO_OFFSET[blk];
                        for r in 0..4 {
                            for c in 0..4 {
                                luma_residual[(blk_row + r) * 16 + blk_col + c] = raster[r * 4 + c];
                            }
                        }
                    }
                }
            }

            for sub_part in sub_parts.iter().take(sub_part_count) {
                let fri = self.frame_ref_idx(mb_idx, sub_part.ref_idx);
                let ref_pic = sp
                    .ref_pic_list
                    .get(fri as usize)
                    .or_else(|| sp.ref_pic_list.last())
                    .ok_or(DecodeError::InvalidSyntax(
                        "P sub-partition references empty ref_pic_list",
                    ))?;
                let (mc_y, ref_stride, ref_y_off, _mc_cy, _c_ref_stride, _c_ref_off) =
                    self.mc_params(mb_idx, mb_y, ref_pic.width as usize, sub_part.ref_idx);
                let mut luma_pred = [P::default(); 256];
                P::luma_mc(
                    ref_pic,
                    (mb_x + sub_part.x) as i32,
                    mc_y + sub_part.y as i32,
                    sub_part.mv[0] as i32,
                    sub_part.mv[1] as i32,
                    sub_part.w,
                    sub_part.h,
                    &mut luma_pred,
                    ref_stride,
                    ref_y_off,
                );
                if sp.use_weight == 1 {
                    sp.wctx
                        .mb(self.mbaff && self.mb_field_decoding[mb_idx / 2], mb_idx)
                        .apply_uni(&mut luma_pred, 0, sub_part.ref_idx as usize, false, 0);
                }
                crate::residual::put_pred_residual(
                    &mut self.frame.y,
                    self.ly_offset + sub_part.y * self.ly_stride + mb_x + sub_part.x,
                    self.ly_stride,
                    &luma_pred,
                    sub_part.w,
                    &luma_residual[sub_part.y * 16 + sub_part.x..],
                    16,
                    (sub_part.w, sub_part.h),
                );
            }

            for sub_part in sub_parts.iter().take(sub_part_count) {
                let pic = sp
                    .ref_pic_list
                    .get(self.frame_ref_idx(mb_idx, sub_part.ref_idx) as usize)
                    .or_else(|| sp.ref_pic_list.last())
                    .ok_or(DecodeError::InvalidSyntax(
                        "P sub-partition chroma references empty ref_pic_list",
                    ))?;
                self.predict_chroma_part(
                    mb_idx,
                    mb_x,
                    mb_y,
                    sp,
                    (sub_part.x, sub_part.y, sub_part.w, sub_part.h),
                    Some((&**pic, sub_part.ref_idx, sub_part.mv)),
                    None,
                );
            }
            self.decode_chroma_residual_cavlc(reader, mb_idx, mb_x, cbp_chroma, qp_y, false, sp)?;

            self.mb_info[mb_idx] = MbInfo {
                mb_type: MbType::Inter,
                qp_y,
                ..Default::default()
            };
            return Ok(());
        }

        let above_mb_avail = self
            .above_mb(mb_idx)
            .is_some_and(|above| self.is_intra_neighbor_avail(above, sp));
        let left_halves = self.left_intra_avail(mb_idx, sp);
        let left_mb_avail = left_halves[0] && left_halves[1];
        let above_left_mb_avail = self.intra_corner_avail(mb_idx, -1, -1, sp);
        let above_right_mb_avail = self.intra_corner_avail(mb_idx, 16, -1, sp);

        let intra_chroma_pred_mode;
        let cbp_chroma: u8;
        let qp_y;

        if mb_type == 0 {
            let use_8x8_intra = sp.transform_8x8_mode_flag && reader.read_bit()? != 0;
            self.mb_is_8x8dct[mb_idx] = use_8x8_intra;

            let intra_avail = self.intra_avail_map(sp);

            let num_modes = if use_8x8_intra { 4 } else { 16 };
            let mut pred_modes = [2u8; 16];
            for blk_idx in 0..num_modes {
                let blk = if use_8x8_intra { blk_idx * 4 } else { blk_idx };
                let prev_flag = reader.read_bit()?;
                let predicted = predict_i4x4_mode(
                    self.i4x4_modes,
                    mb_idx,
                    self.mb_width as usize,
                    blk,
                    self.mb_slice_id,
                    self.this_slice_id,
                    &intra_avail,
                    self.mbaff,
                    self.mb_field_decoding,
                );
                let mode = if prev_flag != 0 {
                    predicted
                } else {
                    let rem = reader.read_bits(3)? as u8;
                    if rem < predicted {
                        rem
                    } else {
                        rem + 1
                    }
                };
                if use_8x8_intra {
                    for sub in 0..4 {
                        pred_modes[blk_idx * 4 + sub] = mode;
                        self.i4x4_modes[mb_idx * 16 + blk_idx * 4 + sub] = mode;
                    }
                } else {
                    pred_modes[blk] = mode;
                    self.i4x4_modes[mb_idx * 16 + blk] = mode;
                }
            }
            intra_chroma_pred_mode = if sp.monochrome {
                0
            } else {
                reader.read_ue()? as u8
            };

            let cbp_code = reader.read_ue()? as usize;
            let cbp = crate::residual::map_cbp(cbp_code, true, sp.monochrome)
                .ok_or(DecodeError::from("invalid coded_block_pattern"))?;
            let cbp_luma = cbp & 0x0F;
            cbp_chroma = cbp >> 4;

            if cbp_luma != 0 || cbp_chroma != 0 {
                let mb_qp_delta = Self::read_mb_qp_delta(reader)?;
                qp_y = self.next_qp(mb_qp_delta);
            } else {
                qp_y = self.prev_mb_qp;
            }
            self.prev_mb_qp = qp_y;

            if use_8x8_intra {
                let mut luma_residual = [0i32; 256];
                for i8x8 in 0..4 {
                    if cbp_luma & (1 << i8x8) == 0 {
                        continue;
                    }
                    let mut block_8x8 = [0i32; 64];
                    for i4x4 in 0..4 {
                        let blk = i8x8 * 4 + i4x4;
                        let nc = compute_nc(
                            self.nc_luma,
                            mb_idx,
                            self.mb_width as usize,
                            blk,
                            16,
                            self.mb_slice_id,
                            self.this_slice_id,
                            self.mbaff,
                            self.mb_field_decoding,
                        );
                        let mut quad_coeffs = [0i32; 16];
                        let tc = parse_residual_block_cavlc(reader, &mut quad_coeffs, 16, nc)?;
                        self.nc_luma[mb_idx * 16 + blk] = tc;
                        let scan_base = i4x4 * 16;
                        for k in 0..16 {
                            if quad_coeffs[k] != 0 {
                                block_8x8[zigzag_8x8_cavlc[scan_base + k]] = quad_coeffs[k];
                            }
                        }
                    }
                    dequant_8x8(
                        &mut block_8x8,
                        qp_y + P::QP_BD_OFFSET,
                        &sp.scaling_list_8x8[0],
                    );
                    inverse_dct_8x8(&mut block_8x8);

                    let row_off = (i8x8 / 2) * 8;
                    let col_off = (i8x8 % 2) * 8;
                    for r in 0..8 {
                        for c in 0..8 {
                            luma_residual[(row_off + r) * 16 + col_off + c] = block_8x8[r * 8 + c];
                        }
                    }
                }
                for i8x8 in 0..4 {
                    self.reconstruct_luma_8x8_block(
                        i8x8,
                        mb_x,
                        pred_modes[i8x8 * 4],
                        &luma_residual,
                        above_mb_avail,
                        left_halves,
                        above_left_mb_avail,
                        above_right_mb_avail,
                    );
                }
            } else {
                for blk in 0..16 {
                    let (blk_row, blk_col) = BLOCK_INDEX_TO_OFFSET[blk];
                    let px = mb_x + blk_col;
                    let py = mb_y + blk_row;

                    let mut block_coeffs = [0i32; 16];
                    if cbp_luma & (1 << (blk / 4)) != 0 {
                        let nc = compute_nc(
                            self.nc_luma,
                            mb_idx,
                            self.mb_width as usize,
                            blk,
                            16,
                            self.mb_slice_id,
                            self.this_slice_id,
                            self.mbaff,
                            self.mb_field_decoding,
                        );
                        let tc = parse_residual_block_cavlc(reader, &mut block_coeffs, 16, nc)?;
                        self.nc_luma[mb_idx * 16 + blk] = tc;

                        let mut raster = [0i32; 16];
                        for i in 0..16 {
                            let (r, c) = zigzag_4x4[i];
                            raster[r * 4 + c] = block_coeffs[i];
                        }
                        block_coeffs = raster;

                        dequant_4x4_full(
                            &mut block_coeffs,
                            qp_y + P::QP_BD_OFFSET,
                            &sp.scaling_list_4x4[0],
                        );
                    }
                    inverse_dct_4x4(&mut block_coeffs);
                    self.reconstruct_luma_4x4_block(
                        px,
                        py,
                        mb_x,
                        mb_y,
                        blk,
                        pred_modes[blk],
                        &block_coeffs,
                        above_mb_avail,
                        left_halves,
                        above_left_mb_avail,
                        above_right_mb_avail,
                    );
                }
            }
        } else if mb_type <= 24 {
            let mt = mb_type - 1;
            let intra16x16_pred_mode = (mt % 4) as u8;
            cbp_chroma = ((mt / 4) % 3) as u8;
            let cbp_luma = if mt >= 12 { 15u8 } else { 0u8 };

            intra_chroma_pred_mode = if sp.monochrome {
                0
            } else {
                reader.read_ue()? as u8
            };

            let mb_qp_delta = Self::read_mb_qp_delta(reader)?;
            qp_y = self.next_qp(mb_qp_delta);
            self.prev_mb_qp = qp_y;

            let mut luma_dc = [0i32; 16];
            let nc_dc = compute_nc(
                self.nc_luma,
                mb_idx,
                self.mb_width as usize,
                0,
                16,
                self.mb_slice_id,
                self.this_slice_id,
                self.mbaff,
                self.mb_field_decoding,
            );
            parse_residual_block_cavlc(reader, &mut luma_dc, 16, nc_dc)?;

            let mut luma_ac_scan = [[0i32; 15]; 16];
            if cbp_luma != 0 {
                for blk in 0..16 {
                    let nc = compute_nc(
                        self.nc_luma,
                        mb_idx,
                        self.mb_width as usize,
                        blk,
                        16,
                        self.mb_slice_id,
                        self.this_slice_id,
                        self.mbaff,
                        self.mb_field_decoding,
                    );
                    let tc = parse_residual_block_cavlc(reader, &mut luma_ac_scan[blk], 15, nc)?;
                    self.nc_luma[mb_idx * 16 + blk] = tc;
                }
            }

            let mut luma_dc_raster = [0i32; 16];
            for i in 0..16 {
                let (r, c) = zigzag_4x4[i];
                luma_dc_raster[r * 4 + c] = luma_dc[i];
            }
            inverse_hadamard_4x4(&mut luma_dc_raster);
            dequant_luma_dc_i16x16(
                &mut luma_dc_raster,
                qp_y + P::QP_BD_OFFSET,
                sp.scaling_list_4x4[0][0],
            );

            const DC_RASTER_TO_BLOCK: [usize; 16] =
                [0, 1, 4, 5, 2, 3, 6, 7, 8, 9, 12, 13, 10, 11, 14, 15];

            let mut luma_residual = [0i32; 256];
            for blk in 0..16 {
                let (blk_row, blk_col) = BLOCK_INDEX_TO_OFFSET[blk];
                let mut block_raster = [0i32; 16];
                let dc_idx = DC_RASTER_TO_BLOCK.iter().position(|&b| b == blk).unwrap();
                block_raster[0] = luma_dc_raster[dc_idx];

                if cbp_luma != 0 {
                    for scan_idx in 0..15 {
                        let (r, c) = zigzag_4x4[scan_idx + 1];
                        block_raster[r * 4 + c] = luma_ac_scan[blk][scan_idx];
                    }
                    dequant_4x4_ac_raster(
                        &mut block_raster,
                        qp_y + P::QP_BD_OFFSET,
                        &sp.scaling_list_4x4[0],
                    );
                }

                inverse_dct_4x4(&mut block_raster);

                for r in 0..4 {
                    for c in 0..4 {
                        luma_residual[(blk_row + r) * 16 + blk_col + c] = block_raster[r * 4 + c];
                    }
                }
            }

            self.reconstruct_luma_16x16(
                mb_x,
                intra16x16_pred_mode,
                &luma_residual,
                above_mb_avail,
                left_mb_avail,
                above_left_mb_avail,
            );
        } else if mb_type == 25 {
            reader.align_to_byte();
            self.write_pcm_samples(
                || reader.read_bits(P::BIT_DEPTH as u8).ok().map(|v| v as i32),
                mb_x,
                sp.monochrome,
            )?;
            for blk in 0..16 {
                self.nc_luma[mb_idx * 16 + blk] = 16;
            }
            for blk in 0..8 {
                self.nc_cb[mb_idx * 8 + blk] = 16;
                self.nc_cr[mb_idx * 8 + blk] = 16;
            }
            self.mb_info[mb_idx] = MbInfo {
                mb_type: MbType::Ipcm,
                qp_y: 0,
                ..Default::default()
            };
            return Ok(());
        } else {
            return Err(DecodeError::from("unsupported mb_type for I slice"));
        }

        self.mb_info[mb_idx] = MbInfo {
            mb_type: MbType::Intra,
            qp_y,
            ..Default::default()
        };

        self.write_chroma_intra_pred(
            mb_x,
            intra_chroma_pred_mode,
            above_mb_avail,
            left_halves,
            above_left_mb_avail,
        );
        self.decode_chroma_residual_cavlc(reader, mb_idx, mb_x, cbp_chroma, qp_y, true, sp)?;
        Ok(())
    }
}
