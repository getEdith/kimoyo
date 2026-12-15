#[allow(unused_imports)]
use rusty_h264_common::fmath::{F32Ext as _, F64Ext as _};
#[allow(unused_imports)]
use rusty_h264_common::once::OnceLock;

pub(crate) fn polytier_on() -> bool {
    crate::tools::media::h264_encoder::knob("RFF_POLYTIER")
        .map(|v| v != "0")
        .unwrap_or(true)
}

pub(crate) fn lambda_qp(qp: u8) -> f64 {
    static TAB: OnceLock<[f64; 256]> = OnceLock::new();
    TAB.get_or_init(|| {
        core::array::from_fn(|q| rusty_h264_common::fmath::powf(2f64, (q as f64 - 12.0) / 3.0))
    })[qp as usize]
}

pub(crate) fn qstep_qp(qp: u8) -> f64 {
    static TAB: OnceLock<[f64; 256]> = OnceLock::new();
    TAB.get_or_init(|| {
        core::array::from_fn(|q| 0.625 * rusty_h264_common::fmath::powf(2f64, q as f64 / 6.0))
    })[qp as usize]
}

pub(crate) fn log2_poly(x: f64) -> f64 {
    let bits = x.to_bits();
    let mut e = ((bits >> 52) & 0x7ff) as i64 - 1023;
    let mut m = f64::from_bits((bits & 0x000f_ffff_ffff_ffff) | 0x3ff0_0000_0000_0000);
    if m > core::f64::consts::SQRT_2 {
        m *= 0.5;
        e += 1;
    }
    let s = (m - 1.0) / (m + 1.0);
    let s2 = s * s;

    const TWO_OVER_LN2: f64 = 2.0 / core::f64::consts::LN_2;
    let p = 1.0
        + s2 * (1.0 / 3.0
            + s2 * (1.0 / 5.0
                + s2 * (1.0 / 7.0 + s2 * (1.0 / 9.0 + s2 * (1.0 / 11.0 + s2 * (1.0 / 13.0))))));
    e as f64 + TWO_OVER_LN2 * s * p
}

const MAGIC_F64: f64 = 6_755_399_441_055_744.0;

pub(crate) fn round_ties_even_fast(x: f64) -> f64 {
    (x + MAGIC_F64) - MAGIC_F64
}
