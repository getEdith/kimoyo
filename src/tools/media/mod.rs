mod aac;
mod ac3;
mod alac;
mod amr;
mod analyze;
mod annotation_layer;
mod annotation_raster;
#[cfg(any(test, not(target_os = "macos")))]
mod annotation_raster_fallback;
#[cfg(target_os = "macos")]
mod annotation_raster_mac;
mod ape;
mod arrange;
mod av1_encoder;
mod avc_colour;
mod avi;
mod avi_movie;
mod avi_out;
mod backdrop_layer;
#[cfg(test)]
mod backdrop_parity_tests;
mod black_bars;
mod camera_layer;
#[cfg(test)]
mod camera_parity_tests;
mod captions;
mod channel_order;
mod clip_effects;
mod codec_table;
#[cfg(test)]
mod codec_tests;
mod codecs;
#[cfg(test)]
mod colour_tags_tests;
#[cfg(test)]
mod combos_parity_tests;
pub(crate) use codecs::av1_trouble;
mod common;
mod copy;
#[cfg(target_os = "macos")]
mod core_image;
mod cursor_layer;
#[cfg(test)]
mod cursor_parity_tests;
mod decode;
mod demux;
mod denoise;
mod detect;
mod dsp;
mod dts;
mod dv;
mod dv_movie;
#[cfg(test)]
mod dv_tests;
mod edit;
mod elementary;
mod encode;
#[cfg(test)]
mod ffv1_tests;
mod filter;
mod flv_movie;
#[cfg(test)]
mod format_tests;
mod frame_encoder;
mod frames;
mod generate;
#[cfg(target_os = "macos")]
mod gif_image_io;
mod gif_movie;
mod gif_palette;
#[cfg(test)]
mod gif_parity_tests;
mod gif_writer;
mod grade;
#[cfg(test)]
mod grading_parity_tests;
mod h264;
mod h264_decoder;
mod h264_encoder;
#[cfg(test)]
mod h264_rate_tests;
#[cfg(test)]
mod h264_tests;
mod h265_decoder;
#[cfg(test)]
mod hdr_parity_tests;
#[cfg(test)]
mod hevc_tests;
mod ima4;
#[cfg(test)]
mod large_screen_parity_tests;
mod leveler;
mod light;
mod linear;
mod lossless;
#[cfg(test)]
mod lossless_tests;
mod lossy;
mod loudness;
mod matroska_out;
mod media_reader;
mod mjpeg;
mod mkv;
mod mkv_writer;
mod mp4;
mod mpeg4;
#[cfg(test)]
mod mpeg4_tests;
#[cfg(test)]
mod mpeg_container_tests;
mod mpeg_frames;
mod mpeg_movie;
mod mpegps;
mod mpegts;
#[cfg(test)]
mod multichannel_tests;
mod mux;
mod ogg_movie;
#[cfg(test)]
mod old_quicktime_tests;
mod out_codec;
#[cfg(test)]
mod out_codec_tests;
mod overlay;
#[cfg(test)]
mod parity_support;
#[cfg(test)]
mod peaks_tests;
#[cfg(test)]
mod phone_tests;
mod picture_format;
#[cfg(test)]
mod picture_profile_tests;
mod planar;
#[cfg(unix)]
pub(crate) mod preview;
#[cfg(target_os = "macos")]
mod preview_audio;
#[cfg(all(unix, not(target_os = "macos")))]
mod preview_no_audio;
#[cfg(test)]
mod probe_tests;
mod recode;
mod reencode;
mod remux;
mod repair;
#[cfg(test)]
mod repair_tests;
mod retime;
mod retro;
#[cfg(test)]
mod retro_tests;
mod salvage;
mod sequence;
#[cfg(test)]
mod skip_tests;
mod slideshow;
mod soundtrack;
mod source_colors;
#[cfg(test)]
mod source_colors_tests;
#[cfg(test)]
mod source_matrix_parity_tests;
mod spare;
mod speed_audio;
#[cfg(test)]
mod speed_audio_parity_tests;
mod stabilize;
#[cfg(target_os = "macos")]
mod studio_sdr;
#[cfg(test)]
mod studio_tests;
mod synth;
mod tags;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod text_parity_tests;
#[cfg(test)]
mod theora_tests;
#[cfg(test)]
mod thread_count_tests;
#[cfg(target_os = "macos")]
mod time_pitch;
mod timeline;
#[cfg(test)]
mod timeline_export_tests;
mod timeline_gif;
#[cfg(test)]
mod timeline_layers_tests;
mod timeline_sound;
#[cfg(test)]
mod timeline_sound_tests;
#[cfg(test)]
mod timeline_timing_tests;
mod tonemap;
mod transition_layer;
#[cfg(test)]
mod transition_parity_tests;
#[cfg(test)]
mod truncated_tests;
#[cfg(test)]
mod uncompressed_tests;
pub(crate) mod video;
mod video_denoise;
#[cfg(target_os = "macos")]
mod videotoolbox;
#[cfg(target_os = "macos")]
mod vt_decode;
#[cfg(test)]
mod vt_decode_tests;
#[cfg(target_os = "macos")]
mod vt_transfer;
mod waveform;
mod wide_ops;
mod wide_picture;
#[cfg(test)]
mod wide_picture_tests;
mod zoom;
#[cfg(test)]
mod zoom_parity_tests;
#[cfg(test)]
mod zoom_tests;

use crate::registry::Tool;
pub use analyze::waveform_image;
pub use common::same_file;
pub use decode::has_audio;
pub use demux::has_video;
pub use frames::poster;
pub use linear::video_gamma_to_linear;

#[cfg(test)]
pub(crate) use h264_tests::fixture as h264_fixture;

pub fn tools() -> Vec<Tool> {
    let mut tools = Vec::new();
    tools.extend(analyze::tools());
    tools.extend(captions::tools());
    tools.extend(arrange::tools());
    tools.extend(denoise::tools());
    tools.extend(detect::tools());
    tools.extend(edit::tools());
    tools.extend(filter::tools());
    tools.extend(frames::tools());
    tools.extend(generate::tools());
    tools.extend(reencode::tools());
    tools.extend(video_denoise::tools());
    tools.extend(retime::tools());
    tools.extend(mux::tools());
    tools.extend(sequence::tools());
    tools.extend(slideshow::tools());
    tools.extend(soundtrack::tools());
    tools.extend(stabilize::tools());
    tools.extend(tags::tools());
    tools.extend(timeline::tools());
    tools.extend(video::tools());
    tools.extend(remux::tools());
    tools.extend(repair::tools());
    tools
}
