use crate::registry::Tool;
use crate::spec::{Param, file, files};

mod animate;
mod animation;
#[cfg(target_os = "macos")]
mod apple_vision;
mod avif;
mod avif_color;
mod avif_meta;
pub(crate) mod budget;
mod captions;
mod carry;
mod common;
mod compose;
mod convert;
mod edit;
mod filters;
mod formats;
mod geometry;
mod gps;
mod keying;
mod meta;
mod pixel;
pub(crate) mod profile;
mod psd;
pub(crate) mod text_draw;
mod trim;
pub(crate) mod typeset;
mod upscale;
mod vector;
pub(crate) mod vision;

#[cfg(test)]
mod avif_color_tests;
#[cfg(test)]
pub mod edge_tests;
#[cfg(test)]
mod format_tests;
#[cfg(test)]
mod polish_tests;
#[cfg(test)]
pub mod profile_tests;
#[cfg(test)]
mod property_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod vision_tests;

pub use common::{
    Encoding, Format, READABLE, decoder_for, encode, load, load_in, parallel, parse_color,
    save_png, sniff,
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
    tools.extend(edit::tools());
    tools.extend(vision::tools());
    tools
}
