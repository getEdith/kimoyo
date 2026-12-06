use crate::registry::Tool;

mod calc;
mod data;
mod dev;
mod files;
mod image;
mod media;
mod pdf;
mod security;
mod text;

pub fn all() -> Vec<Tool> {
    let mut tools = Vec::new();
    tools.extend(text::tools());
    tools.extend(dev::tools());
    tools.extend(data::tools());
    tools.extend(image::tools());
    tools.extend(pdf::tools());
    tools.extend(media::tools());
    tools.extend(files::tools());
    tools.extend(security::tools());
    tools.extend(calc::tools());
    tools
}
