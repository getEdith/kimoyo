use std::vec::Vec;

use super::bitstream::BitstreamReader;

#[rustfmt::skip]
pub const DEFAULT_SCALING_4X4_INTRA: [u8; 16] = [
     6, 13, 13, 20,
    20, 20, 28, 28,
    28, 28, 32, 32,
    32, 37, 37, 42,
];

#[rustfmt::skip]
pub const DEFAULT_SCALING_4X4_INTER: [u8; 16] = [
    10, 14, 14, 20,
    20, 20, 24, 24,
    24, 24, 27, 27,
    27, 30, 30, 34,
];

#[rustfmt::skip]
pub const DEFAULT_SCALING_8X8_INTRA: [u8; 64] = [
     6, 10, 10, 13, 11, 13, 16, 16,
    16, 16, 18, 18, 18, 18, 18, 23,
    23, 23, 23, 23, 23, 25, 25, 25,
    25, 25, 25, 25, 27, 27, 27, 27,
    27, 27, 27, 27, 29, 29, 29, 29,
    29, 29, 29, 31, 31, 31, 31, 31,
    31, 33, 33, 33, 33, 33, 36, 36,
    36, 36, 38, 38, 38, 40, 40, 42,
];

#[rustfmt::skip]
pub const DEFAULT_SCALING_8X8_INTER: [u8; 64] = [
     9, 13, 13, 15, 13, 15, 17, 17,
    17, 17, 19, 19, 19, 19, 19, 21,
    21, 21, 21, 21, 21, 22, 22, 22,
    22, 22, 22, 22, 24, 24, 24, 24,
    24, 24, 24, 24, 25, 25, 25, 25,
    25, 25, 25, 27, 27, 27, 27, 27,
    27, 28, 28, 28, 28, 28, 30, 30,
    30, 30, 32, 32, 32, 33, 33, 35,
];

pub(crate) fn default_scaling_list(i: usize) -> [u8; 64] {
    let mut list = [0u8; 64];
    match i {
        0..=2 => list[..16].copy_from_slice(&DEFAULT_SCALING_4X4_INTRA),
        3..=5 => list[..16].copy_from_slice(&DEFAULT_SCALING_4X4_INTER),
        6 | 8 | 10 => list = DEFAULT_SCALING_8X8_INTRA,
        _ => list = DEFAULT_SCALING_8X8_INTER,
    }
    list
}

pub(crate) fn parse_scaling_matrices(
    r: &mut BitstreamReader,
    count: usize,
    fallback_first: impl Fn(usize) -> [u8; 64],
    lists_4x4: &mut [[u8; 16]; 6],
    lists_8x8: &mut [[u8; 64]; 6],
) -> Result<(), &'static str> {
    for i in 0..count {
        let present = r.read_bit()? != 0;
        let list: [u8; 64] = if present {
            let size = if i < 6 { 16 } else { 64 };
            let (list, use_default) = parse_scaling_list::<64>(r, size)?;
            if use_default {
                default_scaling_list(i)
            } else {
                list
            }
        } else if matches!(i, 0 | 3 | 6 | 7) {
            fallback_first(i)
        } else if i < 6 {
            let mut prev = [0u8; 64];
            prev[..16].copy_from_slice(&lists_4x4[i - 1]);
            prev
        } else {
            lists_8x8[i - 8]
        };
        if i < 6 {
            lists_4x4[i].copy_from_slice(&list[..16]);
        } else {
            lists_8x8[i - 6] = list;
        }
    }
    for i in count.max(6)..12 {
        lists_8x8[i - 6] = if i < 8 {
            fallback_first(i)
        } else {
            lists_8x8[i - 8]
        };
    }
    Ok(())
}

pub const FLAT_SCALING_4X4: [u8; 16] = [16; 16];

#[derive(Debug)]
pub struct Sps {
    pub profile_idc: u8,
    pub constraint_set0_flag: bool,
    pub constraint_set1_flag: bool,
    pub constraint_set2_flag: bool,
    pub constraint_set3_flag: bool,
    pub constraint_set4_flag: bool,
    pub constraint_set5_flag: bool,
    pub level_idc: u8,
    pub seq_parameter_set_id: u32,

    pub chroma_format_idc: u32,
    pub separate_colour_plane_flag: bool,
    pub bit_depth_luma_minus8: u32,
    pub bit_depth_chroma_minus8: u32,
    pub qpprime_y_zero_transform_bypass_flag: bool,
    pub seq_scaling_matrix_present_flag: bool,
    pub scaling_list_4x4: [[u8; 16]; 6],
    pub scaling_list_8x8: [[u8; 64]; 6],

    pub log2_max_frame_num_minus4: u32,
    pub pic_order_cnt_type: u32,
    pub log2_max_pic_order_cnt_lsb_minus4: u32,
    pub delta_pic_order_always_zero_flag: bool,
    pub offset_for_non_ref_pic: i32,
    pub offset_for_top_to_bottom_field: i32,
    pub num_ref_frames_in_pic_order_cnt_cycle: u32,
    pub offset_for_ref_frame: Vec<i32>,

    pub max_num_ref_frames: u32,
    pub gaps_in_frame_num_value_allowed_flag: bool,
    pub pic_width_in_mbs_minus1: u32,
    pub pic_height_in_map_units_minus1: u32,
    pub frame_mbs_only_flag: bool,
    pub mb_adaptive_frame_field_flag: bool,
    pub direct_8x8_inference_flag: bool,

    pub frame_cropping_flag: bool,
    pub frame_crop_left_offset: u32,
    pub frame_crop_right_offset: u32,
    pub frame_crop_top_offset: u32,
    pub frame_crop_bottom_offset: u32,

    pub vui_parameters_present_flag: bool,
    pub vui_flag_bit: usize,
    pub video_signal_bits: Option<(usize, usize)>,
    pub video_signal_type_present_flag: bool,
    pub video_full_range_flag: bool,
    pub colour_primaries: u8,
    pub transfer_characteristics: u8,
    pub matrix_coefficients: u8,
    pub chroma_sample_loc_type_top_field: u32,
    pub max_num_reorder_frames: Option<u32>,

    pub num_units_in_tick: Option<u32>,
    pub time_scale: Option<u32>,
    pub fixed_frame_rate_flag: bool,
}

impl Sps {
    pub fn frame_rate(&self) -> Option<(u32, u32)> {
        let num_units = self.num_units_in_tick?;
        let time_scale = self.time_scale?;
        if num_units == 0 || time_scale == 0 {
            return None;
        }
        Some((time_scale, 2u32.saturating_mul(num_units)))
    }

    pub fn frame_rate_f64(&self) -> Option<f64> {
        let (num, den) = self.frame_rate()?;
        Some(num as f64 / den as f64)
    }

    pub fn width(&self) -> u32 {
        let crop_x = if self.frame_cropping_flag {
            self.frame_crop_left_offset
                .saturating_add(self.frame_crop_right_offset)
                .saturating_mul(self.crop_unit_x())
        } else {
            0
        };
        self.pic_width_in_mbs_minus1
            .saturating_add(1)
            .saturating_mul(16)
            .saturating_sub(crop_x)
    }

    pub fn height(&self) -> u32 {
        let crop_y = if self.frame_cropping_flag {
            self.frame_crop_top_offset
                .saturating_add(self.frame_crop_bottom_offset)
                .saturating_mul(self.crop_unit_y())
        } else {
            0
        };
        self.pic_height_in_map_units_minus1
            .saturating_add(1)
            .saturating_mul(16)
            .saturating_mul(if self.frame_mbs_only_flag { 1 } else { 2 })
            .saturating_sub(crop_y)
    }

    pub fn crop_left(&self) -> u32 {
        if self.frame_cropping_flag {
            self.frame_crop_left_offset
                .saturating_mul(self.crop_unit_x())
        } else {
            0
        }
    }

    pub fn crop_top(&self) -> u32 {
        if self.frame_cropping_flag {
            self.frame_crop_top_offset
                .saturating_mul(self.crop_unit_y())
        } else {
            0
        }
    }

    fn crop_unit_x(&self) -> u32 {
        if self.chroma_format_idc == 0 {
            1
        } else {
            if self.chroma_format_idc == 3 { 1 } else { 2 }
        }
    }

    fn crop_unit_y(&self) -> u32 {
        let sub_height_c = if self.chroma_format_idc == 1 { 2 } else { 1 };
        let frame_factor = if self.frame_mbs_only_flag { 1 } else { 2 };
        if self.chroma_format_idc == 0 {
            frame_factor
        } else {
            sub_height_c * frame_factor
        }
    }
}

fn is_high_profile(profile_idc: u8) -> bool {
    matches!(
        profile_idc,
        100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128 | 138 | 139 | 134 | 135
    )
}

pub fn parse_sps(rbsp: &[u8]) -> Result<Sps, &'static str> {
    let mut r = BitstreamReader::new(rbsp);

    let profile_idc = r.read_bits(8)? as u8;
    let constraint_set0_flag = r.read_bit()? != 0;
    let constraint_set1_flag = r.read_bit()? != 0;
    let constraint_set2_flag = r.read_bit()? != 0;
    let constraint_set3_flag = r.read_bit()? != 0;
    let constraint_set4_flag = r.read_bit()? != 0;
    let constraint_set5_flag = r.read_bit()? != 0;
    let _reserved_zero_2bits = r.read_bits(2)?;
    let level_idc = r.read_bits(8)? as u8;
    let seq_parameter_set_id = r.read_ue()?;
    if seq_parameter_set_id > 31 {
        return Err("seq_parameter_set_id out of range");
    }

    let mut chroma_format_idc = 1;
    let mut separate_colour_plane_flag = false;
    let mut bit_depth_luma_minus8 = 0;
    let mut bit_depth_chroma_minus8 = 0;
    let mut qpprime_y_zero_transform_bypass_flag = false;
    let mut seq_scaling_matrix_present_flag = false;
    let mut scaling_list_4x4 = [FLAT_SCALING_4X4; 6];
    let mut scaling_list_8x8 = [[16u8; 64]; 6];

    if is_high_profile(profile_idc) {
        chroma_format_idc = r.read_ue()?;
        if chroma_format_idc == 3 {
            separate_colour_plane_flag = r.read_bit()? != 0;
        }
        bit_depth_luma_minus8 = r.read_ue()?;
        bit_depth_chroma_minus8 = r.read_ue()?;
        if chroma_format_idc > 3 {
            return Err("chroma_format_idc out of range");
        }
        if bit_depth_luma_minus8 > 6 || bit_depth_chroma_minus8 > 6 {
            return Err("bit depth out of range");
        }
        qpprime_y_zero_transform_bypass_flag = r.read_bit()? != 0;
        seq_scaling_matrix_present_flag = r.read_bit()? != 0;
        if seq_scaling_matrix_present_flag {
            let count = if chroma_format_idc != 3 { 8 } else { 12 };
            parse_scaling_matrices(
                &mut r,
                count,
                default_scaling_list,
                &mut scaling_list_4x4,
                &mut scaling_list_8x8,
            )?;
        }
    }

    let log2_max_frame_num_minus4 = r.read_ue()?;
    let pic_order_cnt_type = r.read_ue()?;
    if log2_max_frame_num_minus4 > 12 {
        return Err("log2_max_frame_num_minus4 out of range");
    }
    if pic_order_cnt_type > 2 {
        return Err("pic_order_cnt_type out of range");
    }

    let mut log2_max_pic_order_cnt_lsb_minus4 = 0;
    let mut delta_pic_order_always_zero_flag = false;
    let mut offset_for_non_ref_pic = 0;
    let mut offset_for_top_to_bottom_field = 0;
    let mut num_ref_frames_in_pic_order_cnt_cycle = 0;
    let mut offset_for_ref_frame = Vec::new();

    if pic_order_cnt_type == 0 {
        log2_max_pic_order_cnt_lsb_minus4 = r.read_ue()?;
        if log2_max_pic_order_cnt_lsb_minus4 > 12 {
            return Err("log2_max_pic_order_cnt_lsb_minus4 out of range");
        }
    } else if pic_order_cnt_type == 1 {
        delta_pic_order_always_zero_flag = r.read_bit()? != 0;
        offset_for_non_ref_pic = r.read_se()?;
        offset_for_top_to_bottom_field = r.read_se()?;
        num_ref_frames_in_pic_order_cnt_cycle = r.read_ue()?;
        if num_ref_frames_in_pic_order_cnt_cycle > 255 {
            return Err("num_ref_frames_in_pic_order_cnt_cycle out of range");
        }
        for _ in 0..num_ref_frames_in_pic_order_cnt_cycle {
            offset_for_ref_frame.push(r.read_se()?);
        }
    }

    let max_num_ref_frames = r.read_ue()?;
    if max_num_ref_frames > 16 {
        return Err("max_num_ref_frames out of range");
    }
    let gaps_in_frame_num_value_allowed_flag = r.read_bit()? != 0;
    let pic_width_in_mbs_minus1 = r.read_ue()?;
    let pic_height_in_map_units_minus1 = r.read_ue()?;
    let frame_mbs_only_flag = r.read_bit()? != 0;

    let mut mb_adaptive_frame_field_flag = false;
    if !frame_mbs_only_flag {
        mb_adaptive_frame_field_flag = r.read_bit()? != 0;
    }

    let direct_8x8_inference_flag = r.read_bit()? != 0;

    let frame_cropping_flag = r.read_bit()? != 0;
    let mut frame_crop_left_offset = 0;
    let mut frame_crop_right_offset = 0;
    let mut frame_crop_top_offset = 0;
    let mut frame_crop_bottom_offset = 0;
    if frame_cropping_flag {
        frame_crop_left_offset = r.read_ue()?;
        frame_crop_right_offset = r.read_ue()?;
        frame_crop_top_offset = r.read_ue()?;
        frame_crop_bottom_offset = r.read_ue()?;
    }

    let vui_flag_bit = r.bits_read();
    let vui_parameters_present_flag = r.read_bit()? != 0;
    let mut video_signal_bits = None;
    let mut num_units_in_tick: Option<u32> = None;
    let mut time_scale: Option<u32> = None;
    let mut fixed_frame_rate_flag = false;
    let mut video_signal_type_present_flag = false;
    let mut video_full_range_flag = false;
    let mut colour_primaries = 2;
    let mut transfer_characteristics = 2;
    let mut matrix_coefficients = 2;
    let mut chroma_sample_loc_type_top_field = 0;
    let mut max_num_reorder_frames = None;
    if vui_parameters_present_flag {
        let aspect_ratio_info_present_flag = r.read_bit()? != 0;
        if aspect_ratio_info_present_flag {
            let aspect_ratio_idc = r.read_bits(8)? as u8;
            if aspect_ratio_idc == 255 {
                r.skip_bits(16);
                r.skip_bits(16);
            }
        }
        let overscan_info_present_flag = r.read_bit()? != 0;
        if overscan_info_present_flag {
            r.skip_bits(1);
        }
        let video_signal_start = r.bits_read();
        video_signal_type_present_flag = r.read_bit()? != 0;
        if video_signal_type_present_flag {
            r.skip_bits(3);
            video_full_range_flag = r.read_bit()? != 0;
            let colour_description_present_flag = r.read_bit()? != 0;
            if colour_description_present_flag {
                colour_primaries = r.read_bits(8)? as u8;
                transfer_characteristics = r.read_bits(8)? as u8;
                matrix_coefficients = r.read_bits(8)? as u8;
            }
        }
        video_signal_bits = Some((video_signal_start, r.bits_read()));
        let chroma_loc_info_present_flag = r.read_bit()? != 0;
        if chroma_loc_info_present_flag {
            chroma_sample_loc_type_top_field = r.read_ue()?;
            let _ = r.read_ue()?;
        }
        let timing_info_present_flag = r.read_bit()? != 0;
        if timing_info_present_flag {
            let hi = r.read_bits(16)?;
            let lo = r.read_bits(16)?;
            num_units_in_tick = Some((hi << 16) | lo);
            let hi = r.read_bits(16)?;
            let lo = r.read_bits(16)?;
            time_scale = Some((hi << 16) | lo);
            fixed_frame_rate_flag = r.read_bit()? != 0;
        }
        max_num_reorder_frames = parse_vui_tail(&mut r);
    }

    Ok(Sps {
        profile_idc,
        constraint_set0_flag,
        constraint_set1_flag,
        constraint_set2_flag,
        constraint_set3_flag,
        constraint_set4_flag,
        constraint_set5_flag,
        level_idc,
        seq_parameter_set_id,
        chroma_format_idc,
        separate_colour_plane_flag,
        bit_depth_luma_minus8,
        bit_depth_chroma_minus8,
        qpprime_y_zero_transform_bypass_flag,
        seq_scaling_matrix_present_flag,
        scaling_list_4x4,
        scaling_list_8x8,
        log2_max_frame_num_minus4,
        pic_order_cnt_type,
        log2_max_pic_order_cnt_lsb_minus4,
        delta_pic_order_always_zero_flag,
        offset_for_non_ref_pic,
        offset_for_top_to_bottom_field,
        num_ref_frames_in_pic_order_cnt_cycle,
        offset_for_ref_frame,
        max_num_ref_frames,
        gaps_in_frame_num_value_allowed_flag,
        pic_width_in_mbs_minus1,
        pic_height_in_map_units_minus1,
        frame_mbs_only_flag,
        mb_adaptive_frame_field_flag,
        direct_8x8_inference_flag,
        frame_cropping_flag,
        frame_crop_left_offset,
        frame_crop_right_offset,
        frame_crop_top_offset,
        frame_crop_bottom_offset,
        vui_parameters_present_flag,
        vui_flag_bit,
        video_signal_bits,
        video_signal_type_present_flag,
        video_full_range_flag,
        colour_primaries,
        transfer_characteristics,
        matrix_coefficients,
        chroma_sample_loc_type_top_field,
        max_num_reorder_frames,
        num_units_in_tick,
        time_scale,
        fixed_frame_rate_flag,
    })
}

pub fn parse_scaling_list<const N: usize>(
    r: &mut BitstreamReader,
    size: usize,
) -> Result<([u8; N], bool), &'static str> {
    let mut scaling_list = [0u8; N];
    let mut last_scale: i32 = 8;
    let mut next_scale: i32 = 8;
    let mut use_default = false;
    for (j, entry) in scaling_list.iter_mut().take(size).enumerate() {
        if next_scale != 0 {
            let delta = r.read_se()?;
            next_scale = (last_scale.wrapping_add(delta).wrapping_add(256)).rem_euclid(256);
            use_default = j == 0 && next_scale == 0;
        }
        let val = if next_scale == 0 {
            last_scale
        } else {
            next_scale
        };
        *entry = val as u8;
        last_scale = val;
    }
    Ok((scaling_list, use_default))
}

fn parse_vui_tail(r: &mut BitstreamReader) -> Option<u32> {
    let nal_hrd = r.read_bit().ok()? != 0;
    if nal_hrd {
        skip_hrd_parameters(r).ok()?;
    }
    let vcl_hrd = r.read_bit().ok()? != 0;
    if vcl_hrd {
        skip_hrd_parameters(r).ok()?;
    }
    if nal_hrd || vcl_hrd {
        r.skip_bits(1);
    }
    r.skip_bits(1);
    if r.read_bit().ok()? == 0 {
        return None;
    }
    r.skip_bits(1);
    r.read_ue().ok()?;
    r.read_ue().ok()?;
    r.read_ue().ok()?;
    r.read_ue().ok()?;
    let max_num_reorder_frames = r.read_ue().ok()?;
    r.read_ue().ok()?;
    Some(max_num_reorder_frames)
}

fn skip_hrd_parameters(r: &mut BitstreamReader) -> Result<(), &'static str> {
    let cpb_count = r.read_ue()?;
    if cpb_count > 31 {
        return Err("invalid HRD CPB count");
    }
    r.skip_bits(8);
    for _ in 0..=cpb_count {
        r.read_ue()?;
        r.read_ue()?;
        r.skip_bits(1);
    }
    r.skip_bits(20);
    Ok(())
}
