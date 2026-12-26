use crate::registry::Tool;

mod calc;
mod clock;
mod data;
mod design;
mod dev;
#[cfg(test)]
pub mod example_tests;
mod files;
pub mod fonts;
pub(crate) mod image;
pub(crate) mod media;
mod pdf;
pub mod preview;
mod rtf;
mod security;
mod style;
mod term;
mod text;
mod text_compare;
mod thumbnail;
#[cfg(test)]
mod thumbnail_tests;
mod web;

pub fn all() -> Vec<Tool> {
    let mut tools = Vec::new();
    tools.extend(text::tools());
    tools.extend(dev::tools());
    tools.extend(data::tools());
    tools.extend(image::tools());
    tools.extend(design::tools());
    tools.extend(pdf::tools());
    tools.extend(media::tools());
    tools.extend(files::tools());
    tools.extend(thumbnail::tools());
    tools.extend(security::tools());
    tools.extend(calc::tools());
    tools.extend(clock::tools());
    tools.extend(style::tools());
    tools.extend(term::tools());
    tools.extend(web::tools());
    tools
}

pub const MAX_DECODE_BYTES: u64 = 1 << 30;

pub fn guard_decoder(decoder: &mut impl ::image::ImageDecoder, label: &str) -> anyhow::Result<()> {
    let (width, height) = decoder.dimensions();
    if decoder.total_bytes() > MAX_DECODE_BYTES {
        return Err(crate::spec::unsupported(format!(
            "{label} is {width}x{height} pixels, which needs more than {} MB to decode",
            MAX_DECODE_BYTES / 1024 / 1024
        )));
    }
    let mut limits = ::image::Limits::default();
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    decoder
        .set_limits(limits)
        .map_err(|error| crate::spec::unsupported(format!("{label}: {error}")))
}
