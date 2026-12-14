use crate::bitstream::BitstreamReader;
use crate::cabac::CabacReader;
use crate::cavlc::parse_residual_block_cavlc;
use crate::deblock::MbType;
use crate::error::DecodeError;
use crate::neighbor::{
    cabac_neighbor_nz_luma, compute_nc, dequant_4x4_ac_raster, luma_neighbor_blk,
};
use crate::pixel::Pixel;
use crate::residual::{
    bypass_dpcm, chroma_qp_bd, dequant_4x4_full, dequant_8x8, dequant_luma_dc_i16x16,
    inverse_dct_4x4, inverse_dct_8x8, inverse_hadamard_4x4, BLOCK_INDEX_TO_OFFSET, ZIGZAG_4X4,
    ZIGZAG_4X4_FIELD, ZIGZAG_8X8_CABAC, ZIGZAG_8X8_CABAC_FIELD, ZIGZAG_8X8_CAVLC,
    ZIGZAG_8X8_CAVLC_FIELD,
};
use crate::slice_context::{SliceContext, SliceParams};

const CAT_DC: [usize; 3] = [0, 6, 10];
const CAT_AC: [usize; 3] = [1, 7, 11];
const CAT_4X4: [usize; 3] = [2, 8, 12];
const CAT_8X8: [usize; 3] = [5, 9, 13];
const DC_CBF_BIT: [u16; 3] = [8, 6, 7];

pub(crate) type Residual = [i32; 256];

pub(crate) struct Quant<'s> {
    qp: i32,
    scale4: &'s [u8; 16],
    scale8: &'s [u8; 64],
    pub(crate) bypass: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct IntraAvail {
    pub(crate) above: bool,
    pub(crate) left: [bool; 2],
    pub(crate) above_left: bool,
    pub(crate) above_right: bool,
}

fn place_block(res: &mut Residual, blk: usize, block: &[i32; 16]) {
    let (row, col) = BLOCK_INDEX_TO_OFFSET[blk];
    for r in 0..4 {
        res[(row + r) * 16 + col..][..4].copy_from_slice(&block[r * 4..r * 4 + 4]);
    }
}

fn place_block_8x8(res: &mut Residual, i8x8: usize, block: &[i32; 64]) {
    let (row, col) = ((i8x8 / 2) * 8, (i8x8 % 2) * 8);
    for r in 0..8 {
        res[(row + r) * 16 + col..][..8].copy_from_slice(&block[r * 8..r * 8 + 8]);
    }
}

fn finish_4x4(block: &mut [i32; 16], q: &Quant) {
    if !q.bypass {
        dequant_4x4_full(block, q.qp, q.scale4);
        inverse_dct_4x4(block);
    }
}

fn finish_8x8(block: &mut [i32; 64], q: &Quant) {
    if !q.bypass {
        dequant_8x8(block, q.qp, q.scale8);
        inverse_dct_8x8(block);
    }
}

fn finish_16x16(
    dc_scan: &[i32; 16],
    ac: &[[i32; 15]; 16],
    has_ac: bool,
    zigzag: &[(usize, usize); 16],
    q: &Quant,
    res: &mut Residual,
) {
    let mut dc = [0i32; 16];
    for (i, &(r, c)) in zigzag.iter().enumerate() {
        dc[r * 4 + c] = dc_scan[i];
    }
    if !q.bypass {
        inverse_hadamard_4x4(&mut dc);
        dequant_luma_dc_i16x16(&mut dc, q.qp, q.scale4[0]);
    }
    for blk in 0..16 {
        let (row, col) = BLOCK_INDEX_TO_OFFSET[blk];
        let mut block = [0i32; 16];
        block[0] = dc[(row / 4) * 4 + col / 4];
        if has_ac {
            for (i, &v) in ac[blk].iter().enumerate() {
                let (r, c) = zigzag[i + 1];
                block[r * 4 + c] = v;
            }
            if !q.bypass {
                dequant_4x4_ac_raster(&mut block, q.qp, q.scale4);
            }
        }
        if !q.bypass {
            inverse_dct_4x4(&mut block);
        }
        place_block(res, blk, &block);
    }
}

impl<P: Pixel> SliceContext<'_, P> {
    #[inline]
    pub(crate) fn plane_count(&self, sp: &SliceParams) -> usize {
        if sp.chroma_444 {
            3
        } else {
            1
        }
    }

    pub(crate) fn quant<'s>(
        &self,
        plane: usize,
        qp_y: i32,
        intra: bool,
        sp: &'s SliceParams,
    ) -> Quant<'s> {
        let qp = match plane {
            0 => qp_y,
            1 => chroma_qp_bd(qp_y, sp.chroma_qp_index_offset, P::QP_BD_OFFSET),
            _ => chroma_qp_bd(qp_y, sp.second_chroma_qp_index_offset, P::QP_BD_OFFSET),
        } + P::QP_BD_OFFSET;
        let inter = usize::from(!intra);
        Quant {
            qp,
            scale4: &sp.scaling_list_4x4[3 * inter + plane],
            scale8: &sp.scaling_list_8x8[2 * plane + inter],
            bypass: sp.bypass(qp_y, P::QP_BD_OFFSET),
        }
    }

    #[inline]
    fn nc_plane(&self, plane: usize) -> &[u8] {
        match plane {
            0 => self.nc_luma,
            1 => self.nc_cb,
            _ => self.nc_cr,
        }
    }

    #[inline]
    fn nc_plane_mut(&mut self, plane: usize) -> &mut [u8] {
        match plane {
            0 => self.nc_luma,
            1 => self.nc_cb,
            _ => self.nc_cr,
        }
    }

    fn cabac_nz(&self, plane: usize, mb_idx: usize, blk: usize, intra: bool) -> (bool, bool) {
        let nz = |is_left: bool| {
            cabac_neighbor_nz_luma(
                self.nc_plane(plane),
                mb_idx,
                self.mb_width as usize,
                blk,
                is_left,
                intra,
                self.mb_slice_id,
                self.this_slice_id,
                self.mbaff,
                self.mb_field_decoding,
            )
        };
        (nz(true), nz(false))
    }

    fn cabac_nz_8x8(&self, plane: usize, mb_idx: usize, i8x8: usize, intra: bool) -> (bool, bool) {
        let nc = self.nc_plane(plane);
        let nz = |is_left: bool| {
            luma_neighbor_blk(
                mb_idx,
                self.mb_width as usize,
                i8x8 * 4,
                is_left,
                self.mb_slice_id,
                self.this_slice_id,
                self.mbaff,
                self.mb_field_decoding,
            )
            .map_or(intra, |(mb_n, blk_n)| {
                (self.mb_is_8x8dct[mb_n] || self.mb_info[mb_n].mb_type == MbType::Ipcm)
                    && nc[mb_n * 16 + blk_n] > 0
            })
        };
        (nz(true), nz(false))
    }

    fn cavlc_nc(&self, plane: usize, mb_idx: usize, blk: usize) -> i32 {
        compute_nc(
            self.nc_plane(plane),
            mb_idx,
            self.mb_width as usize,
            blk,
            16,
            self.mb_slice_id,
            self.this_slice_id,
            self.mbaff,
            self.mb_field_decoding,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn cabac_residual_nxn(
        &mut self,
        cr: &mut CabacReader,
        st: &mut [u8; 1024],
        mb_idx: usize,
        plane: usize,
        cbp_luma: u8,
        transform_8x8: bool,
        intra: bool,
        q: &Quant,
        res: &mut Residual,
    ) {
        let field = self.is_field_coded(mb_idx);
        let field_scan = self.is_field_scan(mb_idx);
        let coded_8x8_flag = self.chroma_444();
        if transform_8x8 {
            let zigzag = if field_scan {
                &ZIGZAG_8X8_CABAC_FIELD
            } else {
                &ZIGZAG_8X8_CABAC
            };
            for i8x8 in 0..4 {
                if cbp_luma & (1 << i8x8) == 0 {
                    continue;
                }
                if coded_8x8_flag {
                    let (left, top) = self.cabac_nz_8x8(plane, mb_idx, i8x8, intra);
                    if !cr.decode_coded_block_flag(st, CAT_8X8[plane], left, top) {
                        continue;
                    }
                }
                let (coeffs, tc) = cr.decode_residual_cabac_field(st, CAT_8X8[plane], 64, field);
                let mut block = [0i32; 64];
                for &(pos, val) in coeffs {
                    block[zigzag[pos]] = val;
                }
                self.nc_plane_mut(plane)[mb_idx * 16 + i8x8 * 4..][..4].fill(tc.div_ceil(4));
                finish_8x8(&mut block, q);
                place_block_8x8(res, i8x8, &block);
            }
        } else {
            let zigzag = if field_scan {
                &ZIGZAG_4X4_FIELD
            } else {
                &ZIGZAG_4X4
            };
            for blk in 0..16 {
                if cbp_luma & (1 << (blk / 4)) == 0 {
                    continue;
                }
                let (left, top) = self.cabac_nz(plane, mb_idx, blk, intra);
                if !cr.decode_coded_block_flag(st, CAT_4X4[plane], left, top) {
                    continue;
                }
                let (coeffs, tc) = cr.decode_residual_cabac_field(st, CAT_4X4[plane], 16, field);
                let mut block = [0i32; 16];
                for &(pos, val) in coeffs {
                    let (r, c) = zigzag[pos];
                    block[r * 4 + c] = val;
                }
                self.nc_plane_mut(plane)[mb_idx * 16 + blk] = tc;
                finish_4x4(&mut block, q);
                place_block(res, blk, &block);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn cavlc_residual_nxn(
        &mut self,
        reader: &mut BitstreamReader,
        mb_idx: usize,
        plane: usize,
        cbp_luma: u8,
        transform_8x8: bool,
        q: &Quant,
        res: &mut Residual,
    ) -> Result<(), DecodeError> {
        let field_scan = self.is_field_scan(mb_idx);
        if transform_8x8 {
            let zigzag = if field_scan {
                &ZIGZAG_8X8_CAVLC_FIELD
            } else {
                &ZIGZAG_8X8_CAVLC
            };
            for i8x8 in 0..4 {
                if cbp_luma & (1 << i8x8) == 0 {
                    continue;
                }
                let mut block = [0i32; 64];
                for i4x4 in 0..4 {
                    let blk = i8x8 * 4 + i4x4;
                    let nc = self.cavlc_nc(plane, mb_idx, blk);
                    let mut coeffs = [0i32; 16];
                    let tc = parse_residual_block_cavlc(reader, &mut coeffs, 16, nc)?;
                    self.nc_plane_mut(plane)[mb_idx * 16 + blk] = tc;
                    for (k, &v) in coeffs.iter().enumerate() {
                        if v != 0 {
                            block[zigzag[i4x4 * 16 + k]] = v;
                        }
                    }
                }
                finish_8x8(&mut block, q);
                place_block_8x8(res, i8x8, &block);
            }
        } else {
            let zigzag = if field_scan {
                &ZIGZAG_4X4_FIELD
            } else {
                &ZIGZAG_4X4
            };
            for blk in 0..16 {
                if cbp_luma & (1 << (blk / 4)) == 0 {
                    continue;
                }
                let nc = self.cavlc_nc(plane, mb_idx, blk);
                let mut coeffs = [0i32; 16];
                let tc = parse_residual_block_cavlc(reader, &mut coeffs, 16, nc)?;
                self.nc_plane_mut(plane)[mb_idx * 16 + blk] = tc;
                let mut block = [0i32; 16];
                for (i, &(r, c)) in zigzag.iter().enumerate() {
                    block[r * 4 + c] = coeffs[i];
                }
                finish_4x4(&mut block, q);
                place_block(res, blk, &block);
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn cabac_residual_16x16(
        &mut self,
        cr: &mut CabacReader,
        st: &mut [u8; 1024],
        mb_idx: usize,
        plane: usize,
        cbp_luma: u8,
        q: &Quant,
        res: &mut Residual,
    ) {
        let field = self.is_field_coded(mb_idx);
        let bit = DC_CBF_BIT[plane];
        let dc_left = self
            .left_mb(mb_idx)
            .is_none_or(|m| (self.mb_cbp[m] >> bit) & 1 != 0);
        let dc_top = self
            .above_mb(mb_idx)
            .is_none_or(|m| (self.mb_cbp[m] >> bit) & 1 != 0);
        let mut dc = [0i32; 16];
        if cr.decode_coded_block_flag(st, CAT_DC[plane], dc_left, dc_top) {
            let (coeffs, _) = cr.decode_residual_cabac_field(st, CAT_DC[plane], 16, field);
            for &(pos, val) in coeffs {
                dc[pos] = val;
            }
            self.mb_cbp[mb_idx] |= 1 << bit;
        }
        let mut ac = [[0i32; 15]; 16];
        if cbp_luma != 0 {
            for (blk, ac) in ac.iter_mut().enumerate() {
                let (left, top) = self.cabac_nz(plane, mb_idx, blk, true);
                if cr.decode_coded_block_flag(st, CAT_AC[plane], left, top) {
                    let (coeffs, tc) = cr.decode_residual_cabac_field(st, CAT_AC[plane], 15, field);
                    for &(pos, val) in coeffs {
                        ac[pos] = val;
                    }
                    self.nc_plane_mut(plane)[mb_idx * 16 + blk] = tc;
                }
            }
        }
        let zigzag = if self.is_field_scan(mb_idx) {
            &ZIGZAG_4X4_FIELD
        } else {
            &ZIGZAG_4X4
        };
        finish_16x16(&dc, &ac, cbp_luma != 0, zigzag, q, res);
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn cavlc_residual_16x16(
        &mut self,
        reader: &mut BitstreamReader,
        mb_idx: usize,
        plane: usize,
        cbp_luma: u8,
        q: &Quant,
        res: &mut Residual,
    ) -> Result<(), DecodeError> {
        let mut dc = [0i32; 16];
        let nc = self.cavlc_nc(plane, mb_idx, 0);
        parse_residual_block_cavlc(reader, &mut dc, 16, nc)?;
        let mut ac = [[0i32; 15]; 16];
        if cbp_luma != 0 {
            for (blk, ac) in ac.iter_mut().enumerate() {
                let nc = self.cavlc_nc(plane, mb_idx, blk);
                let tc = parse_residual_block_cavlc(reader, ac, 15, nc)?;
                self.nc_plane_mut(plane)[mb_idx * 16 + blk] = tc;
            }
        }
        let zigzag = if self.is_field_scan(mb_idx) {
            &ZIGZAG_4X4_FIELD
        } else {
            &ZIGZAG_4X4
        };
        finish_16x16(&dc, &ac, cbp_luma != 0, zigzag, q, res);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn reconstruct_intra_nxn(
        &mut self,
        plane: usize,
        mb_x: usize,
        mb_y: usize,
        transform_8x8: bool,
        pred_modes: &[u8; 16],
        res: &mut Residual,
        bypass: bool,
        avail: IntraAvail,
    ) {
        if transform_8x8 {
            for i8x8 in 0..4 {
                let mode = pred_modes[i8x8 * 4];
                if bypass && mode < 2 {
                    let o = (i8x8 / 2) * 8 * 16 + (i8x8 % 2) * 8;
                    bypass_dpcm(&mut res[o..], 16, 8, 8, mode == 1);
                }
                self.reconstruct_luma_8x8_block(
                    plane,
                    i8x8,
                    mb_x,
                    mode,
                    res,
                    avail.above,
                    avail.left,
                    avail.above_left,
                    avail.above_right,
                );
            }
        } else {
            for blk in 0..16 {
                let (row, col) = BLOCK_INDEX_TO_OFFSET[blk];
                let mode = pred_modes[blk];
                let o = row * 16 + col;
                if bypass && mode < 2 {
                    bypass_dpcm(&mut res[o..], 16, 4, 4, mode == 1);
                }
                self.reconstruct_luma_4x4_block(
                    plane,
                    mb_x + col,
                    mb_y + row,
                    mb_x,
                    mb_y,
                    blk,
                    mode,
                    &res[o..],
                    16,
                    avail.above,
                    avail.left,
                    avail.above_left,
                    avail.above_right,
                );
            }
        }
    }

    pub(crate) fn reconstruct_intra_16x16(
        &mut self,
        plane: usize,
        mb_x: usize,
        mode: u8,
        res: &mut Residual,
        bypass: bool,
        avail: IntraAvail,
    ) {
        if bypass && mode < 2 {
            bypass_dpcm(res, 16, 16, 16, mode == 1);
        }
        self.reconstruct_luma_16x16(
            plane,
            mb_x,
            mode,
            res,
            avail.above,
            avail.left[0] && avail.left[1],
            avail.above_left,
        );
    }

    pub(crate) fn add_plane_residual(&mut self, plane: usize, mb_x: usize, res: &Residual) {
        let (off, stride) = (self.ly_offset + mb_x, self.ly_stride);
        crate::residual::add_residual::<P>(
            self.sample_plane_mut(plane),
            off,
            stride,
            res,
            16,
            (16, 16),
        );
    }
}

impl<P: Pixel> SliceContext<'_, P> {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn cabac_intra_nxn(
        &mut self,
        cr: &mut CabacReader,
        st: &mut [u8; 1024],
        (mb_idx, mb_x, mb_y): (usize, usize, usize),
        cbp_luma: u8,
        transform_8x8: bool,
        pred_modes: &[u8; 16],
        qp_y: i32,
        avail: IntraAvail,
        sp: &SliceParams,
    ) {
        for plane in 0..self.plane_count(sp) {
            let q = self.quant(plane, qp_y, true, sp);
            let mut res = [0i32; 256];
            self.cabac_residual_nxn(
                cr,
                st,
                mb_idx,
                plane,
                cbp_luma,
                transform_8x8,
                true,
                &q,
                &mut res,
            );
            self.reconstruct_intra_nxn(
                plane,
                mb_x,
                mb_y,
                transform_8x8,
                pred_modes,
                &mut res,
                q.bypass,
                avail,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn cabac_intra_16x16(
        &mut self,
        cr: &mut CabacReader,
        st: &mut [u8; 1024],
        (mb_idx, mb_x): (usize, usize),
        cbp_luma: u8,
        mode: u8,
        qp_y: i32,
        avail: IntraAvail,
        sp: &SliceParams,
    ) {
        for plane in 0..self.plane_count(sp) {
            let q = self.quant(plane, qp_y, true, sp);
            let mut res = [0i32; 256];
            self.cabac_residual_16x16(cr, st, mb_idx, plane, cbp_luma, &q, &mut res);
            self.reconstruct_intra_16x16(plane, mb_x, mode, &mut res, q.bypass, avail);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn cabac_inter_residual(
        &mut self,
        cr: &mut CabacReader,
        st: &mut [u8; 1024],
        (mb_idx, mb_x): (usize, usize),
        cbp_luma: u8,
        transform_8x8: bool,
        qp_y: i32,
        sp: &SliceParams,
    ) {
        if cbp_luma == 0 {
            return;
        }
        for plane in 0..self.plane_count(sp) {
            let q = self.quant(plane, qp_y, false, sp);
            let mut res = [0i32; 256];
            self.cabac_residual_nxn(
                cr,
                st,
                mb_idx,
                plane,
                cbp_luma,
                transform_8x8,
                false,
                &q,
                &mut res,
            );
            self.add_plane_residual(plane, mb_x, &res);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn cavlc_inter_residual(
        &mut self,
        reader: &mut BitstreamReader,
        mb_idx: usize,
        cbp_luma: u8,
        transform_8x8: bool,
        qp_y: i32,
        sp: &SliceParams,
    ) -> Result<[Residual; 3], DecodeError> {
        let mut res = [[0i32; 256]; 3];
        for plane in 0..self.plane_count(sp) {
            let q = self.quant(plane, qp_y, false, sp);
            self.cavlc_residual_nxn(
                reader,
                mb_idx,
                plane,
                cbp_luma,
                transform_8x8,
                &q,
                &mut res[plane],
            )?;
        }
        Ok(res)
    }

    pub(crate) fn add_chroma_plane_residuals(
        &mut self,
        mb_x: usize,
        res: &[Residual; 3],
        sp: &SliceParams,
    ) {
        for plane in 1..self.plane_count(sp) {
            self.add_plane_residual(plane, mb_x, &res[plane]);
        }
    }
}
