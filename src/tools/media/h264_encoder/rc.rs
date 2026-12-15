#[allow(unused_imports)]
use rusty_h264_common::fmath::{F32Ext as _, F64Ext as _};

fn qstep(qp: u8) -> f64 {
    crate::tools::media::h264_encoder::fastmath::qstep_qp(qp)
}

const QCOMP: f64 = 0.6;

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
}

impl RateControl {
    pub fn new(bitrate: u32, framerate: f32, qp: u8) -> Self {
        let bitrate = bitrate as f64;
        let framerate = (framerate as f64).max(1.0);
        let target_per_frame = bitrate / framerate;
        let buffer_size = bitrate.max(target_per_frame * 2.0);
        RateControl {
            target_per_frame,
            buffer_size,
            fullness: buffer_size * 0.5,
            base_qp: qp as f64,
            qp_min: (qp as f64 - 18.0).max(10.0),
            qp_max: (qp as f64 + 18.0).min(51.0),
            k_p: 0.0,
            k_i: 0.0,
            avg_c_p: 0.0,
            avg_c_i: 0.0,
            last_qp: qp as f64,
        }
    }

    pub fn pick_qp(&self, is_idr: bool, complexity: f64) -> u8 {
        let deviation = self.fullness - self.buffer_size * 0.5;
        let frames_to_correct = (self.buffer_size / self.target_per_frame).max(4.0);
        let buf_target = (self.target_per_frame - deviation / frames_to_correct)
            .max(self.target_per_frame * 0.2);

        let avg = if is_idr { self.avg_c_i } else { self.avg_c_p };
        let budget = if avg > 0.0 {
            buf_target * rusty_h264_common::fmath::powf((complexity / avg).clamp(0.25, 4.0), QCOMP)
        } else {
            buf_target
        };

        let k = if is_idr { self.k_i } else { self.k_p };
        let qp = if k <= 0.0 {
            self.base_qp + deviation / self.buffer_size * 8.0 - if is_idr { 2.0 } else { 0.0 }
        } else {
            4.0 + 6.0 * rusty_h264_common::fmath::log2(k * complexity / budget)
        };

        rusty_h264_common::fmath::round(
            qp.clamp(self.last_qp - 6.0, self.last_qp + 6.0)
                .clamp(self.qp_min, self.qp_max),
        ) as u8
    }

    pub fn update(&mut self, is_idr: bool, bits: usize, qp: u8, complexity: f64) {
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

        self.fullness =
            (self.fullness + bits as f64 - self.target_per_frame).clamp(0.0, self.buffer_size);
        self.last_qp = qp as f64;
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
