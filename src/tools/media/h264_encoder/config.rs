use rusty_h264_common::{ChromaFormat, Profile};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Preset {
    Fast,

    #[default]
    Balanced,

    Quality,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LookaheadMode {
    FullRes,

    Hybrid,

    #[default]
    HalfRes,
}

#[derive(Debug, Clone)]
pub struct EncoderConfig {
    pub width: usize,

    pub height: usize,

    pub profile: Profile,

    pub chroma: ChromaFormat,

    pub level_idc: u8,

    pub qp: u8,

    pub gop_size: u32,

    pub min_keyint: u32,

    pub scenecut: u32,

    pub lookahead: u32,

    pub bitrate: u32,
    pub crf: Option<f64>,

    pub framerate: f32,

    pub num_ref_frames: u32,

    pub preset: Preset,

    #[doc(hidden)]
    pub tune_skip_accel_check: bool,

    #[doc(hidden)]
    pub coded_path_v2: bool,

    #[doc(hidden)]
    pub tune_lambda_scale: f64,

    #[doc(hidden)]
    pub tune_intra_penalty: f64,

    #[doc(hidden)]
    pub tune_satd_q: f64,

    #[doc(hidden)]
    pub tune_subpel: bool,

    #[doc(hidden)]
    pub tune_me_snap: bool,

    pub tune_me_subpel_iter: bool,
    pub tune_greedy_skip: bool,

    pub tune_greedy_skip_min_free: Option<u32>,

    pub tune_bskip_rd: Option<f64>,

    pub tune_bskip_busy_pct: Option<usize>,

    pub tune_bskip_dirwin_pct: Option<usize>,

    pub tune_b_split: bool,
    pub tune_rd_skip: bool,

    pub tune_rd_skip_min_free: Option<u32>,

    pub tune_rd_skip_fast_t: Option<f64>,

    pub bframes: u32,

    pub bframe_qp_offset: i32,

    pub aq_strength: f64,

    pub bframes_adaptive: bool,

    pub b_pyramid: bool,

    pub i_qp_offset: i32,

    pub cabac: bool,

    pub weightp: bool,

    pub cabac_init_idc: u32,

    pub cabac_lambda_scale: f64,

    pub tune_lme_hi: Option<f64>,

    pub tune_lme_tex_thresh: Option<i64>,

    pub tune_lme_motion_thresh: Option<f64>,

    pub tune_lme_q: Option<f64>,

    pub cabac_dz_div: i64,

    pub cabac_rdoq: f64,

    pub cabac_rdoq_p: f64,

    pub cabac_rdoq_b: f64,

    pub tune_sub8x8_split: bool,

    pub tune_sub8_rd: bool,

    pub tune_intra_rd: bool,

    pub tune_shape_rd: bool,

    pub tune_rd_lambda_mb: bool,

    pub transform_8x8: bool,

    pub sub_8x8: Option<bool>,

    pub me_wide: Option<bool>,

    pub mbtree: bool,

    pub mbtree_spread_min: f64,

    pub mbtree_strength: f64,

    pub mbtree_lookahead: LookaheadMode,
}

fn legacy_cavlc() -> bool {
    rusty_h264_common::cached_knob!(
        bool,
        rusty_h264_common::knob("RUSTY_H264_LEGACY_CAVLC").is_some()
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryEstimate {
    pub per_ref_frame: usize,

    pub ref_frames: usize,

    pub mb_arrays: usize,

    pub hpel_cache: usize,

    pub scratch: usize,

    pub total: usize,
}

impl EncoderConfig {
    pub fn baseline(width: usize, height: usize) -> Self {
        let mut cfg = Self::defaults(width, height);
        cfg.profile = Profile::ConstrainedBaseline;
        cfg.chroma = ChromaFormat::Yuv420;
        cfg.cabac = false;
        cfg.transform_8x8 = false;

        cfg.weightp = false;
        cfg.bframes = 0;
        cfg.num_ref_frames = 1;
        cfg.preset = Preset::Fast;
        cfg.lookahead = 0;
        cfg.scenecut = 0;

        cfg.mbtree = false;
        cfg
    }

    pub fn memory_estimate(&self) -> MemoryEstimate {
        let (mb_w, mb_h) = (self.mb_width(), self.mb_height());
        let mbs = mb_w * mb_h;
        let (cw, ch) = (mb_w * 16, mb_h * 16);
        let planes = cw * ch + 2 * (mb_w * 8) * (mb_h * 8);

        let motion = mbs * 16 * (8 + 4);
        let per_ref_frame = planes + motion;
        let ref_frames = self.num_ref_frames.max(1) as usize;
        let hpel_cache = if self.preset == Preset::Fast {
            0
        } else {
            let pad = rusty_h264_common::inter::HPEL_PAD_DEFAULT;
            ref_frames * 4 * (cw + 2 * pad) * (ch + 2 * pad)
        };

        let mb_arrays = planes + mbs * 16 + 2 * mbs * 4 + mbs * 128;
        let frame_bytes = self.width * self.height * 3 / 2;
        let lookahead_frames = if self.mbtree && self.bframes == 0 && self.bitrate == 0 {
            self.lookahead.max(1) as usize
        } else {
            0
        };
        let retained = lookahead_frames
            + usize::from(self.scenecut > 0)
            + usize::from(self.aq_strength > 0.0 && self.gop_size > 1);
        let scratch = (self.width * self.height / 2 + 4096)
            + self.width * self.height / 4
            + retained * frame_bytes
            + 16 * 1024;
        let total = ref_frames * per_ref_frame + hpel_cache + mb_arrays + scratch;
        MemoryEstimate {
            per_ref_frame,
            ref_frames,
            mb_arrays,
            hpel_cache,
            scratch,
            total,
        }
    }

    pub fn new(width: usize, height: usize) -> Self {
        if legacy_cavlc() {
            return Self::baseline(width, height);
        }
        Self::defaults(width, height)
    }

    fn defaults(width: usize, height: usize) -> Self {
        Self {
            width,
            height,

            profile: Profile::High,
            chroma: ChromaFormat::Yuv420,
            level_idc: 30,
            qp: 26,

            gop_size: 250,
            min_keyint: 25,
            scenecut: 40,
            lookahead: 40,
            bitrate: 0,
            crf: None,
            framerate: 30.0,

            num_ref_frames: 3,
            preset: Preset::Fast,
            tune_skip_accel_check: true,
            coded_path_v2: false,
            tune_lambda_scale: 1.0,
            tune_intra_penalty: 24.0,
            tune_satd_q: 0.5,
            tune_subpel: false,
            tune_me_snap: true,
            tune_me_subpel_iter: true,
            tune_greedy_skip: true,
            tune_greedy_skip_min_free: None,
            tune_bskip_rd: Some(48.0),
            tune_bskip_busy_pct: None,
            tune_bskip_dirwin_pct: None,
            tune_b_split: true,
            tune_rd_skip: false,
            tune_rd_skip_min_free: None,
            tune_rd_skip_fast_t: None,
            aq_strength: 1.0,
            bframes: 0,
            bframe_qp_offset: 3,
            bframes_adaptive: false,
            b_pyramid: true,

            i_qp_offset: -3,
            cabac: true,
            weightp: true,
            cabac_init_idc: 0,
            cabac_lambda_scale: 1.25,
            tune_lme_hi: Some(1.6),
            tune_lme_tex_thresh: None,
            tune_lme_motion_thresh: Some(20.0),
            tune_lme_q: None,
            cabac_dz_div: 0,
            cabac_rdoq: 8.0,

            cabac_rdoq_p: 32.0,

            cabac_rdoq_b: 32.0,

            tune_sub8x8_split: true,
            tune_sub8_rd: true,

            tune_intra_rd: true,
            tune_shape_rd: true,
            tune_rd_lambda_mb: false,

            transform_8x8: true,
            sub_8x8: None,
            me_wide: None,
            mbtree: true,

            mbtree_spread_min: 0.0,
            mbtree_strength: 0.9,
            mbtree_lookahead: LookaheadMode::HalfRes,
        }
    }

    pub fn mb_width(&self) -> usize {
        self.width.div_ceil(16)
    }

    pub fn mb_height(&self) -> usize {
        self.height.div_ceil(16)
    }
}
