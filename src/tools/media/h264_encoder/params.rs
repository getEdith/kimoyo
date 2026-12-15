use crate::tools::media::h264_encoder::config::EncoderConfig;
use rusty_h264_common::{BitWriter, NalUnit, NalUnitType};

#[derive(Debug, Clone)]
pub struct Sps {
    pub profile_idc: u8,
    pub constraint_set1_flag: bool,
    pub level_idc: u8,
    pub seq_parameter_set_id: u32,
    pub log2_max_frame_num_minus4: u32,
    pub pic_order_cnt_type: u32,
    pub log2_max_pic_order_cnt_lsb_minus4: u32,
    pub max_num_ref_frames: u32,
    pub pic_width_in_mbs_minus1: u32,
    pub pic_height_in_map_units_minus1: u32,

    pub frame_crop_right: u32,
    pub frame_crop_bottom: u32,
}

impl Sps {
    pub fn from_config(cfg: &EncoderConfig) -> Self {
        let mb_w = cfg.mb_width();
        let mb_h = cfg.mb_height();

        let crop_right = (mb_w * 16 - cfg.width) / 2;
        let crop_bottom = (mb_h * 16 - cfg.height) / 2;

        let frame_mbs = (mb_w * mb_h) as u32;
        let dpb_mbs = frame_mbs * cfg.num_ref_frames.max(1);
        const LEVEL_CAPS: [(u8, u32, u32); 16] = [
            (10, 99, 396),
            (11, 396, 900),
            (12, 396, 2376),
            (13, 396, 2376),
            (20, 396, 2376),
            (21, 792, 4752),
            (22, 1620, 8100),
            (30, 1620, 8100),
            (31, 3600, 18000),
            (32, 5120, 20480),
            (40, 8192, 32768),
            (41, 8192, 32768),
            (42, 8704, 34816),
            (50, 22080, 110400),
            (51, 36864, 184320),
            (52, 36864, 184320),
        ];
        let level_floor = LEVEL_CAPS
            .iter()
            .find(|&&(_, max_fs, max_dpb)| max_fs >= frame_mbs && max_dpb >= dpb_mbs)
            .map(|&(l, _, _)| l)
            .unwrap_or(52);
        Self {
            profile_idc: cfg.profile.profile_idc(),
            constraint_set1_flag: true,
            level_idc: cfg.level_idc.max(level_floor),
            seq_parameter_set_id: 0,
            log2_max_frame_num_minus4: 0,
            pic_order_cnt_type: 0,
            log2_max_pic_order_cnt_lsb_minus4: 4,
            max_num_ref_frames: cfg.num_ref_frames.max(1),
            pic_width_in_mbs_minus1: (mb_w - 1) as u32,
            pic_height_in_map_units_minus1: (mb_h - 1) as u32,
            frame_crop_right: crop_right as u32,
            frame_crop_bottom: crop_bottom as u32,
        }
    }

    pub fn write_rbsp(&self, w: &mut BitWriter) {
        w.write_bits(self.profile_idc as u32, 8);

        let mut constraints = 0u32;
        if self.constraint_set1_flag {
            constraints |= 1 << 6;
        }
        w.write_bits(constraints, 8);
        w.write_bits(self.level_idc as u32, 8);
        w.write_ue(self.seq_parameter_set_id);

        if self.profile_idc >= 100 {
            w.write_ue(1);
            w.write_ue(0);
            w.write_ue(0);
            w.write_bit(false);
            w.write_bit(false);
        }
        w.write_ue(self.log2_max_frame_num_minus4);
        w.write_ue(self.pic_order_cnt_type);
        if self.pic_order_cnt_type == 0 {
            w.write_ue(self.log2_max_pic_order_cnt_lsb_minus4);
        }
        w.write_ue(self.max_num_ref_frames);
        w.write_bit(false);
        w.write_ue(self.pic_width_in_mbs_minus1);
        w.write_ue(self.pic_height_in_map_units_minus1);
        w.write_bit(true);

        w.write_bit(true);
        let cropping = self.frame_crop_right != 0 || self.frame_crop_bottom != 0;
        w.write_bit(cropping);
        if cropping {
            w.write_ue(0);
            w.write_ue(self.frame_crop_right);
            w.write_ue(0);
            w.write_ue(self.frame_crop_bottom);
        }
        w.write_bit(false);
        w.rbsp_trailing_bits();
    }

    pub fn to_nal(&self) -> NalUnit {
        let mut w = BitWriter::new();
        self.write_rbsp(&mut w);
        NalUnit::new(3, NalUnitType::Sps, w.into_bytes())
    }
}

#[derive(Debug, Clone)]
pub struct Pps {
    pub pic_parameter_set_id: u32,
    pub seq_parameter_set_id: u32,
    pub num_ref_idx_l0_default_active_minus1: u32,
    pub pic_init_qp_minus26: i32,
    pub deblocking_filter_control_present_flag: bool,

    pub weighted_bipred_idc: u8,

    pub weighted_pred_flag: bool,

    pub entropy_coding_mode_flag: bool,

    pub transform_8x8_mode_flag: bool,
}

pub(crate) fn weighted_pred_allowed(profile: rusty_h264_common::Profile) -> bool {
    profile.profile_idc() != 66
}

impl Pps {
    pub fn from_config(cfg: &EncoderConfig) -> Self {
        Self {
            pic_parameter_set_id: 0,
            seq_parameter_set_id: 0,
            num_ref_idx_l0_default_active_minus1: cfg.num_ref_frames.max(1) - 1,
            pic_init_qp_minus26: cfg.qp as i32 - 26,

            deblocking_filter_control_present_flag: true,

            weighted_bipred_idc: if cfg.bframes > 0 && weighted_pred_allowed(cfg.profile) {
                2
            } else {
                0
            },
            weighted_pred_flag: cfg.weightp && weighted_pred_allowed(cfg.profile),
            entropy_coding_mode_flag: cfg.cabac,
            transform_8x8_mode_flag: cfg.transform_8x8,
        }
    }

    pub fn write_rbsp(&self, w: &mut BitWriter) {
        w.write_ue(self.pic_parameter_set_id);
        w.write_ue(self.seq_parameter_set_id);
        w.write_bit(self.entropy_coding_mode_flag);
        w.write_bit(false);
        w.write_ue(0);
        w.write_ue(self.num_ref_idx_l0_default_active_minus1);
        w.write_ue(0);
        w.write_bit(self.weighted_pred_flag);
        w.write_bits(self.weighted_bipred_idc as u32, 2);
        w.write_se(self.pic_init_qp_minus26);
        w.write_se(0);
        w.write_se(0);
        w.write_bit(self.deblocking_filter_control_present_flag);
        w.write_bit(false);
        w.write_bit(false);

        if self.transform_8x8_mode_flag {
            w.write_bit(true);
            w.write_bit(false);
            w.write_se(0);
        }
        w.rbsp_trailing_bits();
    }

    pub fn to_nal(&self) -> NalUnit {
        let mut w = BitWriter::new();
        self.write_rbsp(&mut w);
        NalUnit::new(3, NalUnitType::Pps, w.into_bytes())
    }
}
