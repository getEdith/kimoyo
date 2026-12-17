use std::ffi::OsString;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::{Value, json};

use crate::spec::Invalid;
use crate::tools::image::budget;

#[derive(Debug, Clone, PartialEq)]
pub struct ImageInfo {
    pub width: u32,
    pub height: u32,
    pub format: String,
    pub bytes: u64,
    pub has_alpha: bool,
    pub animated: bool,
    pub has_gps_exif: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioTrack {
    pub codec: String,
    pub channels: Option<u32>,
    pub sample_rate: Option<u32>,
    pub bitrate_kbps: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoInfo {
    pub width: u32,
    pub height: u32,
    pub duration_s: f64,
    pub fps: Option<f64>,
    pub video_codec: Option<String>,
    pub container: String,
    pub bitrate_kbps: Option<f64>,
    pub audio: Option<AudioTrack>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioInfo {
    pub codec: String,
    pub container: String,
    pub channels: Option<u32>,
    pub sample_rate: Option<u32>,
    pub duration_s: f64,
    pub bitrate_kbps: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    pub output: PathBuf,
    pub bytes_before: u64,
    pub bytes_after: u64,
    pub data: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageTarget {
    Webp,
    Avif,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetFormat {
    Keep,
    Jpeg,
    Png,
    Webp,
    Avif,
    Heic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SizeBudget {
    pub max_bytes: u64,
    pub min_quality: u8,
    pub max_width: Option<u32>,
    pub max_height: Option<u32>,
    pub format: BudgetFormat,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Compressed {
    pub output: PathBuf,
    pub bytes: u64,
    pub quality: Option<u8>,
    pub fits: bool,
    pub width: u32,
    pub height: u32,
    pub format: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoCodec {
    H264,
    Av1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaxResolution {
    P2160,
    P1440,
    P1080,
    P720,
    P480,
    P360,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transcode {
    pub codec: VideoCodec,
    pub max_resolution: Option<MaxResolution>,
    pub max_bitrate_kbps: Option<u32>,
    pub max_fps: Option<f64>,
    pub remove_audio: bool,
}

impl Default for Transcode {
    fn default() -> Self {
        Self {
            codec: VideoCodec::H264,
            max_resolution: None,
            max_bitrate_kbps: None,
            max_fps: None,
            remove_audio: false,
        }
    }
}

impl MaxResolution {
    const fn choice(self) -> &'static str {
        match self {
            Self::P2160 => "2160",
            Self::P1440 => "1440",
            Self::P1080 => "1080",
            Self::P720 => "720",
            Self::P480 => "480",
            Self::P360 => "360",
        }
    }
}

pub fn run(tool: &str, args: &[OsString]) -> Result<Value> {
    crate::cli::invoke(tool, args)
}

fn call(tool: &str, args: Value) -> Result<crate::output::Output> {
    let Value::Object(map) = args else {
        return Err(anyhow::Error::new(Invalid(
            "arguments must be an object".to_owned(),
        )));
    };
    crate::cli::call(tool, map)
}

fn text(path: &Path) -> String {
    path.display().to_string()
}

fn u32_of(data: &Value, key: &str) -> Option<u32> {
    data.get(key)
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
}

fn string_of(data: &Value, key: &str) -> Option<String> {
    data.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn file_size(path: &Path) -> Result<u64> {
    Ok(std::fs::metadata(path)
        .with_context(|| format!("failed to read {}", path.display()))?
        .len())
}

pub fn image_info(path: impl AsRef<Path>) -> Result<ImageInfo> {
    let path = path.as_ref();
    let data = call("image-metadata", json!({ "input": text(path) }))?.data;
    Ok(ImageInfo {
        width: u32_of(&data, "width").unwrap_or(0),
        height: u32_of(&data, "height").unwrap_or(0),
        format: string_of(&data, "format").unwrap_or_default(),
        bytes: data.get("bytes").and_then(Value::as_u64).unwrap_or(0),
        has_alpha: data.get("has_alpha").and_then(Value::as_bool) == Some(true),
        animated: budget::frame_count(path)? > 1,
        has_gps_exif: data.get("gps").is_some(),
    })
}

pub fn video_info(path: impl AsRef<Path>) -> Result<VideoInfo> {
    let data = call("video-inspector", json!({ "input": text(path.as_ref()) }))?.data;
    let tracks = data
        .get("tracks")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let of_type = |kind: &str| {
        tracks
            .iter()
            .find(|track| track.get("type").and_then(Value::as_str) == Some(kind))
    };
    let audio = of_type("audio").map(|track| AudioTrack {
        codec: string_of(track, "codec_name")
            .or_else(|| string_of(track, "codec"))
            .unwrap_or_default(),
        channels: u32_of(track, "channels"),
        sample_rate: u32_of(track, "sample_rate"),
        bitrate_kbps: track.get("bitrate_kbps").and_then(Value::as_f64),
    });
    Ok(VideoInfo {
        width: u32_of(&data, "width").unwrap_or(0),
        height: u32_of(&data, "height").unwrap_or(0),
        duration_s: data.get("duration").and_then(Value::as_f64).unwrap_or(0.0),
        fps: data.get("frame_rate").and_then(Value::as_f64),
        video_codec: string_of(&data, "video_codec"),
        container: string_of(&data, "container").unwrap_or_default(),
        bitrate_kbps: of_type("video")
            .and_then(|track| track.get("bitrate_kbps"))
            .and_then(Value::as_f64),
        audio,
    })
}

pub fn audio_info(path: impl AsRef<Path>) -> Result<AudioInfo> {
    let data = call("audio-inspector", json!({ "input": text(path.as_ref()) }))?.data;
    Ok(AudioInfo {
        codec: string_of(&data, "codec").unwrap_or_default(),
        container: string_of(&data, "container").unwrap_or_default(),
        channels: u32_of(&data, "channels"),
        sample_rate: u32_of(&data, "sample_rate"),
        duration_s: data.get("duration").and_then(Value::as_f64).unwrap_or(0.0),
        bitrate_kbps: data.get("bitrate_kbps").and_then(Value::as_f64),
    })
}

fn written(input: &Path, output: &Path, data: Value) -> Result<Written> {
    Ok(Written {
        output: output.to_path_buf(),
        bytes_before: file_size(input)?,
        bytes_after: file_size(output)?,
        data,
    })
}

pub fn optimize_image_lossless(
    input: impl AsRef<Path>,
    output: impl AsRef<Path>,
) -> Result<Written> {
    let (input, output) = (input.as_ref(), output.as_ref());
    let png = image_info(input)?.format == "png";
    let data = if png {
        call(
            "image-compress",
            json!({ "input": [text(input)], "format": "png", "output": text(output), "overwrite": true }),
        )?
    } else {
        call(
            "remove-metadata",
            json!({ "input": [text(input)], "output": text(output), "overwrite": true }),
        )?
    }
    .data;
    written(input, output, data)
}

pub fn convert_image(
    input: impl AsRef<Path>,
    output: impl AsRef<Path>,
    target: ImageTarget,
    quality: Option<u8>,
) -> Result<Written> {
    let (input, output) = (input.as_ref(), output.as_ref());
    let mut args = json!({
        "input": [text(input)],
        "format": match target {
            ImageTarget::Webp => "webp",
            ImageTarget::Avif => "avif",
        },
        "output": text(output),
        "overwrite": true,
    });
    if let (Some(quality), Some(map)) = (quality, args.as_object_mut()) {
        drop(map.insert("quality".to_owned(), json!(quality)));
    }
    let data = call("image-convert", args)?.data;
    written(input, output, data)
}

pub fn compress_image_to_size(
    input: impl AsRef<Path>,
    output: impl AsRef<Path>,
    budget: &SizeBudget,
) -> Result<Compressed> {
    let output = output.as_ref();
    let fitted = budget::compress_to_size(
        input.as_ref(),
        output,
        &budget::Budget {
            max_bytes: budget.max_bytes,
            min_quality: budget.min_quality,
            max_width: budget.max_width,
            max_height: budget.max_height,
            format: match budget.format {
                BudgetFormat::Keep => None,
                BudgetFormat::Jpeg => Some("jpeg"),
                BudgetFormat::Png => Some("png"),
                BudgetFormat::Webp => Some("webp"),
                BudgetFormat::Avif => Some("avif"),
                BudgetFormat::Heic => Some("heic"),
            },
        },
    )?;
    Ok(Compressed {
        output: output.to_path_buf(),
        bytes: fitted.bytes,
        quality: fitted.quality,
        fits: fitted.fits,
        width: fitted.width,
        height: fitted.height,
        format: fitted.format.to_owned(),
    })
}

pub fn strip_image_metadata(input: impl AsRef<Path>, output: impl AsRef<Path>) -> Result<Written> {
    let (input, output) = (input.as_ref(), output.as_ref());
    let data = call(
        "remove-metadata",
        json!({ "input": [text(input)], "output": text(output), "overwrite": true }),
    )?
    .data;
    written(input, output, data)
}

pub fn transcode_video(
    input: impl AsRef<Path>,
    output: impl AsRef<Path>,
    options: &Transcode,
) -> Result<Written> {
    let (input, output) = (input.as_ref(), output.as_ref());
    let ext = output
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let allowed: &[&str] = match options.codec {
        VideoCodec::H264 => &["mp4", "mov", "m4v"],
        VideoCodec::Av1 => &["webm", "mkv"],
    };
    if !allowed.contains(&ext.as_str()) {
        return Err(anyhow::Error::new(Invalid(format!(
            "`output` must end in .{} for this codec",
            allowed.join(", .")
        ))));
    }
    if options.codec == VideoCodec::Av1 && options.max_bitrate_kbps.is_some() {
        return Err(anyhow::Error::new(Invalid(
            "`max_bitrate_kbps` is only supported with the H.264 codec".to_owned(),
        )));
    }
    let audio = if options.remove_audio { "drop" } else { "keep" };
    let scratch = tempfile::tempdir().context("failed to create a temporary folder")?;
    let mut source = input.to_path_buf();
    if let Some(limit) = options.max_fps {
        let current = video_info(&source)?.fps.unwrap_or(0.0);
        if current > limit {
            let staged = scratch.path().join("fps.mp4");
            drop(call(
                "video-fps",
                json!({ "input": text(&source), "fps": limit, "quality": "best", "audio": audio, "output": text(&staged) }),
            )?);
            source = staged;
        }
    }
    if options.codec == VideoCodec::H264 || options.max_resolution.is_some() {
        let h264 = options.codec == VideoCodec::H264;
        let target = if h264 {
            output.to_path_buf()
        } else {
            scratch.path().join("sized.mp4")
        };
        let mut args = json!({
            "input": text(&source),
            "quality": if h264 { "medium" } else { "best" },
            "max_resolution": options.max_resolution.map_or("original", MaxResolution::choice),
            "audio": audio,
            "output": text(&target),
            "overwrite": true,
        });
        if let (Some(kbps), Some(map)) = (options.max_bitrate_kbps, args.as_object_mut()) {
            drop(map.insert("bitrate".to_owned(), json!(kbps)));
        }
        let data = call("video-compress", args)?.data;
        if h264 {
            return written(input, output, data);
        }
        source = target;
    }
    let data = call(
        "video-converter",
        json!({ "input": text(&source), "format": ext, "codec": "av1", "audio": audio, "output": text(output), "overwrite": true }),
    )?
    .data;
    written(input, output, data)
}
