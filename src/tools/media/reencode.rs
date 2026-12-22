use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use serde_json::{Value, json};

use super::codec_table::{containers, decoders};
use super::common::{check_output_ext, invalid, same_file};
use super::frames::{VIDEO, collect_animation, write_gif, write_webp};
use super::h264::{
    self, Clip, Color, Frames, Parts, Picture, SIDE_MAX, Settings, audio_tracks, encode_segment,
    write_movie,
};
use super::out_codec::{BIT_DEPTH, Codec, PRORES_PROFILE, eight_bit_only, narrowed};
use super::video_denoise::Denoiser;
use super::wide_ops::{Op, Ops, Planar};
use super::wide_picture::Image;
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Param, choice, flag, float, int, out};
use crate::{aliases, examples, params};

const VIDEO_OUTS: [&str; 3] = ["mp4", "mov", "m4v"];
pub(super) const QUALITY: Param = choice(
    "quality",
    "Picture quality; higher keeps more detail and makes larger files",
    &["best", "high", "medium", "low"],
)
.default("high");
pub(super) const SPEED: Param = choice(
    "speed",
    "Encoder effort: fast, balanced, quality (slowest, smallest files), or hardware (the GPU video encoder on macOS: much faster, larger files; other systems use balanced)",
    &["fast", "balanced", "quality", "hardware"],
)
.default("balanced");
pub(super) const AUDIO: Param = choice(
    "audio",
    "keep copies the soundtrack without re-encoding; drop removes it",
    &["keep", "drop"],
)
.default("keep");
pub(super) const OUT: Param = out("Output video (.mp4 or .mov), or a folder");

pub(super) const HDR_CODEC: Param = choice(
    "codec",
    "Video codec: auto keeps an HDR (PQ or HLG) source as HEVC Main 10 through VideoToolbox on macOS and writes H.264 at 8 bits for everything else; h264 always writes H.264, with an HDR picture tone-mapped to SDR (BT.709); hevc works only on macOS",
    &["auto", "h264", "hevc"],
)
.default("auto");

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "video-crop",
            Category::Media,
            concat!("Crop a video (", decoders!(short_names), ") to a rectangle or an aspect ratio (1:1, 9:16, 4:5, 16:9) and re-encode it as H.264 MP4, or as HEVC Main 10 through VideoToolbox on macOS for an HDR (PQ or HLG) source"),
            params![
                VIDEO,
                choice("aspect", "Crop to this aspect ratio, keeping as much of the picture as possible", &["1:1", "9:16", "4:5", "16:9", "4:3", "3:4"]).optional(),
                choice("position", "Which part to keep when cropping to an aspect ratio", &["center", "top", "bottom", "left", "right"]).default("center"),
                int("x", "Left edge of the crop rectangle in pixels (default: centered)", 0, SIDE_MAX as i64).optional(),
                int("y", "Top edge of the crop rectangle in pixels (default: centered)", 0, SIDE_MAX as i64).optional(),
                int("width", "Width of the crop rectangle in pixels", 2, SIDE_MAX as i64).optional(),
                int("height", "Height of the crop rectangle in pixels", 2, SIDE_MAX as i64).optional(),
                HDR_CODEC,
                flag("remove_bars", "Find the black bars (letterbox or pillarbox) in frames sampled across the video and crop them away, instead of `aspect` or a rectangle"),
                QUALITY,
                SPEED,
                AUDIO,
                OUT,
            ],
            video_crop,
        )
        .examples(examples![
            example("Square crop from the center", r##"{"input":"{h264}","aspect":"1:1","output":"{out}/square.mp4"}"##).expect("width: 108"),
            example("Exact rectangle", r##"{"input":"{h264}","x":16,"y":8,"width":96,"height":64,"speed":"fast","output":"{out}/box.mp4"}"##).expect("height: 64"),
        ])
        .writes()
        .aliases(aliases![
            alias("crop-video", "Cut away the edges of a video"),
            alias("video-to-square", "Crop a video to a square").preset(&[("aspect", "1:1")]),
            alias("video-to-vertical", "Crop a video to 9:16 for stories and reels").preset(&[("aspect", "9:16")]),
        ]),
        Tool::new(
            "video-resize",
            Category::Media,
            concat!("Scale a video (", decoders!(short_names), ") to a new width, height or percentage and re-encode it as H.264 MP4, or as HEVC Main 10 through VideoToolbox on macOS for an HDR (PQ or HLG) source"),
            params![
                VIDEO,
                int("width", "Target width in pixels", 16, 7_680).optional(),
                int("height", "Target height in pixels", 16, 7_680).optional(),
                float("scale", "Scale by this percentage instead", 1.0, 400.0).optional(),
                choice("aspect", "Exact shape for social posts; the other side follows the source or `width`/`height`", &["1:1", "9:16", "4:5", "16:9", "4:3", "3:4"]).optional(),
                choice("fit", "With both width and height or an aspect: contain fits inside, pad fits inside on black bars at the exact size, blur fits inside on a blurred, dimmed copy of the picture, cover fills and crops, stretch ignores the aspect ratio", &["contain", "pad", "blur", "cover", "stretch"]).default("contain"),
                HDR_CODEC,
                QUALITY,
                SPEED,
                AUDIO,
                OUT,
            ],
            video_resize,
        )
        .examples(examples![
            example("Half size", r##"{"input":"{h264}","scale":50,"output":"{out}/half.mp4"}"##).expect("width: 96"),
            example("Fit inside 128x128", r##"{"input":"{h264}","width":128,"height":128,"output":"{out}/fit.mp4"}"##).expect("height: 72"),
            example("Square with black bars", r##"{"input":"{h264}","aspect":"1:1","fit":"pad","output":"{out}/square.mp4"}"##).expect("width: 192"),
        ])
        .writes()
        .aliases(aliases![
            alias("resize-video", "Change the resolution of a video"),
            alias("video-scaler", "Scale a video up or down"),
            alias("video-to-720p", "Scale a video to 720 pixels tall").preset(&[("height", "720")]),
            alias("resize-for-social", "Fit a video to an exact social shape on a blurred backdrop").preset(&[("aspect", "9:16"), ("fit", "blur")]),
        ]),
        Tool::new(
            "video-adjust",
            Category::Media,
            "Change a video's brightness, contrast, saturation and gamma, and re-encode it as H.264, or as HEVC Main 10 through VideoToolbox on macOS for an HDR (PQ or HLG) source, where everything up to SDR white changes as it would in SDR",
            params![
                VIDEO,
                float("brightness", "Added to the picture, from -1 (black) to 1 (white)", -1.0, 1.0).default("0"),
                float("contrast", "Contrast around mid gray; 1 keeps it", 0.0, 4.0).default("1"),
                float("saturation", "Color intensity; 0 is gray, 1 keeps it", 0.0, 3.0).default("1"),
                float("gamma", "Gamma; above 1 brightens the shadows", 0.1, 10.0).default("1"),
                HDR_CODEC,
                QUALITY,
                SPEED,
                AUDIO,
                OUT,
            ],
            video_adjust,
        )
        .examples(examples![
            example("Brighter and more vivid", r##"{"input":"{h264}","brightness":0.05,"contrast":1.1,"saturation":1.2,"output":"{out}/adjusted.mp4"}"##).expect("width: 192"),
        ])
        .writes()
        .aliases(aliases![
            alias("adjust-video-colors", "Change brightness, contrast, saturation and gamma"),
            alias("video-color-correction", "Grade the colors of a video"),
            alias("video-grayscale", "Turn a video black and white").preset(&[("saturation", "0")]),
        ]),
        Tool::new(
            "video-fade",
            Category::Media,
            "Fade a video's picture in from black and out to black, fade its sound in and out at the sound's own ends, and re-encode it as H.264, or as HEVC Main 10 through VideoToolbox on macOS for an HDR (PQ or HLG) source",
            params![
                VIDEO,
                float("fade_in", "Seconds of fade in from black at the start", 0.0, 3_600.0).default("1"),
                float("fade_out", "Seconds of fade out to black at the end", 0.0, 3_600.0).default("1"),
                HDR_CODEC,
                QUALITY,
                SPEED,
                AUDIO,
                OUT,
            ],
            video_fade,
        )
        .examples(examples![
            example("Fade in and out", r##"{"input":"{h264}","fade_in":0.5,"fade_out":0.5,"output":"{out}/faded.mp4"}"##).expect("fade_in: 0.5"),
        ])
        .writes()
        .aliases(aliases![
            alias("fade-video", "Fade a video in from black and out to black"),
            alias("video-fade-in-out", "Add fades to the start and end of a video"),
        ]),
        Tool::new(
            "video-compress",
            Category::Media,
            concat!("Shrink a video (", decoders!(short_names), ") by re-encoding it as H.264, or HEVC on macOS, at a lower quality or bitrate, optionally at a smaller size"),
            params![
                VIDEO,
                choice("codec", "Video codec: h264 works everywhere; hevc makes smaller files and is encoded by Apple's VideoToolbox, so it works only on macOS", &["h264", "hevc"]).default("h264"),
                choice("quality", "Picture quality: best, high, medium or low. Each level keeps a constant look and spends fewer bits on simple or static footage, such as screen recordings", &["best", "high", "medium", "low"]).default("medium"),
                int("bitrate", "Target video bitrate in kbit/s, instead of a quality level. A very low rate, around 100 at 720p, can be exceeded, and a still picture can turn much coarser once it starts to scroll; when the video comes out more than 10% above it, the result says so in `warnings`", 100, 100_000).optional(),
                float("target_size", "Aim for a whole file of about this many megabytes (1 MB = 1,000,000 bytes), sound included, instead of a quality level or `bitrate`", 0.01, 1_000_000.0).optional(),
                choice("max_resolution", "Scale down so the shorter side is at most this many pixels", &["original", "2160", "1440", "1080", "720", "480", "360"]).default("original"),
                BIT_DEPTH,
                SPEED,
                AUDIO,
                OUT,
            ],
            video_compress,
        )
        .examples(examples![
            example("Smaller at medium quality", r##"{"input":"{h264}","output":"{out}/smaller.mp4"}"##).expect("re_encoded: true"),
            example("Fixed bitrate", r##"{"input":"{h264}","bitrate":200,"quality":"low","output":"{out}/200k.mp4"}"##).expect("frames: 64"),
            example("Aim for a file size", r##"{"input":"{h264}","target_size":0.05,"output":"{out}/50kb.mp4"}"##).expect("frames: 64"),
        ])
        .writes()
        .aliases(aliases![
            alias("compress-video", "Make a video file smaller"),
            alias("video-compressor", "Reduce the size of a video"),
            alias("reduce-video-size", "Shrink a video for sharing"),
            alias("mp4-compressor", "Compress an MP4 video"),
            alias("compress-video-hevc", "Shrink a video as HEVC through VideoToolbox on macOS").preset(&[("codec", "hevc")]),
        ]),
        Tool::new(
            "video-converter",
            Category::Media,
            concat!("Convert a video (", decoders!(short_names), " in ", containers!(one_of), ") to H.264 MP4 or MOV (copying the audio losslessly, or re-encoding it to AAC when an MP4 cannot hold it), HEVC MP4 or MOV and ProRes MOV on macOS, AV1 WebM with Opus sound, H.264 or AV1 MKV, AVI with MP3 sound (H.264 without reordered frames at a constant rate, or the original stream when it is already MPEG-4 Part 2 or Motion JPEG; very old players may not open H.264 in AVI), or an animated GIF or WebP"),
            params![
                VIDEO,
                choice("format", "Output format (default: from the output name, else mp4, or mov for ProRes)", &["mp4", "mov", "webm", "mkv", "avi", "gif", "webp"]).optional(),
                choice("codec", "Video codec: auto picks AV1 for WebM; for MP4 and MOV it keeps an HEVC source as HEVC, copying the stream when it can and otherwise re-encoding it through VideoToolbox on macOS (H.264 elsewhere, noted in the result), re-encodes any other HDR (PQ or HLG) source as HEVC Main 10 on macOS, and picks H.264 for everything else; av1 also works for MKV; hevc (MP4 or MOV) and prores (MOV) are encoded by Apple's VideoToolbox and work only on macOS", &["auto", "h264", "av1", "hevc", "prores"]).default("auto"),
                PRORES_PROFILE,
                BIT_DEPTH,
                QUALITY,
                SPEED,
                AUDIO,
                int("width", "Width of GIF or WebP output in pixels", 16, 3_840).default("480"),
                float("fps", "Frame rate of GIF or WebP output", 1.0, 30.0).default("10"),
                out("Output file (.mp4, .mov, .webm, .mkv, .avi, .gif or .webp), or a folder"),
            ],
            video_converter,
        )
        .examples(examples![
            example("Re-encode to MP4", r##"{"input":"{h264}","output":"{out}/converted.mp4"}"##).expect("video_codec: H.264"),
            example("To QuickTime MOV", r##"{"input":"{h264}","format":"mov","speed":"fast","output":"{out}/converted.mov"}"##).expect("container: mov"),
            example("To AV1 WebM", r##"{"input":"{h264}","format":"webm","speed":"fast","output":"{out}/clip.webm"}"##).expect("video_codec: AV1 Main"),
            example("To animated WebP", r##"{"input":"{h264}","format":"webp","width":96,"fps":5,"output":"{out}/clip.webp"}"##).expect("frames: 13"),
            example("Keep HEVC as HEVC", r##"{"input":"{hevc}","format":"mp4","output":"{out}/kept.mp4"}"##).expect("video_codec: HEVC"),
        ])
        .writes()
        .aliases(aliases![
            alias("mov-to-mp4", "Convert a QuickTime MOV to MP4").preset(&[("format", "mp4")]),
            alias("mp4-to-mov", "Convert an MP4 to QuickTime MOV").preset(&[("format", "mov")]),
            alias("video-to-webp", "Turn a video into an animated WebP").preset(&[("format", "webp")]),
            alias("convert-video", "Convert a video to another format"),
            alias("video-to-mp4", "Convert a video to H.264 MP4").preset(&[("format", "mp4")]),
            alias("video-to-webm", "Convert a video to AV1 WebM with Opus sound").preset(&[("format", "webm")]),
            alias("mp4-to-webm", "Convert an MP4 to AV1 WebM").preset(&[("format", "webm")]),
            alias("video-to-mkv", "Convert a video to Matroska MKV").preset(&[("format", "mkv")]),
            alias("mp4-to-mkv", "Convert an MP4 to Matroska MKV").preset(&[("format", "mkv")]),
            alias("video-to-av1", "Encode a video as AV1 in WebM").preset(&[("format", "webm"), ("codec", "av1")]),
            alias("video-to-hevc", "Encode a video as HEVC through VideoToolbox on macOS").preset(&[("codec", "hevc")]),
            alias("video-to-prores", "Encode a video as Apple ProRes in MOV through VideoToolbox on macOS").preset(&[("codec", "prores")]),
        ]),
    ]
}

const BITRATE_TOLERANCE: f64 = 1.1;
const SMALLEST_RESOLUTION: usize = 360;

pub(super) fn qp_of(quality: &str) -> u8 {
    match quality {
        "best" => 18,
        "high" => 22,
        "medium" => 26,
        _ => 31,
    }
}

pub(super) fn even(value: f64) -> usize {
    ((value / 2.0).round() as usize * 2).max(2)
}

#[derive(Clone)]
pub(super) struct Geometry {
    pub crop: Option<(usize, usize, usize, usize)>,
    pub pad: Option<Pad>,
    pub fade: Option<(f64, f64, f64)>,
    pub tone: Option<super::grade::Grade>,
    pub captions: Option<super::captions::Captions>,
    pub denoise: Option<std::sync::Arc<super::video_denoise::Tables>>,
    pub width: usize,
    pub height: usize,
    pub overlay: Option<std::sync::Arc<super::overlay::Overlay>>,
}

#[derive(Clone, Copy)]
pub(super) struct Pad {
    pub inner: (usize, usize),
    pub backdrop: Option<(usize, usize, usize, usize)>,
}

pub(super) struct Timed {
    fade: Option<(f64, f64, f64)>,
    captions: Option<super::captions::Captions>,
    denoiser: Option<Denoiser>,
}

impl Timed {
    pub(super) fn apply<P: Planar>(&mut self, mut picture: P, time: f64) -> P {
        if let Some(denoiser) = self.denoiser.as_mut() {
            picture = picture.denoised(denoiser);
        }
        if let Some(fades) = self.fade {
            picture = picture.faded(fade_gain(fades, time));
        }
        if let Some(captions) = &self.captions {
            for overlay in super::captions::active(captions, time) {
                picture = picture.overlaid(overlay);
            }
        }
        picture
    }
}

impl Geometry {
    fn in_light(&self, transfer: u8) -> Self {
        let Some(light) = super::light::Light::of(transfer).map(Arc::new) else {
            return self.clone();
        };
        Self {
            tone: self.tone.as_ref().map(|grade| grade.in_light(&light)),
            overlay: self
                .overlay
                .as_ref()
                .map(|overlay| Arc::new(overlay.in_light(&light))),
            captions: self.captions.as_ref().map(|captions| {
                Arc::new(
                    captions
                        .iter()
                        .map(|(start, end, overlay)| (*start, *end, overlay.in_light(&light)))
                        .collect(),
                )
            }),
            ..self.clone()
        }
    }

    pub(super) fn timed(&self) -> Option<Timed> {
        if self.fade.is_none() && self.captions.is_none() && self.denoise.is_none() {
            return None;
        }
        Some(Timed {
            fade: self.fade,
            captions: self.captions.clone(),
            denoiser: self.denoise.clone().map(Denoiser::new),
        })
    }

    pub(super) fn ops(&self, color: Color) -> Ops {
        let size = (self.width, self.height);
        Ops::new()
            .then_some(self.crop.map(|(x, y, w, h)| Op::Crop(x, y, w, h)))
            .then(Op::Limit(color))
            .then_some(self.tone.clone().map(|grade| Op::Grade(Arc::new(grade))))
            .then(match self.pad {
                Some(Pad {
                    inner,
                    backdrop: None,
                }) => Op::Pad { inner, size },
                Some(Pad {
                    inner,
                    backdrop: Some(area),
                }) => Op::Backdrop { inner, area, size },
                None => Op::Scale(size.0, size.1),
            })
            .then_some(self.overlay.clone().map(Op::Overlay))
    }
}

fn check_size(width: usize, height: usize) -> Result<()> {
    if width > SIDE_MAX || height > SIDE_MAX || width * height > 8192 * 4352 {
        return Err(invalid(format!(
            "the output would be {width}x{height}; at most 8192x4352 pixels"
        )));
    }
    Ok(())
}

pub(super) fn output_ext(args: &Args) -> Option<String> {
    let raw = args.opt_str("output")?;
    let path = Path::new(raw);
    if raw.ends_with('/') || path.is_dir() {
        return None;
    }
    path.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
}

pub(super) fn container(args: &Args, clip: &Clip, explicit: Option<&str>) -> Result<String> {
    if let Some(format) = explicit {
        if let Some(ext) = output_ext(args).filter(|ext| ext != format) {
            return Err(invalid(format!(
                "`format` is {format} but `output` ends in .{ext}; make them agree"
            )));
        }
        return Ok(format.to_owned());
    }
    if let Some(ext) = output_ext(args) {
        return Ok(ext);
    }
    let keep = args.str("audio")? == "keep";
    let awkward = clip
        .movie
        .tracks
        .iter()
        .any(|track| track.is_audio() && !h264::mp4_audio(track));
    Ok(if keep && awkward { "mov" } else { "mp4" }.to_owned())
}

pub(super) fn reencode(
    args: &Args,
    clip: &Clip,
    geometry: &Geometry,
    suffix: &str,
    settings: (u8, u32),
    format: &str,
) -> Result<(PathBuf, Value)> {
    let input = clip.path.clone();
    check_output_ext(args, &VIDEO_OUTS)?;
    check_size(geometry.width, geometry.height)?;
    let ext = if format == "m4v" {
        "m4v"
    } else if format == "mov" {
        "mov"
    } else {
        "mp4"
    };
    let mov = ext == "mov";
    let wide = clip.wide();
    let automatic = args.opt_str("codec") == Some("auto")
        && args
            .opt_str("bit_depth")
            .is_none_or(|depth| depth == "auto");
    let hdr = super::tonemap::is_hdr(clip.signal.transfer);
    let codec = if automatic && hdr && Codec::Hevc.require(geometry.width, geometry.height).is_ok()
    {
        Codec::Hevc
    } else {
        Codec::from_args(args)?
    };
    let depth = codec.bit_depth(args, wide)?;
    codec.check_container(ext)?;
    codec.require(geometry.width, geometry.height)?;
    let target = output::target(args, Some(&input), "video", suffix, ext);
    if same_file(&input, &target) || target == input {
        return Err(invalid("`output` must not be the input file"));
    }
    let keep = args.str("audio")? == "keep";
    let transcode = keep
        && !mov
        && clip.movie.tracks.iter().any(|track| {
            track.is_audio()
                && !h264::mp4_audio(track)
                && (track.scattered.is_some()
                    || &track.codec == b"samr"
                    || super::decode::quicktime_decodable(track))
        });
    let audio = if keep && !transcode {
        audio_tracks(clip, mov)?
    } else {
        Vec::new()
    };
    let audio_note = match (keep, audio.is_empty()) {
        _ if transcode => "re-encoded",
        (true, false) => "copied",
        (false, _) if clip.movie.tracks.iter().any(super::mp4::Track::is_audio) => "removed",
        _ => "none",
    };
    let source = clip;
    let clip = &source.encoded_at(depth);
    let geometry = &geometry.in_light(clip.signal.transfer);
    let lead = if geometry.denoise.is_some() {
        super::video_denoise::PRIME_FRAMES
    } else {
        0
    };
    let (jobs, workers) = clip.segments(lead, (geometry.width, geometry.height))?;
    let parts = Parts::new(&target, jobs.len());
    let encode = Settings {
        width: geometry.width,
        height: geometry.height,
        qp: settings.0,
        bitrate: settings.1,
        frames: None,
        pacing: h264::Pacing::default(),
        preset: h264::preset(args.str("speed")?),
        fps: clip.fps(),
        hardware: codec == Codec::H264
            && h264::hardware(args.str("speed")?, geometry.width, geometry.height),
        codec,
        depth,
        signal: clip.signal.limited(),
        hdr_metadata: clip.hdr_metadata,
    };
    let (width, height) = (geometry.width, geometry.height);
    let ops = geometry.ops(clip.color);
    let (pts, start) = (&clip.pts, clip.first_pts());
    let segments = if depth > 8 {
        let layout = codec.subsampling();
        let shape = |image: Image| ops.apply(image);
        clip.run_full_depth(&jobs, workers, &|index, frames: &mut Frames<'_, Image>| {
            let mut timed = geometry.timed();
            if let Some(denoiser) = timed.as_mut().and_then(|timed| timed.denoiser.as_mut()) {
                let lead = jobs.get(index).map_or(0, |job| job.lead);
                super::video_denoise::prime(denoiser, lead, frames, &shape)?;
            }
            h264::encode_wide(
                &mut || match frames.next()? {
                    Some((sample, image)) => {
                        let time = pts.get(sample).map_or(0.0, |pts| pts - start);
                        let image = shape(image)?;
                        let image = match timed.as_mut() {
                            Some(timed) => timed.apply(image, time),
                            None => image,
                        };
                        Ok(Some((sample, image.into_wide(depth, layout))))
                    }
                    None => Ok(None),
                },
                &encode,
                parts.path(index)?,
            )
        })?
    } else {
        let shape = |picture: Picture| ops.apply(picture);
        clip.run(&jobs, workers, &|index, frames: &mut Frames<'_>| {
            let encode = Settings {
                frames: jobs.get(index).map(|job| job.emit.len()),
                ..encode
            };
            let Some(mut timed) = geometry.timed() else {
                return encode_segment(frames, &encode, parts.path(index)?, &shape);
            };
            if let Some(denoiser) = timed.denoiser.as_mut() {
                let lead = jobs.get(index).map_or(0, |job| job.lead);
                super::video_denoise::prime(denoiser, lead, frames, &shape)?;
            }
            h264::encode_pictures(
                &mut || match frames.next()? {
                    Some((sample, picture)) => {
                        let time = pts.get(sample).map_or(0.0, |pts| pts - start);
                        Ok(Some((sample, timed.apply(shape(picture)?, time))))
                    }
                    None => Ok(None),
                },
                &encode,
                parts.path(index)?,
                &Ok,
            )
        })?
    };
    if let Some(parent) = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let written = write_movie(clip, &segments, (width, height), audio, &target, mov)?;
    drop(parts);
    if transcode {
        fade_sound(&input, &target, (0.0, 0.0, written.duration))?;
    }
    let video_bytes: u64 = segments
        .iter()
        .flat_map(|segment| segment.samples.iter().map(|sample| u64::from(sample.0)))
        .sum();
    let kbps = if written.duration > 0.0 {
        (video_bytes as f64 * 8.0 / written.duration / 1000.0).round()
    } else {
        0.0
    };
    let input_bytes = fs::metadata(&input).map_or(0, |meta| meta.len());
    let output_bytes = fs::metadata(&target).map_or(written.bytes, |meta| meta.len());
    let mut extra = json!({
            "width": written.width,
            "height": written.height,
            "frames": written.frames,
            "duration": (written.duration * 1000.0).round() / 1000.0,
            "fps": (clip.fps() * 1000.0).round() / 1000.0,
            "video_codec": codec.name(depth),
            "bit_depth": depth,
            "video_encoder": if codec != Codec::H264 { "videotoolbox" } else if encode.hardware { "hardware" } else { "software" },
            "video_decoder": clip.decoder(),
            "video_kbps": kbps,
            "container": ext,
            "audio": audio_note,
            "source": format!("{}x{} {}", clip.width, clip.height, clip.profile()),
            "input_bytes": input_bytes,
            "output_bytes": output_bytes,
            "re_encoded": true,
    });
    let mut warnings = Vec::new();
    if depth == 8
        && (hdr
            || wide
                && args
                    .opt_str("bit_depth")
                    .is_none_or(|choice| choice == "auto"))
    {
        warnings.push(narrowed(source, codec));
    }
    if codec == Codec::H264 && !encode.hardware {
        warnings.extend(above_bitrate(kbps, encode.bitrate, (width, height)));
    }
    if !warnings.is_empty() {
        extra["warnings"] = json!(warnings);
    }
    Ok((target, extra))
}

pub(super) fn above_bitrate(
    kbps: f64,
    asked: u32,
    (width, height): (usize, usize),
) -> Option<String> {
    let asked = f64::from(asked) / 1000.0;
    (asked > 0.0 && kbps > asked * BITRATE_TOLERANCE).then(|| {
        let advice = if width.min(height) > SMALLEST_RESOLUTION {
            ": choose a smaller `max_resolution` to get closer"
        } else {
            ""
        };
        format!(
            "the video came out at {kbps} kbit/s, above the {asked} asked for, because that is very little for this picture at {width}x{height}{advice}"
        )
    })
}

fn fade_gain((fade_in, fade_out, length): (f64, f64, f64), time: f64) -> f64 {
    let rise = if fade_in > 0.0 {
        (time / fade_in).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let fall = if fade_out > 0.0 {
        ((length - time) / fade_out).clamp(0.0, 1.0)
    } else {
        1.0
    };
    rise.min(fall)
}

fn fade_sound(input: &Path, video: &Path, fades: (f64, f64, f64)) -> Result<()> {
    use super::decode::Source;
    use super::dsp::{Chain, Curve, Fade, Stage};
    use super::encode::{Container, Depth, Spec, Writer};
    use super::soundtrack::{Temp, finish_movie};
    let mut source = Source::open(input)?;
    let (rate, channels) = (source.rate, source.channels);
    let frames = |seconds: f64| (seconds * f64::from(rate)).round() as u64;
    let audio = Temp::near(video);
    let spec = Spec {
        container: Container::Lossy(super::lossy::Codec::M4a),
        depth: Depth::I16,
        kbps: Some(192),
    };
    let mut writer = Writer::create(&audio.0, spec, rate, channels)?;
    let stages: Vec<Box<dyn Stage>> = vec![Box::new(Fade::new(
        channels,
        frames(fades.0),
        frames(fades.1),
        Curve::Linear,
    ))];
    let mut chain = Chain::new(stages);
    while let Some(block) = source.next_block()? {
        writer.write(chain.push(block)?)?;
    }
    writer.write(chain.finish()?)?;
    drop(writer.finish()?);
    let movie = super::video::open_movie(video)?;
    let ext = video
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("mp4");
    let staged = video.with_file_name(format!(".kimoyo-fade-{}.{ext}", std::process::id()));
    let result = finish_movie(video, &movie, &audio, &staged)
        .and_then(|()| fs::rename(&staged, video).context("failed to replace the faded video"));
    if result.is_err() {
        drop(fs::remove_file(&staged));
    }
    result
}

fn video_adjust(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let clip = Clip::open(&input)?;
    let grade = super::grade::Grade::new(
        args.f64("brightness")?,
        args.f64("contrast")?,
        args.f64("saturation")?,
        args.f64("gamma")?,
    )
    .ok_or_else(|| invalid("these settings leave the picture unchanged"))?;
    let geometry = Geometry {
        crop: None,
        pad: None,
        fade: None,
        tone: Some(grade),
        captions: None,
        denoise: None,
        width: clip.width,
        height: clip.height,
        overlay: None,
    };
    let format = container(args, &clip, None)?;
    let qp = qp_of(args.str("quality")?);
    finish(reencode(
        args,
        &clip,
        &geometry,
        "adjusted",
        (qp, 0),
        &format,
    ))
}

fn video_fade(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let clip = Clip::open(&input)?;
    let length = clip.duration();
    let (fade_in, fade_out) = (args.f64("fade_in")?, args.f64("fade_out")?);
    if fade_in <= 0.0 && fade_out <= 0.0 {
        return Err(invalid("give `fade_in`, `fade_out` or both"));
    }
    if fade_in + fade_out > length + 1e-6 {
        return Err(invalid(format!(
            "the fades last {:.2} s but the video is {length:.2} s",
            fade_in + fade_out
        )));
    }
    let fades = (fade_in, fade_out, length);
    let geometry = Geometry {
        crop: None,
        pad: None,
        fade: Some(fades),
        tone: None,
        captions: None,
        denoise: None,
        width: clip.width,
        height: clip.height,
        overlay: None,
    };
    let format = container(args, &clip, None)?;
    let qp = qp_of(args.str("quality")?);
    let (path, mut extra) = reencode(args, &clip, &geometry, "faded", (qp, 0), &format)?;
    let sound =
        args.str("audio")? == "keep" && clip.movie.tracks.iter().any(super::mp4::Track::is_audio);
    if sound {
        if let Err(error) = fade_sound(&input, &path, fades) {
            drop(fs::remove_file(&path));
            return Err(error);
        }
    }
    if let Some(map) = extra.as_object_mut() {
        drop(map.insert("fade_in".to_owned(), json!(fade_in)));
        drop(map.insert("fade_out".to_owned(), json!(fade_out)));
        drop(map.insert(
            "audio".to_owned(),
            json!(if sound { "faded" } else { "none" }),
        ));
    }
    Ok(Output::written(&[path], extra))
}

pub(super) fn finish(result: Result<(PathBuf, Value)>) -> Result<Output> {
    let (path, extra) = result?;
    Ok(Output::written(&[path], extra))
}

fn aspect_ratio(raw: &str) -> (f64, f64) {
    let mut parts = raw.split(':').filter_map(|part| part.parse::<f64>().ok());
    (parts.next().unwrap_or(1.0), parts.next().unwrap_or(1.0))
}

fn video_crop(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let clip = Clip::open(&input)?;
    let (full_w, full_h) = (clip.width, clip.height);
    let rect = if args.bool("remove_bars") {
        if ["aspect", "width", "height", "x", "y"]
            .iter()
            .any(|name| args.has(name))
        {
            return Err(invalid(
                "give `remove_bars`, `aspect` or a rectangle (`x`, `y`, `width`, `height`), not more than one",
            ));
        }
        super::black_bars::detect(&clip)?
    } else if let Some(aspect) = args.opt_str("aspect") {
        if args.has("width") || args.has("height") || args.has("x") || args.has("y") {
            return Err(invalid(
                "give `aspect` or a rectangle (`x`, `y`, `width`, `height`), not both",
            ));
        }
        let (a, b) = aspect_ratio(aspect);
        let mut width = full_w as f64;
        let mut height = width * b / a;
        if height > full_h as f64 {
            height = full_h as f64;
            width = height * a / b;
        }
        let (width, height) = (
            ((width / 2.0).floor() as usize * 2).max(2),
            ((height / 2.0).floor() as usize * 2).max(2),
        );
        let spare_x = full_w.saturating_sub(width);
        let spare_y = full_h.saturating_sub(height);
        let (x, y) = match args.str("position")? {
            "top" => (spare_x / 2, 0),
            "bottom" => (spare_x / 2, spare_y),
            "left" => (0, spare_y / 2),
            "right" => (spare_x, spare_y / 2),
            _ => (spare_x / 2, spare_y / 2),
        };
        (x, y, width, height)
    } else {
        let (Some(width), Some(height)) = (args.opt_int("width"), args.opt_int("height")) else {
            return Err(invalid(
                "give `aspect`, or `width` and `height` for a rectangle",
            ));
        };
        let (width, height) = (width as usize, height as usize);
        if width > full_w || height > full_h {
            return Err(invalid(format!(
                "a {width}x{height} crop does not fit in the {full_w}x{full_h} video"
            )));
        }
        let x = args
            .opt_int("x")
            .map_or((full_w - width) / 2, |x| x as usize);
        let y = args
            .opt_int("y")
            .map_or((full_h - height) / 2, |y| y as usize);
        if x + width > full_w || y + height > full_h {
            return Err(invalid(format!(
                "the rectangle {width}x{height} at ({x}, {y}) runs past the {full_w}x{full_h} picture"
            )));
        }
        (x, y, width, height)
    };
    let (x, y, width, height) = rect;
    let (x, y) = (x & !1, y & !1);
    let (width, height) = ((width & !1).max(2), (height & !1).max(2));
    let geometry = Geometry {
        crop: Some((x, y, width, height)),
        pad: None,
        fade: None,
        tone: None,
        captions: None,
        denoise: None,
        width,
        height,
        overlay: None,
    };
    let format = container(args, &clip, None)?;
    let qp = qp_of(args.str("quality")?);
    finish(
        reencode(args, &clip, &geometry, "cropped", (qp, 0), &format).map(|(path, mut extra)| {
            if let Some(map) = extra.as_object_mut() {
                drop(map.insert("x".to_owned(), json!(x)));
                drop(map.insert("y".to_owned(), json!(y)));
            }
            (path, extra)
        }),
    )
}

fn video_resize(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let clip = Clip::open(&input)?;
    let (w, h) = (clip.width as f64, clip.height as f64);
    let given = [args.has("width") || args.has("height"), args.has("scale")];
    if given.iter().all(|given| *given) {
        return Err(invalid("give `width`/`height` or `scale`, not both"));
    }
    let mut crop = None;
    let mut pad = None;
    let fit = args.str("fit")?;
    let shaped = match args.opt_str("aspect") {
        Some(aspect) => {
            if args.has("scale") || (args.has("width") && args.has("height")) {
                return Err(invalid(
                    "give `aspect` with at most one of `width` or `height`",
                ));
            }
            if fit == "stretch" {
                return Err(invalid(
                    "`aspect` keeps the picture undistorted; use `pad` or `cover`",
                ));
            }
            let (a, b) = aspect_ratio(aspect);
            let (tw, th) = match (args.opt_int("width"), args.opt_int("height")) {
                (Some(tw), _) => (tw as f64, tw as f64 * b / a),
                (_, Some(th)) => (th as f64 * a / b, th as f64),
                _ if (w / h > a / b) == (fit == "cover") => (h * a / b, h),
                _ => (w, w * b / a),
            };
            Some((tw, th))
        }
        None => match (args.opt_int("width"), args.opt_int("height")) {
            (Some(tw), Some(th)) if !args.has("scale") => Some((tw as f64, th as f64)),
            _ => None,
        },
    };
    let (width, height) = if let Some((tw, th)) =
        shaped.filter(|_| ["pad", "blur"].contains(&fit) || args.has("aspect"))
    {
        let (cw, ch) = (even(tw), even(th));
        let ratio = (tw / w).max(th / h);
        let (sw, sh) = (
            (((tw / ratio).min(w) / 2.0).floor() as usize * 2).max(2),
            (((th / ratio).min(h) / 2.0).floor() as usize * 2).max(2),
        );
        let cover = ((clip.width - sw) / 2, (clip.height - sh) / 2, sw, sh);
        if fit == "cover" {
            crop = Some(cover);
        } else {
            let ratio = (tw / w).min(th / h);
            let inner = (even(w * ratio).min(cw), even(h * ratio).min(ch));
            if inner != (cw, ch) {
                pad = Some(Pad {
                    inner,
                    backdrop: (fit == "blur").then_some(cover),
                });
            }
        }
        (cw, ch)
    } else if let Some(scale) = args.opt_f64("scale") {
        (even(w * scale / 100.0), even(h * scale / 100.0))
    } else {
        match (args.opt_int("width"), args.opt_int("height")) {
            (Some(tw), Some(th)) => {
                let (tw, th) = (tw as f64, th as f64);
                match fit {
                    "stretch" => (even(tw), even(th)),
                    "cover" => {
                        let ratio = (tw / w).max(th / h);
                        let (cw, ch) = ((tw / ratio).min(w), (th / ratio).min(h));
                        let (cw, ch) = (
                            ((cw / 2.0).floor() as usize * 2).max(2),
                            ((ch / 2.0).floor() as usize * 2).max(2),
                        );
                        crop = Some(((clip.width - cw) / 2, (clip.height - ch) / 2, cw, ch));
                        (even(tw), even(th))
                    }
                    _ => {
                        let ratio = (tw / w).min(th / h);
                        (even(w * ratio), even(h * ratio))
                    }
                }
            }
            (Some(tw), None) => (even(tw as f64), even(h * tw as f64 / w)),
            (None, Some(th)) => (even(w * th as f64 / h), even(th as f64)),
            (None, None) => return Err(invalid("give `width`, `height` or `scale`")),
        }
    };
    let geometry = Geometry {
        crop,
        pad,
        fade: None,
        tone: None,
        captions: None,
        denoise: None,
        width,
        height,
        overlay: None,
    };
    let format = container(args, &clip, None)?;
    let qp = qp_of(args.str("quality")?);
    finish(reencode(
        args,
        &clip,
        &geometry,
        "resized",
        (qp, 0),
        &format,
    ))
}

fn video_compress(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let clip = Clip::open(&input)?;
    let (w, h) = (clip.width as f64, clip.height as f64);
    let (width, height) = match args.str("max_resolution")?.parse::<f64>() {
        Ok(limit) if w.min(h) > limit => {
            let ratio = limit / w.min(h);
            (even(w * ratio), even(h * ratio))
        }
        _ => (
            even(w).min(clip.width & !1).max(2),
            even(h).min(clip.height & !1).max(2),
        ),
    };
    let geometry = Geometry {
        crop: None,
        pad: None,
        fade: None,
        tone: None,
        captions: None,
        denoise: None,
        width,
        height,
        overlay: None,
    };
    let quality = args.str("quality")?;
    let bitrate = match args.opt_f64("target_size") {
        Some(_) if args.has("bitrate") => {
            return Err(invalid("give `bitrate` or `target_size`, not both"));
        }
        Some(megabytes) => sized_bitrate(args, &clip, megabytes)?,
        None => args
            .opt_int("bitrate")
            .map_or(0.0, |kbps| kbps as f64 * 1000.0),
    };
    let format = container(args, &clip, None)?;
    let qp = qp_of(quality);
    finish(
        reencode(
            args,
            &clip,
            &geometry,
            "compressed",
            (qp, bitrate.round().min(f64::from(u32::MAX)) as u32),
            &format,
        )
        .map(|(path, mut extra)| {
            if let Some(map) = extra.as_object_mut() {
                let before = map.get("input_bytes").and_then(Value::as_u64).unwrap_or(0);
                let after = map.get("output_bytes").and_then(Value::as_u64).unwrap_or(0);
                if before > 0 {
                    let saved = (1.0 - after as f64 / before as f64) * 100.0;
                    drop(map.insert(
                        "saved_percent".to_owned(),
                        json!((saved * 10.0).round() / 10.0),
                    ));
                }
            }
            (path, extra)
        }),
    )
}

const SIZE_MARGIN: f64 = 0.96;
const SIZED_VIDEO_MIN_BPS: f64 = 40_000.0;
const TRANSCODED_SOUND_BPS: f64 = 192_000.0;

fn sized_bitrate(args: &Args, clip: &Clip, megabytes: f64) -> Result<f64> {
    let duration = clip.duration();
    if duration <= 0.0 {
        return Err(super::common::unsupported(
            "the length of this video is unknown, so it cannot aim for a size",
        ));
    }
    let sound_bps: f64 = if args.str("audio")? == "keep" {
        clip.movie
            .tracks
            .iter()
            .filter(|track| track.is_audio() && !track.samples.is_empty())
            .map(|track| {
                if h264::mp4_audio(track) {
                    let bytes: u64 = track
                        .samples
                        .iter()
                        .map(|sample| u64::from(sample.size))
                        .sum();
                    bytes as f64 * 8.0 / duration
                } else {
                    TRANSCODED_SOUND_BPS
                }
            })
            .sum()
    } else {
        0.0
    };
    let video_bps = megabytes * 8_000_000.0 / duration * SIZE_MARGIN - sound_bps;
    if video_bps < SIZED_VIDEO_MIN_BPS {
        return Err(invalid(format!(
            "`target_size` {megabytes} MB is too small for {duration:.1} seconds of video: it leaves {:.0} kbit/s for the picture, and at least {:.0} are needed",
            video_bps.max(0.0) / 1000.0,
            SIZED_VIDEO_MIN_BPS / 1000.0
        )));
    }
    Ok(video_bps)
}

fn copyable_hevc(args: &Args, clip: &Clip, format: &str) -> Result<bool> {
    let video = clip.video();
    if &video.codec != b"hvc1" || !(video.copyable || video.scattered.is_some()) {
        return Ok(false);
    }
    let sound: Vec<&super::mp4::Track> = clip
        .movie
        .tracks
        .iter()
        .filter(|track| track.is_audio() && !track.samples.is_empty())
        .collect();
    if sound.is_empty() {
        return Ok(true);
    }
    let fits = |track: &&super::mp4::Track| {
        (track.copyable || track.scattered.is_some())
            && (format == "mov"
                || (h264::mp4_audio(track)
                    && super::mp4::sound_entry(track).is_none_or(|entry| {
                        entry.version == 0
                            || (&track.codec == b"mp4a" && entry.decoder_config().is_some())
                    })))
    };
    Ok(args.str("audio")? == "keep" && sound.iter().all(fits))
}

fn keep_hevc(args: &Args, clip: &Clip, format: &str) -> Result<Option<Output>> {
    if !matches!(&clip.video().codec, b"hvc1" | b"hev1") {
        return Ok(None);
    }
    let same_depth = match args.opt_str("bit_depth") {
        Some("8") => clip.bit_depth() == 8,
        Some("10") => clip.bit_depth() == 10,
        _ => true,
    };
    if same_depth && copyable_hevc(args, clip, format)? {
        check_output_ext(args, &VIDEO_OUTS)?;
        let ext = if format == "m4v" { "m4v" } else { format };
        let target = output::target(args, Some(&clip.path), "video", "converted", ext);
        if same_file(&clip.path, &target) || target == clip.path {
            return Err(invalid("`output` must not be the input file"));
        }
        let mov = format == "mov";
        let rewritten: Vec<(Vec<u8>, Vec<u8>)> = clip
            .movie
            .tracks
            .iter()
            .filter(|track| track.is_audio() && !mov)
            .filter_map(|track| {
                let entry = super::mp4::sound_entry(track).filter(|entry| entry.version != 0)?;
                Some((
                    super::video::stsd_of(track)?.to_vec(),
                    entry.iso_stsd(track.codec),
                ))
            })
            .collect();
        let (tracks, _) = super::remux::copy_into(&clip.path, &clip.movie, &target, mov, &|out| {
            if let Some(node) = out.node.find_mut(&[b"mdia", b"minf", b"stbl", b"stsd"]) {
                if let Some((_, iso)) = rewritten
                    .iter()
                    .find(|(quicktime, _)| *quicktime == node.payload)
                {
                    node.payload.clone_from(iso);
                }
            }
        })?;
        let input_bytes = fs::metadata(&clip.path).map_or(0, |meta| meta.len());
        let output_bytes = fs::metadata(&target).map_or(0, |meta| meta.len());
        return Ok(Some(Output::written(
            &[target],
            json!({
                "width": clip.width,
                "height": clip.height,
                "frames": clip.order.len(),
                "duration": (clip.duration() * 1000.0).round() / 1000.0,
                "fps": (clip.fps() * 1000.0).round() / 1000.0,
                "video_codec": "HEVC",
                "video_encoder": "copy",
                "bit_depth": clip.bit_depth(),
                "codec_choice": "kept HEVC by copying the stream",
                "container": ext,
                "audio": if tracks.len() > 1 { "copied" } else { "none" },
                "source": format!("{}x{} {}", clip.width, clip.height, clip.profile()),
                "input_bytes": input_bytes,
                "output_bytes": output_bytes,
                "re_encoded": false,
            }),
        )));
    }
    let (width, height) = ((clip.width & !1).max(2), (clip.height & !1).max(2));
    let hevc = Codec::Hevc.require(width, height).is_ok();
    let chosen = if hevc {
        args.with("codec", json!("hevc"))
    } else {
        args.clone()
    };
    let geometry = Geometry {
        crop: None,
        pad: None,
        fade: None,
        tone: None,
        captions: None,
        denoise: None,
        width,
        height,
        overlay: None,
    };
    let qp = qp_of(args.str("quality")?);
    let (path, mut extra) = reencode(&chosen, clip, &geometry, "converted", (qp, 0), format)?;
    if let Some(map) = extra.as_object_mut() {
        let choice = if hevc {
            "kept HEVC by re-encoding through VideoToolbox"
        } else {
            "H.264, because this system cannot encode HEVC"
        };
        drop(map.insert("codec_choice".to_owned(), json!(choice)));
        if !hevc {
            let mut warnings = map
                .remove("warnings")
                .and_then(|list| list.as_array().cloned())
                .unwrap_or_default();
            warnings.insert(
                0,
                json!(format!(
                    "the source is HEVC, which cannot be copied here and can be encoded only on macOS through VideoToolbox, so the video was re-encoded as H.264 on {}",
                    std::env::consts::OS
                )),
            );
            drop(map.insert("warnings".to_owned(), Value::Array(warnings)));
        }
    }
    Ok(Some(Output::written(&[path], extra)))
}

fn video_converter(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let clip = Clip::open(&input)?;
    let implied =
        (args.opt_str("codec") == Some("prores") && output_ext(args).is_none()).then_some("mov");
    let format = container(args, &clip, args.opt_str("format").or(implied))?;
    match format.as_str() {
        "gif" | "webp" => {
            check_output_ext(args, &[format.as_str()])?;
            eight_bit_only(args, &format!("{format} output"))?;
            if let Some(codec) = args.opt_str("codec").filter(|codec| *codec != "auto") {
                return Err(invalid(format!(
                    "`codec` {codec} is for video files; {format} output has its own picture format, so leave `codec` at auto"
                )));
            }
            let target = output::target(args, Some(&input), "video", "", &format);
            if same_file(&input, &target) {
                return Err(invalid("`output` must not be the input file"));
            }
            let fps = args.f64("fps")?;
            let animation =
                collect_animation(&clip, clip.first_pts(), clip.end, fps, args.usize("width")?)?;
            if let Some(parent) = target
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
            {
                fs::create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            let frames = if format == "gif" {
                write_gif(&animation, &target, 256, true, 1.0, 0)
            } else {
                write_webp(&animation, &target, 0)
            }
            .inspect_err(|_| drop(fs::remove_file(&target)))?;
            Ok(Output::written(
                &[target],
                json!({
                    "format": format,
                    "frames": frames,
                    "width": animation.width,
                    "height": animation.height,
                    "fps": fps,
                }),
            ))
        }
        "webm" | "mkv" => {
            eight_bit_only(args, &format!("{format} output (H.264 or AV1)"))?;
            finish(super::matroska_out::convert(args, &clip, &format))
        }
        "avi" => {
            eight_bit_only(args, "AVI output (H.264)")?;
            finish(super::avi_out::convert(args, &clip))
        }
        "mp4" | "mov" | "m4v" => {
            super::matroska_out::video_codec(args, &format)?;
            if args.str("codec")? == "auto" {
                if let Some(output) = keep_hevc(args, &clip, &format)? {
                    return Ok(output);
                }
            }
            let geometry = Geometry {
                crop: None,
                pad: None,
                fade: None,
                tone: None,
                captions: None,
                denoise: None,
                width: (clip.width & !1).max(2),
                height: (clip.height & !1).max(2),
                overlay: None,
            };
            let qp = qp_of(args.str("quality")?);
            finish(reencode(
                args,
                &clip,
                &geometry,
                "converted",
                (qp, 0),
                &format,
            ))
        }
        other => Err(invalid(format!(
            "cannot write .{other} files; use mp4, mov, webm, mkv, avi, gif or webp"
        ))),
    }
}
