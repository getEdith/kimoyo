use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use alloc::vec::Vec;

use crate::bitstream::BitstreamReader;
use crate::deblock::{self, MbInfo, MbType};
use crate::decode_cabac::CabacMbResult;
use crate::dpb::{
    DecodedPicture, Dpb, Motion, PictureMeta, PictureStructure, PictureWriter, ReferenceStatus,
};
use crate::error::DecodeError;
use crate::mv_pred::WeightContext;
use crate::nal::{NalUnit, NalUnitType};
use crate::pixel::Pixel;
use crate::pps::{parse_pps, Pps};
use crate::slice::{parse_slice_header, SliceHeader, SliceType, MMCO_DIFF_BITS};
use crate::slice_context::{SliceContext, SliceParams};
use crate::sps::{parse_sps, Sps};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChromaFormat {
    #[default]
    Yuv420,
    Yuv422,
    Yuv444,
}

impl ChromaFormat {
    pub(crate) fn from_idc(chroma_format_idc: u32) -> Self {
        match chroma_format_idc {
            2 => ChromaFormat::Yuv422,
            3 => ChromaFormat::Yuv444,
            _ => ChromaFormat::Yuv420,
        }
    }

    pub(crate) fn shift_x(self) -> u32 {
        u32::from(self != ChromaFormat::Yuv444)
    }

    pub(crate) fn shift_y(self) -> u32 {
        u32::from(self == ChromaFormat::Yuv420)
    }
}

#[derive(Debug, Clone)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
    pub pic_order_cnt: i32,
    pub chroma_format: ChromaFormat,
    pub bit_depth: u8,
}

impl Frame {
    pub fn bytes_per_sample(&self) -> usize {
        if self.bit_depth > 8 {
            2
        } else {
            1
        }
    }

    pub fn sample(&self, plane: &[u8], i: usize) -> u16 {
        if self.bit_depth > 8 {
            u16::from_le_bytes([plane[2 * i], plane[2 * i + 1]])
        } else {
            plane[i] as u16
        }
    }

    pub fn chroma_width(&self) -> u32 {
        self.width >> self.chroma_format.shift_x()
    }

    pub fn chroma_height(&self) -> u32 {
        self.height >> self.chroma_format.shift_y()
    }
}

#[derive(Clone)]
pub(crate) struct PictureState {
    pub(crate) frame: Frame,
    pub(crate) frame_num: u32,
    pub(crate) poc: i32,
    pub(crate) field_poc: [i32; 2],
    pub(crate) nal_unit_type: NalUnitType,
    pub(crate) nal_ref_idc: u8,
    pub(crate) nc_luma: Vec<u8>,
    pub(crate) nc_cb: Vec<u8>,
    pub(crate) nc_cr: Vec<u8>,
    pub(crate) mv_store_l0: Vec<[i16; 2]>,
    pub(crate) mv_store_l1: Vec<[i16; 2]>,
    pub(crate) ref_idx_store_l0: Vec<i8>,
    pub(crate) ref_poc_store_l0: Vec<i32>,
    pub(crate) ref_poc_store_l1: Vec<i32>,
    pub(crate) ref_idx_store_l1: Vec<i8>,
    pub(crate) mvd_store: Vec<[i16; 2]>,
    pub(crate) mvd_store_l1: Vec<[i16; 2]>,
    pub(crate) mb_info: Vec<deblock::MbInfo>,
    pub(crate) i4x4_modes: Vec<u8>,
    pub(crate) mb_cbp: Vec<u16>,
    pub(crate) mb_chroma_pred: Vec<u8>,
    pub(crate) mb_is_8x8dct: Vec<bool>,
    pub(crate) mb_skip: Vec<bool>,
    pub(crate) mb_is_direct: Vec<bool>,
    pub(crate) blk_is_direct: Vec<bool>,
    pub(crate) is_i16x16: Vec<bool>,
    pub(crate) mb_slice_id: Vec<u16>,
    pub(crate) current_slice_id: u16,
    #[allow(dead_code)]
    pub(crate) prev_mb_qp: i32,
    #[allow(dead_code)]
    pub(crate) last_qp_delta_nonzero: bool,
    pub(crate) mmco_ops: Vec<(u32, u32)>,
    pub(crate) adaptive_ref_pic_marking: bool,
    pub(crate) long_term_reference_flag: bool,
    pub(crate) is_intra_slice: bool,
    pub(crate) slice_deblock: Vec<deblock::SliceDeblock>,
    pub(crate) chroma_qp_index_offset: i32,
    pub(crate) second_chroma_qp_index_offset: i32,
    pub(crate) mb_width: u32,
    pub(crate) mb_height: u32,
    pub(crate) mb_field_decoding: Vec<bool>,
    pub(crate) mbaff_frame_flag: bool,
    pub(crate) field_pic_flag: bool,
    pub(crate) bottom_field_flag: bool,
    pub(crate) frame_height: u32,
    pub(crate) max_frame_num: u32,
    pub(crate) crop_x: u32,
    pub(crate) crop_y: u32,
}

pub struct Decoder {
    sps_table: BTreeMap<u32, Arc<Sps>>,
    pps_table: BTreeMap<u32, Arc<Pps>>,
    dpb: Dpb,
    pending: Option<PictureState>,
    pending_field: Option<Frame>,
    period_start: bool,
}

impl Default for Decoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Decoder {
    pub fn new() -> Self {
        Self {
            sps_table: BTreeMap::new(),
            pps_table: BTreeMap::new(),
            dpb: Dpb::new(0),
            pending: None,
            pending_field: None,
            period_start: false,
        }
    }

    pub fn decode_nal(&mut self, nal: &NalUnit) -> Result<Option<Frame>, DecodeError> {
        match nal.nal_unit_type {
            NalUnitType::Sps | NalUnitType::Pps => {
                store_parameter_set(&mut self.sps_table, &mut self.pps_table, &mut self.dpb, nal)?;
                Ok(None)
            }
            NalUnitType::Sei => Ok(None),
            NalUnitType::SliceIdr | NalUnitType::Slice => {
                if is_redundant_slice(&self.sps_table, &self.pps_table, nal) {
                    return Ok(None);
                }
                let mut peek = BitstreamReader::new(&nal.rbsp);
                let first_mb = peek.read_ue().unwrap_or(0);

                let is_new_picture = first_mb == 0;

                let prev_frame = if is_new_picture {
                    self.finalize_pending()
                } else {
                    None
                };

                let had_pending = !is_new_picture && self.pending.is_some();
                let pending_backup = if had_pending {
                    self.pending.clone()
                } else {
                    None
                };
                match self.decode_slice(nal) {
                    Ok(()) => {}
                    Err(_e) if self.pending.is_some() => {}
                    Err(_e) if had_pending => {
                        self.pending = pending_backup;
                    }
                    Err(e) => return Err(e),
                }

                Ok(prev_frame)
            }
            _ => Ok(None),
        }
    }

    pub fn flush(&mut self) -> Option<Frame> {
        let frame = self.finalize_pending();
        if frame.is_some() {
            return frame;
        }
        self.pending_field.take()
    }

    pub fn frame_rate(&self) -> Option<(u32, u32)> {
        self.sps_table.values().find_map(|s| s.frame_rate())
    }

    pub fn frame_rate_f64(&self) -> Option<f64> {
        let (n, d) = self.frame_rate()?;
        Some(n as f64 / d as f64)
    }

    fn finalize_pending(&mut self) -> Option<Frame> {
        let mut ps = self.pending.take()?;
        deblock_picture(&mut ps);
        {
            let pic = Arc::new(make_decoded_picture(&mut ps));
            apply_reference_marking(
                &mut self.dpb,
                pic,
                ps.nal_unit_type,
                ps.nal_ref_idc,
                ps.frame_num,
                ps.max_frame_num,
                ps.field_pic_flag,
                &ps.mmco_ops,
                ps.adaptive_ref_pic_marking,
                ps.long_term_reference_flag,
            );
        }
        let mmco5 = has_mmco5(&ps.mmco_ops);
        let frame = finish_output(ps, &mut self.pending_field);
        self.period_start = mmco5 && frame.is_some();
        frame
    }

    pub(crate) fn take_period_start(&mut self) -> bool {
        core::mem::take(&mut self.period_start)
    }

    fn decode_slice(&mut self, nal: &NalUnit) -> Result<(), DecodeError> {
        let plan = prepare_slice(&self.sps_table, &self.pps_table, &mut self.dpb, nal)?;
        let pending = self.pending.take();
        let ps = run_slice(&plan, pending, None)?;
        self.pending = Some(ps);
        Ok(())
    }
}

pub(crate) fn check_supported(sps: &Sps) -> Result<(), DecodeError> {
    match sps.chroma_format_idc {
        0..=2 => {}
        3 => return Err(DecodeError::Unsupported("4:4:4 chroma")),
        _ => return Err(DecodeError::InvalidSyntax("chroma_format_idc out of range")),
    }
    if !matches!(sps.bit_depth_luma_minus8, 0 | 2) {
        return Err(DecodeError::Unsupported("bit depth other than 8 or 10"));
    }
    if sps.chroma_format_idc != 0 && sps.bit_depth_chroma_minus8 != sps.bit_depth_luma_minus8 {
        return Err(DecodeError::Unsupported(
            "different luma and chroma bit depths",
        ));
    }
    if sps.qpprime_y_zero_transform_bypass_flag {
        return Err(DecodeError::Unsupported(
            "lossless (transform bypass) coding",
        ));
    }
    Ok(())
}

pub(crate) fn store_parameter_set(
    sps_table: &mut BTreeMap<u32, Arc<Sps>>,
    pps_table: &mut BTreeMap<u32, Arc<Pps>>,
    dpb: &mut Dpb,
    nal: &NalUnit,
) -> Result<(), DecodeError> {
    match nal.nal_unit_type {
        NalUnitType::Sps => {
            let sps = parse_sps(&nal.rbsp)?;
            dpb.set_max_ref_frames(sps.max_num_ref_frames);
            sps_table.insert(sps.seq_parameter_set_id, Arc::new(sps));
        }
        NalUnitType::Pps => {
            let pps_id_sps = {
                let mut peek = BitstreamReader::new(&nal.rbsp);
                let _ = peek.read_ue();
                peek.read_ue().ok()
            };
            let sps_ref = pps_id_sps.and_then(|id| sps_table.get(&id)).map(|s| &**s);
            let pps = parse_pps(&nal.rbsp, sps_ref)?;
            pps_table.insert(pps.pic_parameter_set_id, Arc::new(pps));
        }
        _ => {}
    }
    Ok(())
}

pub(crate) struct SlicePlan {
    pub(crate) sps: Arc<Sps>,
    pub(crate) pps: Arc<Pps>,
    pub(crate) header: SliceHeader,
    pub(crate) nal_unit_type: NalUnitType,
    pub(crate) nal_ref_idc: u8,
    pub(crate) rbsp: Vec<u8>,
    pub(crate) header_end: (usize, u8),
    pub(crate) current_poc: i32,
    pub(crate) ref_pic_list: Vec<Arc<DecodedPicture>>,
    pub(crate) ref_pic_list_l0: Vec<Arc<DecodedPicture>>,
    pub(crate) ref_pic_list_l1: Vec<Arc<DecodedPicture>>,
    pub(crate) long_term_l0: Vec<bool>,
    pub(crate) long_term_l1: Vec<bool>,
    pub(crate) use_weight: u8,
    pub(crate) implicit_weights: Vec<Vec<i32>>,
    pub(crate) implicit_weights_field: [Vec<Vec<i32>>; 2],
    pub(crate) field_poc: [i32; 2],
    pub(crate) slice_qp: i32,
    pub(crate) width: u32,
    pub(crate) frame_height: u32,
    pub(crate) height: u32,
    pub(crate) mb_width: u32,
    pub(crate) mb_height: u32,
    pub(crate) coded_width: u32,
    pub(crate) coded_height: u32,
    pub(crate) total_mbs: usize,
    pub(crate) crop_x: u32,
    pub(crate) crop_y: u32,
}

pub(crate) fn is_redundant_slice(
    sps_table: &BTreeMap<u32, Arc<Sps>>,
    pps_table: &BTreeMap<u32, Arc<Pps>>,
    nal: &NalUnit,
) -> bool {
    let mut peek = BitstreamReader::new(&nal.rbsp);
    let pps_id = (|| {
        peek.read_ue()?;
        peek.read_ue()?;
        peek.read_ue()
    })();
    let Some(pps) = pps_id.ok().and_then(|id| pps_table.get(&id)) else {
        return false;
    };
    if !pps.redundant_pic_cnt_present_flag {
        return false;
    }
    let Some(sps) = sps_table.get(&pps.seq_parameter_set_id) else {
        return false;
    };
    parse_slice_header(&nal.rbsp, sps, pps, nal.nal_unit_type, nal.nal_ref_idc)
        .is_ok_and(|(header, _)| header.redundant_pic_cnt > 0)
}

pub(crate) fn prepare_slice(
    sps_table: &BTreeMap<u32, Arc<Sps>>,
    pps_table: &BTreeMap<u32, Arc<Pps>>,
    dpb: &mut Dpb,
    nal: &NalUnit,
) -> Result<SlicePlan, DecodeError> {
    let pps_id = {
        let mut peek = BitstreamReader::new(&nal.rbsp);
        peek.read_ue()?;
        peek.read_ue()?;
        peek.read_ue()?
    };
    let pps = pps_table
        .get(&pps_id)
        .ok_or(DecodeError::InvalidSyntax("no PPS available"))?;
    let sps = sps_table
        .get(&pps.seq_parameter_set_id)
        .ok_or(DecodeError::InvalidSyntax("no SPS available"))?;
    check_supported(sps)?;

    let (header, reader) =
        parse_slice_header(&nal.rbsp, sps, pps, nal.nal_unit_type, nal.nal_ref_idc)?;

    if header.slice_type != SliceType::I
        && header.slice_type != SliceType::P
        && header.slice_type != SliceType::B
    {
        return Err(DecodeError::from("unsupported slice type"));
    }
    let is_field_pic = header.field_pic_flag;
    let is_p_slice = header.slice_type == SliceType::P;
    let is_b_slice = header.slice_type == SliceType::B;

    let current_poc = dpb.compute_poc(sps, &header, nal.nal_unit_type, nal.nal_ref_idc);

    let max_frame_num = 1u32 << (sps.log2_max_frame_num_minus4 + 4).min(31);
    let max_pic_num = if is_field_pic {
        max_frame_num.saturating_mul(2)
    } else {
        max_frame_num
    };
    let curr_pic_num = if is_field_pic {
        header.frame_num.saturating_mul(2).saturating_add(1)
    } else {
        header.frame_num
    };
    if nal.nal_unit_type != NalUnitType::SliceIdr {
        dpb.fill_frame_num_gap(header.frame_num, max_frame_num);
    }
    let mut ref_pic_list = if is_p_slice {
        let mut refs = dpb.short_term_ref_list(
            header.frame_num,
            max_frame_num,
            is_field_pic,
            header.bottom_field_flag,
        );
        if !refs.is_empty() {
            while refs.len() < header.num_ref_idx_l0_active as usize {
                refs.push(refs.last().unwrap().clone());
            }
        }
        refs
    } else {
        vec![]
    };
    let mut _ref_pic_list_l0 = if is_b_slice {
        let mut refs = dpb.ref_list_l0_b(current_poc, is_field_pic, header.bottom_field_flag);
        if !refs.is_empty() {
            while refs.len() < header.num_ref_idx_l0_active as usize {
                refs.push(refs.last().unwrap().clone());
            }
        }
        refs
    } else {
        vec![]
    };
    let mut _ref_pic_list_l1 = if is_b_slice {
        let mut refs = dpb.ref_list_l1_b(current_poc, is_field_pic, header.bottom_field_flag);
        if !refs.is_empty() {
            while refs.len() < header.num_ref_idx_l1_active as usize {
                refs.push(refs.last().unwrap().clone());
            }
        }
        refs
    } else {
        vec![]
    };

    ref_pic_list.truncate(header.num_ref_idx_l0_active as usize);
    _ref_pic_list_l0.truncate(header.num_ref_idx_l0_active as usize);
    _ref_pic_list_l1.truncate(header.num_ref_idx_l1_active as usize);

    let short_term = dpb.short_term_refs(is_field_pic);
    let long_term = dpb.long_term_refs(is_field_pic);
    if is_p_slice && !header.ref_list_mod_l0.is_empty() {
        Dpb::apply_ref_list_modification(
            &mut ref_pic_list,
            &header.ref_list_mod_l0,
            curr_pic_num,
            max_pic_num,
            is_field_pic,
            header.bottom_field_flag,
            &short_term,
            &long_term,
        );
    }
    if is_b_slice && !header.ref_list_mod_l0.is_empty() {
        Dpb::apply_ref_list_modification(
            &mut _ref_pic_list_l0,
            &header.ref_list_mod_l0,
            curr_pic_num,
            max_pic_num,
            is_field_pic,
            header.bottom_field_flag,
            &short_term,
            &long_term,
        );
    }
    if is_b_slice && !header.ref_list_mod_l1.is_empty() {
        Dpb::apply_ref_list_modification(
            &mut _ref_pic_list_l1,
            &header.ref_list_mod_l1,
            curr_pic_num,
            max_pic_num,
            is_field_pic,
            header.bottom_field_flag,
            &short_term,
            &long_term,
        );
    }

    let is_long_term = |list: &[Arc<DecodedPicture>]| -> Vec<bool> {
        list.iter()
            .map(|p| long_term.iter().any(|(q, _)| Arc::ptr_eq(p, q)))
            .collect()
    };
    let long_term_l0 = is_long_term(&_ref_pic_list_l0);
    let long_term_l1 = is_long_term(&_ref_pic_list_l1);

    let use_weight =
        if (is_p_slice && pps.weighted_pred_flag) || (is_b_slice && pps.weighted_bipred_idc == 1) {
            1
        } else if is_b_slice && pps.weighted_bipred_idc == 2 {
            2
        } else {
            0
        };

    let implicit_weight = |cur: i32, poc0: i32, poc1: i32| {
        let td = (poc1 - poc0).clamp(-128, 127);
        if td == 0 {
            32
        } else {
            let tb = (cur - poc0).clamp(-128, 127);
            let tx = (16384 + (td.abs() / 2)) / td;
            let w1 = (tb * tx + 32) >> 8;
            if !(-64..=128).contains(&w1) {
                32
            } else {
                64 - w1
            }
        }
    };
    let implicit_weights: Vec<Vec<i32>> = if use_weight == 2 {
        _ref_pic_list_l0
            .iter()
            .zip(&long_term_l0)
            .map(|(ref_l0, &lt0)| {
                _ref_pic_list_l1
                    .iter()
                    .zip(&long_term_l1)
                    .map(|(ref_l1, &lt1)| {
                        if lt0 || lt1 {
                            32
                        } else {
                            implicit_weight(current_poc, ref_l0.pic_order_cnt, ref_l1.pic_order_cnt)
                        }
                    })
                    .collect()
            })
            .collect()
    } else {
        vec![]
    };
    let field_poc = Dpb::frame_field_pocs(sps, &header, current_poc);
    let implicit_weights_field: [Vec<Vec<i32>>; 2] = if use_weight == 2 && header.mbaff_frame_flag {
        let field_ref_poc =
            |list: &[Arc<DecodedPicture>], p: usize, k: usize| list[k / 2].field_poc[p ^ (k & 1)];
        [0, 1].map(|p| {
            (0.._ref_pic_list_l0.len() * 2)
                .map(|k0| {
                    (0.._ref_pic_list_l1.len() * 2)
                        .map(|k1| {
                            if long_term_l0[k0 / 2] || long_term_l1[k1 / 2] {
                                return 32;
                            }
                            implicit_weight(
                                field_poc[p],
                                field_ref_poc(&_ref_pic_list_l0, p, k0),
                                field_ref_poc(&_ref_pic_list_l1, p, k1),
                            )
                        })
                        .collect()
                })
                .collect()
        })
    } else {
        [vec![], vec![]]
    };

    let width = sps.width();
    let frame_height = sps.height();
    let mb_width = sps.pic_width_in_mbs_minus1.saturating_add(1);
    let map_units = sps.pic_height_in_map_units_minus1.saturating_add(1);
    let frame_mb_height = if sps.frame_mbs_only_flag {
        map_units
    } else {
        map_units.saturating_mul(2)
    };
    if width == 0 || frame_height == 0 || mb_width > 16384 / 16 || frame_mb_height > 16384 / 16 {
        return Err(DecodeError::InvalidSyntax("SPS dimensions out of range"));
    }
    let (height, mb_height) = if is_field_pic {
        (frame_height / 2, frame_mb_height / 2)
    } else {
        (frame_height, frame_mb_height)
    };
    let coded_width = mb_width * 16;
    let coded_height = mb_height * 16;
    let total_mbs = (mb_width * mb_height) as usize;
    let crop_x = sps.crop_left();
    let crop_y = if is_field_pic {
        sps.crop_top() / 2
    } else {
        sps.crop_top()
    };

    let slice_qp = header.qp_y(pps);

    Ok(SlicePlan {
        sps: Arc::clone(sps),
        pps: Arc::clone(pps),
        header_end: reader.position(),
        header,
        nal_unit_type: nal.nal_unit_type,
        nal_ref_idc: nal.nal_ref_idc,
        rbsp: nal.rbsp.to_vec(),
        current_poc,
        ref_pic_list,
        ref_pic_list_l0: _ref_pic_list_l0,
        ref_pic_list_l1: _ref_pic_list_l1,
        long_term_l0,
        long_term_l1,
        use_weight,
        implicit_weights,
        implicit_weights_field,
        field_poc,
        slice_qp,
        width,
        frame_height,
        height,
        mb_width,
        mb_height,
        coded_width,
        coded_height,
        total_mbs,
        crop_x,
        crop_y,
    })
}

pub(crate) fn run_slice(
    plan: &SlicePlan,
    pending: Option<PictureState>,
    sync: Option<&mut RowSync>,
) -> Result<PictureState, DecodeError> {
    if plan.sps.bit_depth_luma_minus8 == 2 {
        run_slice_px::<u16>(plan, pending, sync)
    } else {
        run_slice_px::<u8>(plan, pending, sync)
    }
}

fn run_slice_px<P: Pixel>(
    plan: &SlicePlan,
    mut pending: Option<PictureState>,
    mut sync: Option<&mut RowSync>,
) -> Result<PictureState, DecodeError> {
    let header = &plan.header;
    let sps: &Sps = &plan.sps;
    let pps: &Pps = &plan.pps;
    let rbsp: &[u8] = &plan.rbsp;
    let mut reader = BitstreamReader::new(rbsp);
    reader.set_position(plan.header_end);
    let is_field_pic = header.field_pic_flag;
    let is_p_slice = header.slice_type == SliceType::P;
    let is_b_slice = header.slice_type == SliceType::B;
    let current_poc = plan.current_poc;
    let ref_pic_list: &[Arc<DecodedPicture>] = &plan.ref_pic_list;
    let _ref_pic_list_l0: &[Arc<DecodedPicture>] = &plan.ref_pic_list_l0;
    let _ref_pic_list_l1: &[Arc<DecodedPicture>] = &plan.ref_pic_list_l1;
    let use_weight = plan.use_weight;
    let implicit_weights = &plan.implicit_weights;
    let implicit_weights_field = &plan.implicit_weights_field;
    let (width, frame_height, height) = (plan.width, plan.frame_height, plan.height);
    let (mb_width, mb_height) = (plan.mb_width, plan.mb_height);
    let (coded_width, coded_height) = (plan.coded_width, plan.coded_height);
    let total_mbs = plan.total_mbs;
    let slice_qp = plan.slice_qp;
    let wctx = WeightContext {
        use_weight,
        wt: header.weight_table.as_ref(),
        implicit_weights,
        implicit_weights_field,
    };

    let is_continuation = header.first_mb_in_slice > 0
        && pending.is_some()
        && pending.as_ref().unwrap().mb_slice_id.len() == total_mbs;
    let ps = if is_continuation {
        pending.take().unwrap()
    } else {
        let chroma_format = ChromaFormat::from_idc(sps.chroma_format_idc);
        let chroma_len = ((coded_width >> chroma_format.shift_x())
            * (coded_height >> chroma_format.shift_y())) as usize
            * P::BYTES;
        let chroma_blocks = if chroma_format == ChromaFormat::Yuv444 {
            16
        } else {
            8
        };
        PictureState {
            frame: Frame {
                width,
                height,
                y: vec![0u8; (coded_width * coded_height) as usize * P::BYTES],
                u: vec![0u8; chroma_len],
                v: vec![0u8; chroma_len],
                pic_order_cnt: current_poc,
                chroma_format,
                bit_depth: P::BIT_DEPTH as u8,
            },
            frame_num: header.frame_num,
            poc: current_poc,
            field_poc: plan.field_poc,
            nal_unit_type: plan.nal_unit_type,
            nal_ref_idc: plan.nal_ref_idc,
            nc_luma: vec![0u8; total_mbs * 16],
            nc_cb: vec![0u8; total_mbs * chroma_blocks],
            nc_cr: vec![0u8; total_mbs * chroma_blocks],
            mv_store_l0: vec![[0i16; 2]; total_mbs * 16],
            mv_store_l1: vec![[0i16; 2]; total_mbs * 16],
            ref_idx_store_l0: vec![-1i8; total_mbs * 16],
            ref_poc_store_l0: vec![-1i32; total_mbs * 16],
            ref_poc_store_l1: vec![-1i32; total_mbs * 16],
            ref_idx_store_l1: vec![-1i8; total_mbs * 16],
            mvd_store: vec![[0i16; 2]; total_mbs * 16],
            mvd_store_l1: vec![[0i16; 2]; total_mbs * 16],
            mb_info: vec![deblock::MbInfo::default(); total_mbs],
            i4x4_modes: vec![2u8; total_mbs * 16],
            mb_cbp: vec![0u16; total_mbs],
            mb_chroma_pred: vec![0u8; total_mbs],
            mb_is_8x8dct: vec![false; total_mbs],
            mb_skip: vec![false; total_mbs],
            mb_is_direct: vec![false; total_mbs],
            blk_is_direct: vec![false; total_mbs * 16],
            is_i16x16: vec![false; total_mbs],
            mb_slice_id: vec![0u16; total_mbs],
            current_slice_id: 0,
            prev_mb_qp: slice_qp,
            last_qp_delta_nonzero: false,
            mmco_ops: header.mmco_ops.clone(),
            adaptive_ref_pic_marking: header.adaptive_ref_pic_marking,
            long_term_reference_flag: header.long_term_reference_flag,
            is_intra_slice: header.slice_type == SliceType::I,
            slice_deblock: Vec::new(),
            chroma_qp_index_offset: pps.chroma_qp_index_offset,
            second_chroma_qp_index_offset: pps.second_chroma_qp_index_offset,
            mb_width,
            mb_height,
            mb_field_decoding: vec![false; total_mbs.div_ceil(2)],
            mbaff_frame_flag: header.mbaff_frame_flag,
            field_pic_flag: header.field_pic_flag,
            bottom_field_flag: header.bottom_field_flag,
            frame_height,
            max_frame_num: 1u32 << (sps.log2_max_frame_num_minus4 + 4).min(31),
            crop_x: plan.crop_x,
            crop_y: plan.crop_y,
        }
    };

    let PictureState {
        mut frame,
        frame_num: _ps_frame_num,
        poc: _ps_poc,
        field_poc: ps_field_poc,
        nal_unit_type: _ps_nal_type,
        nal_ref_idc: _ps_nal_ref_idc,
        mut nc_luma,
        mut nc_cb,
        mut nc_cr,
        mut mv_store_l0,
        mut mv_store_l1,
        mut ref_idx_store_l0,
        mut ref_poc_store_l0,
        mut ref_poc_store_l1,
        mut ref_idx_store_l1,
        mut mvd_store,
        mut mvd_store_l1,
        mut mb_info,
        mut i4x4_modes,
        mut mb_cbp,
        mut mb_chroma_pred,
        mut mb_is_8x8dct,
        mut mb_skip,
        mut mb_is_direct,
        mut blk_is_direct,
        mut is_i16x16,
        mut mb_slice_id,
        mut current_slice_id,
        prev_mb_qp: _,
        last_qp_delta_nonzero: _,
        mmco_ops: _ps_mmco_ops,
        adaptive_ref_pic_marking: _,
        long_term_reference_flag: _ps_lt_ref_flag,
        is_intra_slice: _ps_is_intra,
        mut slice_deblock,
        chroma_qp_index_offset: ps_chroma_qp_offset,
        second_chroma_qp_index_offset: ps_second_chroma_qp_offset,
        mb_width: _ps_mb_width,
        mb_height: _ps_mb_height,
        mb_field_decoding: mut _mb_field_decoding,
        mbaff_frame_flag: _ps_mbaff,
        field_pic_flag: _ps_field,
        bottom_field_flag: _ps_bottom,
        frame_height: _ps_frame_height,
        max_frame_num,
        crop_x,
        crop_y,
    } = ps;

    if is_continuation {
        current_slice_id += 1;
    }
    let this_slice_id = current_slice_id;

    let this_slice_deblock = deblock::SliceDeblock {
        disable_deblocking_filter_idc: header.disable_deblocking_filter_idc,
        slice_alpha_c0_offset_div2: header.slice_alpha_c0_offset_div2,
        slice_beta_offset_div2: header.slice_beta_offset_div2,
    };
    slice_deblock.resize(usize::from(this_slice_id), this_slice_deblock);
    slice_deblock.push(this_slice_deblock);

    let mut prev_mb_qp = slice_qp;
    let mut last_qp_delta_nonzero = false;

    let use_cabac = pps.entropy_coding_mode_flag;

    let cabac_byte_pos = if use_cabac {
        let (pos, _data) = reader.cabac_start();
        Some(pos)
    } else {
        None
    };
    let mut cabac_reader = cabac_byte_pos.map(|pos| crate::cabac::CabacReader::new(rbsp, pos));
    let mut cabac_state = if use_cabac {
        crate::cabac::init_cabac_states(
            slice_qp,
            header.slice_type == SliceType::I,
            header.cabac_init_idc,
        )
    } else {
        [0u8; 1024]
    };

    let mut mb_skip_run: i32 = -1;
    let mut mbaff_skip_lookahead: Option<bool> = None;

    let stride = coded_width as usize;
    let mbaff = header.mbaff_frame_flag;
    let mut mb_ly_stride = stride;
    let mut mb_ly_offset = 0usize;
    let mut mb_lc_stride = (coded_width >> frame.chroma_format.shift_x()) as usize;
    let mut mb_lc_offset = 0usize;

    macro_rules! make_ctx {
        () => {
            SliceContext {
                _pixel: core::marker::PhantomData::<P>,
                frame: &mut frame,
                stride,
                width: coded_width,
                height: coded_height,
                mb_width,
                nc_luma: &mut nc_luma,
                nc_cb: &mut nc_cb,
                nc_cr: &mut nc_cr,
                mv_store_l0: &mut mv_store_l0,
                mv_store_l1: &mut mv_store_l1,
                ref_idx_store_l0: &mut ref_idx_store_l0,
                ref_poc_store_l0: &mut ref_poc_store_l0,
                ref_poc_store_l1: &mut ref_poc_store_l1,
                ref_idx_store_l1: &mut ref_idx_store_l1,
                mvd_store: &mut mvd_store,
                mvd_store_l1: &mut mvd_store_l1,
                mb_info: &mut mb_info,
                i4x4_modes: &mut i4x4_modes,
                mb_cbp: &mut mb_cbp,
                mb_chroma_pred: &mut mb_chroma_pred,
                mb_is_8x8dct: &mut mb_is_8x8dct,
                mb_skip: &mut mb_skip,
                mbaff_skip_lookahead: &mut mbaff_skip_lookahead,
                mb_is_direct: &mut mb_is_direct,
                blk_is_direct: &mut blk_is_direct,
                is_i16x16: &mut is_i16x16,
                mb_slice_id: &mut mb_slice_id,
                this_slice_id,
                prev_mb_qp,
                last_qp_delta_nonzero,
                mbaff,
                mb_field_decoding: &mut _mb_field_decoding,
                ly_stride: mb_ly_stride,
                ly_offset: mb_ly_offset,
                lc_stride: mb_lc_stride,
                lc_offset: mb_lc_offset,
                field_pic_flag: is_field_pic,
                bottom_field_flag: header.bottom_field_flag,
            }
        };
    }

    let params = SliceParams {
        is_p_slice,
        is_b_slice,
        use_weight,
        current_poc,
        current_field_poc: plan.field_poc,
        direct_spatial_mv_pred_flag: header.direct_spatial_mv_pred_flag,
        direct_8x8_inference_flag: sps.direct_8x8_inference_flag,
        transform_8x8_mode_flag: pps.transform_8x8_mode_flag,
        scaling_list_4x4: &pps.scaling_list_4x4,
        scaling_list_8x8: &pps.scaling_list_8x8,
        constrained_intra_pred_flag: pps.constrained_intra_pred_flag,
        chroma_qp_index_offset: pps.chroma_qp_index_offset,
        second_chroma_qp_index_offset: pps.second_chroma_qp_index_offset,
        monochrome: sps.chroma_format_idc == 0,
        chroma_444: sps.chroma_format_idc == 3,
        transform_bypass: sps.qpprime_y_zero_transform_bypass_flag,
        ref_pic_list,
        ref_pic_list_l0: _ref_pic_list_l0,
        ref_pic_list_l1: _ref_pic_list_l1,
        long_term_l0: &plan.long_term_l0,
        long_term_l1: &plan.long_term_l1,
        num_ref_idx_l0_active: header.num_ref_idx_l0_active,
        num_ref_idx_l1_active: header.num_ref_idx_l1_active,
        wctx: &wctx,
        first_mb_in_slice: header.first_mb_in_slice,
        slice_qp,
        is_i_slice: header.slice_type == SliceType::I,
        cabac_init_idc: header.cabac_init_idc,
    };

    let mut mb_idx = if mbaff {
        (header.first_mb_in_slice as usize) * 2
    } else {
        header.first_mb_in_slice as usize
    };
    if mb_idx >= total_mbs {
        return Err(DecodeError::InvalidSyntax("first_mb_in_slice out of range"));
    }
    let mut fin_from = mb_idx;
    let slice_first_mb = mb_idx;
    let unit_len = deblock_unit_len(mb_width as usize, mbaff);
    while mb_idx < total_mbs {
        if let Some(sync) = sync.as_mut() {
            let ready = sync.ready_mb(mb_idx, unit_len);
            if ready >= (sync.next_unit + 2) * unit_len {
                if ready > fin_from {
                    make_ctx!().finalize_mb_info_range(fin_from, ready, &params);
                    fin_from = ready;
                }
                sync.advance(
                    ready,
                    &mut frame,
                    &mb_info,
                    mb_width as usize,
                    deblock::Interlace {
                        mbaff_field: mbaff.then_some(&_mb_field_decoding[..]),
                        field_pic: header.field_pic_flag,
                    },
                    &mb_slice_id,
                    &slice_deblock,
                    ps_chroma_qp_offset,
                    ps_second_chroma_qp_offset,
                );
            }
        }
        if !use_cabac && mb_skip_run <= 0 && !reader.more_rbsp_data() {
            break;
        }

        mb_slice_id[mb_idx] = this_slice_id;
        if mbaff && mb_idx.is_multiple_of(2) {
            let pair = mb_idx / 2;
            let mbw = mb_width as usize;
            _mb_field_decoding[pair] =
                if !pair.is_multiple_of(mbw) && mb_slice_id[mb_idx - 2] == this_slice_id {
                    _mb_field_decoding[pair - 1]
                } else if pair >= mbw && mb_slice_id[mb_idx - 2 * mbw] == this_slice_id {
                    _mb_field_decoding[pair - mbw]
                } else {
                    false
                };
        }
        let (mb_x, mb_y) = if mbaff {
            let pair_addr = mb_idx / 2;
            let pair_col = pair_addr % mb_width as usize;
            let pair_row = pair_addr / mb_width as usize;
            let x = pair_col * 16;
            let y = pair_row * 32 + (mb_idx % 2) * 16;
            (x, y)
        } else {
            (
                (mb_idx % mb_width as usize) * 16,
                (mb_idx / mb_width as usize) * 16,
            )
        };

        if use_cabac {
            let cr = cabac_reader.as_mut().unwrap();
            let st = &mut cabac_state;

            {
                let mut ctx = make_ctx!();
                match ctx.decode_cabac_mb(cr, st, rbsp, mb_idx, mb_x, mb_y, &params)? {
                    CabacMbResult::EndOfSlice => break,
                    CabacMbResult::Decoded => {}
                }
                prev_mb_qp = ctx.prev_mb_qp;
                last_qp_delta_nonzero = ctx.last_qp_delta_nonzero;
            }
            if cr.overread() {
                return Err(DecodeError::InvalidSyntax(
                    "CABAC read past the end of the slice data",
                ));
            }
            if mbaff && mb_idx % 2 != 0 {
                let term = cr.get_cabac_terminate();
                if term != 0 {
                    mb_idx += 1;
                    break;
                }
            }

            mb_idx += 1;
            continue;
        }

        if is_p_slice || is_b_slice {
            if mb_skip_run < 0 {
                mb_skip_run = reader.read_ue()? as i32;
            }
            if mb_skip_run > 0 {
                mb_skip_run -= 1;
                mb_skip[mb_idx] = true;
                if mbaff && mb_idx.is_multiple_of(2) && mb_skip_run == 0 {
                    _mb_field_decoding[mb_idx / 2] = reader.read_bit()? != 0;
                }
                {
                    let mut ctx = make_ctx!();
                    ctx.set_mb_layout(mb_idx, mb_x, mb_y);
                    mb_ly_stride = ctx.ly_stride;
                    mb_ly_offset = ctx.ly_offset;
                    mb_lc_stride = ctx.lc_stride;
                    mb_lc_offset = ctx.lc_offset;
                }
                if is_p_slice {
                    make_ctx!().decode_p_skip_mb(mb_idx, mb_x, mb_y, &params);
                } else {
                    make_ctx!().decode_b_skip_mb(mb_idx, mb_x, mb_y, &params);
                }
                mb_info[mb_idx] = MbInfo {
                    mb_type: MbType::Inter,
                    qp_y: prev_mb_qp,
                    ..Default::default()
                };
                mb_idx += 1;
                continue;
            }
            mb_skip_run = -1;

            if mbaff {
                if mb_idx.is_multiple_of(2) {
                    _mb_field_decoding[mb_idx / 2] = reader.read_bit()? != 0;
                }
            }
        }

        if mbaff && !(is_p_slice || is_b_slice) {
            let is_top = mb_idx % 2 == 0;
            if is_top {
                _mb_field_decoding[mb_idx / 2] = reader.read_bit()? != 0;
            }
        }

        {
            let mut ctx = make_ctx!();
            ctx.set_mb_layout(mb_idx, mb_x, mb_y);
            ctx.decode_cavlc_mb(&mut reader, mb_idx, mb_x, mb_y, &params)?;
            prev_mb_qp = ctx.prev_mb_qp;
            last_qp_delta_nonzero = ctx.last_qp_delta_nonzero;
        }
        mb_idx += 1;

        if !use_cabac && !reader.more_rbsp_data() {
            break;
        }
    }

    let end_mb = mb_idx.min(total_mbs);
    {
        let mut ctx = make_ctx!();
        ctx.finalize_mb_info_range(fin_from, end_mb, &params);
        ctx.fill_ref_poc_table(slice_first_mb, end_mb, &params);
    }
    if let Some(sync) = sync.as_mut() {
        let ready = sync.ready_mb(end_mb, unit_len);
        sync.advance(
            ready,
            &mut frame,
            &mb_info,
            mb_width as usize,
            deblock::Interlace {
                mbaff_field: mbaff.then_some(&_mb_field_decoding[..]),
                field_pic: header.field_pic_flag,
            },
            &mb_slice_id,
            &slice_deblock,
            ps_chroma_qp_offset,
            ps_second_chroma_qp_offset,
        );
    }

    Ok(PictureState {
        frame,
        frame_num: header.frame_num,
        poc: current_poc,
        field_poc: ps_field_poc,
        nal_unit_type: plan.nal_unit_type,
        nal_ref_idc: plan.nal_ref_idc,
        nc_luma,
        nc_cb,
        nc_cr,
        mv_store_l0,
        mv_store_l1,
        ref_idx_store_l0,
        ref_poc_store_l0,
        ref_poc_store_l1,
        ref_idx_store_l1,
        mvd_store,
        mvd_store_l1,
        mb_info,
        i4x4_modes,
        mb_cbp,
        mb_chroma_pred,
        mb_is_8x8dct,
        mb_skip,
        mb_is_direct,
        blk_is_direct,
        is_i16x16,
        mb_slice_id,
        current_slice_id,
        prev_mb_qp,
        last_qp_delta_nonzero,
        mmco_ops: header.mmco_ops.clone(),
        adaptive_ref_pic_marking: header.adaptive_ref_pic_marking,
        long_term_reference_flag: header.long_term_reference_flag,
        is_intra_slice: header.slice_type == SliceType::I,
        slice_deblock,
        chroma_qp_index_offset: ps_chroma_qp_offset,
        second_chroma_qp_index_offset: ps_second_chroma_qp_offset,
        mb_width,
        mb_height,
        mb_field_decoding: _mb_field_decoding,
        mbaff_frame_flag: header.mbaff_frame_flag,
        field_pic_flag: header.field_pic_flag,
        bottom_field_flag: header.bottom_field_flag,
        frame_height,
        max_frame_num,
        crop_x,
        crop_y,
    })
}

pub(crate) fn deblock_picture(ps: &mut PictureState) {
    deblock::filter_frame_mbaff(
        &mut ps.frame,
        &ps.mb_info,
        ps.mb_width as usize,
        &ps.mb_slice_id,
        &ps.slice_deblock,
        ps.chroma_qp_index_offset,
        ps.second_chroma_qp_index_offset,
        deblock::Interlace {
            mbaff_field: ps.mbaff_frame_flag.then_some(&ps.mb_field_decoding[..]),
            field_pic: ps.field_pic_flag,
        },
    );
}

pub(crate) fn picture_meta(ps: &PictureState) -> PictureMeta {
    let (frame_num, pic_order_cnt, field_poc) =
        decoded_numbering(&ps.mmco_ops, ps.frame_num, ps.poc, ps.field_poc);
    PictureMeta {
        width: ps.mb_width * 16,
        height: ps.mb_height * 16,
        frame_num,
        pic_order_cnt,
        field_poc,
        mb_width: ps.mb_width,
        is_intra: ps.is_intra_slice,
        structure: if ps.field_pic_flag {
            if ps.bottom_field_flag {
                crate::dpb::PictureStructure::BottomField
            } else {
                crate::dpb::PictureStructure::TopField
            }
        } else {
            crate::dpb::PictureStructure::Frame
        },
        chroma_format: ps.frame.chroma_format,
        sample_bytes: if ps.frame.bit_depth > 8 { 2 } else { 1 },
    }
}

pub(crate) fn take_motion(ps: &mut PictureState) -> Motion {
    Motion {
        mv_l0: core::mem::take(&mut ps.mv_store_l0),
        ref_idx_l0: core::mem::take(&mut ps.ref_idx_store_l0),
        ref_poc_l0: core::mem::take(&mut ps.ref_poc_store_l0),
        ref_poc_l1: core::mem::take(&mut ps.ref_poc_store_l1),
        mv_l1: core::mem::take(&mut ps.mv_store_l1),
        ref_idx_l1: core::mem::take(&mut ps.ref_idx_store_l1),
        mb_field: if ps.mbaff_frame_flag {
            ps.mb_field_decoding.clone()
        } else {
            Vec::new()
        },
    }
}

pub(crate) fn make_decoded_picture(ps: &mut PictureState) -> DecodedPicture {
    let meta = picture_meta(ps);
    let (y, u, v) = (ps.frame.y.clone(), ps.frame.u.clone(), ps.frame.v.clone());
    DecodedPicture::new_complete(meta, y, u, v, take_motion(ps))
}

#[inline]
pub(crate) fn deblock_unit_len(mb_width: usize, mbaff: bool) -> usize {
    if mbaff {
        2 * mb_width
    } else {
        mb_width
    }
}

pub(crate) struct RowSync {
    pub(crate) writer: PictureWriter,
    pub(crate) next_unit: usize,
    pub(crate) limit_mb: usize,
}

impl RowSync {
    #[inline]
    fn ready_mb(&self, done_mb: usize, unit_len: usize) -> usize {
        if unit_len == 0 {
            return 0;
        }
        done_mb.min(self.limit_mb) / unit_len * unit_len
    }

    #[allow(clippy::too_many_arguments)]
    fn advance(
        &mut self,
        ready_mb: usize,
        frame: &mut Frame,
        mb_info: &[MbInfo],
        mb_width: usize,
        interlace: deblock::Interlace,
        mb_slice_id: &[u16],
        slice_deblock: &[deblock::SliceDeblock],
        chroma_qp_offset: i32,
        second_chroma_qp_offset: i32,
    ) {
        let mbaff = interlace.mbaff_field.is_some();
        let unit_len = deblock_unit_len(mb_width, mbaff);
        if unit_len == 0 {
            return;
        }
        let target = (ready_mb / unit_len).saturating_sub(1);
        if target <= self.next_unit {
            return;
        }
        while self.next_unit < target {
            let start = self.next_unit * unit_len;
            deblock::filter_mb_range(
                frame,
                mb_info,
                mb_width,
                mb_slice_id,
                slice_deblock,
                chroma_qp_offset,
                second_chroma_qp_offset,
                interlace,
                start..start + unit_len,
            );
            self.next_unit += 1;
        }
        let rows_per_unit = if mbaff { 2 } else { 1 };
        let final_rows = (self.next_unit - 1) * rows_per_unit;
        self.writer
            .publish(&frame.y, &frame.u, &frame.v, final_rows as u32);
    }

    #[cfg_attr(not(feature = "std"), allow(dead_code))]
    pub(crate) fn finish(mut self, ps: &mut PictureState) {
        let unit_len = deblock_unit_len(ps.mb_width as usize, ps.mbaff_frame_flag);
        let start = self.next_unit * unit_len;
        {
            deblock::filter_mb_range(
                &mut ps.frame,
                &ps.mb_info,
                ps.mb_width as usize,
                &ps.mb_slice_id,
                &ps.slice_deblock,
                ps.chroma_qp_index_offset,
                ps.second_chroma_qp_index_offset,
                deblock::Interlace {
                    mbaff_field: ps.mbaff_frame_flag.then_some(&ps.mb_field_decoding[..]),
                    field_pic: ps.field_pic_flag,
                },
                start..ps.mb_info.len(),
            );
        }
        self.next_unit = ps.mb_info.len().div_ceil(unit_len.max(1));
        let motion = take_motion(ps);
        self.writer
            .finish(&ps.frame.y, &ps.frame.u, &ps.frame.v, motion);
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_reference_marking(
    dpb: &mut Dpb,
    pic: Arc<DecodedPicture>,
    nal_unit_type: NalUnitType,
    nal_ref_idc: u8,
    frame_num: u32,
    max_frame_num: u32,
    field_pic_flag: bool,
    mmco_ops: &[(u32, u32)],
    adaptive_ref_pic_marking: bool,
    long_term_reference_flag: bool,
) {
    if nal_unit_type == NalUnitType::SliceIdr {
        dpb.clear();
    }

    let reference = if nal_ref_idc > 0 {
        if nal_unit_type == NalUnitType::SliceIdr && long_term_reference_flag {
            ReferenceStatus::LongTerm(0)
        } else {
            ReferenceStatus::ShortTerm
        }
    } else {
        ReferenceStatus::Unused
    };

    let mmco_curr_pic_num = if field_pic_flag {
        (frame_num * 2 + 1) as i32
    } else {
        frame_num as i32
    };
    let current_parity = pic.structure;
    let field_of = |num: i32| -> Option<PictureStructure> {
        field_pic_flag.then(|| {
            if num & 1 == 1 {
                current_parity
            } else if current_parity == PictureStructure::TopField {
                PictureStructure::BottomField
            } else {
                PictureStructure::TopField
            }
        })
    };
    let frame_num_of = |pic_num: i32| -> u32 {
        let wrap = if field_pic_flag {
            pic_num.div_euclid(2)
        } else {
            pic_num
        };
        Dpb::frame_num_for_pic_num(wrap, max_frame_num)
    };
    for &(op, param) in mmco_ops {
        match op {
            1 => {
                let pic_num_to_remove = mmco_curr_pic_num - (param as i32 + 1);
                dpb.mark_short_term_unused(
                    frame_num_of(pic_num_to_remove),
                    field_of(pic_num_to_remove),
                );
            }
            2 => {
                let idx = if field_pic_flag { param / 2 } else { param };
                dpb.mark_long_term_unused(idx, field_of(param as i32));
            }
            3 => {
                let abs_diff_minus1 = param & ((1 << MMCO_DIFF_BITS) - 1);
                let long_term_frame_idx = param >> MMCO_DIFF_BITS;
                let pic_num = mmco_curr_pic_num - (abs_diff_minus1 as i32 + 1);
                dpb.assign_long_term(
                    frame_num_of(pic_num),
                    field_of(pic_num),
                    long_term_frame_idx,
                );
            }
            4 => {
                dpb.set_max_long_term_frame_idx(param);
            }
            5 => {
                dpb.clear_all_refs();
            }
            6 => {}
            _ => {}
        }
    }

    let sliding_window = !adaptive_ref_pic_marking && nal_unit_type != NalUnitType::SliceIdr;
    dpb.insert_marked(pic, reference, sliding_window);
    if nal_ref_idc > 0 {
        dpb.set_prev_ref_frame_num(if has_mmco5(mmco_ops) { 0 } else { frame_num });
    }

    for &(op, param) in mmco_ops {
        if op == 6 {
            let frame_num = if has_mmco5(mmco_ops) { 0 } else { frame_num };
            dpb.mark_current_as_long_term(param, frame_num);
        }
    }
}

pub(crate) fn has_mmco5(mmco_ops: &[(u32, u32)]) -> bool {
    mmco_ops.iter().any(|&(op, _)| op == 5)
}

pub(crate) fn decoded_numbering(
    mmco_ops: &[(u32, u32)],
    frame_num: u32,
    poc: i32,
    field_poc: [i32; 2],
) -> (u32, i32, [i32; 2]) {
    if has_mmco5(mmco_ops) {
        (0, 0, field_poc.map(|p| p.wrapping_sub(poc)))
    } else {
        (frame_num, poc, field_poc)
    }
}

pub(crate) fn finish_output(
    mut ps: PictureState,
    pending_field: &mut Option<Frame>,
) -> Option<Frame> {
    if has_mmco5(&ps.mmco_ops) {
        ps.frame.pic_order_cnt = 0;
    }

    let coded_w = (ps.mb_width * 16) as usize;
    if coded_w == 0 {
        return None;
    }
    let bps = ps.frame.bytes_per_sample();
    let coded_h = ps.frame.y.len() / (coded_w * bps);
    let display_w = ps.frame.width as usize;
    let display_h = ps.frame.height as usize;
    let (x0, y0) = (ps.crop_x as usize, ps.crop_y as usize);
    if coded_w != display_w || coded_h != display_h || x0 != 0 || y0 != 0 {
        if x0 + display_w > coded_w
            || y0 + display_h > coded_h
            || coded_w * coded_h * bps > ps.frame.y.len()
        {
            return None;
        }
        let (sx, sy) = (
            ps.frame.chroma_format.shift_x(),
            ps.frame.chroma_format.shift_y(),
        );
        let chroma_coded_w = coded_w >> sx;
        let chroma_w = display_w >> sx;
        let chroma_h = display_h >> sy;
        let (cx0, cy0) = (x0 >> sx, y0 >> sy);

        if x0 == 0 && y0 == 0 && coded_w == display_w {
            ps.frame.y.truncate(display_w * display_h * bps);
            ps.frame.u.truncate(chroma_w * chroma_h * bps);
            ps.frame.v.truncate(chroma_w * chroma_h * bps);
        } else {
            let crop = |plane: &[u8], stride: usize, x: usize, y: usize, w: usize, h: usize| {
                let (stride, x, w) = (stride * bps, x * bps, w * bps);
                let mut out = vec![0u8; w * h];
                for r in 0..h {
                    let src = (y + r) * stride + x;
                    out[r * w..(r + 1) * w].copy_from_slice(&plane[src..src + w]);
                }
                out
            };
            ps.frame.y = crop(&ps.frame.y, coded_w, x0, y0, display_w, display_h);
            ps.frame.u = crop(&ps.frame.u, chroma_coded_w, cx0, cy0, chroma_w, chroma_h);
            ps.frame.v = crop(&ps.frame.v, chroma_coded_w, cx0, cy0, chroma_w, chroma_h);
        }
    }

    if ps.field_pic_flag {
        let field_frame = ps.frame;
        if let Some(first_field) = pending_field.take() {
            let width = field_frame.width as usize;
            let bit_depth = field_frame.bit_depth;
            let w = width * field_frame.bytes_per_sample();
            let full_h = ps.frame_height as usize;
            let field_h = full_h / 2;
            let mut y = vec![0u8; w * full_h];
            let chroma_format = field_frame.chroma_format;
            let sy = chroma_format.shift_y();
            let cw = w >> chroma_format.shift_x();
            let mut u = vec![0u8; cw * (full_h >> sy)];
            let mut v = vec![0u8; cw * (full_h >> sy)];

            let ch = field_h >> sy;
            let field_ok = |f: &Frame| {
                f.width as usize == width
                    && f.bit_depth == bit_depth
                    && f.y.len() >= field_h * w
                    && f.u.len() >= ch * cw
                    && f.v.len() >= ch * cw
            };
            if w == 0 || full_h < 2 || !field_ok(&first_field) || !field_ok(&field_frame) {
                *pending_field = Some(field_frame);
                return None;
            }

            let (top, bot) = if ps.bottom_field_flag {
                (&first_field, &field_frame)
            } else {
                (&field_frame, &first_field)
            };

            for r in 0..field_h {
                let src_off = r * w;
                y[r * 2 * w..r * 2 * w + w].copy_from_slice(&top.y[src_off..src_off + w]);
                y[(r * 2 + 1) * w..(r * 2 + 1) * w + w]
                    .copy_from_slice(&bot.y[src_off..src_off + w]);
            }
            for r in 0..ch {
                let src_off = r * cw;
                u[r * 2 * cw..r * 2 * cw + cw].copy_from_slice(&top.u[src_off..src_off + cw]);
                u[(r * 2 + 1) * cw..(r * 2 + 1) * cw + cw]
                    .copy_from_slice(&bot.u[src_off..src_off + cw]);
                v[r * 2 * cw..r * 2 * cw + cw].copy_from_slice(&top.v[src_off..src_off + cw]);
                v[(r * 2 + 1) * cw..(r * 2 + 1) * cw + cw]
                    .copy_from_slice(&bot.v[src_off..src_off + cw]);
            }

            return Some(Frame {
                y,
                u,
                v,
                width: width as u32,
                height: full_h as u32,
                pic_order_cnt: field_frame.pic_order_cnt.min(first_field.pic_order_cnt),
                chroma_format,
                bit_depth,
            });
        } else {
            *pending_field = Some(field_frame);
            return None;
        }
    }

    Some(ps.frame)
}

pub struct OrderedDecoder<M = ()> {
    inner: Decoder,
    buffer: Vec<(u32, Frame, Option<M>)>,
    building_meta: Option<M>,
    gop_id: u32,
    max_depth: usize,
}

impl<M> Default for OrderedDecoder<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M> OrderedDecoder<M> {
    pub fn new() -> Self {
        Self::with_max_depth(16)
    }

    pub fn with_max_depth(max_depth: usize) -> Self {
        Self {
            inner: Decoder::new(),
            buffer: Vec::new(),
            building_meta: None,
            gop_id: 0,
            max_depth: max_depth.max(1),
        }
    }
}

impl OrderedDecoder<()> {
    pub fn decode_nal(&mut self, nal: &NalUnit) -> Result<Vec<Frame>, DecodeError> {
        Ok(self
            .decode_nal_with_meta(nal, ())?
            .into_iter()
            .map(|(frame, ())| frame)
            .collect())
    }

    pub fn flush(&mut self) -> Vec<Frame> {
        self.flush_with_meta()
            .into_iter()
            .map(|(frame, ())| frame)
            .collect()
    }
}

impl<M> OrderedDecoder<M> {
    pub fn decode_nal_with_meta(
        &mut self,
        nal: &NalUnit,
        meta: M,
    ) -> Result<Vec<(Frame, M)>, DecodeError> {
        Ok(self
            .decode_nal_buffered(nal, Some(meta))?
            .into_iter()
            .map(Self::expect_meta)
            .collect())
    }

    pub fn flush_with_meta(&mut self) -> Vec<(Frame, M)> {
        self.flush_buffered()
            .into_iter()
            .map(Self::expect_meta)
            .collect()
    }

    fn decode_nal_buffered(
        &mut self,
        nal: &NalUnit,
        meta: Option<M>,
    ) -> Result<Vec<(Frame, Option<M>)>, DecodeError> {
        let mut output = Vec::new();
        let is_idr = nal.nal_unit_type == NalUnitType::SliceIdr;
        let is_slice = matches!(
            nal.nal_unit_type,
            NalUnitType::Slice | NalUnitType::SliceIdr
        );

        let mut finalized_previous = false;
        if let Some(frame) = self.inner.decode_nal(nal)? {
            finalized_previous = true;
            let frame_meta = self.building_meta.take();
            if self.inner.take_period_start() {
                self.gop_id += 1;
                self.drain_completed_gops(&mut output);
            }
            self.buffer.push((self.gop_id, frame, frame_meta));
        }

        if is_slice && (finalized_previous || self.building_meta.is_none()) {
            self.building_meta = meta;
        }

        if is_idr {
            self.gop_id += 1;
            self.drain_completed_gops(&mut output);
        }

        while self.buffer.len() > self.max_depth {
            output.push(self.pop_lowest());
        }

        Ok(output)
    }

    fn flush_buffered(&mut self) -> Vec<(Frame, Option<M>)> {
        if let Some(frame) = self.inner.flush() {
            let frame_meta = self.building_meta.take();
            if self.inner.take_period_start() {
                self.gop_id += 1;
            }
            self.buffer.push((self.gop_id, frame, frame_meta));
        }
        self.buffer.sort_by_key(|(g, f, _)| (*g, f.pic_order_cnt));
        self.buffer.drain(..).map(|(_, f, m)| (f, m)).collect()
    }

    pub fn frame_rate(&self) -> Option<(u32, u32)> {
        self.inner.frame_rate()
    }

    pub fn frame_rate_f64(&self) -> Option<f64> {
        self.inner.frame_rate_f64()
    }

    fn drain_completed_gops(&mut self, output: &mut Vec<(Frame, Option<M>)>) {
        let cur = self.gop_id;
        let mut completed: Vec<(u32, Frame, Option<M>)> = Vec::new();
        let mut remaining: Vec<(u32, Frame, Option<M>)> = Vec::with_capacity(self.buffer.len());
        for entry in self.buffer.drain(..) {
            if entry.0 < cur {
                completed.push(entry);
            } else {
                remaining.push(entry);
            }
        }
        completed.sort_by_key(|(g, f, _)| (*g, f.pic_order_cnt));
        output.extend(completed.into_iter().map(|(_, f, m)| (f, m)));
        self.buffer = remaining;
    }

    fn pop_lowest(&mut self) -> (Frame, Option<M>) {
        let idx = self
            .buffer
            .iter()
            .enumerate()
            .min_by_key(|(_, (g, f, _))| (*g, f.pic_order_cnt))
            .map(|(i, _)| i)
            .unwrap();
        let (_, frame, meta) = self.buffer.remove(idx);
        (frame, meta)
    }

    fn expect_meta((frame, meta): (Frame, Option<M>)) -> (Frame, M) {
        let meta = meta.expect(
            "OrderedDecoder finalized a frame before metadata was attached to its first slice",
        );
        (frame, meta)
    }
}
