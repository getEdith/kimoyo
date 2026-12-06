use crate::registry::Tool;

mod backgrounds;
pub mod code;
mod codes;
mod colors;
mod font;
mod icons;
mod mockup;
#[cfg(test)]
mod property_tests;
pub mod render;
mod social;
mod svg;

pub fn tools() -> Vec<Tool> {
    let mut tools = Vec::new();
    tools.extend(codes::tools());
    tools.extend(svg::tools());
    tools.extend(icons::tools());
    tools.extend(social::tools());
    tools.extend(code::tools());
    tools.extend(mockup::tools());
    tools.extend(colors::tools());
    tools.extend(backgrounds::tools());
    tools.extend(font::tools());
    tools
}
