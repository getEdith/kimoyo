mod analyze;
mod common;
mod decode;
mod dsp;
mod edit;
mod encode;
mod generate;
mod mp4;
#[cfg(test)]
mod tests;
pub(crate) mod video;

use crate::registry::Tool;

pub fn tools() -> Vec<Tool> {
    let mut tools = Vec::new();
    tools.extend(analyze::tools());
    tools.extend(edit::tools());
    tools.extend(generate::tools());
    tools.extend(video::tools());
    tools
}
