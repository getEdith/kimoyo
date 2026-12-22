use crate::registry::Tool;
use crate::spec::{Param, file, files};

mod animate;
mod animation;
mod avif_meta;
pub(crate) mod budget;
mod captions;
mod carry;
mod common;
mod compose;
mod convert;
mod filters;
mod formats;
mod geometry;
mod gps;
mod keying;
mod meta;
mod pixel;
mod psd;
pub(crate) mod text_draw;
mod trim;
mod upscale;
mod vector;

#[cfg(test)]
pub mod edge_tests;
#[cfg(test)]
mod format_tests;
#[cfg(test)]
mod polish_tests;
#[cfg(test)]
mod property_tests;
#[cfg(test)]
mod tests;

pub use common::{
    Encoding, Format, READABLE, decode_bytes, decoder_for, encode, load, parallel, parse_color,
    sniff,
};

pub const INPUT: Param = file("input", "Image file").pos();
pub const INPUTS: Param = files("input", "One or more image files").pos();

pub fn tools() -> Vec<Tool> {
    let mut tools = Vec::new();
    tools.extend(convert::tools());
    tools.extend(meta::tools());
    tools.extend(geometry::tools());
    tools.extend(upscale::tools());
    tools.extend(filters::tools());
    tools.extend(pixel::tools());
    tools.extend(captions::tools());
    tools.extend(compose::tools());
    tools.extend(animate::tools());
    tools.extend(keying::tools());
    tools.extend(vector::tools());
    tools
}
