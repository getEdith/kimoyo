use alloc::vec::Vec;

use crate::bitstream::BitstreamReader;
use crate::nal::NalUnitType;
use crate::pps::Pps;
use crate::sps::Sps;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliceType {
    P,
    B,
    I,
    Sp,
    Si,
}

impl SliceType {
    pub fn from_raw(val: u32) -> Result<Self, &'static str> {
        match val {
            0 | 5 => Ok(SliceType::P),
            1 | 6 => Ok(SliceType::B),
            2 | 7 => Ok(SliceType::I),
            3 | 8 => Ok(SliceType::Sp),
            4 | 9 => Ok(SliceType::Si),
            _ => Err("invalid slice_type"),
        }
    }
}

#[derive(Debug)]
pub struct SliceHeader {
    pub first_mb_in_slice: u32,
    pub slice_type: SliceType,
    pub pic_parameter_set_id: u32,
    pub frame_num: u32,
    pub idr_pic_id: Option<u32>,
    pub redundant_pic_cnt: u32,
    pub no_output_of_prior_pics_flag: bool,
    pub long_term_reference_flag: bool,
    pub slice_qp_delta: i32,
    pub disable_deblocking_filter_idc: u32,
    pub slice_alpha_c0_offset_div2: i32,
    pub slice_beta_offset_div2: i32,
    pub pic_order_cnt_lsb: u32,
    pub delta_pic_order_cnt_bottom: i32,
    pub delta_pic_order_cnt: [i32; 2],
    pub num_ref_idx_l0_active: u32,
    pub num_ref_idx_l1_active: u32,
    pub direct_spatial_mv_pred_flag: bool,
    pub mmco_ops: Vec<(u32, u32)>,
    pub adaptive_ref_pic_marking: bool,
    pub ref_list_mod_l0: Vec<(u32, u32)>,
    pub ref_list_mod_l1: Vec<(u32, u32)>,
    pub cabac_init_idc: u32,
    pub weight_table: Option<PredWeightTable>,
    pub field_pic_flag: bool,
    pub bottom_field_flag: bool,
    pub mbaff_frame_flag: bool,
}

#[derive(Debug, Clone)]
pub struct PredWeightTable {
    pub luma_log2_weight_denom: u32,
    pub chroma_log2_weight_denom: u32,
    pub l0: Vec<RefWeight>,
    pub l1: Vec<RefWeight>,
}

#[derive(Debug, Clone)]
pub struct RefWeight {
    pub luma_weight: i32,
    pub luma_offset: i32,
    pub chroma_weight: [i32; 2],
    pub chroma_offset: [i32; 2],
}

impl SliceHeader {
    pub fn qp_y(&self, pps: &Pps) -> i32 {
        26 + pps.pic_init_qp_minus26 + self.slice_qp_delta
    }
}

pub(crate) const MMCO_DIFF_BITS: u32 = 17;

fn read_pic_num_diff(r: &mut BitstreamReader) -> Result<u32, &'static str> {
    match r.read_ue()? {
        v if v < 1 << MMCO_DIFF_BITS => Ok(v),
        _ => Err("difference_of_pic_nums_minus1 out of range"),
    }
}

fn read_long_term_idx(r: &mut BitstreamReader) -> Result<u32, &'static str> {
    match r.read_ue()? {
        v if v < 32 => Ok(v),
        _ => Err("long-term reference index out of range"),
    }
}

pub fn parse_slice_header(
    rbsp: &[u8],
    sps: &Sps,
    pps: &Pps,
    nal_unit_type: NalUnitType,
    nal_ref_idc: u8,
) -> Result<(SliceHeader, BitstreamReader), &'static str> {
    let mut r = BitstreamReader::new(rbsp);

    let first_mb_in_slice = r.read_ue()?;
    let slice_type_raw = r.read_ue()?;
    let slice_type = SliceType::from_raw(slice_type_raw)?;
    if matches!(slice_type, SliceType::Sp | SliceType::Si) {
        return Err("unsupported slice type (SP/SI)");
    }
    let pic_parameter_set_id = r.read_ue()?;

    let frame_num_bits = sps.log2_max_frame_num_minus4 + 4;
    let frame_num = r.read_bits(frame_num_bits as u8)?;
    let mut field_pic_flag = false;
    let mut bottom_field_flag = false;
    if !sps.frame_mbs_only_flag {
        field_pic_flag = r.read_bit()? != 0;
        if field_pic_flag {
            bottom_field_flag = r.read_bit()? != 0;
        }
    }
    let mbaff_frame_flag = sps.mb_adaptive_frame_field_flag && !field_pic_flag;
    let mut idr_pic_id = None;
    if nal_unit_type == NalUnitType::SliceIdr {
        idr_pic_id = Some(r.read_ue()?);
    }

    let mut pic_order_cnt_lsb = 0u32;
    let mut delta_pic_order_cnt_bottom = 0i32;
    let mut delta_pic_order_cnt = [0i32; 2];

    if sps.pic_order_cnt_type == 0 {
        let poc_lsb_bits = sps.log2_max_pic_order_cnt_lsb_minus4 + 4;
        pic_order_cnt_lsb = r.read_bits(poc_lsb_bits as u8)?;
        if pps.bottom_field_pic_order_in_frame_present_flag && !field_pic_flag {
            delta_pic_order_cnt_bottom = r.read_se()?;
        }
    } else if sps.pic_order_cnt_type == 1 && !sps.delta_pic_order_always_zero_flag {
        delta_pic_order_cnt[0] = r.read_se()?;
        if pps.bottom_field_pic_order_in_frame_present_flag && !field_pic_flag {
            delta_pic_order_cnt[1] = r.read_se()?;
        }
    }
    let redundant_pic_cnt = if pps.redundant_pic_cnt_present_flag {
        match r.read_ue()? {
            v @ 0..=127 => v,
            _ => return Err("redundant_pic_cnt out of range"),
        }
    } else {
        0
    };
    let mut direct_spatial_mv_pred_flag = false;
    if slice_type == SliceType::B {
        direct_spatial_mv_pred_flag = r.read_bit()? != 0;
    }

    let mut num_ref_idx_l0_active = if slice_type == SliceType::I || slice_type == SliceType::Si {
        0
    } else {
        pps.num_ref_idx_l0_default_active_minus1 + 1
    };
    let mut num_ref_idx_l1_active = if slice_type == SliceType::B {
        pps.num_ref_idx_l1_default_active_minus1 + 1
    } else {
        0
    };
    if slice_type != SliceType::I && slice_type != SliceType::Si {
        let num_ref_idx_active_override_flag = r.read_bit()? != 0;
        if num_ref_idx_active_override_flag {
            num_ref_idx_l0_active = r.read_ue()? + 1;
            if slice_type == SliceType::B {
                num_ref_idx_l1_active = r.read_ue()? + 1;
            }
        }
    }

    let max_refs = if field_pic_flag { 32 } else { 16 };
    if num_ref_idx_l0_active > max_refs || num_ref_idx_l1_active > max_refs {
        return Err("num_ref_idx_active out of range");
    }

    let mut ref_list_mod_l0 = Vec::new();
    let mut ref_list_mod_l1 = Vec::new();
    if slice_type != SliceType::I && slice_type != SliceType::Si {
        let ref_pic_list_modification_flag_l0 = r.read_bit()? != 0;
        if ref_pic_list_modification_flag_l0 {
            loop {
                let idc = r.read_ue()?;
                if idc == 3 {
                    break;
                }
                if idc > 3 {
                    return Err("modification_of_pic_nums_idc out of range");
                }
                let val = r.read_ue()?;
                ref_list_mod_l0.push((idc, val));
            }
        }
        if slice_type == SliceType::B {
            let ref_pic_list_modification_flag_l1 = r.read_bit()? != 0;
            if ref_pic_list_modification_flag_l1 {
                loop {
                    let idc = r.read_ue()?;
                    if idc == 3 {
                        break;
                    }
                    if idc > 3 {
                        return Err("modification_of_pic_nums_idc out of range");
                    }
                    let val = r.read_ue()?;
                    ref_list_mod_l1.push((idc, val));
                }
            }
        }
    }

    let needs_weight_table = (slice_type == SliceType::P && pps.weighted_pred_flag)
        || (slice_type == SliceType::B && pps.weighted_bipred_idc == 1);
    let weight_table = if needs_weight_table {
        let luma_log2_weight_denom = r.read_ue()?;
        let has_chroma = sps.chroma_format_idc != 0;
        let chroma_log2_weight_denom = if has_chroma { r.read_ue()? } else { 0 };
        if luma_log2_weight_denom > 7 || chroma_log2_weight_denom > 7 {
            return Err("log2_weight_denom out of range");
        }
        let luma_def = 1i32 << luma_log2_weight_denom;
        let chroma_def = 1i32 << chroma_log2_weight_denom;

        let read_ref_weight = |r: &mut BitstreamReader| -> Result<RefWeight, &'static str> {
            let read_s8 = |r: &mut BitstreamReader| match r.read_se()? {
                v @ -128..=127 => Ok(v),
                _ => Err("prediction weight or offset out of range"),
            };
            let mut rw = RefWeight {
                luma_weight: luma_def,
                luma_offset: 0,
                chroma_weight: [chroma_def, chroma_def],
                chroma_offset: [0, 0],
            };
            if r.read_bit()? != 0 {
                rw.luma_weight = read_s8(r)?;
                rw.luma_offset = read_s8(r)?;
            }
            if has_chroma && r.read_bit()? != 0 {
                for j in 0..2 {
                    rw.chroma_weight[j] = read_s8(r)?;
                    rw.chroma_offset[j] = read_s8(r)?;
                }
            }
            Ok(rw)
        };

        let mut l0 = Vec::new();
        for _ in 0..num_ref_idx_l0_active {
            l0.push(read_ref_weight(&mut r)?);
        }

        let mut l1 = Vec::new();
        if slice_type == SliceType::B {
            for _ in 0..num_ref_idx_l1_active {
                l1.push(read_ref_weight(&mut r)?);
            }
        }

        Some(PredWeightTable {
            luma_log2_weight_denom,
            chroma_log2_weight_denom,
            l0,
            l1,
        })
    } else {
        None
    };

    let mut no_output_of_prior_pics_flag = false;
    let mut long_term_reference_flag = false;
    let mut mmco_ops: Vec<(u32, u32)> = Vec::new();
    let mut adaptive_ref_pic_marking = false;
    if nal_unit_type == NalUnitType::SliceIdr {
        no_output_of_prior_pics_flag = r.read_bit()? != 0;
        long_term_reference_flag = r.read_bit()? != 0;
    } else if nal_ref_idc > 0 {
        adaptive_ref_pic_marking = r.read_bit()? != 0;
        if adaptive_ref_pic_marking {
            loop {
                let op = r.read_ue()?;
                if op == 0 {
                    break;
                }
                match op {
                    1 => {
                        let diff = read_pic_num_diff(&mut r)?;
                        mmco_ops.push((1, diff));
                    }
                    2 => {
                        let long_term_pic_num = read_long_term_idx(&mut r)?;
                        mmco_ops.push((2, long_term_pic_num));
                    }
                    3 => {
                        let diff = read_pic_num_diff(&mut r)?;
                        let long_term_frame_idx = read_long_term_idx(&mut r)?;
                        mmco_ops.push((3, diff | (long_term_frame_idx << MMCO_DIFF_BITS)));
                    }
                    4 => {
                        let max_long_term_frame_idx_plus1 = r.read_ue()?;
                        if max_long_term_frame_idx_plus1 > 16 {
                            return Err("max_long_term_frame_idx_plus1 out of range");
                        }
                        mmco_ops.push((4, max_long_term_frame_idx_plus1));
                    }
                    5 => {
                        mmco_ops.push((5, 0));
                    }
                    6 => {
                        let long_term_frame_idx = read_long_term_idx(&mut r)?;
                        mmco_ops.push((6, long_term_frame_idx));
                    }
                    _ => return Err("memory_management_control_operation out of range"),
                }
            }
        }
    }

    let cabac_init_idc = if pps.entropy_coding_mode_flag
        && slice_type != SliceType::I
        && slice_type != SliceType::Si
    {
        let v = r.read_ue()?;
        if v > 2 {
            return Err("cabac_init_idc out of range");
        }
        v
    } else {
        0
    };

    let slice_qp_delta = r.read_se()?;
    let qp_bd_offset = 6 * sps.bit_depth_luma_minus8 as i64;
    let slice_qp = 26 + pps.pic_init_qp_minus26 as i64 + slice_qp_delta as i64;
    if !(-qp_bd_offset..=51).contains(&slice_qp) {
        return Err("slice QP out of range");
    }

    let mut disable_deblocking_filter_idc = 0;
    let mut slice_alpha_c0_offset_div2 = 0;
    let mut slice_beta_offset_div2 = 0;
    if pps.deblocking_filter_control_present_flag {
        disable_deblocking_filter_idc = r.read_ue()?;
        if disable_deblocking_filter_idc > 2 {
            return Err("disable_deblocking_filter_idc out of range");
        }
        if disable_deblocking_filter_idc != 1 {
            slice_alpha_c0_offset_div2 = r.read_se()?;
            slice_beta_offset_div2 = r.read_se()?;
            if !(-6..=6).contains(&slice_alpha_c0_offset_div2)
                || !(-6..=6).contains(&slice_beta_offset_div2)
            {
                return Err("deblocking filter offset out of range");
            }
        }
    }

    let header = SliceHeader {
        first_mb_in_slice,
        slice_type,
        pic_parameter_set_id,
        frame_num,
        idr_pic_id,
        redundant_pic_cnt,
        no_output_of_prior_pics_flag,
        long_term_reference_flag,
        slice_qp_delta,
        disable_deblocking_filter_idc,
        slice_alpha_c0_offset_div2,
        slice_beta_offset_div2,
        pic_order_cnt_lsb,
        delta_pic_order_cnt_bottom,
        delta_pic_order_cnt,
        num_ref_idx_l0_active,
        num_ref_idx_l1_active,
        direct_spatial_mv_pred_flag,
        mmco_ops,
        adaptive_ref_pic_marking,
        ref_list_mod_l0,
        ref_list_mod_l1,
        cabac_init_idc,
        weight_table,
        field_pic_flag,
        bottom_field_flag,
        mbaff_frame_flag,
    };

    Ok((header, r))
}
