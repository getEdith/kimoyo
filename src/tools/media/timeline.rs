use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, sync_channel};
use std::thread::Scope;

use anyhow::{Context, Result, anyhow};
use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::{ImageBuffer, Rgb, RgbImage};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::annotation_layer;
use super::backdrop_layer::{self, Backdrop, BackdropSpec};
use super::camera_layer;
use super::clip_effects::{
    self, BackgroundSpec, CropSpec, Effects, GradeSpec, KeyframeSpec, Place,
};
use super::common::{check_output_ext, invalid, same_file, seconds};
use super::cursor_layer::{self, FloatRect, Scene, SceneClip};
use super::h264::{self, Clip, Frames, Parts, Picture, Segment, Settings, avcc_record, video_trak};
use super::linear::{
    self, Affine, FrameTime, Layer as Overlay, LinearCanvas, Output as Space, Planes, Reductions,
    Region, code_value, srgb_to_linear, ycbcr_at,
};
use super::mp4::{self, Layout, Node, OutTrack, Sample};
use super::out_codec::{Codec as VideoCodec, PRORES_PROFILE, ProRes};
use super::reencode::{SPEED, qp_of};
use super::soundtrack::planes;
use super::spare;
use super::timeline_gif;
use super::timeline_sound::{self, Track};
use super::tonemap::{ToSdr, is_hdr};
use super::transition_layer::{self, Edge, TransitionSpec};
use super::wide_ops::Planar as _;
use super::wide_picture::{Image as Frame, Subsampling, WidePicture};
use super::zoom::{self, Lens, LensClip, State, Zoom, ZoomSpec};
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, int, list, out, text};
use crate::tools::image::profile::Space as PictureSpace;
use crate::{aliases, examples, params};

const SIDE_MIN: u32 = 16;
const SIDE_MAX: u32 = 8192;
pub(super) const RATE: u32 = 48_000;
const ON_FRAME: f64 = 1e-6;
const FRAMES_MAX: u64 = 24 * 3600 * 240;
const SPEED_MIN: f64 = 0.0625;
const SPEED_MAX: f64 = 16.0;
const DIGITS: &[u8; 16] = b"0123456789abcdef";
const DURATION_MAX: f64 = 172_800.0;
const DEFAULT_QUALITY: &str = "high";
const AVERAGE_LOWEST_QP: u8 = 1;
const SHAPE_SLACK: f64 = 2.0;
const WORKING_DEPTH: u8 = 12;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "timeline-render",
            Category::Media,
            "Render an edit plan of video, picture and sound clips laid out on a timeline into a video, still frames or the mixed sound",
            params![
                text("plan", "Edit plan as JSON: {version: 1, canvas: {width, height, fps: {num, den}, frames, background, color (version 2): rec709|display-p3}, sources: [{id, path, kind: video|image|audio}], clips: [{source, start, end, in, speed, fit: fit|fill|stretch, rect: {x, y, width, height}, opacity, fade_in, fade_out, gain_db, mute, crop (version 2): {x, y, width, height}, keyframes (version 2): [{time, scale, x, y, rotation, ease: linear|smooth}], grade (version 2): {exposure, brightness, contrast, saturation, mode: native|ffmpeg709, domain: srgb|bt709|bt709-to-srgb}, background (version 2): {fit: fill|fit, blur}}], audio: [{source, start, in, duration, gain_db, fade_in, fade_out, speed (version 2)}], transitions (version 2): [{at, kind: fade|flash|blur|zoom, duration}], zooms (version 2): [{start, end, scale, focus: {x, y}, follow_cursor}], cursor (version 2): {tracks: [{source, samples_file}], pointer, scale, smooth, highlight}, camera (version 2): {feeds: [{source, follows, offset, rect, shrink_on_zoom: {center: {x, y}, width, margin}}], layout: pip|none, mask: {shape, radius}, mirror, shadow, fullscreen: [{start, end, ease_in, ease_out, window}]}, backdrop (version 2): {padding, radius, shadow, gradient, wallpaper, blur}, annotations (version 2): [{start, end, position: {x, y}, size: {width, height}, text: {content, color, background, font_size, highlight, words, style}, blur: {mode: gaussian|mosaic, amount}, image: {source}, arrow: {color}}]}. Clip start, end and fades are output frame numbers and later clips draw on top; audio start is an output frame number; `in`, `duration` and audio fades are seconds; sound at a speed other than 1 keeps its pitch (version 2)"),
                choice("mode", "video writes the whole timeline as H.264 MP4, frames writes PNG pictures of chosen frames, audio writes only the mixed sound, gif writes an animated GIF the way Studio's GIF export does", &["video", "frames", "audio", "gif"]).default("video"),
                list("frames", "Frame numbers to write as PNG pictures (mode frames)").optional(),
                int("start_frame", "First timeline frame to render (mode video or audio)", 0, FRAMES_MAX as i64).optional(),
                int("end_frame", "Timeline frame to stop before (mode video or audio)", 1, FRAMES_MAX as i64).optional(),
                choice("codec", "Video codec for mode video: h264 works everywhere; hevc (MP4 or MOV) and prores (MOV) are encoded by Apple's VideoToolbox and work only on macOS", &["h264", "hevc", "prores"]).default("h264"),
                choice("bit_depth", "Bits per sample for mode video: auto writes ProRes at the depth of its format, 10 bits for the 422 profiles and 12 for 4444, and everything else at 8; 10 writes HEVC Main 10 or 10-bit ProRes and 12 writes ProRes 4444, which VideoToolbox encodes on macOS; 8 always writes 8 bits", &["auto", "8", "10", "12"]).default("auto"),
                PRORES_PROFILE,
                choice("quality", "Picture quality for h264 or hevc; higher keeps more detail and makes larger files. high when neither `quality` nor `video_bitrate` is given", &["best", "high", "medium", "low"]).optional(),
                int("video_bitrate", "Average video bitrate in kbps for h264 or hevc, instead of `quality`, with no peak limit; simple pictures use less", 100, 1_000_000).optional(),
                int("keyframe_interval", "Most frames from one keyframe to the next for h264 or hevc; ten seconds of frames, at most 600, when not given", 1, 10_000).optional(),
                SPEED,
                flag("require_hardware", "Encode h264 or hevc on a hardware encoder whatever the `speed`, and stop with an error when this computer has none for that codec and size"),
                int("bitrate", "AAC bitrate in kbps for the sound", 32, 320).default("192"),
                choice("audio_codec", "Sound in mode video: aac, or pcm for uncompressed 24-bit sound (MOV only)", &["aac", "pcm"]).default("aac"),
                choice("sample_rate", "Sample rate of the sound in Hz", &["44100", "48000", "96000"]).default("48000"),
                choice("channels", "Channels of the sound; mono keeps what is in every channel", &["mono", "stereo"]).default("stereo"),
                int("gif_fps", "Pictures per second for mode gif; picture i shows the timeline at i / gif_fps seconds", 1, 120).default("15"),
                int("max_width", "Shrink a wider canvas to this width for mode gif, keeping its shape; 0 keeps the canvas size", 0, 8192).default("0"),
                flag("play_once", "Mode gif plays once instead of looping forever"),
                choice("output_color", "Colour space of the picture for every mode but audio: canvas keeps the plan's `canvas.color`; rec709 and display-p3 convert the picture to that space and tag it accordingly whatever the plan says", &["canvas", "rec709", "display-p3"]).default("canvas"),
                int("output_width", "Width in pixels to compose mode video at, even and at most the canvas width: layers, text and effects are drawn at this size rather than scaled afterwards. Without `output_height` the height keeps the canvas shape", SIDE_MIN as i64, SIDE_MAX as i64).optional(),
                int("output_height", "Height in pixels to compose mode video at, even and at most the canvas height. Without `output_width` the width keeps the canvas shape", SIDE_MIN as i64, SIDE_MAX as i64).optional(),
                out("Output video (.mp4 or .mov), sound (.wav, .aiff or .m4a), GIF (.gif) or, for frames, a folder"),
            ],
            timeline_render,
        )
        .examples(examples![
            example("A two-second colour card", r##"{"plan":"{\"version\":1,\"canvas\":{\"width\":160,\"height\":90,\"fps\":{\"num\":25,\"den\":1},\"frames\":50,\"background\":\"#203040\"},\"sources\":[]}","output":"{out}/card.mp4"}"##).expect("frames: 50"),
            example("Stills of chosen frames", r##"{"plan":"{\"version\":1,\"canvas\":{\"width\":160,\"height\":90,\"fps\":{\"num\":25,\"den\":1},\"frames\":50,\"background\":\"#203040\"},\"sources\":[]}","mode":"frames","frames":["0","49"],"output":"{out}/stills"}"##).expect("mode: frames"),
            example("Only the mixed sound", r##"{"plan":"{\"version\":1,\"canvas\":{\"width\":160,\"height\":90,\"fps\":{\"num\":25,\"den\":1},\"frames\":50,\"background\":\"#203040\"},\"sources\":[]}","mode":"audio","output":"{out}/mix.wav"}"##).expect("samples: 96000"),
        ])
        .writes()
        .aliases(aliases![
            alias("render-timeline", "Render an edit plan to a video"),
            alias("edit-render", "Render a timeline edit"),
        ]),
    ]
}

fn one() -> f64 {
    1.0
}

fn black() -> String {
    "#000000".to_owned()
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Plan {
    version: u32,
    canvas: Canvas,
    sources: Vec<SourceSpec>,
    #[serde(default)]
    clips: Vec<ClipSpec>,
    #[serde(default)]
    audio: Vec<AudioSpec>,
    #[serde(default)]
    transitions: Vec<TransitionSpec>,
    #[serde(default)]
    cursor: Option<Value>,
    #[serde(default)]
    camera: Option<Value>,
    #[serde(default)]
    backdrop: Option<BackdropSpec>,
    #[serde(default)]
    zooms: Vec<ZoomSpec>,
    #[serde(default)]
    annotations: Option<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Canvas {
    width: u32,
    height: u32,
    fps: FrameRate,
    #[serde(default)]
    frames: Option<u64>,
    #[serde(default = "black")]
    background: String,
    #[serde(default)]
    color: ColorSpace,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum ColorSpace {
    #[default]
    Rec709,
    DisplayP3,
}

impl ColorSpace {
    const fn name(self) -> &'static str {
        match self {
            Self::Rec709 => "rec709",
            Self::DisplayP3 => "display-p3",
        }
    }

    const fn pictures(self) -> PictureSpace {
        match self {
            Self::Rec709 => PictureSpace::Srgb,
            Self::DisplayP3 => PictureSpace::DisplayP3,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
struct FrameRate {
    num: u32,
    den: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Kind {
    Video,
    Image,
    Audio,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SourceSpec {
    id: String,
    pub(super) path: PathBuf,
    kind: Kind,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Scaling {
    #[default]
    Fit,
    Fill,
    Stretch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rect {
    pub x: i64,
    pub y: i64,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ClipSpec {
    source: String,
    start: f64,
    end: f64,
    #[serde(default, rename = "in")]
    from: f64,
    #[serde(default = "one")]
    speed: f64,
    #[serde(default)]
    fit: Scaling,
    #[serde(default)]
    rect: Option<Rect>,
    #[serde(default = "one")]
    opacity: f64,
    #[serde(default)]
    fade_in: u64,
    #[serde(default)]
    fade_out: u64,
    #[serde(default)]
    gain_db: f64,
    #[serde(default)]
    mute: bool,
    #[serde(default)]
    crop: Option<CropSpec>,
    #[serde(default)]
    keyframes: Vec<KeyframeSpec>,
    #[serde(default)]
    grade: Option<GradeSpec>,
    #[serde(default)]
    background: Option<BackgroundSpec>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AudioSpec {
    source: String,
    start: f64,
    #[serde(default, rename = "in")]
    from: f64,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    gain_db: f64,
    #[serde(default)]
    fade_in: f64,
    #[serde(default)]
    fade_out: f64,
    #[serde(default = "one")]
    speed: f64,
    #[serde(default)]
    volume: Vec<VolumePoint>,
    #[serde(default, rename = "loop")]
    looped: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct VolumePoint {
    pub time: f64,
    pub level: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Layer {
    pub source: usize,
    pub start: u64,
    pub end: u64,
    pub from: f64,
    pub clock: f64,
    pub speed: f64,
    pub fit: Scaling,
    pub rect: Rect,
    pub opacity: f32,
    pub fade_in: u64,
    pub fade_out: u64,
    pub effects: Option<Effects>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Sound {
    pub source: usize,
    pub start: f64,
    pub from: f64,
    pub duration: Option<f64>,
    pub gain: f32,
    pub fade_in: f64,
    pub fade_out: f64,
    pub speed: f64,
    pub implicit: bool,
    pub volume: Vec<VolumePoint>,
    pub looped: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Timeline {
    pub width: usize,
    pub height: usize,
    pub rate: (u32, u32),
    pub length: u64,
    pub background: Rgb<u8>,
    pub color: ColorSpace,
    pub sources: Vec<SourceSpec>,
    pub layers: Vec<Layer>,
    pub sounds: Vec<Sound>,
    pub transitions: Vec<Edge>,
    pub cursor: Option<Value>,
    pub camera: Option<Value>,
    pub backdrop: Option<Backdrop>,
    pub zooms: Vec<Zoom>,
    pub annotations: Option<Value>,
}

pub(super) const fn reduced((num, den): (u32, u32)) -> (u32, u32) {
    let (mut a, mut b) = (num, den);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    match (num.checked_div(a), den.checked_div(a)) {
        (Some(num), Some(den)) => (num, den),
        _ => (num, den),
    }
}

fn finite(value: f64, what: &str) -> Result<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(invalid(format!("{what} must be a finite number")))
    }
}

fn decibels(gain_db: f64, what: &str) -> Result<f32> {
    let gain_db = finite(gain_db, what)?;
    if !(-60.0..=30.0).contains(&gain_db) {
        return Err(invalid(format!("{what} must be between -60 and 30 dB")));
    }
    Ok(10f64.powf(gain_db / 20.0) as f32)
}

impl Plan {
    pub(super) fn parse(value: &Value) -> Result<Self> {
        serde_json::from_value(value.clone())
            .map_err(|error| invalid(format!("`plan` is not a valid edit plan: {error}")))
    }

    pub(super) fn read(text: &str) -> Result<Self> {
        let value: Value = serde_json::from_str(text)
            .map_err(|error| invalid(format!("`plan` is not JSON: {error}")))?;
        Self::parse(&value)
    }

    pub(super) fn resolve(self) -> Result<Timeline> {
        if !(1..=2).contains(&self.version) {
            return Err(invalid("`plan.version` must be 1 or 2"));
        }
        if self.version == 1 {
            let newer = [
                ("transitions", !self.transitions.is_empty()),
                ("cursor", self.cursor.is_some()),
                ("camera", self.camera.is_some()),
                ("backdrop", self.backdrop.is_some()),
                ("zooms", !self.zooms.is_empty()),
                ("annotations", self.annotations.is_some()),
            ];
            if let Some((key, _)) = newer.iter().find(|(_, used)| *used) {
                return Err(invalid(format!("`{key}` needs `plan.version` 2")));
            }
        }
        let Canvas {
            width,
            height,
            fps,
            frames,
            background,
            color: color_space,
        } = self.canvas;
        if self.version == 1 && color_space != ColorSpace::Rec709 {
            return Err(invalid("`canvas.color` needs `plan.version` 2"));
        }
        for (side, name) in [(width, "width"), (height, "height")] {
            if !(SIDE_MIN..=SIDE_MAX).contains(&side) || side % 2 != 0 {
                return Err(invalid(format!(
                    "`canvas.{name}` must be an even number from {SIDE_MIN} to {SIDE_MAX}"
                )));
            }
        }
        if fps.num == 0
            || fps.den == 0
            || u64::from(fps.num) > 240 * u64::from(fps.den)
            || fps.num < fps.den
        {
            return Err(invalid(
                "`canvas.fps` must be num/den frames per second, from 1 to 240",
            ));
        }
        let rate = reduced((fps.num, fps.den));
        let color = crate::tools::image::parse_color(&background)
            .map_err(|_| invalid(format!("`canvas.background` {background:?} is not a color")))?;
        let background = Rgb([0, 1, 2].map(|channel| {
            code_value(Space::Rec709.encode(srgb_to_linear(f32::from(color[channel]) / 255.0)))
        }));
        let mut ids = HashMap::new();
        for (index, source) in self.sources.iter().enumerate() {
            if ids.insert(source.id.clone(), index).is_some() {
                return Err(invalid(format!("two sources share the id `{}`", source.id)));
            }
        }
        let lookup = |id: &str, owner: &str| {
            ids.get(id)
                .copied()
                .ok_or_else(|| invalid(format!("{owner}: no source has the id `{id}`")))
        };
        let frame_seconds = f64::from(rate.1) / f64::from(rate.0);
        let mut layers = Vec::new();
        let mut sounds = Vec::new();
        for (index, clip) in self.clips.into_iter().enumerate() {
            let owner = format!("clip {index}");
            let source = lookup(&clip.source, &owner)?;
            let kind = self.sources[source].kind;
            if kind == Kind::Audio {
                return Err(invalid(format!(
                    "{owner}: source `{}` is audio; put it in `audio`",
                    clip.source
                )));
            }
            let from_frame = moment(clip.start, self.version, &format!("{owner}: `start`"))?;
            let to_frame = moment(clip.end, self.version, &format!("{owner}: `end`"))?;
            if clip.end <= clip.start {
                return Err(invalid(format!("{owner}: `end` must be after `start`")));
            }
            let from = finite(clip.from, &format!("{owner}: `in`"))?;
            if from < 0.0 {
                return Err(invalid(format!("{owner}: `in` must not be negative")));
            }
            let speed = finite(clip.speed, &format!("{owner}: `speed`"))?;
            if !(SPEED_MIN..=SPEED_MAX).contains(&speed) {
                return Err(invalid(format!(
                    "{owner}: `speed` must be from {SPEED_MIN} to {SPEED_MAX}"
                )));
            }
            let opacity = finite(clip.opacity, &format!("{owner}: `opacity`"))?;
            if !(0.0..=1.0).contains(&opacity) {
                return Err(invalid(format!("{owner}: `opacity` must be from 0 to 1")));
            }
            if clip
                .fade_in
                .checked_add(clip.fade_out)
                .is_none_or(|fades| fades > to_frame - from_frame)
            {
                return Err(invalid(format!(
                    "{owner}: `fade_in` and `fade_out` together must fit inside the clip"
                )));
            }
            let rect = clip.rect.unwrap_or(Rect {
                x: 0,
                y: 0,
                width,
                height,
            });
            let reach = 4 * i64::from(SIDE_MAX);
            if rect.width < 2
                || rect.height < 2
                || rect.width > SIDE_MAX
                || rect.height > SIDE_MAX
                || rect.x.abs() > reach
                || rect.y.abs() > reach
            {
                return Err(invalid(format!(
                    "{owner}: `rect` width and height must be from 2 to {SIDE_MAX}, and x and y within {reach} of the canvas"
                )));
            }
            let gain = decibels(clip.gain_db, &format!("{owner}: `gain_db`"))?;
            if kind == Kind::Video && !clip.mute {
                if self.version == 1 && speed != 1.0 {
                    return Err(invalid(format!(
                        "{owner}: sound at a speed other than 1 needs `plan.version` 2; set `mute`"
                    )));
                }
                sounds.push(Sound {
                    source,
                    start: clip.start * frame_seconds,
                    from,
                    duration: Some((clip.end - clip.start) * frame_seconds),
                    gain,
                    fade_in: clip.fade_in as f64 * frame_seconds,
                    fade_out: clip.fade_out as f64 * frame_seconds,
                    speed,
                    implicit: true,
                    volume: Vec::new(),
                    looped: false,
                });
            }
            let effects = clip_effects_of(&clip, self.version, &owner)?;
            let late = (from_frame as f64 - clip.start).max(0.0) * frame_seconds;
            layers.push(Layer {
                source,
                start: from_frame,
                end: to_frame,
                from: late.mul_add(speed, from),
                clock: from + late,
                speed,
                fit: clip.fit,
                rect,
                opacity: opacity as f32,
                fade_in: clip.fade_in,
                fade_out: clip.fade_out,
                effects,
            });
        }
        let length = frames
            .or_else(|| layers.iter().map(|layer| layer.end).max())
            .unwrap_or(0);
        if length == 0 {
            return Err(invalid(
                "the timeline is empty; add clips or set `canvas.frames`",
            ));
        }
        if length > FRAMES_MAX {
            return Err(invalid(format!(
                "the timeline is {length} frames long; at most {FRAMES_MAX}"
            )));
        }
        let transitions = transition_layer::edges(&self.transitions, rate, length)?;
        let zooms = zoom::zooms(&self.zooms, rate, length)?;
        for (index, sound) in self.audio.into_iter().enumerate() {
            let owner = format!("audio {index}");
            let source = lookup(&sound.source, &owner)?;
            if self.sources[source].kind == Kind::Image {
                return Err(invalid(format!(
                    "{owner}: source `{}` is a picture and has no sound",
                    sound.source
                )));
            }
            let from = finite(sound.from, &format!("{owner}: `in`"))?;
            let speed = finite(sound.speed, &format!("{owner}: `speed`"))?;
            if self.version == 1 && speed != 1.0 {
                return Err(invalid(format!("{owner}: `speed` needs `plan.version` 2")));
            }
            if !(SPEED_MIN..=SPEED_MAX).contains(&speed) {
                return Err(invalid(format!(
                    "{owner}: `speed` must be from {SPEED_MIN} to {SPEED_MAX}"
                )));
            }
            let fade_in = finite(sound.fade_in, &format!("{owner}: `fade_in`"))?;
            let fade_out = finite(sound.fade_out, &format!("{owner}: `fade_out`"))?;
            if from < 0.0 || fade_in < 0.0 || fade_out < 0.0 {
                return Err(invalid(format!(
                    "{owner}: `in`, `fade_in` and `fade_out` must not be negative"
                )));
            }
            moment(sound.start, self.version, &format!("{owner}: `start`"))?;
            if sound.start >= length as f64 {
                return Err(invalid(format!(
                    "{owner}: `start` must be before the timeline's last frame {length}"
                )));
            }
            if self.version == 1 && (sound.looped || !sound.volume.is_empty()) {
                let key = if sound.looped { "loop" } else { "volume" };
                return Err(invalid(format!("{owner}: `{key}` needs `plan.version` 2")));
            }
            check_volume(&sound.volume, &owner)?;
            let duration = match sound.duration {
                Some(duration) => {
                    let duration = finite(duration, &format!("{owner}: `duration`"))?;
                    if duration <= 0.0 || duration > DURATION_MAX {
                        return Err(invalid(format!(
                            "{owner}: `duration` must be more than 0 and at most {DURATION_MAX} seconds"
                        )));
                    }
                    Some(duration)
                }
                None if fade_out > 0.0 => {
                    return Err(invalid(format!("{owner}: `fade_out` needs `duration`")));
                }
                None => None,
            };
            sounds.push(Sound {
                source,
                start: sound.start * frame_seconds,
                from,
                duration,
                gain: decibels(sound.gain_db, &format!("{owner}: `gain_db`"))?,
                fade_in,
                fade_out,
                speed,
                implicit: false,
                volume: sound.volume,
                looped: sound.looped,
            });
        }
        let videos = video_sources(&self.sources);
        if let Some(cursor) = &self.cursor {
            cursor_layer::check(cursor, &videos)?;
        }
        if let Some(camera) = &self.camera {
            camera_layer::check(camera, &videos, rate)?;
        }
        let backdrop = match self.backdrop {
            Some(spec) => {
                let source = |id: &str| {
                    self.sources
                        .iter()
                        .find(|source| source.id == id)
                        .map(|source| (source.kind, source.path.clone()))
                };
                let backdrop =
                    backdrop_layer::resolve(spec, [color[0], color[1], color[2]], &source)?;
                for layer in &mut layers {
                    layer.effects.get_or_insert_default().frame = Some(backdrop.frame);
                }
                Some(backdrop)
            }
            None => None,
        };
        if let Some(annotations) = &self.annotations {
            annotation_layer::check(annotations, &image_sources(&self.sources), length)?;
        }
        Ok(Timeline {
            width: width as usize,
            height: height as usize,
            rate,
            length,
            background,
            color: color_space,
            sources: self.sources,
            layers,
            sounds,
            transitions,
            cursor: self.cursor,
            camera: self.camera,
            backdrop,
            zooms,
            annotations: self.annotations,
        })
    }
}

fn moment(frames: f64, version: u32, field: &str) -> Result<u64> {
    let frames = finite(frames, field)?;
    if !(0.0..=FRAMES_MAX as f64).contains(&frames) {
        return Err(invalid(format!(
            "{field} must be from 0 to {FRAMES_MAX} frames"
        )));
    }
    if version == 1 && frames.fract() != 0.0 {
        return Err(invalid(format!(
            "{field} between two frames needs `plan.version` 2"
        )));
    }
    Ok((frames - ON_FRAME).ceil().max(0.0) as u64)
}

fn check_volume(points: &[VolumePoint], owner: &str) -> Result<()> {
    for (index, point) in points.iter().enumerate() {
        let field = format!("{owner}: `volume` point {index}");
        let time = finite(point.time, &field)?;
        let level = finite(point.level, &field)?;
        if time < 0.0 || !(0.0..=1.0).contains(&level) {
            return Err(invalid(format!(
                "{field}: `time` must not be negative and `level` must be from 0 to 1"
            )));
        }
    }
    if !points.is_sorted_by(|a, b| a.time <= b.time) {
        return Err(invalid(format!(
            "{owner}: `volume` points must be in time order"
        )));
    }
    Ok(())
}

fn clip_effects_of(clip: &ClipSpec, version: u32, owner: &str) -> Result<Option<Effects>> {
    let used = [
        ("crop", clip.crop.is_some()),
        ("keyframes", !clip.keyframes.is_empty()),
        ("grade", clip.grade.is_some()),
        ("background", clip.background.is_some()),
    ];
    if !used.iter().any(|(_, present)| *present) {
        return Ok(None);
    }
    if version == 1
        && let Some((key, _)) = used.iter().find(|(_, present)| *present)
    {
        return Err(invalid(format!("{owner}: `{key}` needs `plan.version` 2")));
    }
    Ok(Some(Effects {
        crop: clip
            .crop
            .map(|spec| clip_effects::crop(spec, owner))
            .transpose()?,
        keyframes: clip_effects::keyframes(&clip.keyframes, owner)?,
        grade: clip
            .grade
            .map(|spec| clip_effects::grade(spec, owner))
            .transpose()?
            .unwrap_or_default(),
        background: clip
            .background
            .map(|spec| clip_effects::background(spec, owner))
            .transpose()?,
        frame: None,
    }))
}

fn image_sources(sources: &[SourceSpec]) -> Vec<(String, PathBuf)> {
    sources
        .iter()
        .filter(|source| source.kind == Kind::Image)
        .map(|source| (source.id.clone(), source.path.clone()))
        .collect()
}

fn video_sources(sources: &[SourceSpec]) -> Vec<(String, PathBuf)> {
    sources
        .iter()
        .filter(|source| source.kind == Kind::Video)
        .map(|source| (source.id.clone(), source.path.clone()))
        .collect()
}

impl Layer {
    pub(super) const fn covers(&self, frame: u64) -> bool {
        frame >= self.start && frame < self.end
    }

    pub(super) fn source_time(&self, frame: u64, (num, den): (u32, u32)) -> f64 {
        self.from + (frame - self.start) as f64 * f64::from(den) / f64::from(num) * self.speed
    }

    pub(super) fn effect_time(&self, frame: u64, (num, den): (u32, u32)) -> f64 {
        self.clock + (frame - self.start) as f64 * f64::from(den) / f64::from(num)
    }

    pub(super) fn alpha(&self, frame: u64) -> f32 {
        let mut alpha = self.opacity;
        let into = frame - self.start;
        if into < self.fade_in {
            alpha *= into as f32 / self.fade_in as f32;
        }
        let left = self.end - 1 - frame;
        if left < self.fade_out {
            alpha *= left as f32 / self.fade_out as f32;
        }
        alpha
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Placement {
    pub scaled: (usize, usize),
    pub crop: (usize, usize, usize, usize),
    pub at: (i64, i64),
}

fn even(value: f64) -> usize {
    ((value / 2.0).round().max(1.0) as usize) * 2
}

const fn floor_even(value: i64) -> i64 {
    value.div_euclid(2) * 2
}

pub(super) fn place(source: (usize, usize), rect: Rect, fit: Scaling) -> Placement {
    let (source_w, source_h) = (source.0.max(1) as f64, source.1.max(1) as f64);
    let (rect_w, rect_h) = (f64::from(rect.width), f64::from(rect.height));
    let whole = (0, 0, source.0, source.1);
    match fit {
        Scaling::Stretch => Placement {
            scaled: (even(rect_w), even(rect_h)),
            crop: whole,
            at: (floor_even(rect.x), floor_even(rect.y)),
        },
        Scaling::Fit => {
            let scale = (rect_w / source_w).min(rect_h / source_h);
            let size = (even(source_w * scale), even(source_h * scale));
            Placement {
                scaled: size,
                crop: whole,
                at: (
                    floor_even(rect.x + (i64::from(rect.width) - size.0 as i64) / 2),
                    floor_even(rect.y + (i64::from(rect.height) - size.1 as i64) / 2),
                ),
            }
        }
        Scaling::Fill => {
            let (want_w, want_h) = (even(rect_w), even(rect_h));
            let aspect = want_w as f64 / want_h as f64;
            let (crop_w, crop_h) = if source_w / source_h > aspect {
                (source_h * aspect, source_h)
            } else {
                (source_w, source_w / aspect)
            };
            let crop_w = even(crop_w).min((source.0 & !1).max(2));
            let crop_h = even(crop_h).min((source.1 & !1).max(2));
            Placement {
                scaled: (want_w, want_h),
                crop: (
                    (source.0.saturating_sub(crop_w) / 2) & !1,
                    (source.1.saturating_sub(crop_h) / 2) & !1,
                    crop_w,
                    crop_h,
                ),
                at: (floor_even(rect.x), floor_even(rect.y)),
            }
        }
    }
}

pub(super) fn resample(
    plane: &[u8],
    size: (usize, usize),
    target: (usize, usize),
    resizer: &mut Resizer,
) -> Result<Vec<u8>> {
    if size == target {
        return Ok(plane.to_vec());
    }
    let source = ImageRef::new(size.0 as u32, size.1 as u32, plane, PixelType::U8)
        .map_err(|error| anyhow!("internal error: a picture plane has the wrong size: {error}"))?;
    let mut out = Image::new(target.0 as u32, target.1 as u32, PixelType::U8);
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::CatmullRom));
    resizer
        .resize(&source, &mut out, &options)
        .map_err(|error| anyhow!("internal error: a picture could not be scaled: {error}"))?;
    Ok(out.into_vec())
}

pub(super) fn shaped(picture: Picture, placement: Placement) -> Result<Picture> {
    let (x, y, width, height) = placement.crop;
    let picture = if (x, y, width, height) == (0, 0, picture.width, picture.height) {
        picture
    } else {
        picture.crop(x, y, width, height)
    };
    let target = placement.scaled;
    if (picture.width, picture.height) == target {
        return Ok(picture);
    }
    let mut resizer = Resizer::new();
    let size = (picture.width, picture.height);
    let chroma = picture.chroma();
    let chroma_target = (target.0.div_ceil(2), target.1.div_ceil(2));
    Ok(Picture {
        width: target.0,
        height: target.1,
        y: resample(&picture.y, size, target, &mut resizer)?,
        u: resample(&picture.u, chroma, chroma_target, &mut resizer)?,
        v: resample(&picture.v, chroma, chroma_target, &mut resizer)?,
    })
}

fn blend_plane(
    target: &mut [u8],
    (target_w, target_h): (usize, usize),
    layer: &[u8],
    (layer_w, layer_h): (usize, usize),
    (x, y): (i64, i64),
    alpha: f32,
) {
    let left = x.max(0);
    let top = y.max(0);
    let right = (x + layer_w as i64).min(target_w as i64);
    let bottom = (y + layer_h as i64).min(target_h as i64);
    if left >= right || top >= bottom {
        return;
    }
    let width = (right - left) as usize;
    for row in top..bottom {
        let to = row as usize * target_w + left as usize;
        let from = (row - y) as usize * layer_w + (left - x) as usize;
        let (out, over) = (&mut target[to..to + width], &layer[from..from + width]);
        if alpha >= 1.0 {
            out.copy_from_slice(over);
        } else {
            for (under, over) in out.iter_mut().zip(over) {
                *under =
                    (f32::from(*under) * (1.0 - alpha) + f32::from(*over) * alpha).round() as u8;
            }
        }
    }
}

pub(super) fn paint(canvas: &mut Picture, layer: &Picture, at: (i64, i64), alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    let size = (canvas.width, canvas.height);
    blend_plane(
        &mut canvas.y,
        size,
        &layer.y,
        (layer.width, layer.height),
        at,
        alpha,
    );
    let (chroma, layer_chroma) = (canvas.chroma(), layer.chroma());
    let half = (at.0.div_euclid(2), at.1.div_euclid(2));
    blend_plane(&mut canvas.u, chroma, &layer.u, layer_chroma, half, alpha);
    blend_plane(&mut canvas.v, chroma, &layer.v, layer_chroma, half, alpha);
}

fn paint_opaque(canvas: &mut Picture, painted: &Painted<'_>) {
    if let Frame::Eight(picture) = painted.picture {
        paint(canvas, picture, painted.at, painted.alpha);
    }
}

fn shaped_decoded(picture: Frame, placement: Placement) -> Result<Frame> {
    let whole = (0, 0, picture.size().0, picture.size().1);
    if placement.crop == whole && placement.scaled == picture.size() {
        return Ok(picture);
    }
    Ok(match picture {
        Frame::Eight(picture) => Frame::Eight(shaped(picture, placement)?),
        Frame::Wide(picture) => {
            let (x, y, width, height) = placement.crop;
            let (scaled_width, scaled_height) = placement.scaled;
            Frame::Wide(
                picture
                    .crop(x, y, width, height)
                    .scaled(scaled_width, scaled_height)?,
            )
        }
    })
}

fn solid(width: usize, height: usize, color: Rgb<u8>) -> Picture {
    let sample = planes(&RgbImage::from_pixel(2, 2, color));
    let (chroma_w, chroma_h) = (width.div_ceil(2), height.div_ceil(2));
    Picture {
        width,
        height,
        y: vec![sample.y[0]; width * height],
        u: vec![sample.u[0]; chroma_w * chroma_h],
        v: vec![sample.v[0]; chroma_w * chroma_h],
    }
}

pub(super) fn to_rgb(picture: &Picture) -> Result<RgbImage> {
    let mut raw = Vec::with_capacity(picture.width * picture.height * 3);
    for row in 0..picture.height {
        for column in 0..picture.width {
            raw.extend(ycbcr_at(picture, column, row).map(code_value));
        }
    }
    RgbImage::from_raw(picture.width as u32, picture.height as u32, raw)
        .ok_or_else(|| anyhow!("internal error: the frame has the wrong size"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Surface {
    Eight,
    Rgb,
    Wide(u8, Subsampling),
}

impl Surface {
    const fn deep(self) -> bool {
        matches!(
            self,
            Self::Wide(_, Subsampling::Yuv422 | Subsampling::Yuv444)
        )
    }
}

pub(super) enum Composite {
    Picture(Frame),
    Linear(LinearCanvas),
}

impl Composite {
    pub(super) fn into_picture(self) -> Picture {
        match self {
            Self::Picture(picture) => picture.into_8bit(),
            Self::Linear(canvas) => canvas.to_picture(),
        }
    }

    fn into_wide(self, depth: u8, subsampling: Subsampling) -> Result<WidePicture> {
        match self {
            Self::Picture(picture) => Ok(picture.into_wide(depth, subsampling)),
            Self::Linear(canvas) => canvas.to_wide_picture(depth, subsampling),
        }
    }

    pub(super) fn to_rgb(&self) -> Result<RgbImage> {
        match self {
            Self::Picture(Frame::Eight(picture)) => to_rgb(picture),
            Self::Picture(Frame::Wide(picture)) => to_rgb(&picture.to_8bit()),
            Self::Linear(canvas) => canvas.to_rgb8(),
        }
    }
}

pub(super) const DISPLAY_P3: h264::Signal = h264::Signal {
    primaries: 12,
    transfer: 13,
    matrix: 1,
    full_range: false,
};

pub(super) const fn signal_of(timeline: &Timeline) -> h264::Signal {
    match timeline.color {
        ColorSpace::Rec709 => h264::BT709,
        ColorSpace::DisplayP3 => DISPLAY_P3,
    }
}

fn save_frame(image: &RgbImage, path: &Path, color: ColorSpace) -> Result<()> {
    if color == ColorSpace::Rec709 {
        return crate::tools::image::save_png(image, path);
    }
    let file =
        fs::File::create(path).with_context(|| format!("failed to write {}", path.display()))?;
    let mut encoder =
        png::Encoder::new(std::io::BufWriter::new(file), image.width(), image.height());
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_chunk(
        png::chunk::cICP,
        &[DISPLAY_P3.primaries, DISPLAY_P3.transfer, 0, 1],
    )?;
    writer.write_image_data(image.as_raw())?;
    writer.finish()?;
    Ok(())
}

fn view_of(overlays: &[&dyn Overlay], time: FrameTime) -> Option<Affine> {
    overlays.iter().find_map(|overlay| overlay.view(time))
}

fn paint_viewed(
    canvas: &mut LinearCanvas,
    picture: &impl Planes,
    at: (i64, i64),
    alpha: f32,
    view: Option<Affine>,
) {
    match view {
        Some(view) => {
            let to_picture = Affine {
                tx: view.tx - at.0 as f32,
                ty: view.ty - at.1 as f32,
                ..view
            };
            canvas.paint_picture_through(picture, to_picture, alpha);
        }
        None => canvas.paint_picture(picture, at, alpha),
    }
}

pub(super) struct Painted<'a> {
    pub picture: &'a Frame,
    pub at: (i64, i64),
    pub alpha: f32,
    pub effects: Option<(&'a Effects, Place, State)>,
    pub through: Option<Affine>,
    pub reductions: Arc<Reductions>,
    pub display_p3: bool,
}

fn paint_planes(
    canvas: &mut LinearCanvas,
    picture: &impl Planes,
    painted: &Painted<'_>,
    view: Option<Affine>,
) -> Result<()> {
    match (painted.effects, painted.through) {
        (Some((effects, place, zoom)), _) => {
            let source = (picture, &*painted.reductions);
            clip_effects::paint_clip(canvas, source, effects, place, view, zoom)?;
        }
        (None, Some(to_picture)) => {
            let scale = to_picture.inverse().map_or(1.0, Affine::scale);
            let to_picture = to_picture.after(view.unwrap_or(Affine::IDENTITY));
            match painted.reductions.drawn_at(scale, canvas, picture) {
                Some(reduced) => canvas.paint_reduced_through(reduced, to_picture, painted.alpha),
                None => canvas.paint_picture_through(picture, to_picture, painted.alpha),
            }
        }
        (None, None) => paint_viewed(canvas, picture, painted.at, painted.alpha, view),
    }
    Ok(())
}

fn paint_layer(
    canvas: &mut LinearCanvas,
    painted: &Painted<'_>,
    view: Option<Affine>,
) -> Result<()> {
    if painted.display_p3 {
        canvas.set_pictures(Space::DisplayP3);
    }
    match painted.picture {
        Frame::Eight(picture) => paint_planes(canvas, picture, painted, view)?,
        Frame::Wide(picture) => paint_planes(canvas, picture, painted, view)?,
    }
    canvas.set_pictures(Space::Rec709);
    Ok(())
}

#[cfg(target_os = "macos")]
fn in_display_p3(picture: Picture) -> Result<(Picture, bool)> {
    Ok(match super::vt_transfer::to_display_p3(&picture)? {
        Some(converted) => (converted, true),
        None => (picture, false),
    })
}

#[cfg(not(target_os = "macos"))]
#[expect(clippy::unnecessary_wraps)]
fn in_display_p3(picture: Picture) -> Result<(Picture, bool)> {
    Ok((picture, false))
}

#[cfg(target_os = "macos")]
fn warn(object: &mut serde_json::Map<String, Value>, warning: String) {
    if let Some(list) = object
        .entry("warnings")
        .or_insert_with(|| json!([]))
        .as_array_mut()
    {
        list.push(json!(warning));
    }
}

#[cfg(target_os = "macos")]
fn hdr_report(media: &Media, output: &mut Output) {
    if !media.has_hdr() {
        return;
    }
    let unavailable = super::studio_sdr::unavailable();
    if let Some(object) = output.data.as_object_mut() {
        let path = if unavailable.is_some() {
            "portable"
        } else {
            "videotoolbox"
        };
        drop(object.insert("hdr_conversion".to_owned(), json!(path)));
        if let Some(reason) = unavailable {
            warn(
                object,
                format!(
                    "VideoToolbox could not map HDR video to SDR ({reason}), so it was tone-mapped with Kimoyo's own curve and differs from Studio in the highlights"
                ),
            );
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn hdr_report(media: &Media, output: &mut Output) {
    if !media.has_hdr() {
        return;
    }
    if let Some(object) = output.data.as_object_mut() {
        drop(object.insert("hdr_conversion".to_owned(), json!("portable")));
    }
}

#[cfg(target_os = "macos")]
fn display_p3_report(timeline: &Timeline, surface: Surface, output: &mut Output) {
    if timeline.color != ColorSpace::DisplayP3 {
        return;
    }
    let unavailable = super::vt_transfer::unavailable().filter(|_| !surface.deep());
    if let Some(object) = output.data.as_object_mut() {
        let path = if surface.deep() || unavailable.is_some() {
            "portable"
        } else {
            "videotoolbox"
        };
        drop(object.insert("display_p3_conversion".to_owned(), json!(path)));
        if let Some(reason) = unavailable {
            warn(
                object,
                format!(
                    "VideoToolbox could not convert to Display P3 ({reason}), so videos were converted in linear light and can differ from Studio at sharp colour edges"
                ),
            );
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn display_p3_report(timeline: &Timeline, _surface: Surface, output: &mut Output) {
    if timeline.color != ColorSpace::DisplayP3 {
        return;
    }
    if let Some(object) = output.data.as_object_mut() {
        drop(object.insert("display_p3_conversion".to_owned(), json!("portable")));
    }
}

trait Sheet: linear::Planes + Sized {
    fn copied(&self) -> Self;

    fn lay(&mut self, painted: &Painted<'_>);

    fn covering<'a>(&self, painted: &Painted<'a>) -> Option<&'a Self>;

    fn keep(&mut self, canvas: &LinearCanvas, region: Region);
}

impl Sheet for Picture {
    fn copied(&self) -> Self {
        let [y, u, v] = [&self.y, &self.u, &self.v].map(|plane| spare::copied(plane));
        Self { y, u, v, ..*self }
    }

    fn lay(&mut self, painted: &Painted<'_>) {
        paint_opaque(self, painted);
    }

    fn covering<'a>(&self, painted: &Painted<'a>) -> Option<&'a Self> {
        match painted.picture {
            Frame::Eight(picture) if painted.at == (0, 0) && painted.alpha >= 1.0 => {
                ((picture.width, picture.height) == (self.width, self.height)).then_some(picture)
            }
            _ => None,
        }
    }

    fn keep(&mut self, canvas: &LinearCanvas, region: Region) {
        canvas.store(self, region);
    }
}

impl Sheet for WidePicture {
    fn copied(&self) -> Self {
        let [y, u, v] = [&self.y, &self.u, &self.v].map(|plane| spare::copied(plane));
        Self { y, u, v, ..*self }
    }

    fn lay(&mut self, painted: &Painted<'_>) {
        self.cover(painted.picture, painted.at, linear::default_threads());
    }

    fn covering<'a>(&self, painted: &Painted<'a>) -> Option<&'a Self> {
        match painted.picture {
            Frame::Wide(picture) if painted.at == (0, 0) => ((picture.width, picture.height)
                == (self.width, self.height)
                && (picture.depth, picture.subsampling) == (self.depth, self.subsampling))
                .then_some(picture),
            _ => None,
        }
    }

    fn keep(&mut self, canvas: &LinearCanvas, region: Region) {
        canvas.store_wide(self, region);
    }
}

impl Painted<'_> {
    fn reach(&self, canvas: (usize, usize)) -> Option<Region> {
        let (width, height) = self.picture.size();
        if let Some((effects, place, zoom)) = self.effects {
            return clip_effects::reach(effects, place, (width, height), canvas, zoom);
        }
        let Some(to_picture) = self.through else {
            return Region::covering(
                self.at.0 as f64,
                self.at.1 as f64,
                width as f64,
                height as f64,
                canvas,
            );
        };
        let to_canvas = to_picture.inverse()?;
        let edge = linear::reduced_step(to_canvas.scale());
        Region::drawn(to_canvas, (width as f32, height as f32), edge, canvas)
    }
}

impl Painted<'_> {
    fn hides(&self, canvas: (usize, usize)) -> Option<Region> {
        let (width, height) = self.picture.size();
        if let Some((effects, place, zoom)) = self.effects {
            return clip_effects::hidden(effects, place, (width, height), canvas, zoom);
        }
        let to_canvas = self
            .through
            .filter(|_| self.alpha >= 1.0)
            .and_then(Affine::inverse)?;
        let edge = linear::reduced_step(to_canvas.scale());
        Region::hidden(to_canvas, (width as f32, height as f32), edge, canvas)
    }
}

thread_local! {
    static SCRATCH: std::cell::Cell<Option<LinearCanvas>> = const { std::cell::Cell::new(None) };
}

fn blend_region<S: Sheet>(
    background: &S,
    layers: &[Painted<'_>],
    first: usize,
    overlays: &[&dyn Overlay],
    time: FrameTime,
    color: ColorSpace,
) -> Result<S> {
    let covered = layers[..first]
        .iter()
        .enumerate()
        .rev()
        .find_map(|(index, painted)| Some((index + 1, background.covering(painted)?)));
    let (laid, sheet) = covered.unwrap_or((0, background));
    blend_onto(
        sheet.copied(),
        &layers[laid..],
        first - laid,
        overlays,
        time,
        color,
    )
}

fn blend_onto<S: Sheet>(
    mut canvas: S,
    layers: &[Painted<'_>],
    first: usize,
    overlays: &[&dyn Overlay],
    time: FrameTime,
    color: ColorSpace,
) -> Result<S> {
    for painted in &layers[..first] {
        canvas.lay(painted);
    }
    let size = canvas.size();
    let whole = Region::covering(0.0, 0.0, size.0 as f64, size.1 as f64, size);
    let everything = color == ColorSpace::DisplayP3 || view_of(overlays, time).is_some();
    let region = layers[first..]
        .iter()
        .map(|painted| painted.reach(size))
        .chain(everything.then_some(whole))
        .chain(
            overlays
                .iter()
                .map(|overlay| overlay.bounds(time).or(whole)),
        )
        .flatten()
        .reduce(Region::union);
    let Some(region) = region else {
        return Ok(canvas);
    };
    let mut linear = SCRATCH
        .take()
        .filter(|scratch| overlays.is_empty() && (scratch.width, scratch.height) == size)
        .map_or_else(
            || LinearCanvas::blank(size.0, size.1, Space::Rec709),
            |scratch| scratch.with_threads(linear::default_threads()),
        );
    let hidden = layers
        .get(first)
        .filter(|_| !everything)
        .and_then(|painted| painted.hides(size));
    linear.load_around(&canvas, region, hidden);
    compose(&mut linear, &layers[first..], overlays, time)?;
    if color == ColorSpace::DisplayP3 {
        clip_effects::to_display_p3(&mut linear);
    }
    canvas.keep(&linear, region);
    if overlays.is_empty() {
        SCRATCH.set(Some(linear));
    }
    Ok(canvas)
}

fn linear_composite(
    timeline: &Timeline,
    backdrop: Option<&LinearCanvas>,
    painted: &[Painted<'_>],
    overlays: &[&dyn Overlay],
    time: FrameTime,
) -> Result<LinearCanvas> {
    let Rgb(color) = timeline.background;
    let mut canvas = backdrop.cloned().unwrap_or_else(|| {
        LinearCanvas::filled(
            timeline.width,
            timeline.height,
            Space::Rec709,
            color.map(|channel| f32::from(channel) / 255.0),
        )
    });
    compose(&mut canvas, painted, overlays, time)?;
    if timeline.color == ColorSpace::DisplayP3 {
        clip_effects::to_display_p3(&mut canvas);
    }
    Ok(canvas)
}

pub(super) fn compose(
    canvas: &mut LinearCanvas,
    painted: &[Painted<'_>],
    overlays: &[&dyn Overlay],
    time: FrameTime,
) -> Result<()> {
    let Some(view) = view_of(overlays, time) else {
        for layer in painted {
            paint_layer(canvas, layer, None)?;
        }
        for overlay in overlays {
            overlay.draw(time, canvas)?;
        }
        return Ok(());
    };
    let mut unzoomed = overlays
        .iter()
        .any(|overlay| overlay.reads_frame(time))
        .then(|| canvas.clone());
    if let Some(unzoomed) = &mut unzoomed {
        for layer in painted {
            paint_layer(unzoomed, layer, None)?;
        }
        canvas.show_canvas_through(unzoomed, view);
    } else {
        let background = canvas.clone();
        canvas.paint_canvas_through(&background, view);
        for layer in painted {
            paint_layer(canvas, layer, Some(view))?;
        }
    }
    let (zooming, drawn): (Vec<&dyn Overlay>, Vec<&dyn Overlay>) = overlays
        .iter()
        .partition(|overlay| overlay.view(time).is_some());
    for overlay in drawn {
        overlay.draw_through(time, view, unzoomed.as_mut(), canvas)?;
    }
    for overlay in zooming {
        overlay.draw(time, canvas)?;
    }
    Ok(())
}

enum Drawn {
    Placed,
    Zoomable(Frame),
    Framed,
    Cropped(Effects),
}

struct Ready {
    sample: usize,
    picture: Frame,
    at: (i64, i64),
    display_p3: bool,
    drawn: Drawn,
    reductions: Arc<Reductions>,
}

impl Ready {
    fn covers(&self, background: &WidePicture) -> bool {
        matches!((&self.drawn, &self.picture), (Drawn::Placed, Frame::Wide(picture))
            if self.at == (0, 0)
                && (picture.width, picture.height) == (background.width, background.height)
                && (picture.depth, picture.subsampling)
                    == (background.depth, background.subsampling))
    }
}

fn prepared(
    picture: Frame,
    layer: &Layer,
    zoomed: bool,
    hdr: bool,
    surface: Surface,
) -> Result<(Frame, (i64, i64), Drawn)> {
    if layer.effects.is_some() {
        return Ok((picture, (0, 0), Drawn::Placed));
    }
    let size = picture.size();
    let placement = place(size, layer.rect, layer.fit);
    let framing = zoom::Framing::new(size, zoom::bounds(layer.rect), layer.fit);
    let whole = placement.crop == (0, 0, size.0, size.1);
    let shrinks = cursor_layer::sprite_level(framing.scale.0.min(framing.scale.1)) > 0;
    if whole && (shrinks || (hdr && matches!(picture, Frame::Wide(_)))) {
        return Ok((picture, placement.at, Drawn::Framed));
    }
    if shrinks {
        let cropped = Effects {
            crop: Some(framing.crop_of(size)),
            ..Effects::default()
        };
        return Ok((picture, placement.at, Drawn::Cropped(cropped)));
    }
    let drawn = if zoomed {
        Drawn::Zoomable(picture.clone())
    } else {
        Drawn::Placed
    };
    let picture = if surface.deep() && placement.scaled != size {
        deepened(picture)
    } else {
        picture
    };
    Ok((shaped_decoded(picture, placement)?, placement.at, drawn))
}

fn shrink_of(layer: &Layer, size: (usize, usize), canvas: (usize, usize)) -> f64 {
    if let Some(effects) = &layer.effects {
        let place = Place {
            rect: layer.rect,
            fit: layer.fit,
            time: 0.0,
            opacity: 1.0,
        };
        return clip_effects::scale(effects, place, size, canvas);
    }
    zoom::Framing::new(size, zoom::bounds(layer.rect), layer.fit)
        .through(State::IDENTITY)
        .inverse()
        .map_or(1.0, Affine::scale)
}

fn framed_view(
    layer: &Layer,
    lens: &Lens,
    index: usize,
    frame: u64,
    size: (usize, usize),
) -> Option<Affine> {
    let state = lens.state(index, frame);
    if state == State::IDENTITY && place(size, layer.rect, layer.fit).scaled == size {
        return None;
    }
    let framing = zoom::Framing::new(size, zoom::bounds(layer.rect), layer.fit);
    Some(framing.through(state))
}

fn retire(picture: Frame) {
    match picture {
        Frame::Eight(Picture { y, u, v, .. }) => spare::retire([y, u, v]),
        Frame::Wide(WidePicture { y, u, v, .. }) => spare::retire([y, u, v]),
    }
}

fn unpainted(like: &WidePicture) -> WidePicture {
    let [y, u, v] = [&like.y, &like.u, &like.v].map(|plane| spare::unpainted(plane.len()));
    WidePicture { y, u, v, ..*like }
}

struct Decoded {
    index: usize,
    picture: Frame,
    reductions: Arc<Reductions>,
}

struct Ahead<'a> {
    layer: &'a Layer,
    canvas: (usize, usize),
    surface: Surface,
    base: Option<Arc<WidePicture>>,
    threads: usize,
    reduces: bool,
}

impl Ahead<'_> {
    fn ready(&self, index: usize, picture: Frame) -> Result<Decoded> {
        let reductions = Arc::<Reductions>::default();
        if let Some(base) = &self.base {
            let (picture, at, drawn) = prepared(picture, self.layer, false, false, self.surface)?;
            if matches!(drawn, Drawn::Placed) && at == (0, 0) && picture.size() == self.canvas {
                let mut sheet = unpainted(base);
                sheet.cover(&picture, at, self.threads);
                retire(picture);
                return Ok(Decoded {
                    index,
                    picture: Frame::Wide(sheet),
                    reductions,
                });
            }
            return Ok(Decoded {
                index,
                picture,
                reductions,
            });
        }
        if self.reduces {
            let scale = shrink_of(self.layer, picture.size(), self.canvas);
            let canvas = LinearCanvas::blank(1, 1, Space::Rec709).with_threads(self.threads);
            match &picture {
                Frame::Eight(picture) => drop(reductions.drawn_at(scale, &canvas, picture)),
                Frame::Wide(picture) => drop(reductions.drawn_at(scale, &canvas, picture)),
            }
        }
        Ok(Decoded {
            index,
            picture,
            reductions,
        })
    }
}

struct Reel {
    rx: Receiver<Result<Decoded>>,
}

impl Reel {
    fn start<'scope>(
        scope: &'scope Scope<'scope, '_>,
        clip: &'scope Clip,
        space: Space,
        wanted: &[usize],
        ahead: Ahead<'scope>,
    ) -> Result<Self> {
        let jobs = clip.sparse_jobs(wanted)?;
        let (threads, surface) = (ahead.threads, ahead.surface);
        let (tx, rx) = sync_channel(1);
        scope.spawn(move || {
            let send = |index: usize, picture: Frame| {
                Ok(tx.send(Ok(ahead.ready(index, picture)?)).is_ok())
            };
            let outcome = if is_hdr(clip.signal.transfer) {
                sdr_frames(clip, &jobs, &send)
            } else if surface.deep()
                && (clip.source_colors.is_some() || clip.bit_depth() > 8 || clip.color.full())
            {
                deep_frames(clip, threads, &jobs, &send)
            } else {
                clip.run(&jobs, 1, &|_, frames: &mut Frames<'_>| {
                    while let Some((index, picture)) = frames.next()? {
                        let picture = clip.in_space(space, threads, picture);
                        if !send(index, Frame::Eight(picture))? {
                            break;
                        }
                    }
                    Ok(())
                })
                .map(drop)
            };
            if let Err(error) = outcome {
                drop(tx.send(Err(error)));
            }
        });
        Ok(Self { rx })
    }

    fn picture(&mut self, wanted: usize) -> Result<Decoded> {
        loop {
            let next = self.rx.recv().map_err(|_| {
                anyhow!("the video decoder stopped before the frame the timeline needs")
            })??;
            if next.index == wanted {
                return Ok(next);
            }
        }
    }
}

type PictureSender<'a> = dyn Fn(usize, Frame) -> Result<bool> + Sync + 'a;

fn sdr_frames(clip: &Clip, jobs: &[h264::Job], send: &PictureSender<'_>) -> Result<()> {
    let portable = ToSdr::new(clip.signal.transfer);
    clip.run_full_depth(jobs, 1, &|_, frames: &mut Frames<'_, Frame>| {
        #[cfg(target_os = "macos")]
        let studio = super::studio_sdr::StudioSdr::open(clip.signal, clip.hdr_metadata);
        while let Some((index, image)) = frames.next()? {
            let wide = image.into_wide(10, Subsampling::Yuv420);
            #[cfg(target_os = "macos")]
            if let Some(studio) = &studio
                && let Some(mapped) = studio.convert(&wide)?
            {
                if !send(index, Frame::Wide(mapped))? {
                    break;
                }
                continue;
            }
            let mut picture = wide.to_8bit().limited(clip.color);
            portable.apply(&mut picture);
            if !send(index, Frame::Eight(picture))? {
                break;
            }
        }
        Ok(())
    })
    .map(drop)
}

fn deep_frames(
    clip: &Clip,
    threads: usize,
    jobs: &[h264::Job],
    send: &PictureSender<'_>,
) -> Result<()> {
    clip.run_full_depth(jobs, 1, &|_, frames: &mut Frames<'_, Frame>| {
        while let Some((index, image)) = frames.next()? {
            let picture = match (clip.source_colors, deepened(image)) {
                (Some(colors), Frame::Wide(wide)) => {
                    Frame::Wide(colors.wide_in(threads, &wide, WORKING_DEPTH)?)
                }
                (_, picture) => picture.limited(clip.color),
            };
            if !send(index, picture)? {
                break;
            }
        }
        Ok(())
    })
    .map(drop)
}

fn deepened(image: Frame) -> Frame {
    match image {
        Frame::Eight(picture) => Frame::Wide(WidePicture::from_8bit(picture, WORKING_DEPTH)),
        wide @ Frame::Wide(_) => wide,
    }
}

fn sample_of(layer: &Layer, clip: &Clip, frame: u64, rate: (u32, u32)) -> usize {
    clip.frame_at(clip.first_pts() + layer.source_time(frame, rate))
}

fn wanted(layer: &Layer, clip: &Clip, frames: &[u64], rate: (u32, u32)) -> Vec<usize> {
    let mut list: Vec<usize> = frames
        .iter()
        .filter(|frame| layer.covers(**frame))
        .map(|frame| sample_of(layer, clip, *frame, rate))
        .collect();
    list.dedup();
    list
}

fn still(path: &Path, color: ColorSpace, surface: Surface) -> Result<Frame> {
    let space = match color {
        ColorSpace::Rec709 => PictureSpace::Video,
        ColorSpace::DisplayP3 => PictureSpace::DisplayP3,
    };
    let image = crate::tools::image::load_in(path, space)
        .with_context(|| format!("cannot read the picture {}", path.display()))?;
    if surface.deep() {
        return deep_still(&image.to_rgb16()).map(Frame::Wide);
    }
    Ok(Frame::Eight(planes(&image.to_rgb8())))
}

fn deep_still(image: &ImageBuffer<Rgb<u16>, Vec<u16>>) -> Result<WidePicture> {
    let unit = f32::from(1u16 << (WORKING_DEPTH - 8));
    let code = |value: f32| (value * unit).round() as u16;
    let mut planes = [(); 3].map(|()| Vec::with_capacity(image.pixels().len()));
    for Rgb(pixel) in image.pixels() {
        let [red, green, blue] = pixel.map(|channel| f32::from(channel) / f32::from(u16::MAX));
        let luma = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
        planes[0].push(code(16.0 + 219.0 * luma));
        planes[1].push(code(128.0 + 224.0 * (blue - luma) / 1.8556));
        planes[2].push(code(128.0 + 224.0 * (red - luma) / 1.5748));
    }
    let size = (image.width() as usize, image.height() as usize);
    WidePicture::new(size, WORKING_DEPTH, Subsampling::Yuv444, planes)
}

pub(super) struct Media {
    clips: Vec<Option<Clip>>,
    overlays: Vec<Box<dyn Overlay>>,
    backdrop: Option<LinearCanvas>,
    lens: Arc<Lens>,
}

impl Media {
    fn has_hdr(&self) -> bool {
        self.clips
            .iter()
            .flatten()
            .any(|clip| is_hdr(clip.signal.transfer))
    }

    pub(super) fn open(timeline: &Timeline, frames: Option<&[u64]>) -> Result<Self> {
        let clips = timeline
            .layers
            .iter()
            .map(|layer| {
                let source = &timeline.sources[layer.source];
                let shown =
                    frames.is_none_or(|frames| frames.iter().any(|frame| layer.covers(*frame)));
                match source.kind {
                    Kind::Video if shown => Clip::open(&source.path)
                        .with_context(|| format!("cannot read the video {}", source.path.display()))
                        .map(Some),
                    _ => Ok(None),
                }
            })
            .collect::<Result<Vec<_>>>()?;
        let lens = Arc::new(lens(timeline, &clips)?);
        let overlays = overlays(timeline, &clips, &lens)?;
        let backdrop = timeline
            .backdrop
            .as_ref()
            .map(|backdrop| {
                backdrop_layer::render(
                    backdrop,
                    (timeline.width, timeline.height),
                    timeline.color.pictures(),
                )
            })
            .transpose()?;
        Ok(Self {
            clips,
            overlays,
            backdrop,
            lens,
        })
    }
}

fn lens(timeline: &Timeline, clips: &[Option<Clip>]) -> Result<Lens> {
    let videos = video_sources(&timeline.sources);
    let follows = timeline.zooms.iter().any(|zoom| zoom.follow_cursor);
    let named = match &timeline.cursor {
        Some(cursor) if follows => cursor_layer::samples_files(cursor, &videos)?,
        _ => Vec::new(),
    };
    let mut tracks: HashMap<usize, Arc<zoom::Track>> = HashMap::new();
    let mut clips_seen = Vec::with_capacity(timeline.layers.len());
    for (layer, clip) in timeline.layers.iter().zip(clips) {
        let source = &timeline.sources[layer.source];
        let cursor = if let Some(track) = tracks.get(&layer.source) {
            Arc::clone(track)
        } else {
            let file = named
                .iter()
                .find(|(id, _)| *id == source.id)
                .map(|(_, file)| file.clone())
                .unwrap_or_else(|| cursor_layer::sidecar(&source.path));
            let samples = if follows && source.kind == Kind::Video {
                zoom::cursor_samples(&file)?
            } else {
                Vec::new()
            };
            let track = Arc::new(samples);
            tracks.insert(layer.source, Arc::clone(&track));
            track
        };
        clips_seen.push(LensClip {
            layer: layer.clone(),
            picture: clip.as_ref().map(|clip| (clip.width, clip.height)),
            cursor,
        });
    }
    Ok(Lens {
        zooms: timeline.zooms.clone(),
        rate: timeline.rate,
        canvas: (timeline.width, timeline.height),
        clips: clips_seen,
    })
}

fn scene(timeline: &Timeline, clips: &[Option<Clip>]) -> Scene {
    let clips = timeline
        .layers
        .iter()
        .zip(clips)
        .enumerate()
        .filter_map(|(index, (layer, clip))| {
            let clip = clip.as_ref()?;
            let size = (clip.width.max(1) as f64, clip.height.max(1) as f64);
            let placement = place((clip.width, clip.height), layer.rect, layer.fit);
            let (left, top, width, height) = placement.crop;
            let crop = match &layer.effects {
                Some(effects) => effects.crop.map_or(FloatRect::WHOLE, |crop| FloatRect {
                    x: crop.x,
                    y: crop.y,
                    width: crop.width,
                    height: crop.height,
                }),
                None => FloatRect {
                    x: left as f64 / size.0,
                    y: top as f64 / size.1,
                    width: width as f64 / size.0,
                    height: height as f64 / size.1,
                },
            };
            Some(SceneClip {
                source: timeline.sources[layer.source].id.clone(),
                layer: index,
                start: layer.start,
                end: layer.end,
                from: layer.from,
                speed: layer.speed,
                crop,
                drawn: FloatRect {
                    x: placement.at.0 as f64,
                    y: placement.at.1 as f64,
                    width: placement.scaled.0 as f64,
                    height: placement.scaled.1 as f64,
                },
            })
        })
        .collect();
    Scene {
        width: timeline.width,
        height: timeline.height,
        rate: timeline.rate,
        videos: video_sources(&timeline.sources),
        clips,
    }
}

fn overlays(
    timeline: &Timeline,
    clips: &[Option<Clip>],
    lens: &Arc<Lens>,
) -> Result<Vec<Box<dyn Overlay>>> {
    let scene = scene(timeline, clips);
    let (pointer, halo) = match &timeline.cursor {
        Some(cursor) => cursor_layer::layers_through(cursor, &scene, Some(Arc::clone(lens)))?,
        None => (None, None),
    };
    let camera = match &timeline.camera {
        Some(camera) => camera_layer::layers(camera, &scene, Some(Arc::clone(lens)))?,
        None => Vec::new(),
    };
    let size = (timeline.width, timeline.height);
    let annotations = match &timeline.annotations {
        Some(annotations) => annotation_layer::layer(
            annotations,
            &image_sources(&timeline.sources),
            size,
            timeline.rate,
            timeline.length,
            timeline.color.pictures(),
        )?,
        None => None,
    };
    let transitions = transition_layer::layer(&timeline.transitions, size);
    Ok(pointer
        .into_iter()
        .chain(camera)
        .chain(halo)
        .chain(annotations)
        .chain(transitions)
        .collect())
}

impl Timeline {
    pub(super) fn fitted(&self, (max_width, max_height): (usize, usize)) -> Self {
        let scale = (max_width as f64 / self.width as f64)
            .min(max_height as f64 / self.height as f64)
            .min(1.0);
        self.resized((
            even(self.width as f64 * scale).max(SIDE_MIN as usize),
            even(self.height as f64 * scale).max(SIDE_MIN as usize),
        ))
    }

    fn resized(&self, (width, height): (usize, usize)) -> Self {
        let across = width as f64 / self.width as f64;
        let down = height as f64 / self.height as f64;
        let scale = across.min(down);
        let mut out = self.clone();
        out.width = width;
        out.height = height;
        if let Some(camera) = &mut out.camera {
            camera_layer::scale_rects(camera, scale);
        }
        for layer in &mut out.layers {
            let rect = layer.rect;
            layer.rect = Rect {
                x: (rect.x as f64 * across).round() as i64,
                y: (rect.y as f64 * down).round() as i64,
                width: ((f64::from(rect.width) * across).round() as u32).max(2),
                height: ((f64::from(rect.height) * down).round() as u32).max(2),
            };
            if let Some(effects) = &mut layer.effects {
                effects.scaled(scale);
            }
        }
        out
    }
}

fn sound_frames(sound: &Sound, (num, den): (u32, u32), length: u64) -> [u64; 2] {
    let fps = f64::from(num) / f64::from(den);
    let start = (sound.start * fps).floor().max(0.0) as u64;
    let end = sound.duration.map_or(length, |duration| {
        ((sound.start + duration) * fps).ceil() as u64
    });
    [start.min(length), end.min(length).max(start.min(length))]
}

pub(super) fn changed_ranges(old: &Timeline, new: &Timeline) -> Vec<[u64; 2]> {
    let length = old.length.max(new.length);
    if (
        old.width,
        old.height,
        old.rate,
        old.background,
        old.color,
        &old.transitions,
        &old.cursor,
        &old.camera,
        &old.backdrop,
        &old.zooms,
    ) != (
        new.width,
        new.height,
        new.rate,
        new.background,
        new.color,
        &new.transitions,
        &new.cursor,
        &new.camera,
        &new.backdrop,
        &new.zooms,
    ) {
        return vec![[0, length]];
    }
    let pictures = |timeline: &Timeline| -> Vec<(Layer, PathBuf)> {
        timeline
            .layers
            .iter()
            .map(|layer| {
                let path = timeline.sources[layer.source].path.clone();
                (
                    Layer {
                        source: 0,
                        ..layer.clone()
                    },
                    path,
                )
            })
            .collect()
    };
    let sounds = |timeline: &Timeline| -> Vec<(Sound, PathBuf)> {
        timeline
            .sounds
            .iter()
            .map(|sound| {
                let path = timeline.sources[sound.source].path.clone();
                (
                    Sound {
                        source: 0,
                        ..sound.clone()
                    },
                    path,
                )
            })
            .collect()
    };
    let mut ranges = Vec::new();
    let notes = |timeline: &Timeline| {
        timeline.annotations.as_ref().map_or_else(Vec::new, |plan| {
            annotation_layer::resolved(plan, &image_sources(&timeline.sources), timeline.length)
        })
    };
    let (before, after) = (notes(old), notes(new));
    for index in 0..before.len().max(after.len()) {
        if before.get(index) != after.get(index) {
            for item in [before.get(index), after.get(index)].into_iter().flatten() {
                ranges.push([item.start, item.end.min(length)]);
            }
        }
    }
    let (before, after) = (pictures(old), pictures(new));
    for index in 0..before.len().max(after.len()) {
        if before.get(index) != after.get(index) {
            for (layer, _) in [before.get(index), after.get(index)].into_iter().flatten() {
                ranges.push([layer.start, layer.end.min(length)]);
            }
        }
    }
    let (before, after) = (sounds(old), sounds(new));
    for index in 0..before.len().max(after.len()) {
        if before.get(index) != after.get(index) {
            if let Some((sound, _)) = before.get(index) {
                ranges.push(sound_frames(sound, old.rate, length));
            }
            if let Some((sound, _)) = after.get(index) {
                ranges.push(sound_frames(sound, new.rate, length));
            }
        }
    }
    if old.length != new.length {
        ranges.push([old.length.min(new.length), length]);
    }
    ranges.retain(|range| range[0] < range[1]);
    ranges.sort_unstable();
    let mut merged: Vec<[u64; 2]> = Vec::new();
    for range in ranges {
        match merged.last_mut() {
            Some(last) if range[0] <= last[1] => last[1] = last[1].max(range[1]),
            _ => merged.push(range),
        }
    }
    merged
}

pub(super) fn render_frames(
    timeline: &Timeline,
    media: &Media,
    frames: &[u64],
    sink: &mut dyn FnMut(u64, Picture) -> Result<()>,
) -> Result<()> {
    composite(
        timeline,
        media,
        frames,
        false,
        Surface::Eight,
        &mut |frame, made| sink(frame, made.into_picture()),
    )
}

pub(super) fn render_wide(
    timeline: &Timeline,
    media: &Media,
    frames: &[u64],
    (depth, subsampling): (u8, Subsampling),
    sink: &mut dyn FnMut(u64, WidePicture) -> Result<()>,
) -> Result<()> {
    let surface = Surface::Wide(depth, subsampling);
    composite(
        timeline,
        media,
        frames,
        false,
        surface,
        &mut |frame, made| sink(frame, made.into_wide(depth, subsampling)?),
    )
}

pub(super) fn render_images(
    timeline: &Timeline,
    media: &Media,
    frames: &[u64],
    sink: &mut dyn FnMut(u64, RgbImage) -> Result<()>,
) -> Result<()> {
    composite(
        timeline,
        media,
        frames,
        false,
        Surface::Rgb,
        &mut |frame, made| sink(frame, made.to_rgb()?),
    )
}

pub(super) fn render_snapped(
    timeline: &Timeline,
    media: &Media,
    frame: u64,
    sink: &mut dyn FnMut(u64, Picture) -> Result<()>,
) -> Result<()> {
    composite(
        timeline,
        media,
        &[frame],
        true,
        Surface::Eight,
        &mut |frame, made| sink(frame, made.into_picture()),
    )
}

fn always_covered(timeline: &Timeline, media: &Media, frames: &[u64], hdr: &[bool]) -> bool {
    let Some(layer) = timeline.layers.first() else {
        return false;
    };
    let (num, den) = timeline.rate;
    timeline.color == ColorSpace::Rec709
        && timeline.zooms.is_empty()
        && media.backdrop.is_none()
        && layer.effects.is_none()
        && !hdr.first().copied().unwrap_or(true)
        && frames.iter().all(|&frame| {
            let time = FrameTime {
                frame,
                seconds: frame as f64 * f64::from(den) / f64::from(num),
            };
            let viewed = media
                .overlays
                .iter()
                .any(|overlay| overlay.active(time) && overlay.view(time).is_some());
            !viewed && (!layer.covers(frame) || layer.alpha(frame) >= 1.0)
        })
}

pub(super) fn composite(
    timeline: &Timeline,
    media: &Media,
    frames: &[u64],
    snap: bool,
    surface: Surface,
    sink: &mut dyn FnMut(u64, Composite) -> Result<()>,
) -> Result<()> {
    let clips = &media.clips;
    let space = match timeline.color {
        ColorSpace::Rec709 => Space::Rec709,
        ColorSpace::DisplayP3 => Space::DisplayP3,
    };
    let hdr: Vec<bool> = clips
        .iter()
        .map(|clip| {
            clip.as_ref()
                .is_some_and(|clip| is_hdr(clip.signal.transfer))
        })
        .collect();
    let background = solid(timeline.width, timeline.height, timeline.background);
    let wide_background = match surface {
        Surface::Wide(depth, subsampling) => Some(Arc::new(
            Frame::Eight(background.clone()).into_wide(depth, subsampling),
        )),
        Surface::Eight | Surface::Rgb => None,
    };
    let count = timeline.layers.len();
    let base = wide_background
        .as_ref()
        .filter(|_| !snap && always_covered(timeline, media, frames, &hdr))
        .map(Arc::clone);
    std::thread::scope(|scope| -> Result<()> {
        let mut reels: Vec<Option<Reel>> = (0..count).map(|_| None).collect();
        let mut ready: Vec<Option<Ready>> = (0..count).map(|_| None).collect();
        for (at, &frame) in frames.iter().enumerate() {
            let mut painted: Vec<(usize, f32)> = Vec::new();
            for (index, layer) in timeline.layers.iter().enumerate() {
                if !layer.covers(frame) {
                    if frame >= layer.end {
                        reels[index] = None;
                        ready[index] = None;
                    }
                    continue;
                }
                let key = match &clips[index] {
                    Some(clip) => {
                        let fetch = |sample: usize| {
                            if snap {
                                clip.keyframe_at(sample)
                            } else {
                                Ok(sample)
                            }
                        };
                        if reels[index].is_none() {
                            let list = wanted(layer, clip, frames, timeline.rate)
                                .into_iter()
                                .map(fetch)
                                .collect::<Result<Vec<_>>>()?;
                            let reel = Reel::start(
                                scope,
                                clip,
                                space,
                                &list,
                                Ahead {
                                    layer,
                                    canvas: (timeline.width, timeline.height),
                                    surface,
                                    base: base.clone().filter(|_| index == 0),
                                    threads: linear::default_threads(),
                                    reduces: timeline.color == ColorSpace::Rec709
                                        && surface != Surface::Rgb,
                                },
                            )?;
                            reels[index] = Some(reel);
                        }
                        fetch(sample_of(layer, clip, frame, timeline.rate))?
                    }
                    None => 0,
                };
                if ready[index]
                    .as_ref()
                    .is_none_or(|shown| shown.sample != key)
                {
                    let (picture, display_p3, reductions) =
                        match (&clips[index], reels[index].as_mut()) {
                            (Some(clip), Some(reel)) => {
                                let decoded = reel.picture(key)?;
                                let (picture, display_p3) = match decoded.picture {
                                    Frame::Eight(picture)
                                        if timeline.color == ColorSpace::DisplayP3
                                            && !hdr[index] =>
                                    {
                                        if clip.source_colors.is_some() {
                                            (Frame::Eight(picture), true)
                                        } else if surface.deep() {
                                            (Frame::Eight(picture), false)
                                        } else {
                                            let (picture, converted) = in_display_p3(picture)?;
                                            (Frame::Eight(picture), converted)
                                        }
                                    }
                                    picture => (picture, false),
                                };
                                (picture, display_p3, decoded.reductions)
                            }
                            _ => (
                                still(
                                    &timeline.sources[layer.source].path,
                                    timeline.color,
                                    surface,
                                )?,
                                timeline.color == ColorSpace::DisplayP3,
                                Arc::default(),
                            ),
                        };
                    let zoomed = !timeline.zooms.is_empty();
                    let (picture, at, drawn) =
                        prepared(picture, layer, zoomed, hdr[index], surface)?;
                    let shown = ready[index].replace(Ready {
                        sample: key,
                        picture,
                        at,
                        display_p3,
                        drawn,
                        reductions,
                    });
                    if let Some(shown) = shown {
                        retire(shown.picture);
                    }
                }
                let alpha = layer.alpha(frame);
                if alpha > 0.0 && ready[index].is_some() {
                    painted.push((index, alpha));
                }
            }
            let finished = base.is_some()
                && painted.first().is_some_and(|&(index, _)| index == 0)
                && clips[0].as_ref().is_some_and(|clip| {
                    let layer = &timeline.layers[0];
                    frames.get(at + 1).is_none_or(|&next| {
                        !layer.covers(next)
                            || sample_of(layer, clip, next, timeline.rate)
                                != sample_of(layer, clip, frame, timeline.rate)
                    })
                });
            let sheet = ready
                .first_mut()
                .filter(|_| finished)
                .and_then(|shown| {
                    shown.take_if(|shown| {
                        wide_background
                            .as_deref()
                            .is_some_and(|background| shown.covers(background))
                    })
                })
                .map(|shown| shown.picture);
            if sheet.is_some() {
                painted.remove(0);
            }
            let layers: Vec<Painted<'_>> = painted
                .iter()
                .filter_map(|&(index, alpha)| {
                    let layer = &timeline.layers[index];
                    let shown = ready[index].as_ref()?;
                    let (picture, through) = match &shown.drawn {
                        Drawn::Zoomable(raw) => {
                            let view = media.lens.picture_view(index, frame, raw.size());
                            (view.map_or(&shown.picture, |_| raw), view)
                        }
                        Drawn::Framed => {
                            let size = shown.picture.size();
                            let view = framed_view(layer, &media.lens, index, frame, size);
                            (&shown.picture, view)
                        }
                        Drawn::Placed | Drawn::Cropped(_) => (&shown.picture, None),
                    };
                    let effects = match &shown.drawn {
                        Drawn::Cropped(cropped) => Some(cropped),
                        _ => layer.effects.as_ref(),
                    };
                    Some(Painted {
                        picture,
                        at: shown.at,
                        alpha,
                        display_p3: shown.display_p3,
                        effects: effects.map(|effects| {
                            (
                                effects,
                                Place {
                                    rect: layer.rect,
                                    fit: layer.fit,
                                    time: layer.effect_time(frame, timeline.rate),
                                    opacity: alpha,
                                },
                                media.lens.state(index, frame),
                            )
                        }),
                        through,
                        reductions: Arc::clone(&shown.reductions),
                    })
                })
                .collect();
            let (num, den) = timeline.rate;
            let time = FrameTime {
                frame,
                seconds: frame as f64 * f64::from(den) / f64::from(num),
            };
            let overlays: Vec<&dyn Overlay> = media
                .overlays
                .iter()
                .map(AsRef::as_ref)
                .filter(|overlay| overlay.active(time))
                .collect();
            let backdrop = media.backdrop.as_ref();
            let everything = backdrop.is_some()
                || view_of(&overlays, time).is_some()
                || timeline.color == ColorSpace::DisplayP3;
            let translucent = if everything {
                Some(0)
            } else {
                layers
                    .iter()
                    .zip(&painted)
                    .position(|(painted, &(index, _))| {
                        painted.alpha < 1.0
                            || painted.effects.is_some()
                            || painted.through.is_some()
                            || (hdr[index] && matches!(painted.picture, Frame::Wide(_)))
                    })
                    .or_else(|| (!overlays.is_empty()).then_some(layers.len()))
            };
            let linear = match surface {
                Surface::Eight => backdrop.is_some(),
                Surface::Rgb => translucent.is_some(),
                Surface::Wide(..) => everything,
            };
            let first = translucent.unwrap_or(layers.len());
            let made = if linear {
                Composite::Linear(linear_composite(
                    timeline, backdrop, &layers, &overlays, time,
                )?)
            } else {
                let color = timeline.color;
                Composite::Picture(match (sheet, &wide_background) {
                    (Some(Frame::Wide(sheet)), _) => {
                        Frame::Wide(blend_onto(sheet, &layers, first, &overlays, time, color)?)
                    }
                    (_, Some(sheet)) => Frame::Wide(blend_region(
                        &**sheet, &layers, first, &overlays, time, color,
                    )?),
                    (_, None) => Frame::Eight(blend_region(
                        &background,
                        &layers,
                        first,
                        &overlays,
                        time,
                        color,
                    )?),
                })
            };
            sink(frame, made)?;
        }
        Ok(())
    })
}

fn sound_lead(path: &Path) -> Option<f64> {
    let clip = Clip::open(path).ok()?;
    let audio = clip.movie.tracks.iter().find(|track| track.is_audio())?;
    let start = audio.edit.empty as f64 / f64::from(clip.movie.timescale.max(1));
    Some(clip.first_pts() - start)
}

pub(super) fn aligned(sound: &Sound, path: &Path) -> Option<Sound> {
    if !sound.implicit {
        return Some(sound.clone());
    }
    shifted(sound, sound_lead(path)?)
}

pub(super) fn shifted(sound: &Sound, lead: f64) -> Option<Sound> {
    let mut sound = sound.clone();
    let from = sound.from + lead;
    if from < 0.0 {
        sound.start -= from / sound.speed;
        let left = sound.duration? + from / sound.speed;
        if left <= 0.0 {
            return None;
        }
        sound.duration = Some(left);
        sound.from = 0.0;
    } else {
        sound.from = from;
    }
    Some(sound)
}

pub(super) fn sha256(path: &Path) -> Result<String> {
    let mut file = File::open(path).with_context(|| format!("cannot read {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .flat_map(|byte| {
            [
                char::from(DIGITS[usize::from(byte >> 4)]),
                char::from(DIGITS[usize::from(byte & 15)]),
            ]
        })
        .collect())
}

fn range(args: &Args, length: u64) -> Result<(u64, u64)> {
    let first = args.opt_int("start_frame").map_or(0, |value| value as u64);
    let last = args
        .opt_int("end_frame")
        .map_or(length, |value| value as u64);
    if first >= last || last > length {
        return Err(invalid(format!(
            "`start_frame` and `end_frame` must pick a non-empty range inside the {length} timeline frames"
        )));
    }
    Ok((first, last))
}

pub(super) fn check_inputs(timeline: &Timeline, target: &Path) -> Result<()> {
    if timeline
        .sources
        .iter()
        .any(|source| same_file(&source.path, target))
    {
        return Err(invalid("`output` must not be one of the plan's sources"));
    }
    Ok(())
}

fn encoder_option(args: &Args) -> Option<&'static str> {
    ["video_bitrate", "keyframe_interval"]
        .into_iter()
        .find(|name| args.has(name))
        .or_else(|| args.bool("require_hardware").then_some("require_hardware"))
}

fn output_size(args: &Args, canvas: (usize, usize)) -> Result<(usize, usize)> {
    let asked = |name| args.opt_int(name).map(|value| value as usize);
    let (asked_width, asked_height) = (asked("output_width"), asked("output_height"));
    for (name, side, limit) in [
        ("output_width", asked_width, canvas.0),
        ("output_height", asked_height, canvas.1),
    ] {
        if side.is_some_and(|side| side % 2 != 0 || side > limit) {
            return Err(invalid(format!(
                "`{name}` must be an even number no larger than the canvas, which is {}x{}",
                canvas.0, canvas.1
            )));
        }
    }
    let shape = canvas.0 as f64 / canvas.1 as f64;
    let least = SIDE_MIN as usize;
    match (asked_width, asked_height) {
        (None, None) => Ok(canvas),
        (Some(width), None) => Ok((width, even(width as f64 / shape).max(least))),
        (None, Some(height)) => Ok((even(height as f64 * shape).max(least), height)),
        (Some(width), Some(height)) => {
            let across = (width as f64 - height as f64 * shape).abs();
            let down = (height as f64 - width as f64 / shape).abs();
            if across.min(down) > SHAPE_SLACK {
                return Err(invalid(format!(
                    "`output_width` {width} and `output_height` {height} do not keep the shape of the {}x{} canvas; set only one of them to have the other worked out",
                    canvas.0, canvas.1
                )));
            }
            Ok((width, height))
        }
    }
}

fn timeline_render(args: &Args) -> Result<Output> {
    let mut timeline = Plan::read(args.str("plan")?)?.resolve()?;
    let mode = args.str("mode")?;
    match args.str("output_color")? {
        "canvas" => {}
        _ if mode == "audio" => {
            return Err(invalid("`output_color` does not apply to mode audio"));
        }
        "display-p3" => timeline.color = ColorSpace::DisplayP3,
        _ => timeline.color = ColorSpace::Rec709,
    }
    if mode != "video"
        && let Some(name) = encoder_option(args)
    {
        return Err(invalid(format!(
            "`{name}` applies to mode video, not to mode {mode}"
        )));
    }
    if mode != "video"
        && let Some(name) = ["output_width", "output_height"]
            .into_iter()
            .find(|name| args.opt_int(name).is_some())
    {
        return Err(invalid(format!("`{name}` applies only to mode video")));
    }
    match mode {
        "frames" => render_stills(args, &timeline),
        "audio" => render_audio(args, &timeline),
        "gif" => timeline_gif::render_gif(args, &timeline),
        _ => {
            let size = output_size(args, (timeline.width, timeline.height))?;
            render_video(args, &timeline.resized(size))
        }
    }
}

fn rate_json(timeline: &Timeline) -> Value {
    json!({ "num": timeline.rate.0, "den": timeline.rate.1 })
}

pub(super) fn chunks(frames: &[u64], most: usize, least: usize) -> Vec<&[u64]> {
    let count = (frames.len() / least.max(1)).clamp(1, most.max(1));
    let size = frames.len().div_ceil(count).max(1);
    frames.chunks(size).collect()
}

pub(super) fn overlap(layers: &[&Layer]) -> usize {
    let mut edges: Vec<(u64, i64)> = layers
        .iter()
        .flat_map(|layer| [(layer.start, 1), (layer.end, -1)])
        .collect();
    edges.sort_unstable();
    let mut active = 0i64;
    let mut most = 0i64;
    for (_, step) in edges {
        active += step;
        most = most.max(active);
    }
    most.max(1) as usize
}

fn encoder_sessions(settings: &Settings) -> usize {
    if settings.hardware || settings.codec != VideoCodec::H264 {
        1
    } else {
        usize::MAX
    }
}

fn segment_workers(timeline: &Timeline, pieces: usize) -> usize {
    let videos: Vec<&Layer> = timeline
        .layers
        .iter()
        .filter(|layer| timeline.sources[layer.source].kind == Kind::Video)
        .collect();
    let output = (timeline.width, timeline.height);
    let by_memory = videos
        .iter()
        .filter_map(|layer| Clip::open(&timeline.sources[layer.source].path).ok())
        .map(|clip| clip.workers(usize::MAX, output))
        .min();
    let workers = by_memory.map_or_else(h264::workers_cap, |workers| {
        (workers / overlap(&videos)).max(1)
    });
    workers.min(pieces)
}

fn encode_parallel(
    timeline: &Timeline,
    media: &Media,
    pieces: &[&[u64]],
    workers: usize,
    settings: &Settings,
    parts: &Parts,
) -> Result<Vec<Segment>> {
    let tracker = crate::progress::Tracker::new(
        pieces.iter().map(|piece| piece.len() as u64).sum(),
        "frames",
    );
    let tracker = &tracker;
    let budget = (crate::cpu::threads() / workers).max(1);
    let _reusing = spare::reuse();
    let stop = AtomicBool::new(false);
    let stop = &stop;
    let encode = |index: usize, piece: &[u64]| -> Result<Segment> {
        let part = parts.path(index)?;
        let settings = &Settings {
            frames: Some(piece.len()),
            ..*settings
        };
        let (tx, rx) = sync_channel::<Result<(usize, Frame)>>(1);
        std::thread::scope(|inner| {
            inner.spawn(move || {
                let outcome = linear::with_thread_budget(budget, || {
                    let send = |frame: u64, picture: Frame| {
                        tx.send(Ok((frame as usize, picture)))
                            .map_err(|_| anyhow!("the encoder stopped"))
                    };
                    if settings.depth > 8 {
                        render_wide(
                            timeline,
                            media,
                            piece,
                            (settings.depth, settings.codec.subsampling()),
                            &mut |frame, picture| send(frame, Frame::Wide(picture)),
                        )
                    } else {
                        render_frames(timeline, media, piece, &mut |frame, picture| {
                            send(frame, Frame::Eight(picture))
                        })
                    }
                });
                if let Err(error) = outcome {
                    drop(tx.send(Err(error)));
                }
            });
            let next = || -> Result<Option<(usize, Frame)>> {
                match rx.recv() {
                    _ if stop.load(Ordering::Relaxed) => Ok(None),
                    Ok(Ok(item)) => {
                        tracker.advance(1)?;
                        Ok(Some(item))
                    }
                    Ok(Err(error)) => Err(error),
                    Err(_) => Ok(None),
                }
            };
            let segment = if settings.depth > 8 {
                h264::encode_wide(
                    &mut || {
                        Ok(next()?.map(|(index, picture)| {
                            let subsampling = settings.codec.subsampling();
                            (index, picture.into_wide(settings.depth, subsampling))
                        }))
                    },
                    settings,
                    part,
                )
            } else {
                h264::encode_pictures(
                    &mut || Ok(next()?.map(|(index, picture)| (index, picture.into_8bit()))),
                    settings,
                    part,
                    &Ok,
                )
            };
            drop(rx);
            if segment.is_err() {
                stop.store(true, Ordering::Relaxed);
            }
            segment
        })
    };
    let next = AtomicUsize::new(0);
    let mut results = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    while !stop.load(Ordering::Relaxed) {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(piece) = pieces.get(index) else {
                            break;
                        };
                        done.push((index, encode(index, piece)));
                    }
                    done
                })
            })
            .collect();
        let mut results = Vec::with_capacity(pieces.len());
        for handle in handles {
            results.extend(
                handle
                    .join()
                    .map_err(|_| anyhow!("a render worker stopped unexpectedly"))?,
            );
        }
        Ok::<_, anyhow::Error>(results)
    })?;
    results.sort_by_key(|(index, _)| *index);
    results.into_iter().map(|(_, segment)| segment).collect()
}

fn covering(value: u64, from: u32, to: u32) -> u64 {
    (u128::from(value) * u128::from(to)).div_ceil(u128::from(from.max(1))) as u64
}

fn write_segments(
    path: &Path,
    segments: &[Segment],
    timeline: &Timeline,
    first: u64,
    sound: Option<&Track>,
    mov: bool,
) -> Result<f64> {
    let lead = segments
        .iter()
        .find(|segment| !segment.samples.is_empty())
        .ok_or_else(|| anyhow!("no frames were encoded"))?;
    if segments.iter().any(|segment| {
        !segment.samples.is_empty()
            && (segment.codec != lead.codec
                || segment.vps != lead.vps
                || segment.sps != lead.sps
                || segment.pps != lead.pps)
    }) {
        return Err(anyhow!(
            "internal error: encoded segments disagree on their parameters"
        ));
    }
    let config = match lead.codec {
        VideoCodec::H264 => avcc_record(&lead.sps, &lead.pps)?,
        VideoCodec::Hevc => super::codecs::hvcc_record(&lead.vps, &lead.sps, &lead.pps)
            .ok_or_else(|| anyhow!("the HEVC encoder wrote no usable parameter sets"))?,
        VideoCodec::ProRes(_) => Vec::new(),
    };
    let (num, den) = timeline.rate;
    let tick = if den == 1 { 600 } else { 1 };
    let timescale = num * tick;
    let step = u64::from(den * tick);
    let base = usize::from(sound.is_some());
    let clock = sound.map_or(timeline_sound::MILLISECONDS, Track::timescale);
    let mut entries: Vec<(u64, u32, bool, u64)> = Vec::new();
    for (part, segment) in segments.iter().enumerate() {
        let mut offset = 0u64;
        for &(bytes, sync, index) in &segment.samples {
            entries.push((
                (index as u64).saturating_sub(first) * step,
                bytes,
                sync,
                mp4::from_source(base + part, offset),
            ));
            offset += u64::from(bytes);
        }
    }
    let presented: Vec<u64> = entries.iter().map(|entry| entry.0).collect();
    let mut decoded = presented.clone();
    decoded.sort_unstable();
    let shift = presented
        .iter()
        .zip(&decoded)
        .map(|(&shown, &decode)| decode.saturating_sub(shown))
        .max()
        .unwrap_or(0);
    let mut samples = Vec::with_capacity(entries.len());
    for (position, entry) in entries.iter().enumerate() {
        let decode = decoded[position];
        let duration = decoded
            .get(position + 1)
            .map_or(step, |next| next.saturating_sub(decode))
            .max(1);
        samples.push(Sample {
            offset: entry.3,
            size: entry.1,
            duration: duration.min(u64::from(u32::MAX)) as u32,
            cts: (presented[position] + shift - decode).min(i32::MAX as u64) as i32,
            sync: entry.2,
        });
    }
    let media: u64 = samples
        .iter()
        .map(|sample| u64::from(sample.duration))
        .sum();
    let (width, height) = h264::encoded_size(timeline.width, timeline.height);
    let mut tracks = vec![OutTrack {
        node: video_trak(
            1,
            timescale,
            width,
            height,
            (lead.codec, config),
            (
                h264::colr_box(signal_of(timeline), mov),
                super::picture_format::HdrMetadata::default(),
            ),
            mov,
        ),
        samples,
        timescale,
        pcm_frame: None,
        edits: vec![(covering(media, timescale, clock), shift as i64)],
        ctts_signed: false,
    }];
    if let Some(sound) = sound {
        tracks.push(sound.out(2, clock)?);
    }
    let ftyp = if mov {
        mp4::ftyp_box(*b"qt  ", &[b"qt  "])
    } else if lead.codec == VideoCodec::H264 {
        mp4::ftyp_box(*b"isom", &[b"isom", b"iso2", b"avc1", b"mp41"])
    } else {
        mp4::ftyp_box(*b"isom", &[b"isom", b"iso2", b"mp41"])
    };
    let layout = Layout {
        ftyp,
        moov: Node::parent(*b"moov", vec![super::lossy::mvhd(clock, 3)]),
        timescale: clock,
        duration: None,
    };
    let mut sources: Vec<&Path> = sound.map(Track::path).into_iter().collect();
    sources.extend(segments.iter().map(|segment| segment.part.as_path()));
    mp4::write(&sources, path, &layout, &tracks, &[])?;
    Ok(media as f64 / f64::from(timescale))
}

fn sample_depth(asked: &str, codec: VideoCodec) -> Result<u8> {
    let full = codec == VideoCodec::ProRes(ProRes::Full);
    match asked {
        "12" if !full => Err(invalid(
            "`bit_depth` 12 needs `codec` prores with `prores_profile` 4444",
        )),
        "10" if codec == VideoCodec::H264 => Err(invalid(
            "`bit_depth` 10 needs `codec` hevc, which writes HEVC Main 10, or prores; H.264 is written at 8 bits",
        )),
        "8" => Ok(8),
        "10" => Ok(10),
        _ if full => Ok(12),
        _ if codec.is_prores() => Ok(10),
        _ => Ok(8),
    }
}

fn render_video(args: &Args, timeline: &Timeline) -> Result<Output> {
    check_output_ext(args, &["mp4", "mov"])?;
    let codec = VideoCodec::from_args(args)?;
    if codec.is_prores()
        && let Some(name) = encoder_option(args)
    {
        return Err(invalid(format!(
            "`{name}` needs `codec` h264 or hevc; ProRes takes only `prores_profile`"
        )));
    }
    let average = args.has("video_bitrate");
    if average && args.has("quality") {
        return Err(invalid(
            "give either `quality` or `video_bitrate`, not both",
        ));
    }
    let ext = args
        .opt_str("output")
        .filter(|raw| !raw.ends_with('/') && !raw.ends_with('\\') && !Path::new(raw).is_dir())
        .and_then(|raw| {
            Path::new(raw)
                .extension()
                .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        })
        .filter(|ext| ext == "mov" || ext == "mp4")
        .unwrap_or_else(|| if codec.is_prores() { "mov" } else { "mp4" }.to_owned());
    codec.check_container(&ext)?;
    if args.str("audio_codec")? == "pcm" && ext != "mov" {
        return Err(invalid("`audio_codec` pcm needs a .mov output"));
    }
    let required = args.bool("require_hardware");
    if !required {
        codec.require(timeline.width, timeline.height)?;
    }
    let depth = sample_depth(args.str("bit_depth")?, codec)?;
    if required {
        codec.require_hardware((timeline.width, timeline.height), depth)?;
    }
    let mov = ext == "mov";
    let (first, last) = range(args, timeline.length)?;
    let path = output::target(args, None, "timeline", "", &ext);
    check_inputs(timeline, &path)?;
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let sound = || timeline_sound::soundtrack(args, timeline, (first, last), &path);
    let speed = args.str("speed")?;
    let settings = Settings {
        width: timeline.width,
        height: timeline.height,
        qp: qp_of(args.opt_str("quality").unwrap_or(DEFAULT_QUALITY)),
        bitrate: if average {
            args.uint("video_bitrate")? * 1000
        } else {
            0
        },
        frames: None,
        pacing: h264::Pacing {
            keyframes: args
                .has("keyframe_interval")
                .then(|| args.uint("keyframe_interval"))
                .transpose()?,
            reorder: average,
            lowest_qp: average.then_some(AVERAGE_LOWEST_QP),
        },
        preset: h264::preset(speed),
        fps: f64::from(timeline.rate.0) / f64::from(timeline.rate.1),
        hardware: required
            || (codec == VideoCodec::H264
                && h264::hardware(speed, timeline.width, timeline.height)),
        codec,
        depth,
        signal: signal_of(timeline),
        hdr_metadata: super::picture_format::HdrMetadata::default(),
    };
    let frames: Vec<u64> = (first..last).collect();
    let least = (settings.fps * 2.0).ceil() as usize;
    let count = h264::segment_count(frames.len(), settings.fps).min(encoder_sessions(&settings));
    let pieces = chunks(&frames, count, least);
    let workers = segment_workers(timeline, pieces.len());
    let parts = Parts::new(&path, pieces.len());
    let media = Media::open(timeline, None)?;
    let quiet = crate::progress::muted();
    let (segments, sound) = std::thread::scope(|scope| {
        let sound = scope.spawn(|| crate::progress::scope(quiet, sound));
        let segments = encode_parallel(timeline, &media, &pieces, workers, &settings, &parts);
        let sound = sound
            .join()
            .map_err(|_| anyhow!("the sound mixer stopped unexpectedly"))?;
        Ok::<_, anyhow::Error>((segments?, sound?))
    })?;
    let length = write_segments(&path, &segments, timeline, first, sound.as_ref(), mov)?;
    drop(parts);
    let digest = sha256(&path)?;
    let mut output = Output::written(
        &[path],
        json!({
            "mode": "video",
            "width": timeline.width,
            "height": timeline.height,
            "fps": rate_json(timeline),
            "frames": last - first,
            "start_frame": first,
            "duration": seconds(length),
            "video_codec": codec.name(depth),
            "bit_depth": depth,
            "color": timeline.color.name(),
            "video_encoder": if settings.hardware { "hardware" } else if codec == VideoCodec::H264 { "software" } else { "videotoolbox" },
            "segments": segments.len(),
            "container": ext,
            "audio": sound.is_some(),
            "audio_codec": sound.as_ref().map_or("none", Track::codec),
            "sha256": digest,
        }),
    );
    let surface = if depth > 8 {
        Surface::Wide(depth, codec.subsampling())
    } else {
        Surface::Eight
    };
    display_p3_report(timeline, surface, &mut output);
    hdr_report(&media, &mut output);
    Ok(output)
}

fn render_audio(args: &Args, timeline: &Timeline) -> Result<Output> {
    check_output_ext(args, &["wav", "aiff", "aif", "m4a"])?;
    let (first, last) = range(args, timeline.length)?;
    let ext = args
        .opt_path("output")
        .and_then(|path| {
            path.extension()
                .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        })
        .filter(|ext| ["m4a", "aiff", "aif"].contains(&ext.as_str()))
        .unwrap_or_else(|| "wav".to_owned());
    let path = output::target(args, None, "timeline", "", &ext);
    check_inputs(timeline, &path)?;
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let (format, samples) =
        timeline_sound::write_audio(args, timeline, (first, last), &path, &ext)?;
    let digest = sha256(&path)?;
    Ok(Output::written(
        &[path],
        json!({
            "mode": "audio",
            "format": ext,
            "sample_rate": format.rate,
            "channels": format.channels,
            "samples": samples,
            "duration": seconds(samples as f64 / f64::from(format.rate)),
            "start_frame": first,
            "frames": last - first,
            "sha256": digest,
        }),
    ))
}

fn render_stills(args: &Args, timeline: &Timeline) -> Result<Output> {
    let mut frames = Vec::new();
    for raw in args.strings("frames") {
        let frame: u64 = raw
            .trim()
            .parse()
            .map_err(|_| invalid(format!("`frames` entry {raw:?} is not a frame number")))?;
        if frame >= timeline.length {
            return Err(invalid(format!(
                "frame {frame} is past the end of the {} frame timeline",
                timeline.length
            )));
        }
        frames.push(frame);
    }
    if frames.is_empty() {
        return Err(invalid(
            "mode frames needs `frames`, a list of frame numbers",
        ));
    }
    frames.sort_unstable();
    frames.dedup();
    let folder = args
        .opt_path("output")
        .unwrap_or_else(|| PathBuf::from("timeline-frames"));
    if folder.extension().is_some() && !folder.is_dir() {
        return Err(invalid("for mode frames `output` must be a folder"));
    }
    fs::create_dir_all(&folder)
        .with_context(|| format!("failed to create {}", folder.display()))?;
    let target = |frame: u64| folder.join(format!("frame-{frame:06}.png"));
    let overwrite = args.bool("overwrite");
    for &frame in &frames {
        let path = target(frame);
        if path.exists() && !overwrite {
            return Err(invalid(format!(
                "{} already exists; set `overwrite` to replace it",
                path.display()
            )));
        }
        check_inputs(timeline, &path)?;
    }
    let mut written = Vec::new();
    let media = Media::open(timeline, Some(&frames))?;
    render_images(timeline, &media, &frames, &mut |frame, image| {
        let path = target(frame);
        save_frame(&image, &path, timeline.color)?;
        written.push(path);
        Ok(())
    })?;
    let mut output = Output::written(
        &written,
        json!({
            "mode": "frames",
            "width": timeline.width,
            "height": timeline.height,
            "fps": rate_json(timeline),
            "frames": frames,
        }),
    );
    display_p3_report(timeline, Surface::Rgb, &mut output);
    hdr_report(&media, &mut output);
    Ok(output)
}

#[cfg(test)]
#[path = "timeline_tests.rs"]
mod tests;
