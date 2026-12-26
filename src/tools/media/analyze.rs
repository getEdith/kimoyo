use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::Path;

use anyhow::{Context, Result};
use rustfft::FftPlanner;
use rustfft::num_complex::Complex;
use serde_json::{Map, Value, json};

use super::common::{INPUT, check_output_ext, invalid, same_file, seconds};
use super::decode::{AudioFormat, Source};
use super::encode::{db, round};
use super::loudness::Meter;
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, float, int, out, short};
use crate::tools::image::{Encoding, Format};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "audio-inspector",
            Category::Media,
            "Show an audio file's format, codec, duration, sample rate, channels, bit depth, bitrate, peak, true peak, RMS, loudness, loudness range and tags; `measure` false gives a fast header-only probe",
            params![
                INPUT,
                flag("measure", "Decode the whole file to measure peak, true peak, RMS, loudness, loudness range and clipping; false skips that pass for a fast probe that reads only the format, duration and tags").default("true"),
            ],
            audio_inspector,
        )
        .examples(examples![
            example("Inspect a WAV file", r##"{"input":"{wav}"}"##).expect("sample_rate: 44100"),
            example("Inspect a mono recording", r##"{"input":"{wav2}"}"##).expect("channels: 1"),
            example("Fast probe without measuring", r##"{"input":"{wav}","measure":false}"##).expect("duration: 2.6"),
        ])
        .aliases(aliases![
            alias("audio-info", "Technical details of an audio file"),
            alias("audio-metadata", "Read the tags and format of an audio file"),
            alias("audio-analyzer", "Measure the peak, RMS and loudness of audio"),
            alias("loudness-meter", "Measure integrated loudness in LUFS"),
        ]),
        Tool::new(
            "audio-waveform",
            Category::Media,
            "Render a waveform image (PNG, SVG, QOI, PNM or farbfeld) of an audio file",
            params![
                INPUT,
                choice("format", "Image format; defaults to the output file's extension, otherwise PNG; qoi and farbfeld keep a transparent background, pnm (binary P6) flattens it onto white", &["png", "svg", "qoi", "pnm", "farbfeld"]).optional(),
                int("width", "Image width in pixels", 100, 10_000).default("1800"),
                int("height", "Image height in pixels", 40, 4_000).default("280"),
                short("color", "Waveform color, any CSS color").len(3, 40).default("#4f46e5"),
                short("background", "Background color, any CSS color or `transparent`").len(3, 40).default("#ffffff"),
                choice("channels", "Draw one mixed waveform or one lane per channel", &["mixed", "separate"]).default("mixed"),
                out("Output image file (.png, .svg, .qoi, .ppm or .ff), or a folder"),
            ],
            audio_waveform,
        )
        .examples(examples![
            example("Waveform PNG", r##"{"input":"{wav}","output":"{out}/waveform.png"}"##).expect("format: png"),
            example("One lane per channel as SVG", r##"{"input":"{wav}","channels":"separate","output":"{out}/waveform.svg"}"##).expect("format: svg"),
            example("Small transparent thumbnail", r##"{"input":"{wav2}","width":600,"height":120,"color":"#e11d48","background":"transparent","output":"{out}/thumb.png"}"##).expect("width: 600"),
            example("Transparent QOI for a decoder-free preview", r##"{"input":"{wav2}","width":400,"height":80,"background":"transparent","output":"{out}/waveform.qoi"}"##).expect("format: qoi"),
        ])
        .writes()
        .aliases(aliases![
            alias("waveform-generator", "Make a waveform image from audio"),
            alias("waveform-image", "Draw the waveform of a recording"),
            alias("audio-waveform-svg", "Draw a waveform as SVG").preset(&[("format", "svg")]),
        ]),
        Tool::new(
            "audio-peaks",
            Category::Media,
            "Measure waveform peak data of an audio file: the min, max and optionally RMS of every bin, mixed or per channel, as JSON or a little-endian f32 or i16 file, with sample-exact bins for drawing timelines",
            params![
                INPUT,
                int("bins", "Number of bins covering the whole file; 2000 when neither `bins` nor `per_second` is given", 1, 10_000_000).optional(),
                float("per_second", "Bins per second of audio, for example 100; bin i covers frames floor(i*rate/per_second) up to floor((i+1)*rate/per_second); not with `bins`", 0.01, 192_000.0).optional(),
                choice("channels", "One mixed lane that averages the channels, or one lane per channel", &["mixed", "separate"]).default("mixed"),
                flag("rms", "Also measure the RMS of every bin"),
                choice("format", "json returns the peaks inline or writes them as JSON; f32 and i16 write a little-endian binary file", &["json", "f32", "i16"]).default("json"),
                out("Output file (.json, or .f32, .i16, .bin or .raw for the binary formats), or a folder; required for f32 and i16, and without it JSON is returned inline"),
            ],
            audio_peaks,
        )
        .examples(examples![
            example("Peaks of the whole file in 200 bins", r##"{"input":"{wav}","bins":200}"##).expect("exact: true"),
            example("100 bins per second per channel with RMS, saved as JSON", r##"{"input":"{wav}","per_second":100,"channels":"separate","rms":true,"output":"{out}/peaks.json"}"##).expect("frames_per_bin: 441"),
            example("Binary f32 peaks for a timeline", r##"{"input":"{wav2}","per_second":50,"format":"f32","output":"{out}/peaks.f32"}"##).expect("format: f32"),
        ])
        .writes()
        .aliases(aliases![
            alias("waveform-data", "Get waveform min and max values as numbers"),
            alias("audio-envelope", "Measure the amplitude envelope of audio over time"),
            alias("waveform-peaks", "Compute peak data for drawing a waveform"),
        ]),
        Tool::new(
            "audio-spectrogram",
            Category::Media,
            "Render a spectrogram PNG and find the dominant frequency and its musical note",
            params![
                INPUT,
                int("width", "Image width in pixels", 100, 8_000).default("1200"),
                int("height", "Image height in pixels", 64, 4_000).default("512"),
                choice("fft_size", "FFT window size in samples; larger sizes resolve frequencies more finely", &["512", "1024", "2048", "4096", "8192"]).default("4096"),
                choice("scale", "Frequency axis", &["log", "linear"]).default("log"),
                float("min_freq", "Lowest frequency shown in Hz", 0.0, 20_000.0).default("20"),
                float("max_freq", "Highest frequency shown in Hz; defaults to half the sample rate", 100.0, 96_000.0).optional(),
                float("range_db", "Dynamic range shown, in dB below the loudest point", 30.0, 150.0).default("90"),
                choice("palette", "Color palette", &["magma", "viridis", "gray"]).default("magma"),
                out("Output PNG file, or a folder"),
            ],
            audio_spectrogram,
        )
        .examples(examples![
            example("Spectrogram and dominant note", r##"{"input":"{wav2}","output":"{out}/spectrogram.png"}"##).expect("note: E5"),
            example("Linear axis with the viridis palette", r##"{"input":"{wav}","scale":"linear","palette":"viridis","fft_size":"2048","output":"{out}/linear.png"}"##).expect("note: A4"),
        ])
        .writes()
        .aliases(aliases![
            alias("spectrogram", "See the frequencies of audio over time"),
            alias("pitch-detector", "Find the dominant pitch and note of audio"),
            alias("frequency-analyzer", "Find the dominant frequency of a recording"),
        ]),
    ]
}

fn inspector_output(data: Map<String, Value>) -> Output {
    let mut text = String::new();
    for (key, value) in &data {
        let shown = match value {
            Value::String(text) => text.clone(),
            Value::Null => "unknown".to_owned(),
            Value::Object(map) if map.is_empty() => "none".to_owned(),
            Value::Object(map) => map.iter().fold(String::new(), |mut lines, (key, value)| {
                let _ = write!(lines, "\n  {key}: {}", value.as_str().unwrap_or_default());
                lines
            }),
            other => other.to_string(),
        };
        let _ = writeln!(text, "{key}: {shown}");
    }
    Output::with(text.trim_end().to_owned(), Value::Object(data))
}

fn probe_audio(input: &Path, size: u64) -> Result<Output> {
    let mut format = AudioFormat::probe(input)?;
    let mut tags = super::tags::summary(input);
    if tags.is_empty() {
        tags = std::mem::take(&mut format.tags);
    }
    let duration = format.seconds();
    let bitrate = duration
        .filter(|seconds| *seconds > 0.0)
        .map_or(Value::Null, |seconds| {
            round(size as f64 * 8.0 / seconds / 1000.0, 1)
        });
    let mut data = Map::new();
    let mut put = |key: &str, value: Value| drop(data.insert(key.to_owned(), value));
    put("file", json!(input.display().to_string()));
    put("size_bytes", json!(size));
    put("container", json!(format.container));
    put("codec", json!(format.codec));
    put("duration", duration.map_or(Value::Null, seconds));
    put(
        "frames",
        format.frames.map_or(Value::Null, |frames| json!(frames)),
    );
    put("sample_rate", json!(format.rate));
    put("channels", json!(format.channels));
    put(
        "bits_per_sample",
        format.bits.map_or(Value::Null, |bits| json!(bits)),
    );
    put("bitrate_kbps", bitrate);
    put("tags", Value::Object(tags));
    Ok(inspector_output(data))
}

fn audio_inspector(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let size = fs::metadata(&input)
        .with_context(|| format!("failed to read {}", input.display()))?
        .len();
    if !args.bool("measure") {
        return probe_audio(&input, size);
    }
    let mut source = Source::open(&input)?;
    let mut tags = super::tags::summary(&input);
    if tags.is_empty() {
        tags = source.tags();
    }
    let channels = source.channels;
    let mut meter = Meter::new(channels, source.rate).ok();
    let mut peaks = vec![0f32; channels];
    let mut squares = 0f64;
    let mut frames = 0u64;
    let mut clipped = 0u64;
    while let Some(block) = source.next_block()? {
        frames += (block.len() / channels) as u64;
        for frame in block.chunks_exact(channels) {
            for (peak, &sample) in peaks.iter_mut().zip(frame) {
                let magnitude = sample.abs();
                *peak = peak.max(magnitude);
                if magnitude >= 0.999 {
                    clipped += 1;
                }
                squares += f64::from(sample) * f64::from(sample);
            }
        }
        if let Some(active) = meter.as_mut() {
            if active.add(block).is_err() {
                meter = None;
            }
        }
    }
    let rate = f64::from(source.rate);
    let duration = frames as f64 / rate;
    let peak = peaks.iter().copied().fold(0f32, f32::max);
    let samples = frames * channels as u64;
    let rms = if samples == 0 {
        0.0
    } else {
        (squares / samples as f64).sqrt()
    };
    let measured = meter.map(|meter| meter.finish());
    let loudness = measured.as_ref().and_then(|measured| measured.integrated);
    let bitrate = if duration > 0.0 {
        Some(size as f64 * 8.0 / duration / 1000.0)
    } else {
        None
    };
    let mut data = Map::new();
    let mut put = |key: &str, value: Value| drop(data.insert(key.to_owned(), value));
    put("file", json!(input.display().to_string()));
    put("size_bytes", json!(size));
    put("container", json!(source.container));
    put("codec", json!(source.codec));
    put("duration", seconds(duration));
    put("frames", json!(frames));
    put("sample_rate", json!(source.rate));
    put("channels", json!(channels));
    put(
        "bits_per_sample",
        source.bits.map_or(Value::Null, |bits| json!(bits)),
    );
    put(
        "bitrate_kbps",
        bitrate.map_or(Value::Null, |kbps| round(kbps, 1)),
    );
    put("peak_dbfs", round(db(f64::from(peak)), 2));
    put("rms_dbfs", round(db(rms), 2));
    put(
        "loudness_lufs",
        loudness.map_or(Value::Null, |lufs| round(lufs, 2)),
    );
    put(
        "true_peak_dbtp",
        measured
            .as_ref()
            .filter(|measured| measured.true_peak > 0.0)
            .map_or(Value::Null, |measured| round(db(measured.true_peak), 2)),
    );
    put(
        "loudness_range_lu",
        measured
            .as_ref()
            .and_then(|measured| measured.range)
            .map_or(Value::Null, |range| round(range, 2)),
    );
    put(
        "channel_peaks_dbfs",
        Value::Array(
            peaks
                .iter()
                .map(|&peak| round(db(f64::from(peak)), 2))
                .collect(),
        ),
    );
    put("clipped_samples", json!(clipped));
    if source.skipped_packets > 0 {
        put("damaged_packets", json!(source.skipped_packets));
    }
    put("tags", Value::Object(tags));
    Ok(inspector_output(data))
}

fn color(args: &Args, key: &str) -> Result<[u8; 4]> {
    let raw = args.str(key)?;
    csscolorparser::parse(raw)
        .map(|color| color.to_rgba8())
        .map_err(|_| invalid(format!("`{key}`: {raw} is not a CSS color")))
}

fn image_target(args: &Args, input: &Path, suffix: &str, ext: &str) -> Result<std::path::PathBuf> {
    let path = output::target(args, Some(input), "audio", suffix, ext);
    if same_file(input, &path) {
        return Err(invalid("`output` must not be the input file"));
    }
    Ok(path)
}

pub fn write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<()> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let file =
        File::create(path).with_context(|| format!("failed to create {}", path.display()))?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder
        .write_header()
        .with_context(|| format!("failed to write {}", path.display()))?;
    writer
        .write_image_data(rgba)
        .with_context(|| format!("failed to write {}", path.display()))?;
    writer
        .finish()
        .with_context(|| format!("failed to write {}", path.display()))
}

#[derive(Clone, Copy, Default)]
pub(super) struct Bucket {
    pub(super) min: f32,
    pub(super) max: f32,
    squares: f64,
    pub(super) count: u64,
}

impl Bucket {
    fn add(&mut self, sample: f32) {
        if self.count == 0 {
            self.min = sample;
            self.max = sample;
        } else {
            self.min = self.min.min(sample);
            self.max = self.max.max(sample);
        }
        self.squares += f64::from(sample) * f64::from(sample);
        self.count += 1;
    }

    fn merge(&mut self, other: &Self) {
        if other.count == 0 {
            return;
        }
        if self.count == 0 {
            *self = *other;
            return;
        }
        self.min = self.min.min(other.min);
        self.max = self.max.max(other.max);
        self.squares += other.squares;
        self.count += other.count;
    }

    pub(super) fn rms(&self) -> f32 {
        if self.count == 0 {
            0.0
        } else {
            (self.squares / self.count as f64).sqrt() as f32
        }
    }
}

const BUCKET: usize = 256;
const WAVE_COLOR: [u8; 4] = [0x4f, 0x46, 0xe5, 0xff];
const WAVE_BACKGROUND: [u8; 4] = [0xff; 4];

fn blend(pixel: &mut [u8], color: [u8; 4], alpha: f32) {
    let a = f32::from(color[3]) / 255.0 * alpha;
    let base = f32::from(pixel[3]) / 255.0;
    let out_alpha = a + base * (1.0 - a);
    for index in 0..3 {
        let top = f32::from(color[index]) * a;
        let bottom = f32::from(pixel[index]) * base * (1.0 - a);
        pixel[index] = if out_alpha > 0.0 {
            ((top + bottom) / out_alpha).round() as u8
        } else {
            0
        };
    }
    pixel[3] = (out_alpha * 255.0).round() as u8;
}

fn waveform_format(args: &Args) -> Result<(String, Option<Format>)> {
    let given = args
        .opt_str("output")
        .filter(|raw| !raw.ends_with('/') && !Path::new(raw).is_dir())
        .and_then(|raw| Path::new(raw).extension())
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase());
    let format = match args.opt_str("format") {
        Some(format) => format.to_owned(),
        None => match given.as_deref() {
            Some("svg") => "svg".to_owned(),
            Some(ext) => {
                Format::raw(ext).map_or_else(|| "png".to_owned(), |raw| raw.name().to_owned())
            }
            None => "png".to_owned(),
        },
    };
    let raw = Format::raw(&format);
    let ext = raw.map_or(format.as_str(), |raw| raw.ext());
    let fits = match (&given, raw) {
        (None, _) => true,
        (Some(given), Some(raw)) => Format::raw(given) == Some(raw),
        (Some(given), None) => *given == format,
    };
    if !fits {
        return Err(invalid(format!("`output` must end in .{ext}")));
    }
    Ok((format, raw))
}

struct Measured {
    columns: Vec<Vec<Bucket>>,
    seconds: f64,
    peak: f32,
}

fn measure_waveform(input: &Path, width: usize, separate: bool) -> Result<Measured> {
    let mut source = Source::open(input)?;
    let channels = source.channels;
    let lanes = if separate { channels } else { 1 };
    let mut buckets: Vec<Vec<Bucket>> = vec![Vec::new(); lanes];
    let mut current = vec![Bucket::default(); lanes];
    let mut in_bucket = 0;
    let mut frames = 0u64;
    let mut peak = 0f32;
    while let Some(block) = source.next_block()? {
        for frame in block.chunks_exact(channels) {
            if separate {
                for (lane, &sample) in current.iter_mut().zip(frame) {
                    lane.add(sample);
                    peak = peak.max(sample.abs());
                }
            } else {
                let mix = frame.iter().sum::<f32>() / channels as f32;
                current[0].add(mix);
                peak = peak.max(mix.abs());
            }
            in_bucket += 1;
            frames += 1;
            if in_bucket == BUCKET {
                for (lane, bucket) in current.iter_mut().enumerate() {
                    buckets[lane].push(*bucket);
                    *bucket = Bucket::default();
                }
                in_bucket = 0;
            }
        }
    }
    if in_bucket > 0 {
        for (lane, bucket) in current.iter().enumerate() {
            buckets[lane].push(*bucket);
        }
    }
    if frames == 0 {
        return Err(super::common::unsupported("the audio is empty"));
    }
    let total = buckets[0].len();
    let columns: Vec<Vec<Bucket>> = buckets
        .iter()
        .map(|lane| {
            (0..width)
                .map(|x| {
                    let start = x * total / width;
                    let end = ((x + 1) * total / width).max(start + 1).min(total);
                    let mut merged = Bucket::default();
                    for bucket in lane.get(start..end).unwrap_or_default() {
                        merged.merge(bucket);
                    }
                    merged
                })
                .collect()
        })
        .collect();
    Ok(Measured {
        columns,
        seconds: frames as f64 / f64::from(source.rate),
        peak,
    })
}

fn paint_waveform(
    columns: &[Vec<Bucket>],
    width: usize,
    height: usize,
    fg: [u8; 4],
    bg: [u8; 4],
) -> Result<image::RgbaImage> {
    let lane_height = height as f32 / columns.len() as f32;
    let mut rgba = Vec::with_capacity(width * height * 4);
    for _ in 0..width * height {
        rgba.extend_from_slice(&bg);
    }
    for (lane, column) in columns.iter().enumerate() {
        let middle = lane_height * (lane as f32 + 0.5);
        let half = lane_height / 2.0 * 0.96;
        let top_limit = (lane_height * lane as f32).floor() as usize;
        let bottom_limit = ((lane_height * (lane as f32 + 1.0)).ceil() as usize).min(height);
        for (x, bucket) in column.iter().enumerate() {
            if bucket.count == 0 {
                continue;
            }
            let spans = [
                (bucket.max, bucket.min, 0.5f32),
                (bucket.rms(), -bucket.rms(), 1.0f32),
            ];
            for (high, low, alpha) in spans {
                let y0 = (middle - high.clamp(-1.0, 1.0) * half).floor() as usize;
                let y1 = (middle - low.clamp(-1.0, 1.0) * half).ceil() as usize;
                let y0 = y0.max(top_limit);
                let y1 = y1.max(y0 + 1).min(bottom_limit);
                for y in y0..y1 {
                    let at = (y * width + x) * 4;
                    blend(&mut rgba[at..at + 4], fg, alpha);
                }
            }
        }
    }
    image::RgbaImage::from_raw(width as u32, height as u32, rgba)
        .context("the waveform has an unexpected size")
}

pub fn waveform_image(input: &Path, width: u32, height: u32) -> Result<image::RgbaImage> {
    let measured = measure_waveform(input, width as usize, false)?;
    paint_waveform(
        &measured.columns,
        width as usize,
        height as usize,
        WAVE_COLOR,
        WAVE_BACKGROUND,
    )
}

fn audio_waveform(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let (format, raw) = waveform_format(args)?;
    let ext = raw.map_or(format.as_str(), |raw| raw.ext()).to_owned();
    let width = args.usize("width")?;
    let height = args.usize("height")?;
    let fg = color(args, "color")?;
    let bg = color(args, "background")?;
    let separate = args.str("channels")? == "separate";
    let path = image_target(args, &input, "waveform", &ext)?;
    let Measured {
        columns,
        seconds: length,
        peak,
    } = measure_waveform(&input, width, separate)?;
    let lanes = columns.len();
    let lane_height = height as f32 / lanes as f32;
    if ext == "svg" {
        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">"
        );
        if bg[3] > 0 {
            let _ = write!(
                svg,
                "<rect width=\"100%\" height=\"100%\" fill=\"rgb({},{},{})\" fill-opacity=\"{:.3}\"/>",
                bg[0],
                bg[1],
                bg[2],
                f32::from(bg[3]) / 255.0
            );
        }
        let fill = format!("rgb({},{},{})", fg[0], fg[1], fg[2]);
        let opacity = f32::from(fg[3]) / 255.0;
        for (lane, column) in columns.iter().enumerate() {
            let middle = lane_height * (lane as f32 + 0.5);
            let half = lane_height / 2.0 * 0.96;
            let shape = |top: &dyn Fn(&Bucket) -> f32, bottom: &dyn Fn(&Bucket) -> f32| {
                let mut path = String::new();
                for (x, bucket) in column.iter().enumerate() {
                    let y = middle - top(bucket).clamp(-1.0, 1.0) * half;
                    let _ = write!(
                        path,
                        "{}{:.1} {:.2}",
                        if x == 0 { "M" } else { "L" },
                        x as f32 + 0.5,
                        y
                    );
                }
                for (x, bucket) in column.iter().enumerate().rev() {
                    let y = middle - bottom(bucket).clamp(-1.0, 1.0) * half;
                    let _ = write!(path, "L{:.1} {:.2}", x as f32 + 0.5, y);
                }
                path.push('Z');
                path
            };
            let peaks = shape(&|bucket: &Bucket| bucket.max, &|bucket: &Bucket| bucket.min);
            let rms = shape(&|bucket: &Bucket| bucket.rms(), &|bucket: &Bucket| {
                -bucket.rms()
            });
            let _ = write!(
                svg,
                "<path d=\"{peaks}\" fill=\"{fill}\" fill-opacity=\"{:.3}\"/><path d=\"{rms}\" fill=\"{fill}\" fill-opacity=\"{opacity:.3}\"/>",
                opacity * 0.5
            );
        }
        svg.push_str("</svg>\n");
        output::write(&path, svg.as_bytes())?;
    } else {
        let image = paint_waveform(&columns, width, height, fg, bg)?;
        if let Some(raw) = raw {
            let bytes = crate::tools::image::encode(
                &image::DynamicImage::ImageRgba8(image),
                raw,
                Encoding::default(),
            )?;
            output::write(&path, &bytes)?;
        } else {
            write_png(&path, image.width(), image.height(), image.as_raw())?;
        }
    }
    Ok(Output::written(
        &[path],
        json!({
            "format": format,
            "width": width,
            "height": height,
            "duration": seconds(length),
            "peak_dbfs": round(db(f64::from(peak)), 2),
        }),
    ))
}

const PEAKS_DEFAULT_BINS: u64 = 2_000;
const PEAKS_INLINE_MAX: u64 = 200_000;
const PEAKS_BINS_MAX: u64 = 10_000_000;

#[derive(Clone, Copy)]
pub(super) enum Spacing {
    Rate { rate: f64, per_second: f64 },
    Count { total: u64, bins: u64 },
    Unknown { bins: u64 },
}

fn floor_exact(value: f64) -> u64 {
    let nearest = value.round();
    if (value - nearest).abs() <= value.abs().max(1.0) * 1e-12 {
        nearest as u64
    } else {
        value.floor() as u64
    }
}

fn share(index: u64, total: u64, bins: u64) -> u64 {
    (u128::from(index) * u128::from(total) / u128::from(bins.max(1))) as u64
}

impl Spacing {
    fn start(self, index: u64) -> u64 {
        match self {
            Self::Rate { rate, per_second } => floor_exact(index as f64 * rate / per_second),
            Self::Count { total, bins } => share(index, total, bins),
            Self::Unknown { .. } => 0,
        }
    }

    fn last(self) -> u64 {
        match self {
            Self::Count { bins, .. } => bins - 1,
            Self::Rate { .. } | Self::Unknown { .. } => u64::MAX,
        }
    }
}

struct Lanes {
    done: Vec<Vec<Bucket>>,
    current: Vec<Bucket>,
}

impl Lanes {
    fn new(lanes: usize) -> Self {
        Self {
            done: vec![Vec::new(); lanes],
            current: vec![Bucket::default(); lanes],
        }
    }

    fn add(&mut self, frame: &[f32], mixed: bool) {
        if mixed {
            self.current[0].add(frame.iter().sum::<f32>() / frame.len() as f32);
        } else {
            for (bucket, &sample) in self.current.iter_mut().zip(frame) {
                bucket.add(sample);
            }
        }
    }

    fn close(&mut self) {
        for (lane, bucket) in self.done.iter_mut().zip(self.current.iter_mut()) {
            lane.push(std::mem::take(bucket));
        }
    }

    fn len(&self) -> u64 {
        self.done.first().map_or(0, Vec::len) as u64
    }

    fn halve(&mut self) {
        for lane in &mut self.done {
            *lane = lane
                .chunks(2)
                .map(|pair| {
                    let mut merged = pair[0];
                    if let Some(next) = pair.get(1) {
                        merged.merge(next);
                    }
                    merged
                })
                .collect();
        }
    }
}

pub(super) struct Binned {
    pub(super) lanes: Vec<Vec<Bucket>>,
    pub(super) frames: u64,
    pub(super) exact: bool,
}

pub(super) struct Binner {
    spacing: Spacing,
    mixed: bool,
    lanes: Lanes,
    last: u64,
    frames: u64,
    index: u64,
    end: u64,
    size: u64,
    filled: u64,
}

impl Binner {
    pub(super) fn new(spacing: Spacing, channels: usize, mixed: bool) -> Self {
        Self {
            spacing,
            mixed,
            lanes: Lanes::new(if mixed { 1 } else { channels }),
            last: spacing.last(),
            frames: 0,
            index: 0,
            end: spacing.start(1),
            size: 1,
            filled: 0,
        }
    }

    pub(super) fn push(&mut self, frame: &[f32]) -> Result<()> {
        if let Spacing::Unknown { bins } = self.spacing {
            if self.filled == self.size {
                self.lanes.close();
                self.filled = 0;
                if self.lanes.len() >= bins.saturating_mul(4) {
                    self.lanes.halve();
                    self.size *= 2;
                }
            }
            self.filled += 1;
        } else {
            while self.frames >= self.end && self.index < self.last {
                self.lanes.close();
                self.index += 1;
                if self.index >= PEAKS_BINS_MAX {
                    return Err(invalid(format!(
                        "more than {PEAKS_BINS_MAX} bins; lower `per_second`"
                    )));
                }
                self.end = self.spacing.start(self.index + 1);
            }
        }
        self.lanes.add(frame, self.mixed);
        self.frames += 1;
        Ok(())
    }

    pub(super) fn finish(mut self) -> Result<Binned> {
        let frames = self.frames;
        if frames == 0 {
            return Err(super::common::unsupported("the audio is empty"));
        }
        self.lanes.close();
        let lanes = match self.spacing {
            Spacing::Rate { .. } => self.lanes.done,
            Spacing::Count { bins, .. } => {
                let mut done = self.lanes.done;
                for lane in &mut done {
                    lane.resize(bins as usize, Bucket::default());
                }
                done
            }
            Spacing::Unknown { bins } => {
                let bins = bins.min(frames);
                let size = self.size;
                let fine = self.lanes.len();
                self.lanes
                    .done
                    .iter()
                    .map(|lane| {
                        (0..bins)
                            .map(|bin| {
                                let first = share(bin, frames, bins) / size;
                                let stop = share(bin + 1, frames, bins)
                                    .div_ceil(size)
                                    .clamp(first + 1, fine);
                                let mut merged = Bucket::default();
                                for bucket in
                                    lane.get(first as usize..stop as usize).unwrap_or_default()
                                {
                                    merged.merge(bucket);
                                }
                                merged
                            })
                            .collect()
                    })
                    .collect()
            }
        };
        let exact = match self.spacing {
            Spacing::Rate { .. } => true,
            Spacing::Count { total, .. } => frames == total,
            Spacing::Unknown { .. } => self.size == 1,
        };
        Ok(Binned {
            lanes,
            frames,
            exact,
        })
    }
}

fn bin_audio(source: &mut Source, spacing: Spacing, mixed: bool) -> Result<Binned> {
    let channels = source.channels;
    let mut binner = Binner::new(spacing, channels, mixed);
    while let Some(block) = source.next_block()? {
        for frame in block.chunks_exact(channels) {
            binner.push(frame)?;
        }
    }
    binner.finish()
}

fn whole_or_rounded(value: f64, places: i32) -> Value {
    if value.fract() == 0.0 && value.abs() < 9e15 {
        json!(value as i64)
    } else {
        round(value, places)
    }
}

fn peak_values(bucket: &Bucket, rms: bool) -> impl Iterator<Item = f32> {
    let (min, max) = if bucket.count == 0 {
        (0.0, 0.0)
    } else {
        (bucket.min, bucket.max)
    };
    [min, max, bucket.rms()]
        .into_iter()
        .take(if rms { 3 } else { 2 })
}

fn peaks_target(args: &Args, input: &Path, ext: &str) -> Result<std::path::PathBuf> {
    let allowed: &[&str] = if ext == "json" {
        &["json"]
    } else {
        &[ext, "bin", "raw"]
    };
    check_output_ext(args, allowed)?;
    let path = output::target(args, Some(input), "audio", "peaks", ext);
    if same_file(input, &path) {
        return Err(invalid("`output` must not be the input file"));
    }
    Ok(path)
}

fn peaks_layout(format: &str, bins: usize, lanes: usize, values: usize) -> String {
    let (kind, width) = if format == "i16" {
        (
            "i16, each value round(v * 32767) clamped to -32768..32767",
            2,
        )
    } else {
        ("f32", 4)
    };
    let names = if values == 3 {
        "min, max, rms"
    } else {
        "min, max"
    };
    format!(
        "little-endian {kind}; {bins} bins in order, each bin holds {lanes} lane(s) in order, each lane holds {names}; {} bytes per bin",
        lanes * values * width
    )
}

fn audio_peaks(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let requested = args.opt_int("bins");
    let per_second = args.opt_f64("per_second");
    if requested.is_some() && per_second.is_some() {
        return Err(invalid("pass either `bins` or `per_second`, not both"));
    }
    let format = args.str("format")?.to_owned();
    let mixed = args.str("channels")? == "mixed";
    let rms = args.bool("rms");
    let values_per_bin: u64 = if rms { 3 } else { 2 };
    let inline = format == "json" && args.opt_path("output").is_none();
    if format != "json" && args.opt_path("output").is_none() {
        return Err(invalid(format!(
            "`format` {format} writes a binary file; pass `output`"
        )));
    }
    let path = if inline {
        None
    } else {
        Some(peaks_target(args, &input, &format)?)
    };
    let too_many = |bins: u64| {
        invalid(format!(
            "{bins} bins hold {} values per lane, over the inline limit of {PEAKS_INLINE_MAX}; pass `output` to save them to a file, or use the f32 or i16 format",
            bins * values_per_bin
        ))
    };
    let mut source = Source::open(&input)?;
    let rate = f64::from(source.rate);
    let total = source.playable_frames();
    let spacing = if let Some(per_second) = per_second {
        if per_second > rate {
            return Err(invalid(format!(
                "`per_second` {per_second} is above the sample rate of {} Hz",
                source.rate
            )));
        }
        Spacing::Rate { rate, per_second }
    } else {
        let bins = requested.map_or(PEAKS_DEFAULT_BINS, |bins| bins.max(1) as u64);
        total.map_or(Spacing::Unknown { bins }, |total| Spacing::Count {
            total,
            bins: bins.min(total),
        })
    };
    let expected = match spacing {
        Spacing::Rate { per_second, .. } => {
            total.map(|total| (total as f64 * per_second / rate).ceil() as u64)
        }
        Spacing::Count { bins, .. } => Some(bins),
        Spacing::Unknown { .. } => None,
    };
    if let Some(bins) = expected.filter(|bins| *bins > PEAKS_BINS_MAX) {
        return Err(invalid(format!(
            "{bins} bins is more than {PEAKS_BINS_MAX}; lower `per_second`"
        )));
    }
    if let Some(bins) = expected.filter(|bins| inline && bins * values_per_bin > PEAKS_INLINE_MAX) {
        return Err(too_many(bins));
    }
    let binned = bin_audio(&mut source, spacing, mixed)?;
    let bins = binned.lanes.first().map_or(0, Vec::len);
    if inline && bins as u64 * values_per_bin > PEAKS_INLINE_MAX {
        return Err(too_many(bins as u64));
    }
    let lanes = binned.lanes.len();
    let frames_per_bin = match spacing {
        Spacing::Rate { per_second, .. } => rate / per_second,
        Spacing::Count { .. } | Spacing::Unknown { .. } => binned.frames as f64 / bins as f64,
    };
    let peak = binned
        .lanes
        .iter()
        .flatten()
        .filter(|bucket| bucket.count > 0)
        .map(|bucket| bucket.min.abs().max(bucket.max.abs()))
        .fold(0f32, f32::max);
    let mut summary = Map::new();
    let mut put = |key: &str, value: Value| drop(summary.insert(key.to_owned(), value));
    put("sample_rate", json!(source.rate));
    put("channels", json!(source.channels));
    put("lanes", json!(lanes));
    put("frames", json!(binned.frames));
    put("duration", seconds(binned.frames as f64 / rate));
    put("bins", json!(bins));
    put("frames_per_bin", whole_or_rounded(frames_per_bin, 6));
    put("bin_seconds", round(frames_per_bin / rate, 9));
    put("exact", json!(binned.exact));
    put("rms", json!(rms));
    put("format", json!(format));
    put("peak", round(f64::from(peak), 5));
    let peaks = || {
        Value::Array(
            binned
                .lanes
                .iter()
                .map(|lane| {
                    Value::Array(
                        lane.iter()
                            .map(|bucket| {
                                Value::Array(
                                    peak_values(bucket, rms)
                                        .map(|value| round(f64::from(value), 5))
                                        .collect(),
                                )
                            })
                            .collect(),
                    )
                })
                .collect(),
        )
    };
    let Some(path) = path else {
        let text = summary
            .iter()
            .map(|(key, value)| match value {
                Value::String(text) => format!("{key}: {text}"),
                other => format!("{key}: {other}"),
            })
            .collect::<Vec<_>>()
            .join("\n");
        let mut data = summary;
        drop(data.insert("peaks".to_owned(), peaks()));
        return Ok(Output::with(text, Value::Object(data)));
    };
    let bytes = if format == "json" {
        let mut data = summary.clone();
        drop(data.insert("peaks".to_owned(), peaks()));
        let mut text = serde_json::to_vec(&Value::Object(data))?;
        text.push(b'\n');
        text
    } else {
        let width = if format == "i16" { 2 } else { 4 };
        let mut bytes = Vec::with_capacity(bins * lanes * values_per_bin as usize * width);
        for bin in 0..bins {
            for lane in &binned.lanes {
                for value in peak_values(&lane[bin], rms) {
                    if format == "i16" {
                        let scaled = (f64::from(value) * 32767.0)
                            .round()
                            .clamp(f64::from(i16::MIN), f64::from(i16::MAX));
                        bytes.extend_from_slice(&(scaled as i16).to_le_bytes());
                    } else {
                        bytes.extend_from_slice(&value.to_le_bytes());
                    }
                }
            }
        }
        drop(summary.insert(
            "layout".to_owned(),
            json!(peaks_layout(&format, bins, lanes, values_per_bin as usize)),
        ));
        bytes
    };
    output::write(&path, &bytes)?;
    drop(summary.insert("file".to_owned(), json!(path.display().to_string())));
    drop(summary.insert("bytes".to_owned(), json!(bytes.len())));
    Ok(Output::written(&[path], Value::Object(summary)))
}

const NOTES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

pub fn note_name(frequency: f64) -> (String, f64) {
    let midi = 69.0 + 12.0 * (frequency / 440.0).log2();
    let nearest = midi.round();
    let cents = (midi - nearest) * 100.0;
    let index = (nearest as i64).rem_euclid(12) as usize;
    let octave = (nearest as i64).div_euclid(12) - 1;
    (format!("{}{octave}", NOTES[index]), cents)
}

fn palette(name: &str, t: f32) -> [u8; 4] {
    const MAGMA: [[f32; 3]; 6] = [
        [0.0, 0.0, 4.0],
        [59.0, 15.0, 112.0],
        [140.0, 41.0, 129.0],
        [222.0, 73.0, 104.0],
        [254.0, 159.0, 109.0],
        [252.0, 253.0, 191.0],
    ];
    const VIRIDIS: [[f32; 3]; 6] = [
        [68.0, 1.0, 84.0],
        [65.0, 68.0, 135.0],
        [42.0, 120.0, 142.0],
        [34.0, 168.0, 132.0],
        [122.0, 209.0, 81.0],
        [253.0, 231.0, 37.0],
    ];
    let t = t.clamp(0.0, 1.0);
    if name == "gray" {
        let value = (t * 255.0).round() as u8;
        return [value, value, value, 255];
    }
    let stops = if name == "viridis" { &VIRIDIS } else { &MAGMA };
    let scaled = t * (stops.len() - 1) as f32;
    let index = (scaled.floor() as usize).min(stops.len() - 2);
    let frac = scaled - index as f32;
    let mut rgba = [0, 0, 0, 255];
    for channel in 0..3 {
        let value =
            stops[index][channel] + (stops[index + 1][channel] - stops[index][channel]) * frac;
        rgba[channel] = value.round() as u8;
    }
    rgba
}

struct Rows {
    ranges: Vec<(usize, usize)>,
}

impl Rows {
    fn new(
        height: usize,
        bins: usize,
        rate: f64,
        size: usize,
        min_freq: f64,
        max_freq: f64,
        log: bool,
    ) -> Self {
        let bin_width = rate / size as f64;
        let freq_at = |fraction: f64| {
            if log {
                min_freq * (max_freq / min_freq).powf(fraction)
            } else {
                min_freq + (max_freq - min_freq) * fraction
            }
        };
        let ranges = (0..height)
            .map(|row| {
                let low = freq_at((height - 1 - row) as f64 / height as f64);
                let high = freq_at((height - row) as f64 / height as f64);
                let first = ((low / bin_width).round() as usize).clamp(1, bins - 1);
                let last = ((high / bin_width).round() as usize).clamp(first, bins - 1);
                (first, last)
            })
            .collect();
        Self { ranges }
    }
}

fn count_frames(input: &Path) -> Result<u64> {
    let mut source = Source::open(input)?;
    let mut frames = 0u64;
    let channels = source.channels;
    while let Some(block) = source.next_block()? {
        frames += (block.len() / channels) as u64;
    }
    Ok(frames)
}

fn audio_spectrogram(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let width = args.usize("width")?;
    let height = args.usize("height")?;
    let size: usize = args.str("fft_size")?.parse().context("bad fft size")?;
    let log = args.str("scale")? == "log";
    let range_db = args.f64("range_db")? as f32;
    let palette_name = args.str("palette")?.to_owned();
    check_output_ext(args, &["png"])?;
    let path = image_target(args, &input, "spectrogram", "png")?;
    let mut source = Source::open(&input)?;
    let rate = f64::from(source.rate);
    let nyquist = rate / 2.0;
    let max_freq = args.opt_f64("max_freq").unwrap_or(nyquist).min(nyquist);
    let mut min_freq = args.f64("min_freq")?;
    if log && min_freq <= 0.0 {
        min_freq = 20.0;
    }
    if min_freq >= max_freq {
        return Err(invalid(format!(
            "`min_freq` must be below `max_freq` ({max_freq} Hz for this file)"
        )));
    }
    let total = match source.frames_hint {
        Some(frames) if frames > 0 => frames,
        _ => count_frames(&input)?,
    };
    if total == 0 {
        return Err(super::common::unsupported("the audio is empty"));
    }
    let per_column = total as f64 / width as f64;
    let hop = ((per_column / 24.0)
        .max(size as f64 / 4.0)
        .min(per_column.max(1.0)) as usize)
        .max(1);
    let bins = size / 2 + 1;
    let rows = Rows::new(height, bins, rate, size, min_freq, max_freq, log);
    let window: Vec<f32> = (0..size)
        .map(|index| {
            (0.5 - 0.5 * (2.0 * std::f64::consts::PI * index as f64 / size as f64).cos()) as f32
        })
        .collect();
    let fft = FftPlanner::<f32>::new().plan_fft_forward(size);
    let mut buffer = vec![Complex::new(0.0f32, 0.0); size];
    let mut grid = vec![0f32; width * height];
    let mut counts = vec![0u32; width];
    let mut spectrum = vec![0f64; bins];
    let mut mono: Vec<f32> = vec![0.0; size / 2];
    let mut base: i64 = -((size / 2) as i64);
    let mut next: i64 = base;
    let channels = source.channels;
    let mut analyze = |mono: &mut Vec<f32>, base: &mut i64, next: &mut i64, last: bool| {
        loop {
            let offset = (*next - *base) as usize;
            if offset + size > mono.len() {
                if !last || (*next + size as i64 / 2) as u64 >= total {
                    break;
                }
                mono.resize(offset + size, 0.0);
            }
            for (index, slot) in buffer.iter_mut().enumerate() {
                *slot = Complex::new(mono[offset + index] * window[index], 0.0);
            }
            fft.process(&mut buffer);
            let center = (*next + size as i64 / 2).max(0) as u64;
            let column = ((center as f64 / per_column) as usize).min(width - 1);
            for (bin, value) in buffer.iter().take(bins).enumerate() {
                spectrum[bin] += f64::from(value.norm_sqr());
            }
            for (row, &(first, last_bin)) in rows.ranges.iter().enumerate() {
                let mut power = 0f32;
                for value in &buffer[first..=last_bin] {
                    power = power.max(value.norm_sqr());
                }
                grid[row * width + column] += power;
            }
            counts[column] += 1;
            *next += hop as i64;
            let consumed = (*next - *base).max(0) as usize;
            if consumed > 65_536 {
                let cut = consumed.min(mono.len());
                drop(mono.drain(..cut));
                *base += cut as i64;
            }
        }
    };
    let mut frames = 0u64;
    while let Some(block) = source.next_block()? {
        frames += (block.len() / channels) as u64;
        mono.extend(
            block
                .chunks_exact(channels)
                .map(|frame| frame.iter().sum::<f32>() / channels as f32),
        );
        analyze(&mut mono, &mut base, &mut next, false);
    }
    analyze(&mut mono, &mut base, &mut next, true);
    let mut loudest = f32::NEG_INFINITY;
    for row in 0..height {
        for column in 0..width {
            let count = counts[column].max(1) as f32;
            let value = grid[row * width + column] / count;
            let level = if value > 0.0 {
                10.0 * value.log10()
            } else {
                f32::NEG_INFINITY
            };
            grid[row * width + column] = level;
            loudest = loudest.max(level);
        }
    }
    let mut rgba = Vec::with_capacity(width * height * 4);
    for row in 0..height {
        for column in 0..width {
            let mut filled = column;
            while counts[filled] == 0 && filled > 0 {
                filled -= 1;
            }
            let level = grid[row * width + filled];
            let t = if loudest.is_finite() && level.is_finite() {
                1.0 + (level - loudest) / range_db
            } else {
                0.0
            };
            rgba.extend_from_slice(&palette(&palette_name, t));
        }
    }
    write_png(&path, width as u32, height as u32, &rgba)?;
    let first_bin = ((20.0 / (rate / size as f64)).ceil() as usize).max(1);
    let dominant = (first_bin..bins.saturating_sub(1))
        .max_by(|&a, &b| spectrum[a].total_cmp(&spectrum[b]))
        .filter(|&bin| spectrum[bin] > 0.0)
        .map(|bin| {
            let a = spectrum[bin - 1].max(1e-30).ln();
            let b = spectrum[bin].max(1e-30).ln();
            let c = spectrum[bin + 1].max(1e-30).ln();
            let denominator = a - 2.0 * b + c;
            let delta = if denominator.abs() > 1e-12 {
                (0.5 * (a - c) / denominator).clamp(-0.5, 0.5)
            } else {
                0.0
            };
            (bin as f64 + delta) * rate / size as f64
        });
    let mut data = json!({
        "width": width,
        "height": height,
        "duration": seconds(frames as f64 / rate),
        "sample_rate": source.rate,
        "fft_size": size,
        "frequency_resolution_hz": round(rate / size as f64, 3),
    });
    if let (Some(map), Some(frequency)) = (data.as_object_mut(), dominant) {
        let (note, cents) = note_name(frequency);
        drop(map.insert("dominant_frequency_hz".to_owned(), round(frequency, 2)));
        drop(map.insert("note".to_owned(), json!(note)));
        drop(map.insert("cents".to_owned(), round(cents, 1)));
    }
    Ok(Output::written(&[path], data))
}
