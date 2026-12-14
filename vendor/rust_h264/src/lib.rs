/*!
rust_h264 0.6.1, https://github.com/roticv/rust_h264
Copyright (c) the rust_h264 authors.
Licensed under either of the Apache License, Version 2.0 (LICENSE-APACHE) or the
MIT license (LICENSE-MIT), at your option.
Vendored into Kimoyo: comments, tests and optional features removed; 4:4:4 chroma
and transform-bypass (lossless) decoding added from ITU-T Rec. H.264.
*/

#![cfg_attr(not(feature = "std"), no_std)]

#[macro_use]
extern crate alloc;

#[allow(dead_code)]
mod bitstream;
mod cabac;
mod cabac_tables;
mod cavlc;
mod chroma;
#[allow(dead_code)]
mod deblock;
mod decode_cabac;
mod decode_cavlc;
pub mod decoder;
#[allow(dead_code)]
mod dpb;
pub mod error;
mod inter_pred;
mod intra_pred;
mod mv_pred;
pub mod nal;
mod neighbor;
mod once;
mod picture_sync;
mod pixel;
mod plane;
#[allow(dead_code)]
mod pps;

#[allow(dead_code)]
mod residual;
#[allow(dead_code)]
mod sei;
mod simd;
#[cfg(feature = "std")]
pub mod threading;

#[allow(dead_code)]
mod slice;

mod slice_context;

#[allow(dead_code)]
mod sps;
