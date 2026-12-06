use crate::registry::Tool;

mod calc;
mod data;
mod design;
mod dev;
#[cfg(test)]
pub mod example_tests;
mod files;
pub mod fonts;
mod image;
mod media;
mod pdf;
mod security;
mod style;
mod text;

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
    tools.extend(security::tools());
    tools.extend(calc::tools());
    tools.extend(style::tools());
    tools
}
