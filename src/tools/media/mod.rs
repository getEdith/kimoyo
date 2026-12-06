mod analyze;
mod arrange;
mod common;
mod decode;
mod detect;
mod dsp;
mod edit;
mod encode;
mod filter;
mod generate;
mod mp4;
#[cfg(test)]
mod tests;
pub(crate) mod video;

use crate::registry::Tool;

pub fn tools() -> Vec<Tool> {
    let mut tools = Vec::new();
    tools.extend(analyze::tools());
    tools.extend(arrange::tools());
    tools.extend(detect::tools());
    tools.extend(edit::tools());
    tools.extend(filter::tools());
    tools.extend(generate::tools());
    tools.extend(video::tools());
    tools
}
