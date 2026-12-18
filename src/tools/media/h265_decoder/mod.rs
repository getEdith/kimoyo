/*!
rust_h265 0.4.1, https://github.com/roticv/rust_h265
Copyright (c) the rust_h265 authors.
Licensed under either of the Apache License, Version 2.0 (LICENSE-APACHE) or the
MIT license (LICENSE-MIT), at your option.
Vendored into Kimoyo: comments and tests removed; 4:2:2 chroma decoding added from
ITU-T Rec. H.265.
*/

#![allow(
    dead_code,
    unsafe_code,
    rust_2018_idioms,
    clippy::all,
    clippy::pedantic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

#[allow(dead_code)]
mod bitstream;
#[allow(dead_code)]
mod cabac;
#[allow(dead_code)]
mod cabac_tables;
#[allow(dead_code)]
mod cu_tree;
#[allow(dead_code)]
mod deblock;
#[allow(dead_code)]
mod inter_pred;
#[allow(dead_code)]
mod intra_pred;
#[allow(dead_code)]
mod inverse_transform;
mod output;
mod parallel;
#[allow(dead_code)]
pub(crate) mod pixel;
#[allow(dead_code)]
mod pps;
#[allow(dead_code)]
mod profile_tier_level;
#[allow(dead_code)]
mod residual_coding;
mod rowfilter;
#[allow(dead_code)]
mod sao;
#[allow(dead_code)]
mod scaling_list;
#[allow(dead_code)]
mod shared;
#[allow(dead_code)]
mod slice;
#[allow(dead_code)]
mod sps;
#[allow(dead_code)]
mod vps;
mod wavefront;

#[allow(dead_code)]
pub(crate) mod dpb;

pub mod decoder;
pub mod error;
pub mod nal;

pub use decoder::{Decoder, Frame};
pub use error::DecodeError;
pub use nal::{NalUnit, NalUnitType, parse_annex_b, parse_hvcc, parse_nal};
pub use pixel::PixelData;
pub use sps::parse_sps;
