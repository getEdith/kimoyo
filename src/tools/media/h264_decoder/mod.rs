/*!
rust_h264 0.6.1, https://github.com/roticv/rust_h264
Copyright (c) the rust_h264 authors.
Licensed under either of the Apache License, Version 2.0 (LICENSE-APACHE) or the
MIT license (LICENSE-MIT), at your option.
Vendored into Kimoyo: comments, tests and optional features removed; 4:4:4 chroma
and transform-bypass (lossless) decoding added from ITU-T Rec. H.264.
*/

#![allow(
    dead_code,
    rust_2018_idioms,
    clippy::all,
    clippy::pedantic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

mod bitstream;
mod cabac;
mod cabac_tables;
mod cavlc;
mod chroma;
mod deblock;
mod decode_cabac;
mod decode_cavlc;
pub mod decoder;
mod dpb;
pub mod error;
mod inter_pred;
mod intra_pred;
mod mv_pred;
pub mod nal;
mod neighbor;
mod pixel;
mod plane;
mod pps;
mod residual;
mod sei;
#[expect(
    unsafe_code,
    reason = "SIMD intrinsics for interpolation, averaging and deblocking; every other module stays safe"
)]
#[allow(unsafe_op_in_unsafe_fn)]
mod simd;
#[cfg(test)]
mod simd_tests;
mod slice;
mod slice_context;
pub mod sps;
