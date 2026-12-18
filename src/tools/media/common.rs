use std::path::{Path, PathBuf};

use anyhow::Result;
use serde_json::{Value, json};

use super::decode::Source;
use super::dsp::{Chain, Stage};
use super::encode::{Spec, Summary, Writer, extend, round};
use crate::output::{self, Output};
use crate::spec::{Args, Invalid, Param, choice, file, int, out};

pub const INPUT: Param = file(
    "input",
    "Audio file: WAV, MP3, M4A/AAC, ALAC, FLAC, Ogg Vorbis, Opus, WavPack, Monkey's Audio, TTA, AC-3, E-AC-3, DTS, AMR-NB, AIFF/AIFF-C, CAF, MKV/WebM audio, or the audio track of an MP4/MOV/3GP/AVI video",
)
.pos()
.streamed();
pub const FORMAT: Param = choice(
    "format",
    "Output format: wav, flac, aiff or alac (Apple Lossless in M4A), mp3, aac/m4a (AAC in M4A), opus or ogg (Vorbis); defaults to the output file's extension, otherwise WAV",
    &["wav", "flac", "aiff", "alac", "mp3", "aac", "m4a", "opus", "ogg"],
)
.optional();
pub const BITRATE: Param = int(
    "bitrate",
    "Bitrate in kbps for mp3, aac/m4a, opus and ogg output; defaults to 192 for MP3, 160 for AAC and Vorbis, 128 for Opus (stereo; half for mono)",
    8,
    512,
)
.optional();
pub const BITS: Param = choice(
    "bits",
    "Sample format; auto keeps the source depth where it can (16-bit for lossy sources)",
    &["auto", "16", "24", "32f"],
)
.default("auto");
pub const OUTPUT: Param =
    out("Output audio file (.wav, .flac, .aiff, .mp3, .m4a, .aac, .opus or .ogg), or a folder");
pub const AUDIO_EXTS: [&str; 10] = [
    "wav", "flac", "aiff", "aif", "mp3", "m4a", "aac", "opus", "ogg", "oga",
];
pub const SECONDS_MAX: f64 = 86_400.0;

pub fn invalid(message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Invalid(message.into()))
}

pub fn unsupported(message: impl Into<String>) -> anyhow::Error {
    crate::spec::unsupported(message)
}

pub fn check_output_ext(args: &Args, allowed: &[&str]) -> Result<()> {
    let Some(path) = args.opt_path("output") else {
        return Ok(());
    };
    if path.is_dir() || args.opt_str("output").is_some_and(|raw| raw.ends_with('/')) {
        return Ok(());
    }
    let ext = path
        .extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if allowed.contains(&ext.as_str()) {
        Ok(())
    } else {
        Err(invalid(format!(
            "`output` must end in {}",
            allowed
                .iter()
                .map(|ext| format!(".{ext}"))
                .collect::<Vec<_>>()
                .join(" or ")
        )))
    }
}

pub fn audio_target(
    args: &Args,
    input: Option<&Path>,
    base: &str,
    suffix: &str,
    spec: Spec,
) -> Result<PathBuf> {
    check_output_ext(args, &AUDIO_EXTS)?;
    let path = output::target(args, input, base, suffix, spec.ext());
    if let Some(input) = input {
        if same_file(input, &path) {
            return Err(invalid("`output` must not be the input file"));
        }
    }
    Ok(path)
}

pub fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

pub struct Plan {
    pub stages: Vec<Box<dyn Stage>>,
    pub rate: u32,
    pub channels: usize,
}

impl Plan {
    pub fn same(source: &Source, stages: Vec<Box<dyn Stage>>) -> Self {
        Self {
            stages,
            rate: source.rate,
            channels: source.channels,
        }
    }
}

pub struct Transformed {
    pub summary: Summary,
    pub source_rate: u32,
    pub source_frames: u64,
}

impl Transformed {
    pub fn source_duration(&self) -> f64 {
        self.source_frames as f64 / f64::from(self.source_rate)
    }
}

pub fn transform(
    args: &Args,
    suffix: &str,
    plan: impl FnOnce(&Source) -> Result<Plan>,
) -> Result<Transformed> {
    let input = args.path("input")?;
    let mut source = Source::open(&input)?;
    let plan = plan(&source)?;
    let spec = Spec::from_args(args, source.bits, source.float)?;
    let path = audio_target(args, Some(&input), "audio", suffix, spec)?;
    let mut writer = Writer::create(&path, spec, plan.rate, plan.channels)?;
    let mut chain = Chain::new(plan.stages);
    let mut source_frames = 0u64;
    let channels = source.channels;
    while let Some(block) = source.next_block()? {
        source_frames += (block.len() / channels) as u64;
        let processed = chain.push(block)?;
        writer.write(processed)?;
        if chain.done() {
            break;
        }
    }
    let tail = chain.finish()?;
    writer.write(tail)?;
    let summary = writer.finish()?;
    Ok(Transformed {
        summary,
        source_rate: source.rate,
        source_frames,
    })
}

pub fn written(summary: &Summary, extra: Value) -> Output {
    let mut facts = summary.facts();
    extend(&mut facts, extra);
    Output::written(std::slice::from_ref(&summary.path), facts)
}

pub fn seconds(value: f64) -> Value {
    round(value, 3)
}

pub fn frames_at(seconds: f64, rate: u32) -> u64 {
    (seconds * f64::from(rate)).round().max(0.0) as u64
}

pub fn empty_check(summary: &Summary) -> Result<()> {
    if summary.frames == 0 {
        drop(std::fs::remove_file(&summary.path));
        return Err(invalid("the result would be empty"));
    }
    Ok(())
}

pub fn json_extra(pairs: &[(&str, Value)]) -> Value {
    let mut map = serde_json::Map::new();
    for (key, value) in pairs {
        drop(map.insert((*key).to_owned(), value.clone()));
    }
    json!(map)
}
