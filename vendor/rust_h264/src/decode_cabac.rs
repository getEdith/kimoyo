#![allow(clippy::needless_range_loop)]

use crate::cabac::CabacReader;
use crate::deblock::{MbInfo, MbType};
use crate::error::DecodeError;
use crate::mv_pred::{predict_mv, predict_mv_sub, ref_pic_safe, MbaffCtx};
use crate::neighbor::{
    cabac_amvd, cabac_neighbor_nz_luma, cabac_neighbor_ref, dequant_4x4_ac_raster,
    predict_i4x4_mode,
};
use crate::pixel::Pixel;
use crate::residual::{
    dequant_4x4_full, dequant_8x8, dequant_luma_dc_i16x16, inverse_dct_4x4, inverse_dct_8x8,
    inverse_hadamard_4x4, BLOCK_INDEX_TO_OFFSET, OFFSET_TO_BLOCK, ZIGZAG_4X4, ZIGZAG_4X4_FIELD,
    ZIGZAG_8X8_CABAC, ZIGZAG_8X8_CABAC_FIELD,
};
use crate::slice_context::{SliceContext, SliceParams};

pub(crate) enum CabacMbResult {
    Decoded,
    EndOfSlice,
}

impl<P: Pixel> SliceContext<'_, P> {
    #[allow(clippy::needless_range_loop)]
    #[allow(clippy::too_many_arguments)]
    fn decode_mbaff_field_flag(
        &mut self,
        cr: &mut CabacReader,
        st: &mut [u8; 1024],
        mb_idx: usize,
    ) {
        let pair_addr = mb_idx / 2;
        let pair_col = pair_addr % self.mb_width as usize;
        let pair_row = pair_addr / self.mb_width as usize;
        let cond = |pair: usize| {
            (self.mb_slice_id[pair * 2] == self.this_slice_id && self.mb_field_decoding[pair])
                as u16
        };
        let cond_a = if pair_col > 0 { cond(pair_addr - 1) } else { 0 };
        let cond_b = if pair_row > 0 {
            cond(pair_addr - self.mb_width as usize)
        } else {
            0
        };
        let ctx_idx = 70 + cond_a + cond_b;
        self.mb_field_decoding[pair_addr] = cr.get_cabac(&mut st[ctx_idx as usize]) != 0;
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn decode_cabac_mb(
        &mut self,
        cr: &mut CabacReader,
        st: &mut [u8; 1024],
        rbsp: &[u8],
        mb_idx: usize,
        mb_x: usize,
        mb_y: usize,
        sp: &SliceParams,
    ) -> Result<CabacMbResult, DecodeError> {
        let first_mb_addr = if self.mbaff {
            (sp.first_mb_in_slice as usize) * 2
        } else {
            sp.first_mb_in_slice as usize
        };
        let should_check_terminate = if self.mbaff {
            false
        } else {
            mb_idx > first_mb_addr
        };
        if should_check_terminate && cr.get_cabac_terminate() != 0 {
            return Ok(CabacMbResult::EndOfSlice);
        }

        if self.mbaff && !(sp.is_p_slice || sp.is_b_slice) {
            if mb_idx.is_multiple_of(2) {
                self.decode_mbaff_field_flag(cr, st, mb_idx);
            }
        }
        if !(sp.is_p_slice || sp.is_b_slice) {
            self.set_mb_layout(mb_idx, mb_x, mb_y);
        }

        let zigzag_tables = |field_scan: bool| {
            if field_scan {
                (&ZIGZAG_4X4_FIELD, &ZIGZAG_8X8_CABAC_FIELD)
            } else {
                (&ZIGZAG_4X4, &ZIGZAG_8X8_CABAC)
            }
        };
        let (zigzag_4x4, zigzag_8x8_cabac) = zigzag_tables(self.is_field_scan(mb_idx));

        if sp.is_p_slice || sp.is_b_slice {
            let skip_ctx = |ctx: &Self, idx: usize| {
                let left = ctx.left_mb(idx).is_none_or(|l| ctx.mb_skip[l]);
                let top = ctx.above_mb(idx).is_none_or(|a| ctx.mb_skip[a]);
                (left, top)
            };
            let is_top = mb_idx.is_multiple_of(2);
            let lookahead = if self.mbaff && !is_top {
                self.mbaff_skip_lookahead.take()
            } else {
                None
            };
            let is_skip = match lookahead {
                Some(skip) => skip,
                None => {
                    let (left_skip, top_skip) = skip_ctx(self, mb_idx);
                    cr.decode_mb_skip(st, left_skip, top_skip, sp.is_b_slice)
                }
            };

            if self.mbaff && is_top {
                if is_skip {
                    self.mb_skip[mb_idx] = true;
                    let (left_skip, top_skip) = skip_ctx(self, mb_idx + 1);
                    let bottom_skip = cr.decode_mb_skip(st, left_skip, top_skip, sp.is_b_slice);
                    *self.mbaff_skip_lookahead = Some(bottom_skip);
                    if !bottom_skip {
                        self.decode_mbaff_field_flag(cr, st, mb_idx);
                    }
                } else {
                    self.decode_mbaff_field_flag(cr, st, mb_idx);
                }
            }
            self.set_mb_layout(mb_idx, mb_x, mb_y);
            let (zigzag_4x4, zigzag_8x8_cabac) = zigzag_tables(self.is_field_scan(mb_idx));

            if is_skip {
                self.mb_skip[mb_idx] = true;
                if sp.is_p_slice {
                    self.decode_p_skip_mb(mb_idx, mb_x, mb_y, sp);
                } else {
                    self.decode_b_skip_mb(mb_idx, mb_x, mb_y, sp);
                }
                for blk in 0..16 {
                    self.mvd_store[mb_idx * 16 + blk] = [0, 0];
                    self.mvd_store_l1[mb_idx * 16 + blk] = [0, 0];
                }
                self.mb_info[mb_idx] = MbInfo {
                    mb_type: MbType::Inter,
                    qp_y: self.prev_mb_qp,
                    ..Default::default()
                };
                self.last_qp_delta_nonzero = false;
                return Ok(CabacMbResult::Decoded);
            }

            let raw_mb_type = if sp.is_p_slice {
                cr.decode_p_mb_type(st)
            } else {
                let left_not_direct = if let Some(left) = self.left_mb(mb_idx) {
                    !self.mb_is_direct[left]
                } else {
                    false
                };
                let top_not_direct = if let Some(above) = self.above_mb(mb_idx) {
                    !self.mb_is_direct[above]
                } else {
                    false
                };
                cr.decode_b_mb_type(st, left_not_direct, top_not_direct)
            };

            let intra_limit = if sp.is_p_slice { 5 } else { 23 };
            if raw_mb_type >= intra_limit {
                let i_mb_type = raw_mb_type - intra_limit;

                for blk in 0..16 {
                    self.ref_idx_store_l0[mb_idx * 16 + blk] = -1;
                    self.ref_idx_store_l1[mb_idx * 16 + blk] = -1;
                }

                let above_mb_avail = self
                    .above_mb(mb_idx)
                    .is_some_and(|above| self.is_intra_neighbor_avail(above, sp));
                let left_halves = self.left_intra_avail(mb_idx, sp);
                let left_mb_avail = left_halves[0] && left_halves[1];
                let above_left_mb_avail = self.intra_corner_avail(mb_idx, -1, -1, sp);
                let above_right_mb_avail = self.intra_corner_avail(mb_idx, 16, -1, sp);

                let intra_avail = self.intra_avail_map(sp);

                if i_mb_type == 0 {
                    let nts = {
                        let left = if let Some(left) = self.left_mb(mb_idx) {
                            self.mb_is_8x8dct[left] as usize
                        } else {
                            0
                        };
                        let top = if let Some(above) = self.above_mb(mb_idx) {
                            self.mb_is_8x8dct[above] as usize
                        } else {
                            0
                        };
                        left + top
                    };
                    let use_8x8_intra_pb =
                        sp.transform_8x8_mode_flag && cr.get_cabac(&mut st[399 + nts]) != 0;
                    self.mb_is_8x8dct[mb_idx] = use_8x8_intra_pb;

                    let num_modes = if use_8x8_intra_pb { 4 } else { 16 };
                    let mut pred_modes = [2u8; 16];
                    for blk_idx in 0..num_modes {
                        let blk = if use_8x8_intra_pb {
                            blk_idx * 4
                        } else {
                            blk_idx
                        };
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
                        let mode = cr.decode_intra4x4_pred_mode(st, predicted);
                        if use_8x8_intra_pb {
                            for sub in 0..4 {
                                pred_modes[blk_idx * 4 + sub] = mode;
                                self.i4x4_modes[mb_idx * 16 + blk_idx * 4 + sub] = mode;
                            }
                        } else {
                            pred_modes[blk] = mode;
                            self.i4x4_modes[mb_idx * 16 + blk] = mode;
                        }
                    }
                    let left_cm = if let Some(left) = self.left_mb(mb_idx) {
                        self.mb_chroma_pred[left]
                    } else {
                        0
                    };
                    let top_cm = if let Some(above) = self.above_mb(mb_idx) {
                        self.mb_chroma_pred[above]
                    } else {
                        0
                    };
                    let intra_chroma_pred_mode = if sp.monochrome {
                        0
                    } else {
                        cr.decode_chroma_pred_mode(st, left_cm, top_cm)
                    };
                    self.mb_chroma_pred[mb_idx] = intra_chroma_pred_mode;

                    let (left_cbp, top_cbp, left_cbp_c, top_cbp_c) =
                        self.cabac_cbp_context(mb_idx, false);
                    let cbp_luma = cr.decode_cbp_luma(st, left_cbp, top_cbp);
                    let cbp_chroma = if sp.monochrome {
                        0
                    } else {
                        cr.decode_cbp_chroma(st, left_cbp_c, top_cbp_c)
                    };
                    self.mb_cbp[mb_idx] = (cbp_luma as u16) | ((cbp_chroma as u16) << 4);

                    let qp_y = if cbp_luma != 0 || cbp_chroma != 0 {
                        let delta = cr.decode_mb_qp_delta(st, self.last_qp_delta_nonzero);
                        self.last_qp_delta_nonzero = delta != 0;
                        self.next_qp(delta)
                    } else {
                        self.last_qp_delta_nonzero = false;
                        self.prev_mb_qp
                    };
                    self.prev_mb_qp = qp_y;

                    if use_8x8_intra_pb {
                        let mut luma_residual = [0i32; 256];
                        for i8x8 in 0..4 {
                            if cbp_luma & (1 << i8x8) != 0 {
                                let (coeffs, tc) = cr.decode_residual_cabac_field(
                                    st,
                                    5,
                                    64,
                                    self.is_field_coded(mb_idx),
                                );
                                let tc_per = tc.div_ceil(4);
                                for sub in 0..4 {
                                    self.nc_luma[mb_idx * 16 + i8x8 * 4 + sub] = tc_per;
                                }
                                let mut block_8x8 = [0i32; 64];
                                for &(pos, val) in coeffs {
                                    block_8x8[zigzag_8x8_cabac[pos]] = val;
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
                                        luma_residual[(row_off + r) * 16 + col_off + c] =
                                            block_8x8[r * 8 + c];
                                    }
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
                                let left_nz = cabac_neighbor_nz_luma(
                                    self.nc_luma,
                                    mb_idx,
                                    self.mb_width as usize,
                                    blk,
                                    true,
                                    true,
                                    self.mb_slice_id,
                                    self.this_slice_id,
                                    self.mbaff,
                                    self.mb_field_decoding,
                                );
                                let top_nz = cabac_neighbor_nz_luma(
                                    self.nc_luma,
                                    mb_idx,
                                    self.mb_width as usize,
                                    blk,
                                    false,
                                    true,
                                    self.mb_slice_id,
                                    self.this_slice_id,
                                    self.mbaff,
                                    self.mb_field_decoding,
                                );
                                if cr.decode_coded_block_flag(st, 2, left_nz, top_nz) {
                                    let (coeffs, tc) = cr.decode_residual_cabac_field(
                                        st,
                                        2,
                                        16,
                                        self.is_field_coded(mb_idx),
                                    );
                                    self.nc_luma[mb_idx * 16 + blk] = tc;
                                    for &(pos, val) in coeffs {
                                        let (r, c) = zigzag_4x4[pos];
                                        block_coeffs[r * 4 + c] = val;
                                    }
                                    dequant_4x4_full(
                                        &mut block_coeffs,
                                        qp_y + P::QP_BD_OFFSET,
                                        &sp.scaling_list_4x4[0],
                                    );
                                }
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

                    let _chroma_width = (self.width / 2) as usize;
                    let _chroma_mb_x = mb_x / 2;
                    let _chroma_mb_y = mb_y / 2;
                    self.write_chroma_intra_pred(
                        mb_x,
                        intra_chroma_pred_mode,
                        above_mb_avail,
                        left_halves,
                        above_left_mb_avail,
                    );
                    self.decode_chroma_residual_cabac(
                        cr, st, mb_idx, mb_x, cbp_chroma, qp_y, true, sp,
                    );
                    self.mb_info[mb_idx] = MbInfo {
                        mb_type: MbType::Intra,
                        qp_y,
                        ..Default::default()
                    };
                } else if i_mb_type <= 24 {
                    self.is_i16x16[mb_idx] = true;
                    let mt = i_mb_type - 1;
                    let i16_pred = (mt % 4) as u8;
                    let cbp_chroma = ((mt / 4) % 3) as u8;
                    let cbp_luma = if mt >= 12 { 15u8 } else { 0u8 };
                    let left_cm = if let Some(left) = self.left_mb(mb_idx) {
                        self.mb_chroma_pred[left]
                    } else {
                        0
                    };
                    let top_cm = if let Some(above) = self.above_mb(mb_idx) {
                        self.mb_chroma_pred[above]
                    } else {
                        0
                    };
                    let intra_chroma_pred_mode = if sp.monochrome {
                        0
                    } else {
                        cr.decode_chroma_pred_mode(st, left_cm, top_cm)
                    };
                    self.mb_chroma_pred[mb_idx] = intra_chroma_pred_mode;

                    let delta = cr.decode_mb_qp_delta(st, self.last_qp_delta_nonzero);
                    self.last_qp_delta_nonzero = delta != 0;
                    let qp_y = self.next_qp(delta);
                    self.prev_mb_qp = qp_y;

                    let mut luma_dc = [0i32; 16];
                    let dc_left_nz = if let Some(left) = self.left_mb(mb_idx) {
                        (self.mb_cbp[left] >> 8) & 1 != 0
                    } else {
                        true
                    };
                    let dc_top_nz = if let Some(above) = self.above_mb(mb_idx) {
                        (self.mb_cbp[above] >> 8) & 1 != 0
                    } else {
                        true
                    };
                    if cr.decode_coded_block_flag(st, 0, dc_left_nz, dc_top_nz) {
                        let (coeffs, _) =
                            cr.decode_residual_cabac_field(st, 0, 16, self.is_field_coded(mb_idx));
                        for &(p, v) in coeffs {
                            luma_dc[p] = v;
                        }
                        self.mb_cbp[mb_idx] |= 0x100;
                    }

                    let mut luma_ac = [[0i32; 15]; 16];
                    if cbp_luma != 0 {
                        for blk in 0..16 {
                            let left_nz = cabac_neighbor_nz_luma(
                                self.nc_luma,
                                mb_idx,
                                self.mb_width as usize,
                                blk,
                                true,
                                true,
                                self.mb_slice_id,
                                self.this_slice_id,
                                self.mbaff,
                                self.mb_field_decoding,
                            );
                            let top_nz = cabac_neighbor_nz_luma(
                                self.nc_luma,
                                mb_idx,
                                self.mb_width as usize,
                                blk,
                                false,
                                true,
                                self.mb_slice_id,
                                self.this_slice_id,
                                self.mbaff,
                                self.mb_field_decoding,
                            );
                            if cr.decode_coded_block_flag(st, 1, left_nz, top_nz) {
                                let (coeffs, tc) = cr.decode_residual_cabac_field(
                                    st,
                                    1,
                                    15,
                                    self.is_field_coded(mb_idx),
                                );
                                self.nc_luma[mb_idx * 16 + blk] = tc;
                                for &(p, v) in coeffs {
                                    luma_ac[blk][p] = v;
                                }
                            }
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

                    const DC_RASTER_TO_BLOCK_P: [usize; 16] =
                        [0, 1, 4, 5, 2, 3, 6, 7, 8, 9, 12, 13, 10, 11, 14, 15];
                    let mut luma_residual = [0i32; 256];
                    for blk in 0..16 {
                        let (blk_row, blk_col) = BLOCK_INDEX_TO_OFFSET[blk];
                        let mut block_raster = [0i32; 16];
                        let dc_idx = DC_RASTER_TO_BLOCK_P.iter().position(|&b| b == blk).unwrap();
                        block_raster[0] = luma_dc_raster[dc_idx];

                        if cbp_luma != 0 {
                            for scan_idx in 0..15 {
                                let (r, c) = zigzag_4x4[scan_idx + 1];
                                block_raster[r * 4 + c] = luma_ac[blk][scan_idx];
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
                                luma_residual[(blk_row + r) * 16 + blk_col + c] =
                                    block_raster[r * 4 + c];
                            }
                        }
                    }

                    self.reconstruct_luma_16x16(
                        mb_x,
                        i16_pred,
                        &luma_residual,
                        above_mb_avail,
                        left_mb_avail,
                        above_left_mb_avail,
                    );

                    let _chroma_width = (self.width / 2) as usize;
                    let _chroma_mb_x = mb_x / 2;
                    let _chroma_mb_y = mb_y / 2;
                    self.write_chroma_intra_pred(
                        mb_x,
                        intra_chroma_pred_mode,
                        above_mb_avail,
                        left_halves,
                        above_left_mb_avail,
                    );
                    self.decode_chroma_residual_cabac(
                        cr, st, mb_idx, mb_x, cbp_chroma, qp_y, true, sp,
                    );
                    self.mb_cbp[mb_idx] |= (cbp_luma as u16) | ((cbp_chroma as u16) << 4);

                    self.mb_info[mb_idx] = MbInfo {
                        mb_type: MbType::Intra,
                        qp_y,
                        ..Default::default()
                    };
                } else {
                    let pcm_pos = cr.pcm_byte_position();
                    let pcm_bytes = rbsp.get(pcm_pos..).unwrap_or(&[]);
                    let mut bit = 0usize;
                    self.write_pcm_samples(
                        || {
                            let bd = P::BIT_DEPTH as usize;
                            if (bit + bd).div_ceil(8) > pcm_bytes.len() {
                                return None;
                            }
                            let mut v = 0i32;
                            for _ in 0..bd {
                                v = (v << 1) | ((pcm_bytes[bit / 8] >> (7 - bit % 8)) & 1) as i32;
                                bit += 1;
                            }
                            Some(v)
                        },
                        mb_x,
                        sp.monochrome,
                    )?;
                    let off = bit / 8;
                    for blk in 0..16 {
                        self.nc_luma[mb_idx * 16 + blk] = 16;
                    }
                    for blk in 0..8 {
                        self.nc_cb[mb_idx * 8 + blk] = 16;
                        self.nc_cr[mb_idx * 8 + blk] = 16;
                    }
                    cr.reinit(pcm_pos + off);
                    self.last_qp_delta_nonzero = false;
                    self.is_i16x16[mb_idx] = true;
                    self.mb_cbp[mb_idx] = 0x7EF;
                    self.mb_info[mb_idx] = MbInfo {
                        mb_type: MbType::Ipcm,
                        qp_y: 0,
                        ..Default::default()
                    };
                }
                return Ok(CabacMbResult::Decoded);
            }

            if sp.is_p_slice {
                let is_p8x8 = raw_mb_type == 3 || raw_mb_type == 4;
                let (part_w, part_h, num_parts) = match raw_mb_type {
                    0 => (16usize, 16usize, 1usize),
                    1 => (16, 8, 2),
                    2 => (8, 16, 2),
                    3 | 4 => (8, 8, 4),
                    _ => unreachable!(),
                };

                let sub_mb_origins = [(0usize, 0usize), (0, 8), (8, 0), (8, 8)];
                let mut sub_mb_types = [0u32; 4];
                if is_p8x8 {
                    for smt in &mut sub_mb_types {
                        *smt = cr.decode_p_sub_mb_type(st);
                    }
                    let mut sub_ref = [0i8; 4];
                    if raw_mb_type == 3 {
                        for (smb, sr) in sub_ref.iter_mut().enumerate() {
                            if self.effective_num_ref(mb_idx, sp.num_ref_idx_l0_active) > 1 {
                                let (sy, sx) = sub_mb_origins[smb];
                                let (left_ref, top_ref) = cabac_neighbor_ref(
                                    self.ref_idx_store_l0,
                                    mb_idx,
                                    self.mb_width as usize,
                                    sy,
                                    sx,
                                    self.mb_slice_id,
                                    self.this_slice_id,
                                    self.mb_is_direct,
                                    self.blk_is_direct,
                                    sp.is_b_slice,
                                    self.mbaff,
                                    self.mb_field_decoding,
                                );
                                *sr = cr.decode_ref_idx(st, left_ref, top_ref);
                            }
                            let (sy, sx) = sub_mb_origins[smb];
                            for r in (0..8).step_by(4) {
                                for c in (0..8).step_by(4) {
                                    let lr = (sy + r) / 4;
                                    let lc = (sx + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    self.ref_idx_store_l0[mb_idx * 16 + blk] = *sr;
                                }
                            }
                        }
                    }
                    for smb in 0..4 {
                        let (sy, sx) = sub_mb_origins[smb];
                        let ref_idx = sub_ref[smb];
                        let sub_parts_layout: &[(usize, usize, usize, usize)] =
                            match sub_mb_types[smb] {
                                0 => &[(0, 0, 8, 8)],
                                1 => &[(0, 0, 8, 4), (0, 4, 8, 4)],
                                2 => &[(0, 0, 4, 8), (4, 0, 4, 8)],
                                3 => &[(0, 0, 4, 4), (4, 0, 4, 4), (0, 4, 4, 4), (4, 4, 4, 4)],
                                _ => return Err(DecodeError::from("invalid sub_mb_type")),
                            };
                        for &(dx, dy, spw, sph) in sub_parts_layout {
                            let px = sx + dx;
                            let py = sy + dy;
                            let amvd_x = cabac_amvd(
                                self.mvd_store,
                                mb_idx,
                                self.mb_width as usize,
                                py,
                                px,
                                0,
                                self.mb_slice_id,
                                self.this_slice_id,
                                self.mbaff,
                                self.mb_field_decoding,
                            );
                            let amvd_y = cabac_amvd(
                                self.mvd_store,
                                mb_idx,
                                self.mb_width as usize,
                                py,
                                px,
                                1,
                                self.mb_slice_id,
                                self.this_slice_id,
                                self.mbaff,
                                self.mb_field_decoding,
                            );
                            let mvd_x = cr.decode_mvd_comp(st, 40, amvd_x) as i16;
                            let mvd_y = cr.decode_mvd_comp(st, 47, amvd_y) as i16;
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
                                    self.mvd_store[mb_idx * 16 + blk] = [mvd_x, mvd_y];
                                }
                            }
                            let ref_pic = sp
                                .ref_pic_list
                                .get(self.frame_ref_idx(mb_idx, ref_idx) as usize)
                                .or_else(|| sp.ref_pic_list.last())
                                .ok_or(DecodeError::InvalidSyntax(
                                    "P-slice references empty ref_pic_list",
                                ))?;
                            let (mc_y, ref_stride, ref_y_off, _mc_cy, _c_ref_stride, _c_ref_off) =
                                self.mc_params(mb_idx, mb_y, ref_pic.width as usize, ref_idx);
                            let mut luma_pred = [P::default(); 256];
                            P::luma_mc(
                                ref_pic,
                                (mb_x + px) as i32,
                                mc_y + py as i32,
                                mv[0] as i32,
                                mv[1] as i32,
                                spw,
                                sph,
                                &mut luma_pred,
                                ref_stride,
                                ref_y_off,
                            );
                            if sp.use_weight == 1 {
                                sp.wctx
                                    .mb(self.mbaff && self.mb_field_decoding[mb_idx / 2], mb_idx)
                                    .apply_uni(&mut luma_pred, 0, ref_idx as usize, false, 0);
                            }
                            crate::residual::put_block(
                                &mut self.frame.y,
                                self.ly_offset + py * self.ly_stride + mb_x + px,
                                self.ly_stride,
                                &luma_pred,
                                spw,
                                (spw, sph),
                            );
                        }
                    }
                    for smb in 0..4 {
                        let (sy, sx) = sub_mb_origins[smb];
                        let ref_pic = sp
                            .ref_pic_list
                            .get(self.frame_ref_idx(mb_idx, sub_ref[smb]) as usize)
                            .or_else(|| sp.ref_pic_list.last())
                            .ok_or(DecodeError::InvalidSyntax(
                                "P_8x8 references empty ref_pic_list",
                            ))?;
                        let sub_parts: &[(usize, usize, usize, usize)] = match sub_mb_types[smb] {
                            0 => &[(0, 0, 8, 8)],
                            1 => &[(0, 0, 8, 4), (0, 4, 8, 4)],
                            2 => &[(0, 0, 4, 8), (4, 0, 4, 8)],
                            3 => &[(0, 0, 4, 4), (4, 0, 4, 4), (0, 4, 4, 4), (4, 4, 4, 4)],
                            _ => &[(0, 0, 8, 8)],
                        };
                        for &(dx, dy, spw, sph) in sub_parts {
                            let (px, py) = (sx + dx, sy + dy);
                            let mv =
                                self.mv_store_l0[mb_idx * 16 + OFFSET_TO_BLOCK[py / 4][px / 4]];
                            self.predict_chroma_part(
                                mb_idx,
                                mb_x,
                                mb_y,
                                sp,
                                (px, py, spw, sph),
                                Some((&**ref_pic, sub_ref[smb], mv)),
                                None,
                            );
                        }
                    }
                } else {
                    let mut part_ref = [0i8; 2];
                    for (p, ref_entry) in part_ref.iter_mut().enumerate().take(num_parts) {
                        if self.effective_num_ref(mb_idx, sp.num_ref_idx_l0_active) > 1 {
                            let (py_off, px_off) = match raw_mb_type {
                                1 => (p * 8, 0),
                                2 => (0, p * 8),
                                _ => (0, 0),
                            };
                            let (left_ref, top_ref) = cabac_neighbor_ref(
                                self.ref_idx_store_l0,
                                mb_idx,
                                self.mb_width as usize,
                                py_off,
                                px_off,
                                self.mb_slice_id,
                                self.this_slice_id,
                                self.mb_is_direct,
                                self.blk_is_direct,
                                sp.is_b_slice,
                                self.mbaff,
                                self.mb_field_decoding,
                            );
                            *ref_entry = cr.decode_ref_idx(st, left_ref, top_ref);
                        }
                        let (py_off, px_off) = match raw_mb_type {
                            1 => (p * 8, 0),
                            2 => (0, p * 8),
                            _ => (0, 0),
                        };
                        for r in (0..part_h).step_by(4) {
                            for c in (0..part_w).step_by(4) {
                                let lr = (py_off + r) / 4;
                                let lc = (px_off + c) / 4;
                                let blk = OFFSET_TO_BLOCK[lr][lc];
                                self.ref_idx_store_l0[mb_idx * 16 + blk] = *ref_entry;
                            }
                        }
                    }
                    for p in 0..num_parts {
                        let (py_off, px_off) = match raw_mb_type {
                            1 => (p * 8, 0),
                            2 => (0, p * 8),
                            _ => (0, 0),
                        };
                        let amvd_x = cabac_amvd(
                            self.mvd_store,
                            mb_idx,
                            self.mb_width as usize,
                            py_off,
                            px_off,
                            0,
                            self.mb_slice_id,
                            self.this_slice_id,
                            self.mbaff,
                            self.mb_field_decoding,
                        );
                        let amvd_y = cabac_amvd(
                            self.mvd_store,
                            mb_idx,
                            self.mb_width as usize,
                            py_off,
                            px_off,
                            1,
                            self.mb_slice_id,
                            self.this_slice_id,
                            self.mbaff,
                            self.mb_field_decoding,
                        );
                        let mvd_x = cr.decode_mvd_comp(st, 40, amvd_x) as i16;
                        let mvd_y = cr.decode_mvd_comp(st, 47, amvd_y) as i16;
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
                        for r in (0..part_h).step_by(4) {
                            for c in (0..part_w).step_by(4) {
                                let lr = (py_off + r) / 4;
                                let lc = (px_off + c) / 4;
                                let blk = OFFSET_TO_BLOCK[lr][lc];
                                self.mv_store_l0[mb_idx * 16 + blk] = mv;
                                self.ref_idx_store_l0[mb_idx * 16 + blk] = part_ref[p];
                                self.mvd_store[mb_idx * 16 + blk] = [mvd_x, mvd_y];
                            }
                        }

                        let ref_pic = sp
                            .ref_pic_list
                            .get(self.frame_ref_idx(mb_idx, part_ref[p]) as usize)
                            .or_else(|| sp.ref_pic_list.last())
                            .ok_or(DecodeError::InvalidSyntax(
                                "P 16x8/8x16 references empty ref_pic_list",
                            ))?;
                        let (mc_y, ref_stride, ref_y_off, _, _, _) =
                            self.mc_params(mb_idx, mb_y, ref_pic.width as usize, part_ref[p]);
                        let mut luma_pred = [P::default(); 256];
                        P::luma_mc(
                            ref_pic,
                            (mb_x + px_off) as i32,
                            mc_y + py_off as i32,
                            mv[0] as i32,
                            mv[1] as i32,
                            part_w,
                            part_h,
                            &mut luma_pred,
                            ref_stride,
                            ref_y_off,
                        );
                        if sp.use_weight == 1 {
                            sp.wctx
                                .mb(self.mbaff && self.mb_field_decoding[mb_idx / 2], mb_idx)
                                .apply_uni(&mut luma_pred, 0, part_ref[p] as usize, false, 0);
                        }
                        crate::residual::put_block(
                            &mut self.frame.y,
                            self.ly_offset + py_off * self.ly_stride + mb_x + px_off,
                            self.ly_stride,
                            &luma_pred,
                            part_w,
                            (part_w, part_h),
                        );

                        self.predict_chroma_part(
                            mb_idx,
                            mb_x,
                            mb_y,
                            sp,
                            (px_off, py_off, part_w, part_h),
                            Some((&**ref_pic, part_ref[p], mv)),
                            None,
                        );
                    }
                }

                let (left_cbp, top_cbp, left_cbp_c, top_cbp_c) =
                    self.cabac_cbp_context(mb_idx, false);
                let cbp_luma = cr.decode_cbp_luma(st, left_cbp, top_cbp);
                let cbp_chroma = if sp.monochrome {
                    0
                } else {
                    cr.decode_cbp_chroma(st, left_cbp_c, top_cbp_c)
                };
                self.mb_cbp[mb_idx] = (cbp_luma as u16) | ((cbp_chroma as u16) << 4);
                let no_sub_less_than_8x8 = if is_p8x8 {
                    sub_mb_types.iter().all(|&smt| smt == 0)
                } else {
                    true
                };
                let use_8x8_inter =
                    if sp.transform_8x8_mode_flag && cbp_luma != 0 && no_sub_less_than_8x8 {
                        let nts = {
                            let left = if let Some(left) = self.left_mb(mb_idx) {
                                self.mb_is_8x8dct[left] as usize
                            } else {
                                0
                            };
                            let top = if let Some(above) = self.above_mb(mb_idx) {
                                self.mb_is_8x8dct[above] as usize
                            } else {
                                0
                            };
                            left + top
                        };
                        cr.get_cabac(&mut st[399 + nts]) != 0
                    } else {
                        false
                    };
                self.mb_is_8x8dct[mb_idx] = use_8x8_inter;

                let qp_y = if cbp_luma != 0 || cbp_chroma != 0 {
                    let delta = cr.decode_mb_qp_delta(st, self.last_qp_delta_nonzero);
                    self.last_qp_delta_nonzero = delta != 0;
                    self.next_qp(delta)
                } else {
                    self.last_qp_delta_nonzero = false;
                    self.prev_mb_qp
                };
                self.prev_mb_qp = qp_y;
                if cbp_luma != 0 {
                    let mut luma_residual = [0i32; 256];
                    if use_8x8_inter {
                        let scale_8x8 = &sp.scaling_list_8x8[1];
                        for i8x8 in 0..4 {
                            if cbp_luma & (1 << i8x8) == 0 {
                                continue;
                            }
                            let (coeffs, tc) = cr.decode_residual_cabac_field(
                                st,
                                5,
                                64,
                                self.is_field_coded(mb_idx),
                            );
                            let tc_per = tc.div_ceil(4);
                            for sub in 0..4 {
                                self.nc_luma[mb_idx * 16 + i8x8 * 4 + sub] = tc_per;
                            }
                            let mut block_8x8 = [0i32; 64];
                            for &(pos, val) in coeffs {
                                block_8x8[zigzag_8x8_cabac[pos]] = val;
                            }
                            dequant_8x8(&mut block_8x8, qp_y + P::QP_BD_OFFSET, scale_8x8);
                            inverse_dct_8x8(&mut block_8x8);
                            let row_off = (i8x8 / 2) * 8;
                            let col_off = (i8x8 % 2) * 8;
                            for r in 0..8 {
                                for c in 0..8 {
                                    luma_residual[(row_off + r) * 16 + col_off + c] =
                                        block_8x8[r * 8 + c];
                                }
                            }
                        }
                    } else {
                        for blk in 0..16 {
                            if cbp_luma & (1 << (blk / 4)) != 0 {
                                let left_nz = cabac_neighbor_nz_luma(
                                    self.nc_luma,
                                    mb_idx,
                                    self.mb_width as usize,
                                    blk,
                                    true,
                                    false,
                                    self.mb_slice_id,
                                    self.this_slice_id,
                                    self.mbaff,
                                    self.mb_field_decoding,
                                );
                                let top_nz = cabac_neighbor_nz_luma(
                                    self.nc_luma,
                                    mb_idx,
                                    self.mb_width as usize,
                                    blk,
                                    false,
                                    false,
                                    self.mb_slice_id,
                                    self.this_slice_id,
                                    self.mbaff,
                                    self.mb_field_decoding,
                                );
                                let cbf = cr.decode_coded_block_flag(st, 2, left_nz, top_nz);
                                if cbf {
                                    let (coeffs, tc) = cr.decode_residual_cabac_field(
                                        st,
                                        2,
                                        16,
                                        self.is_field_coded(mb_idx),
                                    );
                                    self.nc_luma[mb_idx * 16 + blk] = tc;
                                    let mut block_coeffs = [0i32; 16];
                                    for &(pos, val) in coeffs {
                                        let (r, c) = zigzag_4x4[pos];
                                        block_coeffs[r * 4 + c] = val;
                                    }
                                    dequant_4x4_full(
                                        &mut block_coeffs,
                                        qp_y + P::QP_BD_OFFSET,
                                        &sp.scaling_list_4x4[3],
                                    );
                                    inverse_dct_4x4(&mut block_coeffs);
                                    let (blk_row, blk_col) = BLOCK_INDEX_TO_OFFSET[blk];
                                    for r in 0..4 {
                                        for c in 0..4 {
                                            luma_residual[(blk_row + r) * 16 + blk_col + c] =
                                                block_coeffs[r * 4 + c];
                                        }
                                    }
                                }
                            }
                        }
                    }
                    crate::residual::add_residual::<P>(
                        &mut self.frame.y,
                        self.ly_offset + mb_x,
                        self.ly_stride,
                        &luma_residual,
                        16,
                        (16, 16),
                    );
                }

                self.decode_chroma_residual_cabac(
                    cr, st, mb_idx, mb_x, cbp_chroma, qp_y, false, sp,
                );

                self.mb_info[mb_idx] = MbInfo {
                    mb_type: MbType::Inter,
                    qp_y,
                    ..Default::default()
                };
                return Ok(CabacMbResult::Decoded);
            } else {
                let mut no_sub_less_than_8x8_b = true;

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

                #[derive(Clone, Copy, Default)]
                struct BSubPart {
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
                let mut b_sub_parts = [BSubPart::default(); 16];
                let mut b_sub_count = 0usize;

                if raw_mb_type == 0 {
                    self.mb_is_direct[mb_idx] = true;
                    for blk in 0..16 {
                        self.blk_is_direct[mb_idx * 16 + blk] = true;
                    }
                    if !sp.direct_8x8_inference_flag {
                        no_sub_less_than_8x8_b = false;
                    }
                    self.derive_direct_mvs(mb_idx, 0, 16, sp);
                    for blk in 0..16 {
                        self.mvd_store[mb_idx * 16 + blk] = [0, 0];
                        self.mvd_store_l1[mb_idx * 16 + blk] = [0, 0];
                    }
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
                            b_sub_parts[b_sub_count] = BSubPart {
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
                            };
                            b_sub_count += 1;
                        } else {
                            for sub in 0..4 {
                                let b = blk0 + sub;
                                let (br, bc) = BLOCK_INDEX_TO_OFFSET[b];
                                let rl0 = self.ref_idx_store_l0[base + b];
                                let rl1 = self.ref_idx_store_l1[base + b];
                                b_sub_parts[b_sub_count] = BSubPart {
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
                                };
                                b_sub_count += 1;
                            }
                        }
                    }
                } else if raw_mb_type <= 3 {
                    let pred_l0 = raw_mb_type == 1 || raw_mb_type == 3;
                    let pred_l1 = raw_mb_type == 2 || raw_mb_type == 3;

                    let mut ref_l0 = 0i8;
                    let mut ref_l1 = 0i8;

                    if pred_l0 && self.effective_num_ref(mb_idx, sp.num_ref_idx_l0_active) > 1 {
                        let (left_ref, top_ref) = cabac_neighbor_ref(
                            self.ref_idx_store_l0,
                            mb_idx,
                            self.mb_width as usize,
                            0,
                            0,
                            self.mb_slice_id,
                            self.this_slice_id,
                            self.mb_is_direct,
                            self.blk_is_direct,
                            sp.is_b_slice,
                            self.mbaff,
                            self.mb_field_decoding,
                        );
                        ref_l0 = cr.decode_ref_idx(st, left_ref, top_ref);
                    }
                    if pred_l1 && self.effective_num_ref(mb_idx, sp.num_ref_idx_l1_active) > 1 {
                        let (left_ref, top_ref) = cabac_neighbor_ref(
                            self.ref_idx_store_l1,
                            mb_idx,
                            self.mb_width as usize,
                            0,
                            0,
                            self.mb_slice_id,
                            self.this_slice_id,
                            self.mb_is_direct,
                            self.blk_is_direct,
                            sp.is_b_slice,
                            self.mbaff,
                            self.mb_field_decoding,
                        );
                        ref_l1 = cr.decode_ref_idx(st, left_ref, top_ref);
                    }

                    let mut mv_l0 = [0i16; 2];
                    let mut mv_l1 = [0i16; 2];

                    if pred_l0 {
                        let amvd_x = cabac_amvd(
                            self.mvd_store,
                            mb_idx,
                            self.mb_width as usize,
                            0,
                            0,
                            0,
                            self.mb_slice_id,
                            self.this_slice_id,
                            self.mbaff,
                            self.mb_field_decoding,
                        );
                        let amvd_y = cabac_amvd(
                            self.mvd_store,
                            mb_idx,
                            self.mb_width as usize,
                            0,
                            0,
                            1,
                            self.mb_slice_id,
                            self.this_slice_id,
                            self.mbaff,
                            self.mb_field_decoding,
                        );
                        let mvd_x = cr.decode_mvd_comp(st, 40, amvd_x) as i16;
                        let mvd_y = cr.decode_mvd_comp(st, 47, amvd_y) as i16;
                        let (mvp_x, mvp_y) = predict_mv(
                            self.mv_store_l0,
                            self.ref_idx_store_l0,
                            mb_idx,
                            self.mb_width as usize,
                            0,
                            16,
                            16,
                            ref_l0,
                            self.mb_slice_id,
                            self.this_slice_id,
                            MbaffCtx {
                                mbaff: self.mbaff,
                                mb_field_decoding: self.mb_field_decoding,
                            },
                        );
                        mv_l0 = [mvp_x.wrapping_add(mvd_x), mvp_y.wrapping_add(mvd_y)];
                        for blk in 0..16 {
                            self.mv_store_l0[mb_idx * 16 + blk] = mv_l0;
                            self.ref_idx_store_l0[mb_idx * 16 + blk] = ref_l0;
                            self.mvd_store[mb_idx * 16 + blk] = [mvd_x, mvd_y];
                        }
                    }
                    if pred_l1 {
                        let amvd_x = cabac_amvd(
                            self.mvd_store_l1,
                            mb_idx,
                            self.mb_width as usize,
                            0,
                            0,
                            0,
                            self.mb_slice_id,
                            self.this_slice_id,
                            self.mbaff,
                            self.mb_field_decoding,
                        );
                        let amvd_y = cabac_amvd(
                            self.mvd_store_l1,
                            mb_idx,
                            self.mb_width as usize,
                            0,
                            0,
                            1,
                            self.mb_slice_id,
                            self.this_slice_id,
                            self.mbaff,
                            self.mb_field_decoding,
                        );
                        let mvd_x = cr.decode_mvd_comp(st, 40, amvd_x) as i16;
                        let mvd_y = cr.decode_mvd_comp(st, 47, amvd_y) as i16;
                        let (mvp_x, mvp_y) = predict_mv(
                            self.mv_store_l1,
                            self.ref_idx_store_l1,
                            mb_idx,
                            self.mb_width as usize,
                            0,
                            16,
                            16,
                            ref_l1,
                            self.mb_slice_id,
                            self.this_slice_id,
                            MbaffCtx {
                                mbaff: self.mbaff,
                                mb_field_decoding: self.mb_field_decoding,
                            },
                        );
                        mv_l1 = [mvp_x.wrapping_add(mvd_x), mvp_y.wrapping_add(mvd_y)];
                        for blk in 0..16 {
                            self.mv_store_l1[mb_idx * 16 + blk] = mv_l1;
                            self.ref_idx_store_l1[mb_idx * 16 + blk] = ref_l1;
                            self.mvd_store_l1[mb_idx * 16 + blk] = [mvd_x, mvd_y];
                        }
                    }

                    if !pred_l0 {
                        for blk in 0..16 {
                            self.ref_idx_store_l0[mb_idx * 16 + blk] = -1;
                            self.mv_store_l0[mb_idx * 16 + blk] = [0, 0];
                            self.mvd_store[mb_idx * 16 + blk] = [0, 0];
                        }
                    }
                    if !pred_l1 {
                        for blk in 0..16 {
                            self.ref_idx_store_l1[mb_idx * 16 + blk] = -1;
                            self.mv_store_l1[mb_idx * 16 + blk] = [0, 0];
                            self.mvd_store_l1[mb_idx * 16 + blk] = [0, 0];
                        }
                    }

                    b_sub_parts[b_sub_count] = BSubPart {
                        x: 0,
                        y: 0,
                        w: 16,
                        h: 16,
                        ref_idx_l0: if pred_l0 { ref_l0 } else { -1 },
                        ref_idx_l1: if pred_l1 { ref_l1 } else { -1 },
                        mv_l0,
                        mv_l1,
                        pred_l0,
                        pred_l1,
                    };
                    b_sub_count += 1;
                } else if raw_mb_type <= 21 {
                    let entry = B_PART_TABLE[(raw_mb_type - 4) as usize];
                    let (part_w, part_h) = (entry.0, entry.1);
                    let pred_flags = entry.2;

                    let mut part_ref_l0 = [-1i8; 2];
                    let mut part_ref_l1 = [-1i8; 2];
                    for p in 0..2 {
                        if pred_flags[p].0 {
                            if self.effective_num_ref(mb_idx, sp.num_ref_idx_l0_active) > 1 {
                                let (py_off, px_off) =
                                    if part_h == 8 { (p * 8, 0) } else { (0, p * 8) };
                                let (left_ref, top_ref) = cabac_neighbor_ref(
                                    self.ref_idx_store_l0,
                                    mb_idx,
                                    self.mb_width as usize,
                                    py_off,
                                    px_off,
                                    self.mb_slice_id,
                                    self.this_slice_id,
                                    self.mb_is_direct,
                                    self.blk_is_direct,
                                    sp.is_b_slice,
                                    self.mbaff,
                                    self.mb_field_decoding,
                                );
                                part_ref_l0[p] = cr.decode_ref_idx(st, left_ref, top_ref);
                            } else {
                                part_ref_l0[p] = 0;
                            }
                        }
                        let (py_off, px_off) = if part_h == 8 { (p * 8, 0) } else { (0, p * 8) };
                        for r in (0..part_h).step_by(4) {
                            for c in (0..part_w).step_by(4) {
                                let lr = (py_off + r) / 4;
                                let lc = (px_off + c) / 4;
                                let blk = OFFSET_TO_BLOCK[lr][lc];
                                self.ref_idx_store_l0[mb_idx * 16 + blk] = part_ref_l0[p];
                            }
                        }
                    }
                    for p in 0..2 {
                        if pred_flags[p].1 {
                            if self.effective_num_ref(mb_idx, sp.num_ref_idx_l1_active) > 1 {
                                let (py_off, px_off) =
                                    if part_h == 8 { (p * 8, 0) } else { (0, p * 8) };
                                let (left_ref, top_ref) = cabac_neighbor_ref(
                                    self.ref_idx_store_l1,
                                    mb_idx,
                                    self.mb_width as usize,
                                    py_off,
                                    px_off,
                                    self.mb_slice_id,
                                    self.this_slice_id,
                                    self.mb_is_direct,
                                    self.blk_is_direct,
                                    sp.is_b_slice,
                                    self.mbaff,
                                    self.mb_field_decoding,
                                );
                                part_ref_l1[p] = cr.decode_ref_idx(st, left_ref, top_ref);
                            } else {
                                part_ref_l1[p] = 0;
                            }
                        }
                        let (py_off, px_off) = if part_h == 8 { (p * 8, 0) } else { (0, p * 8) };
                        for r in (0..part_h).step_by(4) {
                            for c in (0..part_w).step_by(4) {
                                let lr = (py_off + r) / 4;
                                let lc = (px_off + c) / 4;
                                let blk = OFFSET_TO_BLOCK[lr][lc];
                                self.ref_idx_store_l1[mb_idx * 16 + blk] = part_ref_l1[p];
                            }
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
                            let amvd_x = cabac_amvd(
                                self.mvd_store,
                                mb_idx,
                                self.mb_width as usize,
                                py_off,
                                px_off,
                                0,
                                self.mb_slice_id,
                                self.this_slice_id,
                                self.mbaff,
                                self.mb_field_decoding,
                            );
                            let amvd_y = cabac_amvd(
                                self.mvd_store,
                                mb_idx,
                                self.mb_width as usize,
                                py_off,
                                px_off,
                                1,
                                self.mb_slice_id,
                                self.this_slice_id,
                                self.mbaff,
                                self.mb_field_decoding,
                            );
                            let mvd_x = cr.decode_mvd_comp(st, 40, amvd_x) as i16;
                            let mvd_y = cr.decode_mvd_comp(st, 47, amvd_y) as i16;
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
                                    self.mvd_store[mb_idx * 16 + blk] = [mvd_x, mvd_y];
                                }
                            }
                        } else {
                            let (py_off, px_off) =
                                if part_h == 8 { (p * 8, 0) } else { (0, p * 8) };
                            for r in (0..part_h).step_by(4) {
                                for c in (0..part_w).step_by(4) {
                                    let lr = (py_off + r) / 4;
                                    let lc = (px_off + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    self.ref_idx_store_l0[mb_idx * 16 + blk] = -1;
                                    self.mv_store_l0[mb_idx * 16 + blk] = [0, 0];
                                    self.mvd_store[mb_idx * 16 + blk] = [0, 0];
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
                            let amvd_x = cabac_amvd(
                                self.mvd_store_l1,
                                mb_idx,
                                self.mb_width as usize,
                                py_off,
                                px_off,
                                0,
                                self.mb_slice_id,
                                self.this_slice_id,
                                self.mbaff,
                                self.mb_field_decoding,
                            );
                            let amvd_y = cabac_amvd(
                                self.mvd_store_l1,
                                mb_idx,
                                self.mb_width as usize,
                                py_off,
                                px_off,
                                1,
                                self.mb_slice_id,
                                self.this_slice_id,
                                self.mbaff,
                                self.mb_field_decoding,
                            );
                            let mvd_x = cr.decode_mvd_comp(st, 40, amvd_x) as i16;
                            let mvd_y = cr.decode_mvd_comp(st, 47, amvd_y) as i16;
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
                                    self.mvd_store_l1[mb_idx * 16 + blk] = [mvd_x, mvd_y];
                                }
                            }
                        } else {
                            let (py_off, px_off) =
                                if part_h == 8 { (p * 8, 0) } else { (0, p * 8) };
                            for r in (0..part_h).step_by(4) {
                                for c in (0..part_w).step_by(4) {
                                    let lr = (py_off + r) / 4;
                                    let lc = (px_off + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    self.ref_idx_store_l1[mb_idx * 16 + blk] = -1;
                                    self.mv_store_l1[mb_idx * 16 + blk] = [0, 0];
                                    self.mvd_store_l1[mb_idx * 16 + blk] = [0, 0];
                                }
                            }
                        }
                    }

                    for p in 0..2 {
                        let (py_off, px_off) = if part_h == 8 { (p * 8, 0) } else { (0, p * 8) };
                        b_sub_parts[b_sub_count] = BSubPart {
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
                        };
                        b_sub_count += 1;
                    }
                } else if raw_mb_type == 22 {
                    let sub_mb_origins = [(0usize, 0usize), (0, 8), (8, 0), (8, 8)];
                    let mut sub_mb_types = [0u32; 4];
                    for smt in &mut sub_mb_types {
                        *smt = cr.decode_b_sub_mb_type(st);
                    }
                    if sub_mb_types
                        .iter()
                        .any(|&smt| smt > 3 || (smt == 0 && !sp.direct_8x8_inference_flag))
                    {
                        no_sub_less_than_8x8_b = false;
                    }

                    let mut sub_ref_l0 = [-1i8; 4];
                    let mut sub_ref_l1 = [-1i8; 4];
                    for smb in 0..4 {
                        if sub_mb_types[smb] == 0 {
                        } else {
                            let (_, _, pl0, _) = B_SUB_TABLE[sub_mb_types[smb] as usize];
                            if pl0 {
                                if self.effective_num_ref(mb_idx, sp.num_ref_idx_l0_active) > 1 {
                                    let (sy, sx) = sub_mb_origins[smb];
                                    let (left_ref, top_ref) = cabac_neighbor_ref(
                                        self.ref_idx_store_l0,
                                        mb_idx,
                                        self.mb_width as usize,
                                        sy,
                                        sx,
                                        self.mb_slice_id,
                                        self.this_slice_id,
                                        self.mb_is_direct,
                                        self.blk_is_direct,
                                        sp.is_b_slice,
                                        self.mbaff,
                                        self.mb_field_decoding,
                                    );
                                    sub_ref_l0[smb] = cr.decode_ref_idx(st, left_ref, top_ref);
                                } else {
                                    sub_ref_l0[smb] = 0;
                                }
                            }
                        }
                        let (sy, sx) = sub_mb_origins[smb];
                        for r in (0..8).step_by(4) {
                            for c in (0..8).step_by(4) {
                                let lr = (sy + r) / 4;
                                let lc = (sx + c) / 4;
                                let blk = OFFSET_TO_BLOCK[lr][lc];
                                self.ref_idx_store_l0[mb_idx * 16 + blk] = sub_ref_l0[smb];
                            }
                        }
                    }
                    for smb in 0..4 {
                        if sub_mb_types[smb] == 0 {
                        } else {
                            let (_, _, _, pl1) = B_SUB_TABLE[sub_mb_types[smb] as usize];
                            if pl1 {
                                if self.effective_num_ref(mb_idx, sp.num_ref_idx_l1_active) > 1 {
                                    let (sy, sx) = sub_mb_origins[smb];
                                    let (left_ref, top_ref) = cabac_neighbor_ref(
                                        self.ref_idx_store_l1,
                                        mb_idx,
                                        self.mb_width as usize,
                                        sy,
                                        sx,
                                        self.mb_slice_id,
                                        self.this_slice_id,
                                        self.mb_is_direct,
                                        self.blk_is_direct,
                                        sp.is_b_slice,
                                        self.mbaff,
                                        self.mb_field_decoding,
                                    );
                                    sub_ref_l1[smb] = cr.decode_ref_idx(st, left_ref, top_ref);
                                } else {
                                    sub_ref_l1[smb] = 0;
                                }
                            }
                        }
                        let (sy, sx) = sub_mb_origins[smb];
                        for r in (0..8).step_by(4) {
                            for c in (0..8).step_by(4) {
                                let lr = (sy + r) / 4;
                                let lc = (sx + c) / 4;
                                let blk = OFFSET_TO_BLOCK[lr][lc];
                                self.ref_idx_store_l1[mb_idx * 16 + blk] = sub_ref_l1[smb];
                            }
                        }
                    }

                    for smb in 0..4 {
                        let (sy, sx) = sub_mb_origins[smb];
                        for r in (0..8).step_by(4) {
                            for c in (0..8).step_by(4) {
                                let lr = (sy + r) / 4;
                                let lc = (sx + c) / 4;
                                let blk = OFFSET_TO_BLOCK[lr][lc];
                                self.ref_idx_store_l0[mb_idx * 16 + blk] = sub_ref_l0[smb];
                                self.ref_idx_store_l1[mb_idx * 16 + blk] = sub_ref_l1[smb];
                            }
                        }
                    }

                    for (smb, &smt) in sub_mb_types.iter().enumerate() {
                        if smt != 0 {
                            continue;
                        }
                        self.derive_direct_mvs(mb_idx, smb * 4, 4, sp);
                        let (sy, sx) = sub_mb_origins[smb];
                        for r in (0..8).step_by(4) {
                            for c in (0..8).step_by(4) {
                                let lr = (sy + r) / 4;
                                let lc = (sx + c) / 4;
                                let blk = OFFSET_TO_BLOCK[lr][lc];
                                self.mvd_store[mb_idx * 16 + blk] = [0, 0];
                                self.mvd_store_l1[mb_idx * 16 + blk] = [0, 0];
                                self.blk_is_direct[mb_idx * 16 + blk] = true;
                            }
                        }
                    }

                    #[derive(Clone, Copy)]
                    struct BSubLayout {
                        smb: usize,
                        sub_w: usize,
                        sub_h: usize,
                        pl0: bool,
                        pl1: bool,
                        offsets: [(usize, usize); 4],
                        num_offsets: usize,
                    }
                    let mut layouts = [BSubLayout {
                        smb: 0,
                        sub_w: 0,
                        sub_h: 0,
                        pl0: false,
                        pl1: false,
                        offsets: [(0, 0); 4],
                        num_offsets: 0,
                    }; 4];
                    let mut layout_count = 0usize;
                    for (smb, &smt_val) in sub_mb_types.iter().enumerate() {
                        let smt = smt_val as usize;
                        if smt == 0 {
                            layouts[layout_count] = BSubLayout {
                                smb,
                                sub_w: 8,
                                sub_h: 8,
                                pl0: false,
                                pl1: false,
                                offsets: [(0, 0), (0, 0), (0, 0), (0, 0)],
                                num_offsets: 1,
                            };
                            layout_count += 1;
                            continue;
                        }
                        let (sub_w, sub_h, pl0, pl1) = B_SUB_TABLE[smt];
                        let (offsets, num_offsets) = match (sub_w, sub_h) {
                            (8, 8) => ([(0, 0), (0, 0), (0, 0), (0, 0)], 1),
                            (8, 4) => ([(0, 0), (0, 4), (0, 0), (0, 0)], 2),
                            (4, 8) => ([(0, 0), (4, 0), (0, 0), (0, 0)], 2),
                            (4, 4) => ([(0, 0), (4, 0), (0, 4), (4, 4)], 4),
                            _ => unreachable!(),
                        };
                        layouts[layout_count] = BSubLayout {
                            smb,
                            sub_w,
                            sub_h,
                            pl0,
                            pl1,
                            offsets,
                            num_offsets,
                        };
                        layout_count += 1;
                    }

                    for li in 0..layout_count {
                        let layout = &layouts[li];
                        if sub_mb_types[layout.smb] == 0 {
                            continue;
                        }
                        if !layout.pl0 {
                            let (sy, sx) = sub_mb_origins[layout.smb];
                            for r in (0..8).step_by(4) {
                                for c in (0..8).step_by(4) {
                                    let lr = (sy + r) / 4;
                                    let lc = (sx + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    self.mv_store_l0[mb_idx * 16 + blk] = [0, 0];
                                    self.mvd_store[mb_idx * 16 + blk] = [0, 0];
                                }
                            }
                            continue;
                        }
                        let (sy, sx) = sub_mb_origins[layout.smb];
                        for oi in 0..layout.num_offsets {
                            let (dx, dy) = layout.offsets[oi];
                            let px = sx + dx;
                            let py = sy + dy;
                            let amvd_x = cabac_amvd(
                                self.mvd_store,
                                mb_idx,
                                self.mb_width as usize,
                                py,
                                px,
                                0,
                                self.mb_slice_id,
                                self.this_slice_id,
                                self.mbaff,
                                self.mb_field_decoding,
                            );
                            let amvd_y = cabac_amvd(
                                self.mvd_store,
                                mb_idx,
                                self.mb_width as usize,
                                py,
                                px,
                                1,
                                self.mb_slice_id,
                                self.this_slice_id,
                                self.mbaff,
                                self.mb_field_decoding,
                            );
                            let mvd_x = cr.decode_mvd_comp(st, 40, amvd_x) as i16;
                            let mvd_y = cr.decode_mvd_comp(st, 47, amvd_y) as i16;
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
                            for r in (0..layout.sub_h).step_by(4) {
                                for c in (0..layout.sub_w).step_by(4) {
                                    let lr = (py + r) / 4;
                                    let lc = (px + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    self.mv_store_l0[mb_idx * 16 + blk] = mv;
                                    self.mvd_store[mb_idx * 16 + blk] = [mvd_x, mvd_y];
                                }
                            }
                        }
                    }

                    for li in 0..layout_count {
                        let layout = &layouts[li];
                        if sub_mb_types[layout.smb] == 0 {
                            continue;
                        }
                        if !layout.pl1 {
                            let (sy, sx) = sub_mb_origins[layout.smb];
                            for r in (0..8).step_by(4) {
                                for c in (0..8).step_by(4) {
                                    let lr = (sy + r) / 4;
                                    let lc = (sx + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    self.mv_store_l1[mb_idx * 16 + blk] = [0, 0];
                                    self.mvd_store_l1[mb_idx * 16 + blk] = [0, 0];
                                }
                            }
                            continue;
                        }
                        let (sy, sx) = sub_mb_origins[layout.smb];
                        for oi in 0..layout.num_offsets {
                            let (dx, dy) = layout.offsets[oi];
                            let px = sx + dx;
                            let py = sy + dy;
                            let amvd_x = cabac_amvd(
                                self.mvd_store_l1,
                                mb_idx,
                                self.mb_width as usize,
                                py,
                                px,
                                0,
                                self.mb_slice_id,
                                self.this_slice_id,
                                self.mbaff,
                                self.mb_field_decoding,
                            );
                            let amvd_y = cabac_amvd(
                                self.mvd_store_l1,
                                mb_idx,
                                self.mb_width as usize,
                                py,
                                px,
                                1,
                                self.mb_slice_id,
                                self.this_slice_id,
                                self.mbaff,
                                self.mb_field_decoding,
                            );
                            let mvd_x = cr.decode_mvd_comp(st, 40, amvd_x) as i16;
                            let mvd_y = cr.decode_mvd_comp(st, 47, amvd_y) as i16;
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
                            for r in (0..layout.sub_h).step_by(4) {
                                for c in (0..layout.sub_w).step_by(4) {
                                    let lr = (py + r) / 4;
                                    let lc = (px + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    self.mv_store_l1[mb_idx * 16 + blk] = mv;
                                    self.mvd_store_l1[mb_idx * 16 + blk] = [mvd_x, mvd_y];
                                }
                            }
                        }
                    }

                    for li in 0..layout_count {
                        let layout = &layouts[li];
                        let (sy, sx) = sub_mb_origins[layout.smb];
                        if sub_mb_types[layout.smb] == 0 {
                            let base = mb_idx * 16;
                            for r in (0..8).step_by(4) {
                                for c in (0..8).step_by(4) {
                                    let lr = (sy + r) / 4;
                                    let lc = (sx + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    let ri_l0 = self.ref_idx_store_l0[base + blk];
                                    let ri_l1 = self.ref_idx_store_l1[base + blk];
                                    b_sub_parts[b_sub_count] = BSubPart {
                                        x: sx + c,
                                        y: sy + r,
                                        w: 4,
                                        h: 4,
                                        ref_idx_l0: ri_l0,
                                        ref_idx_l1: ri_l1,
                                        mv_l0: self.mv_store_l0[base + blk],
                                        mv_l1: self.mv_store_l1[base + blk],
                                        pred_l0: ri_l0 >= 0,
                                        pred_l1: ri_l1 >= 0,
                                    };
                                    b_sub_count += 1;
                                }
                            }
                        } else {
                            let smt = sub_mb_types[layout.smb] as usize;
                            let (_, _, pl0, pl1) = B_SUB_TABLE[smt];
                            for oi in 0..layout.num_offsets {
                                let (dx, dy) = layout.offsets[oi];
                                let px = sx + dx;
                                let py = sy + dy;
                                let blk0 = OFFSET_TO_BLOCK[py / 4][px / 4];
                                let base = mb_idx * 16;
                                b_sub_parts[b_sub_count] = BSubPart {
                                    x: px,
                                    y: py,
                                    w: layout.sub_w,
                                    h: layout.sub_h,
                                    ref_idx_l0: sub_ref_l0[layout.smb],
                                    ref_idx_l1: sub_ref_l1[layout.smb],
                                    mv_l0: self.mv_store_l0[base + blk0],
                                    mv_l1: self.mv_store_l1[base + blk0],
                                    pred_l0: pl0,
                                    pred_l1: pl1,
                                };
                                b_sub_count += 1;
                            }
                        }
                    }
                } else {
                    return Err(DecodeError::InvalidSyntax("invalid CABAC B-slice mb_type"));
                }

                for _sp_i in 0..b_sub_count {
                    let sub_part = &b_sub_parts[_sp_i];
                    let abs_x = mb_x + sub_part.x;
                    let mut luma_pred = [P::default(); 256];

                    if sub_part.pred_l0 && sub_part.pred_l1 {
                        let mut p0 = [P::default(); 256];
                        let mut p1 = [P::default(); 256];
                        let frame_ri_l0 = self.frame_ref_idx(mb_idx, sub_part.ref_idx_l0);
                        let ref_l0 = ref_pic_safe(sp.ref_pic_list_l0, frame_ri_l0)
                            .ok_or(DecodeError::InvalidSyntax("empty ref list"))?;
                        let (
                            mc_y_l0,
                            ref_stride_l0,
                            ref_y_off_l0,
                            _mc_cy_l0,
                            _c_ref_stride_l0,
                            _c_ref_off_l0,
                        ) = self.mc_params(
                            mb_idx,
                            mb_y,
                            ref_l0.width as usize,
                            sub_part.ref_idx_l0,
                        );
                        P::luma_mc(
                            ref_l0,
                            abs_x as i32,
                            mc_y_l0 + sub_part.y as i32,
                            sub_part.mv_l0[0] as i32,
                            sub_part.mv_l0[1] as i32,
                            sub_part.w,
                            sub_part.h,
                            &mut p0,
                            ref_stride_l0,
                            ref_y_off_l0,
                        );
                        let frame_ri_l1 = self.frame_ref_idx(mb_idx, sub_part.ref_idx_l1);
                        let ref_l1 = ref_pic_safe(sp.ref_pic_list_l1, frame_ri_l1)
                            .ok_or(DecodeError::InvalidSyntax("empty ref list"))?;
                        let (
                            mc_y_l1,
                            ref_stride_l1,
                            ref_y_off_l1,
                            _mc_cy_l1,
                            _c_ref_stride_l1,
                            _c_ref_off_l1,
                        ) = self.mc_params(
                            mb_idx,
                            mb_y,
                            ref_l1.width as usize,
                            sub_part.ref_idx_l1,
                        );
                        P::luma_mc(
                            ref_l1,
                            abs_x as i32,
                            mc_y_l1 + sub_part.y as i32,
                            sub_part.mv_l1[0] as i32,
                            sub_part.mv_l1[1] as i32,
                            sub_part.w,
                            sub_part.h,
                            &mut p1,
                            ref_stride_l1,
                            ref_y_off_l1,
                        );
                        sp.wctx
                            .mb(self.mbaff && self.mb_field_decoding[mb_idx / 2], mb_idx)
                            .apply_bi(
                                &p0,
                                &p1,
                                &mut luma_pred,
                                sub_part.ref_idx_l0 as usize,
                                sub_part.ref_idx_l1 as usize,
                                false,
                                0,
                            );
                    } else if sub_part.pred_l0 {
                        let ref_pic = ref_pic_safe(
                            sp.ref_pic_list_l0,
                            self.frame_ref_idx(mb_idx, sub_part.ref_idx_l0),
                        )
                        .ok_or(DecodeError::InvalidSyntax("empty ref list"))?;
                        let (mc_y, ref_stride, ref_y_off, _mc_cy, _c_ref_stride, _c_ref_off) = self
                            .mc_params(mb_idx, mb_y, ref_pic.width as usize, sub_part.ref_idx_l0);
                        P::luma_mc(
                            ref_pic,
                            abs_x as i32,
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
                                .apply_uni(
                                    &mut luma_pred,
                                    0,
                                    sub_part.ref_idx_l0 as usize,
                                    false,
                                    0,
                                );
                        }
                    } else if sub_part.pred_l1 {
                        let ref_pic = ref_pic_safe(
                            sp.ref_pic_list_l1,
                            self.frame_ref_idx(mb_idx, sub_part.ref_idx_l1),
                        )
                        .ok_or(DecodeError::InvalidSyntax("empty ref list"))?;
                        let (mc_y, ref_stride, ref_y_off, _mc_cy, _c_ref_stride, _c_ref_off) = self
                            .mc_params(mb_idx, mb_y, ref_pic.width as usize, sub_part.ref_idx_l1);
                        P::luma_mc(
                            ref_pic,
                            abs_x as i32,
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
                                .apply_uni(
                                    &mut luma_pred,
                                    1,
                                    sub_part.ref_idx_l1 as usize,
                                    false,
                                    0,
                                );
                        }
                    }

                    crate::residual::put_block(
                        &mut self.frame.y,
                        self.ly_offset + sub_part.y * self.ly_stride + abs_x,
                        self.ly_stride,
                        &luma_pred,
                        sub_part.w,
                        (sub_part.w, sub_part.h),
                    );
                    let m0 = if sub_part.pred_l0 {
                        let pic = ref_pic_safe(
                            sp.ref_pic_list_l0,
                            self.frame_ref_idx(mb_idx, sub_part.ref_idx_l0),
                        )
                        .ok_or(DecodeError::InvalidSyntax("empty ref list"))?;
                        Some((&**pic, sub_part.ref_idx_l0, sub_part.mv_l0))
                    } else {
                        None
                    };
                    let m1 = if sub_part.pred_l1 {
                        let pic = ref_pic_safe(
                            sp.ref_pic_list_l1,
                            self.frame_ref_idx(mb_idx, sub_part.ref_idx_l1),
                        )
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

                let (left_cbp, top_cbp, left_cbp_c, top_cbp_c) =
                    self.cabac_cbp_context(mb_idx, false);
                let cbp_luma = cr.decode_cbp_luma(st, left_cbp, top_cbp);
                let cbp_chroma = if sp.monochrome {
                    0
                } else {
                    cr.decode_cbp_chroma(st, left_cbp_c, top_cbp_c)
                };
                self.mb_cbp[mb_idx] = (cbp_luma as u16) | ((cbp_chroma as u16) << 4);

                let use_8x8_b_inter =
                    if sp.transform_8x8_mode_flag && cbp_luma != 0 && no_sub_less_than_8x8_b {
                        let nts = {
                            let left = if let Some(left) = self.left_mb(mb_idx) {
                                self.mb_is_8x8dct[left] as usize
                            } else {
                                0
                            };
                            let top = if let Some(above) = self.above_mb(mb_idx) {
                                self.mb_is_8x8dct[above] as usize
                            } else {
                                0
                            };
                            left + top
                        };
                        cr.get_cabac(&mut st[399 + nts]) != 0
                    } else {
                        false
                    };
                self.mb_is_8x8dct[mb_idx] = use_8x8_b_inter;

                let qp_y = if cbp_luma != 0 || cbp_chroma != 0 {
                    let delta = cr.decode_mb_qp_delta(st, self.last_qp_delta_nonzero);
                    self.last_qp_delta_nonzero = delta != 0;
                    self.next_qp(delta)
                } else {
                    self.last_qp_delta_nonzero = false;
                    self.prev_mb_qp
                };
                self.prev_mb_qp = qp_y;

                if cbp_luma != 0 {
                    let mut luma_residual = [0i32; 256];
                    if use_8x8_b_inter {
                        let scale_8x8 = &sp.scaling_list_8x8[1];
                        for i8x8 in 0..4 {
                            if cbp_luma & (1 << i8x8) == 0 {
                                continue;
                            }
                            let (coeffs, tc) = cr.decode_residual_cabac_field(
                                st,
                                5,
                                64,
                                self.is_field_coded(mb_idx),
                            );
                            let tc_per = tc.div_ceil(4);
                            for sub in 0..4 {
                                self.nc_luma[mb_idx * 16 + i8x8 * 4 + sub] = tc_per;
                            }
                            let mut block_8x8 = [0i32; 64];
                            for &(pos, val) in coeffs {
                                block_8x8[zigzag_8x8_cabac[pos]] = val;
                            }
                            dequant_8x8(&mut block_8x8, qp_y + P::QP_BD_OFFSET, scale_8x8);
                            inverse_dct_8x8(&mut block_8x8);
                            let row_off = (i8x8 / 2) * 8;
                            let col_off = (i8x8 % 2) * 8;
                            for r in 0..8 {
                                for c in 0..8 {
                                    luma_residual[(row_off + r) * 16 + col_off + c] =
                                        block_8x8[r * 8 + c];
                                }
                            }
                        }
                    } else {
                        for blk in 0..16 {
                            if cbp_luma & (1 << (blk / 4)) != 0 {
                                let left_nz = cabac_neighbor_nz_luma(
                                    self.nc_luma,
                                    mb_idx,
                                    self.mb_width as usize,
                                    blk,
                                    true,
                                    false,
                                    self.mb_slice_id,
                                    self.this_slice_id,
                                    self.mbaff,
                                    self.mb_field_decoding,
                                );
                                let top_nz = cabac_neighbor_nz_luma(
                                    self.nc_luma,
                                    mb_idx,
                                    self.mb_width as usize,
                                    blk,
                                    false,
                                    false,
                                    self.mb_slice_id,
                                    self.this_slice_id,
                                    self.mbaff,
                                    self.mb_field_decoding,
                                );
                                if cr.decode_coded_block_flag(st, 2, left_nz, top_nz) {
                                    let (coeffs, tc) = cr.decode_residual_cabac_field(
                                        st,
                                        2,
                                        16,
                                        self.is_field_coded(mb_idx),
                                    );
                                    self.nc_luma[mb_idx * 16 + blk] = tc;
                                    let mut block_coeffs = [0i32; 16];
                                    for &(pos, val) in coeffs {
                                        let (r, c) = zigzag_4x4[pos];
                                        block_coeffs[r * 4 + c] = val;
                                    }
                                    dequant_4x4_full(
                                        &mut block_coeffs,
                                        qp_y + P::QP_BD_OFFSET,
                                        &sp.scaling_list_4x4[3],
                                    );
                                    inverse_dct_4x4(&mut block_coeffs);
                                    let (blk_row, blk_col) = BLOCK_INDEX_TO_OFFSET[blk];
                                    for r in 0..4 {
                                        for c in 0..4 {
                                            luma_residual[(blk_row + r) * 16 + blk_col + c] =
                                                block_coeffs[r * 4 + c];
                                        }
                                    }
                                }
                            }
                        }
                    }
                    crate::residual::add_residual::<P>(
                        &mut self.frame.y,
                        self.ly_offset + mb_x,
                        self.ly_stride,
                        &luma_residual,
                        16,
                        (16, 16),
                    );
                }

                self.decode_chroma_residual_cabac(
                    cr, st, mb_idx, mb_x, cbp_chroma, qp_y, false, sp,
                );

                self.mb_info[mb_idx] = MbInfo {
                    mb_type: MbType::Inter,
                    qp_y,
                    ..Default::default()
                };
                return Ok(CabacMbResult::Decoded);
            }
        }

        let left_is_i16 = if let Some(left) = self.left_mb(mb_idx) {
            self.is_i16x16[left]
        } else {
            false
        };
        let top_is_i16 = if let Some(above) = self.above_mb(mb_idx) {
            self.is_i16x16[above]
        } else {
            false
        };
        let mb_type = cr.decode_intra_mb_type(st, 3, left_is_i16, top_is_i16, true);

        let above_mb_avail_i = self.above_mb(mb_idx).is_some();
        let left_halves = self.left_intra_avail(mb_idx, sp);
        let left_mb_avail_i = left_halves[0] && left_halves[1];
        let above_left_mb_avail_i = self.intra_corner_avail(mb_idx, -1, -1, sp);

        if mb_type == 25 {
            let pcm_pos = cr.pcm_byte_position();
            let pcm_bytes = rbsp.get(pcm_pos..).unwrap_or(&[]);
            let mut bit = 0usize;
            self.write_pcm_samples(
                || {
                    let bd = P::BIT_DEPTH as usize;
                    if (bit + bd).div_ceil(8) > pcm_bytes.len() {
                        return None;
                    }
                    let mut v = 0i32;
                    for _ in 0..bd {
                        v = (v << 1) | ((pcm_bytes[bit / 8] >> (7 - bit % 8)) & 1) as i32;
                        bit += 1;
                    }
                    Some(v)
                },
                mb_x,
                sp.monochrome,
            )?;
            let off = bit / 8;
            for blk in 0..16 {
                self.nc_luma[mb_idx * 16 + blk] = 16;
            }
            for blk in 0..8 {
                self.nc_cb[mb_idx * 8 + blk] = 16;
                self.nc_cr[mb_idx * 8 + blk] = 16;
            }
            cr.reinit(pcm_pos + off);
            self.last_qp_delta_nonzero = false;
            self.is_i16x16[mb_idx] = true;
            self.mb_cbp[mb_idx] = 0x7EF;
            self.mb_info[mb_idx] = MbInfo {
                mb_type: MbType::Ipcm,
                qp_y: 0,
                ..Default::default()
            };
            return Ok(CabacMbResult::Decoded);
        }

        if mb_type == 0 {
            let nts = {
                let left = if let Some(left) = self.left_mb(mb_idx) {
                    self.mb_is_8x8dct[left] as usize
                } else {
                    0
                };
                let top = if let Some(above) = self.above_mb(mb_idx) {
                    self.mb_is_8x8dct[above] as usize
                } else {
                    0
                };
                left + top
            };
            let use_8x8_intra = sp.transform_8x8_mode_flag && cr.get_cabac(&mut st[399 + nts]) != 0;
            self.mb_is_8x8dct[mb_idx] = use_8x8_intra;

            let intra_avail = self.intra_avail_map(sp);

            let num_modes = if use_8x8_intra { 4 } else { 16 };
            let mut pred_modes = [2u8; 16];
            for blk_idx in 0..num_modes {
                let blk = if use_8x8_intra { blk_idx * 4 } else { blk_idx };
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
                let mode = cr.decode_intra4x4_pred_mode(st, predicted);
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

            let left_cm = if let Some(left) = self.left_mb(mb_idx) {
                self.mb_chroma_pred[left]
            } else {
                0
            };
            let top_cm = if let Some(above) = self.above_mb(mb_idx) {
                self.mb_chroma_pred[above]
            } else {
                0
            };
            let intra_chroma_pred_mode = if sp.monochrome {
                0
            } else {
                cr.decode_chroma_pred_mode(st, left_cm, top_cm)
            };
            self.mb_chroma_pred[mb_idx] = intra_chroma_pred_mode;

            let (left_cbp, top_cbp, left_cbp_c, top_cbp_c) = self.cabac_cbp_context(mb_idx, true);
            let cbp_luma = cr.decode_cbp_luma(st, left_cbp, top_cbp);
            let cbp_chroma = if sp.monochrome {
                0
            } else {
                cr.decode_cbp_chroma(st, left_cbp_c, top_cbp_c)
            };
            self.mb_cbp[mb_idx] = (cbp_luma as u16) | ((cbp_chroma as u16) << 4);
            let qp_y = if cbp_luma != 0 || cbp_chroma != 0 {
                let delta = cr.decode_mb_qp_delta(st, self.last_qp_delta_nonzero);
                self.last_qp_delta_nonzero = delta != 0;
                self.next_qp(delta)
            } else {
                self.last_qp_delta_nonzero = false;
                self.prev_mb_qp
            };
            self.prev_mb_qp = qp_y;
            let above_mb_avail = above_mb_avail_i;
            let above_left_mb_avail = above_left_mb_avail_i;
            let above_right_mb_avail = self.intra_corner_avail(mb_idx, 16, -1, sp);
            if use_8x8_intra {
                let mut luma_residual = [0i32; 256];
                for i8x8 in 0..4 {
                    if cbp_luma & (1 << i8x8) == 0 {
                        for sub in 0..4 {
                            self.nc_luma[mb_idx * 16 + i8x8 * 4 + sub] = 0;
                        }
                        continue;
                    }
                    let (coeffs, tc) =
                        cr.decode_residual_cabac_field(st, 5, 64, self.is_field_coded(mb_idx));
                    let tc_per = tc.div_ceil(4);
                    for sub in 0..4 {
                        self.nc_luma[mb_idx * 16 + i8x8 * 4 + sub] = tc_per;
                    }
                    let mut block_8x8 = [0i32; 64];
                    for &(pos, val) in coeffs {
                        block_8x8[zigzag_8x8_cabac[pos]] = val;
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
                        let left_nz_blk = cabac_neighbor_nz_luma(
                            self.nc_luma,
                            mb_idx,
                            self.mb_width as usize,
                            blk,
                            true,
                            true,
                            self.mb_slice_id,
                            self.this_slice_id,
                            self.mbaff,
                            self.mb_field_decoding,
                        );
                        let top_nz_blk = cabac_neighbor_nz_luma(
                            self.nc_luma,
                            mb_idx,
                            self.mb_width as usize,
                            blk,
                            false,
                            true,
                            self.mb_slice_id,
                            self.this_slice_id,
                            self.mbaff,
                            self.mb_field_decoding,
                        );

                        let cbf = cr.decode_coded_block_flag(st, 2, left_nz_blk, top_nz_blk);
                        if cbf {
                            let (coeffs, tc) = cr.decode_residual_cabac_field(
                                st,
                                2,
                                16,
                                self.is_field_coded(mb_idx),
                            );
                            self.nc_luma[mb_idx * 16 + blk] = tc;
                            for &(pos, val) in coeffs {
                                let (r, c) = zigzag_4x4[pos];
                                block_coeffs[r * 4 + c] = val;
                            }
                            dequant_4x4_full(
                                &mut block_coeffs,
                                qp_y + P::QP_BD_OFFSET,
                                &sp.scaling_list_4x4[0],
                            );
                        }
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

            let _chroma_width = (self.width / 2) as usize;
            let _chroma_mb_x = mb_x / 2;
            let _chroma_mb_y = mb_y / 2;

            self.write_chroma_intra_pred(
                mb_x,
                intra_chroma_pred_mode,
                above_mb_avail,
                left_halves,
                above_left_mb_avail,
            );
            self.decode_chroma_residual_cabac(cr, st, mb_idx, mb_x, cbp_chroma, qp_y, true, sp);

            self.mb_info[mb_idx] = MbInfo {
                mb_type: MbType::Intra,
                qp_y,
                ..Default::default()
            };
        } else if mb_type <= 24 {
            self.is_i16x16[mb_idx] = true;
            let mt = mb_type - 1;
            let intra16x16_pred_mode = (mt % 4) as u8;
            let cbp_chroma = ((mt / 4) % 3) as u8;
            let cbp_luma = if mt >= 12 { 15u8 } else { 0u8 };

            let left_cm = if let Some(left) = self.left_mb(mb_idx) {
                self.mb_chroma_pred[left]
            } else {
                0
            };
            let top_cm = if let Some(above) = self.above_mb(mb_idx) {
                self.mb_chroma_pred[above]
            } else {
                0
            };
            let intra_chroma_pred_mode = if sp.monochrome {
                0
            } else {
                cr.decode_chroma_pred_mode(st, left_cm, top_cm)
            };
            self.mb_chroma_pred[mb_idx] = intra_chroma_pred_mode;
            let delta = cr.decode_mb_qp_delta(st, self.last_qp_delta_nonzero);
            self.last_qp_delta_nonzero = delta != 0;
            let qp_y = self.next_qp(delta);
            self.prev_mb_qp = qp_y;
            let mut luma_dc = [0i32; 16];
            let dc_left_nz = if let Some(left) = self.left_mb(mb_idx) {
                (self.mb_cbp[left] >> 8) & 1 != 0
            } else {
                true
            };
            let dc_top_nz = if let Some(above) = self.above_mb(mb_idx) {
                (self.mb_cbp[above] >> 8) & 1 != 0
            } else {
                true
            };
            if cr.decode_coded_block_flag(st, 0, dc_left_nz, dc_top_nz) {
                let (coeffs, _tc) =
                    cr.decode_residual_cabac_field(st, 0, 16, self.is_field_coded(mb_idx));
                for &(pos, val) in coeffs {
                    luma_dc[pos] = val;
                }
                self.mb_cbp[mb_idx] |= 0x100;
            }

            let mut luma_ac_scan = [[0i32; 15]; 16];
            if cbp_luma != 0 {
                for blk in 0..16 {
                    let left_nz = cabac_neighbor_nz_luma(
                        self.nc_luma,
                        mb_idx,
                        self.mb_width as usize,
                        blk,
                        true,
                        true,
                        self.mb_slice_id,
                        self.this_slice_id,
                        self.mbaff,
                        self.mb_field_decoding,
                    );
                    let top_nz = cabac_neighbor_nz_luma(
                        self.nc_luma,
                        mb_idx,
                        self.mb_width as usize,
                        blk,
                        false,
                        true,
                        self.mb_slice_id,
                        self.this_slice_id,
                        self.mbaff,
                        self.mb_field_decoding,
                    );
                    if cr.decode_coded_block_flag(st, 1, left_nz, top_nz) {
                        let (coeffs, tc) =
                            cr.decode_residual_cabac_field(st, 1, 15, self.is_field_coded(mb_idx));
                        self.nc_luma[mb_idx * 16 + blk] = tc;
                        for &(pos, val) in coeffs {
                            luma_ac_scan[blk][pos] = val;
                        }
                    }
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
                above_mb_avail_i,
                left_mb_avail_i,
                above_left_mb_avail_i,
            );

            let _chroma_width = (self.width / 2) as usize;
            let _chroma_mb_x = mb_x / 2;
            let _chroma_mb_y = mb_y / 2;
            self.write_chroma_intra_pred(
                mb_x,
                intra_chroma_pred_mode,
                above_mb_avail_i,
                left_halves,
                above_left_mb_avail_i,
            );
            self.decode_chroma_residual_cabac(cr, st, mb_idx, mb_x, cbp_chroma, qp_y, true, sp);

            self.mb_info[mb_idx] = MbInfo {
                mb_type: MbType::Intra,
                qp_y,
                ..Default::default()
            };
            self.mb_cbp[mb_idx] |= (cbp_luma as u16) | ((cbp_chroma as u16) << 4);
        } else {
            let pcm_pos = cr.pcm_byte_position();
            let pcm_bytes = rbsp.get(pcm_pos..).unwrap_or(&[]);
            let mut bit = 0usize;
            self.write_pcm_samples(
                || {
                    let bd = P::BIT_DEPTH as usize;
                    if (bit + bd).div_ceil(8) > pcm_bytes.len() {
                        return None;
                    }
                    let mut v = 0i32;
                    for _ in 0..bd {
                        v = (v << 1) | ((pcm_bytes[bit / 8] >> (7 - bit % 8)) & 1) as i32;
                        bit += 1;
                    }
                    Some(v)
                },
                mb_x,
                sp.monochrome,
            )?;
            let off = bit / 8;
            for blk in 0..16 {
                self.nc_luma[mb_idx * 16 + blk] = 16;
            }
            for blk in 0..8 {
                self.nc_cb[mb_idx * 8 + blk] = 16;
                self.nc_cr[mb_idx * 8 + blk] = 16;
            }
            cr.reinit(pcm_pos + off);
            self.last_qp_delta_nonzero = false;
            self.is_i16x16[mb_idx] = true;
            self.mb_cbp[mb_idx] = 0x7EF;
            self.mb_info[mb_idx] = MbInfo {
                mb_type: MbType::Ipcm,
                qp_y: 0,
                ..Default::default()
            };
        }

        Ok(CabacMbResult::Decoded)
    }
}
