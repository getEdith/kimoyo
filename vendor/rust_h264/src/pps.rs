use crate::bitstream::BitstreamReader;
use crate::sps::Sps;

#[derive(Debug)]
pub struct Pps {
    pub pic_parameter_set_id: u32,
    pub seq_parameter_set_id: u32,
    pub entropy_coding_mode_flag: bool,
    pub bottom_field_pic_order_in_frame_present_flag: bool,
    pub num_slice_groups_minus1: u32,
    pub num_ref_idx_l0_default_active_minus1: u32,
    pub num_ref_idx_l1_default_active_minus1: u32,
    pub weighted_pred_flag: bool,
    pub weighted_bipred_idc: u8,
    pub pic_init_qp_minus26: i32,
    pub pic_init_qs_minus26: i32,
    pub chroma_qp_index_offset: i32,
    pub deblocking_filter_control_present_flag: bool,
    pub constrained_intra_pred_flag: bool,
    pub redundant_pic_cnt_present_flag: bool,

    pub transform_8x8_mode_flag: bool,
    pub pic_scaling_matrix_present_flag: bool,
    pub second_chroma_qp_index_offset: i32,
    pub scaling_list_4x4: [[u8; 16]; 6],
    pub scaling_list_8x8: [[u8; 64]; 6],
}

pub fn parse_pps(rbsp: &[u8], sps: Option<&Sps>) -> Result<Pps, &'static str> {
    let mut r = BitstreamReader::new(rbsp);

    let pic_parameter_set_id = r.read_ue()?;
    let seq_parameter_set_id = r.read_ue()?;
    if pic_parameter_set_id > 255 || seq_parameter_set_id > 31 {
        return Err("parameter set id out of range");
    }
    let entropy_coding_mode_flag = r.read_bit()? != 0;
    let bottom_field_pic_order_in_frame_present_flag = r.read_bit()? != 0;
    let num_slice_groups_minus1 = r.read_ue()?;

    if num_slice_groups_minus1 > 0 {
        return Err("slice groups not yet supported");
    }

    let num_ref_idx_l0_default_active_minus1 = r.read_ue()?;
    let num_ref_idx_l1_default_active_minus1 = r.read_ue()?;
    let weighted_pred_flag = r.read_bit()? != 0;
    let weighted_bipred_idc = r.read_bits(2)? as u8;
    let pic_init_qp_minus26 = r.read_se()?;
    let pic_init_qs_minus26 = r.read_se()?;
    let chroma_qp_index_offset = r.read_se()?;
    if num_ref_idx_l0_default_active_minus1 > 31 || num_ref_idx_l1_default_active_minus1 > 31 {
        return Err("num_ref_idx_default_active_minus1 out of range");
    }
    if weighted_bipred_idc > 2 {
        return Err("weighted_bipred_idc out of range");
    }
    if !(-(26 + 36)..=25).contains(&pic_init_qp_minus26)
        || !(-26..=25).contains(&pic_init_qs_minus26)
    {
        return Err("pic_init_qp/qs_minus26 out of range");
    }
    if !(-12..=12).contains(&chroma_qp_index_offset) {
        return Err("chroma_qp_index_offset out of range");
    }
    let deblocking_filter_control_present_flag = r.read_bit()? != 0;
    let constrained_intra_pred_flag = r.read_bit()? != 0;
    let redundant_pic_cnt_present_flag = r.read_bit()? != 0;
    let mut transform_8x8_mode_flag = false;
    let mut pic_scaling_matrix_present_flag = false;
    let mut second_chroma_qp_index_offset = chroma_qp_index_offset;

    let mut scaling_list_4x4 = sps
        .map(|s| s.scaling_list_4x4)
        .unwrap_or([crate::sps::FLAT_SCALING_4X4; 6]);
    let mut scaling_list_8x8 = sps.map(|s| s.scaling_list_8x8).unwrap_or([[16u8; 64]; 6]);

    if r.more_rbsp_data() {
        transform_8x8_mode_flag = r.read_bit()? != 0;
        pic_scaling_matrix_present_flag = r.read_bit()? != 0;
        if pic_scaling_matrix_present_flag {
            let lists_8x8 = if sps.is_some_and(|s| s.chroma_format_idc == 3) {
                6
            } else {
                2
            };
            let count = 6 + if transform_8x8_mode_flag {
                lists_8x8
            } else {
                0
            };
            let sps_lists = sps
                .filter(|s| s.seq_scaling_matrix_present_flag)
                .map(|s| (s.scaling_list_4x4, s.scaling_list_8x8));
            let fallback = |i: usize| match sps_lists {
                Some((l4, l8)) => {
                    let mut list = [0u8; 64];
                    if i < 6 {
                        list[..16].copy_from_slice(&l4[i]);
                    } else {
                        list = l8[i - 6];
                    }
                    list
                }
                None => crate::sps::default_scaling_list(i),
            };
            crate::sps::parse_scaling_matrices(
                &mut r,
                count,
                fallback,
                &mut scaling_list_4x4,
                &mut scaling_list_8x8,
            )?;
        }
        second_chroma_qp_index_offset = r.read_se()?;
        if !(-12..=12).contains(&second_chroma_qp_index_offset) {
            return Err("second_chroma_qp_index_offset out of range");
        }
    }

    Ok(Pps {
        pic_parameter_set_id,
        seq_parameter_set_id,
        entropy_coding_mode_flag,
        bottom_field_pic_order_in_frame_present_flag,
        num_slice_groups_minus1,
        num_ref_idx_l0_default_active_minus1,
        num_ref_idx_l1_default_active_minus1,
        weighted_pred_flag,
        weighted_bipred_idc,
        pic_init_qp_minus26,
        pic_init_qs_minus26,
        chroma_qp_index_offset,
        deblocking_filter_control_present_flag,
        constrained_intra_pred_flag,
        redundant_pic_cnt_present_flag,
        transform_8x8_mode_flag,
        pic_scaling_matrix_present_flag,
        second_chroma_qp_index_offset,
        scaling_list_4x4,
        scaling_list_8x8,
    })
}
