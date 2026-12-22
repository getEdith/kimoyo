#[allow(unused_imports)]
use rusty_h264_common::fmath::{F32Ext as _, F64Ext as _};

fn qstep(qp: u8) -> f64 {
    crate::tools::media::h264_encoder::fastmath::qstep_qp(qp)
}

const QCOMP: f64 = 0.6;
const LOWEST_QP: f64 = 10.0;
const HIGHEST_QP: f64 = 51.0;
const REPAY_SECONDS: (f64, f64) = (0.3, 5.0);
const TOLERATED_SHARE: f64 = 0.04;
const FULL_QUALITY_BITS_PER_PIXEL: f64 = 0.036;
const FULL_QUALITY_SECONDS: f64 = 5.0;
const QP_PER_HALVING: f64 = 5.0;
const SKIPPED_BITS_PER_PIXEL: f64 = 0.0006;
const REFINE_STEP: f64 = 6.0;
const STILL_ERROR_PER_STEP: f64 = 1.0;
const STILL_JUMP: f64 = 8.0;
const STILL_GOAL_QP: f64 = 14.0;
const STILL_SPARE_SHARE: f64 = 0.6;
const FIRST_B_SHARE: f64 = 0.5;
const B_SHARE_LIMIT: f64 = 4.0;

#[derive(Debug, Clone)]
pub struct RateControl {
    target_per_frame: f64,

    buffer_size: f64,

    fullness: f64,

    base_qp: f64,
    qp_min: f64,
    qp_max: f64,

    k_p: f64,
    k_i: f64,

    avg_c_p: f64,
    avg_c_i: f64,

    last_qp: f64,

    frames_per_second: f64,
    frames: Option<f64>,
    frames_left: f64,
    pixels: f64,
    skipped_bits: f64,
    coded_bits: f64,
    coded_qp: f64,
    skipped: bool,
    b_frames: f64,
    b_share: f64,
    anchor_bits: f64,
}

impl RateControl {
    pub fn new(bitrate: u32, framerate: f32, qp: u8, pixels: usize, frames: Option<usize>) -> Self {
        let bitrate = bitrate as f64;
        let framerate = (framerate as f64).max(1.0);
        let target_per_frame = bitrate / framerate;
        let buffer_size = bitrate.max(target_per_frame * 2.0);
        let seconds = frames.map_or(FULL_QUALITY_SECONDS, |frames| {
            (frames as f64 / framerate).min(FULL_QUALITY_SECONDS)
        });
        let density = target_per_frame / pixels as f64 * seconds / FULL_QUALITY_SECONDS;
        let thrift = QP_PER_HALVING
            * rusty_h264_common::fmath::log2(FULL_QUALITY_BITS_PER_PIXEL / density).max(0.0);
        let first_qp = (f64::from(qp) + thrift).min(HIGHEST_QP);
        RateControl {
            target_per_frame,
            buffer_size,
            fullness: buffer_size * 0.5,
            base_qp: first_qp,
            qp_min: LOWEST_QP,
            qp_max: HIGHEST_QP,
            k_p: 0.0,
            k_i: 0.0,
            avg_c_p: 0.0,
            avg_c_i: 0.0,
            last_qp: first_qp,
            frames_per_second: framerate,
            frames: frames.map(|frames| frames as f64),
            frames_left: frames.unwrap_or(0) as f64,
            pixels: pixels as f64,
            skipped_bits: pixels as f64 * SKIPPED_BITS_PER_PIXEL,
            coded_bits: 0.0,
            coded_qp: first_qp,
            skipped: false,
            b_frames: 0.0,
            b_share: FIRST_B_SHARE,
            anchor_bits: 0.0,
        }
    }

    pub fn expect_b_frames(&mut self, count: usize) {
        self.b_frames = count as f64;
    }

    pub fn pick_qp(&self, is_idr: bool, complexity: f64) -> u8 {
        if !is_idr && self.can_sharpen(complexity) {
            return rusty_h264_common::fmath::round((self.coded_qp - STILL_JUMP).max(STILL_GOAL_QP))
                as u8;
        }
        let deviation = self.fullness - self.buffer_size * 0.5;
        let (deviation, frames_to_correct) = if deviation > 0.0 {
            self.repayment(deviation)
        } else {
            (
                deviation,
                (self.buffer_size / self.target_per_frame).max(4.0),
            )
        };
        let buf_target = (self.target_per_frame - deviation / frames_to_correct)
            .max(self.target_per_frame * 0.2)
            * (1.0 + self.b_frames)
            / (1.0 + self.b_frames * self.b_share);

        let avg = if is_idr { self.avg_c_i } else { self.avg_c_p };
        let budget = if avg > 0.0 {
            buf_target * rusty_h264_common::fmath::powf((complexity / avg).clamp(0.25, 4.0), QCOMP)
        } else {
            buf_target
        };

        let k = if is_idr { self.k_i } else { self.k_p };
        let qp = if k <= 0.0 {
            self.base_qp + (deviation / self.buffer_size).min(0.5) * 8.0
                - if is_idr { 2.0 } else { 0.0 }
        } else {
            4.0 + 6.0 * rusty_h264_common::fmath::log2(k * complexity / budget)
        };

        let qp = if self.skipped && !is_idr {
            qp.max(self.coded_qp - REFINE_STEP)
        } else {
            qp
        };
        rusty_h264_common::fmath::round(
            qp.clamp(self.last_qp - 6.0, self.last_qp + 6.0)
                .clamp(self.qp_min, self.qp_max),
        ) as u8
    }

    pub fn update(&mut self, is_idr: bool, bits: usize, qp: u8, complexity: f64) {
        self.skipped = !is_idr && (bits as f64) < self.skipped_bits;
        self.last_qp = qp as f64;
        self.anchor_bits = bits as f64;
        if self.skipped {
            self.charge(bits);
            return;
        }
        self.coded_qp = qp as f64;
        self.coded_bits = bits as f64;
        let k_new = bits as f64 * qstep(qp) / complexity.max(1.0);
        let ema = |old: f64, new: f64| {
            if old <= 0.0 {
                new
            } else {
                0.5 * old + 0.5 * new
            }
        };
        if is_idr {
            self.k_i = ema(self.k_i, k_new);
            self.avg_c_i = ema(self.avg_c_i, complexity);
        } else {
            self.k_p = ema(self.k_p, k_new);
            self.avg_c_p = ema(self.avg_c_p, complexity);
        }

        self.charge(bits);
    }

    pub fn update_b(&mut self, bits: usize) {
        let share = bits as f64 / self.anchor_bits.max(self.skipped_bits);
        self.b_share = 0.75 * self.b_share + 0.25 * share.min(B_SHARE_LIMIT);
        self.charge(bits);
    }

    fn can_sharpen(&self, complexity: f64) -> bool {
        let still = complexity / self.pixels < STILL_ERROR_PER_STEP * qstep(self.coded_qp as u8);
        let frames_left = self
            .frames
            .map_or(REPAY_SECONDS.1 * self.frames_per_second, |_| {
                self.frames_left
            });
        let spare =
            frames_left * self.target_per_frame - (self.fullness - self.buffer_size * 0.5).max(0.0);
        self.skipped
            && still
            && self.coded_qp > STILL_GOAL_QP
            && self.coded_bits < spare * STILL_SPARE_SHARE
    }

    fn repayment(&self, debt: f64) -> (f64, f64) {
        let (least, most) = REPAY_SECONDS;
        let (least, most) = (
            least * self.frames_per_second,
            most * self.frames_per_second,
        );
        self.frames.map_or((debt, most), |frames| {
            let tolerated = frames * self.target_per_frame * TOLERATED_SHARE;
            (
                (debt - tolerated).max(0.0),
                (self.frames_left / 2.0).clamp(least, most),
            )
        })
    }

    fn charge(&mut self, bits: usize) {
        self.frames_left = (self.frames_left - 1.0).max(0.0);
        self.fullness = (self.fullness + bits as f64 - self.target_per_frame).max(0.0);
    }
}

const CRF_SLOPE: f64 = 1.87;
const CRF_REFERENCE: f64 = 0.68;
const CRF_SMOOTHING: f64 = 0.8;

#[derive(Debug, Clone)]
pub struct CrfControl {
    rate_factor: f64,
    complexity: f64,
}

impl CrfControl {
    pub fn new(rate_factor: f64) -> Self {
        CrfControl {
            rate_factor,
            complexity: 0.0,
        }
    }

    pub fn pick_qp(&self, is_idr: bool, i_qp_offset: i32) -> u8 {
        let mut qp = self.rate_factor;
        if self.complexity > 0.0 {
            qp += (CRF_SLOPE * rusty_h264_common::fmath::log2(self.complexity / CRF_REFERENCE))
                .max(0.0);
        }
        if is_idr {
            qp += f64::from(i_qp_offset);
        }
        rusty_h264_common::fmath::round(qp.clamp(0.0, 51.0)) as u8
    }

    pub fn update(&mut self, is_idr: bool, bits: usize, qp: u8, pixels: usize) {
        if is_idr {
            return;
        }
        let measured = bits as f64 * qstep(qp) / pixels.max(1) as f64;
        self.complexity = if self.complexity <= 0.0 {
            measured
        } else {
            CRF_SMOOTHING * self.complexity + (1.0 - CRF_SMOOTHING) * measured
        };
    }
}
