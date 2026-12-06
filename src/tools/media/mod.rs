mod analyze;
mod arrange;
mod avi;
#[cfg(test)]
mod codec_tests;
mod common;
mod copy;
mod decode;
mod detect;
mod dsp;
mod edit;
mod encode;
mod filter;
mod frames;
mod generate;
mod h264;
#[cfg(test)]
mod h264_tests;
mod lossy;
mod mp4;
mod reencode;
mod tags;
#[cfg(test)]
mod tests;
pub(crate) mod video;

use crate::registry::Tool;

#[cfg(test)]
pub(crate) use h264_tests::fixture as h264_fixture;

pub fn tools() -> Vec<Tool> {
    let mut tools = Vec::new();
    tools.extend(analyze::tools());
    tools.extend(arrange::tools());
    tools.extend(detect::tools());
    tools.extend(edit::tools());
    tools.extend(filter::tools());
    tools.extend(frames::tools());
    tools.extend(generate::tools());
    tools.extend(reencode::tools());
    tools.extend(tags::tools());
    tools.extend(video::tools());
    tools
}
