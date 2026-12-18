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
            "Render a waveform image (PNG or SVG) of an audio file",
            params![
                INPUT,
                choice("format", "Image format; defaults to the output file's extension, otherwise PNG", &["png", "svg"]).optional(),
                int("width", "Image width in pixels", 100, 10_000).default("1800"),
                int("height", "Image height in pixels", 40, 4_000).default("280"),
                short("color", "Waveform color, any CSS color").len(3, 40).default("#4f46e5"),
                short("background", "Background color, any CSS color or `transparent`").len(3, 40).default("#ffffff"),
                choice("channels", "Draw one mixed waveform or one lane per channel", &["mixed", "separate"]).default("mixed"),
                out("Output image file (.png or .svg), or a folder"),
            ],
            audio_waveform,
        )
        .examples(examples![
            example("Waveform PNG", r##"{"input":"{wav}","output":"{out}/waveform.png"}"##).expect("format: png"),
            example("One lane per channel as SVG", r##"{"input":"{wav}","channels":"separate","output":"{out}/waveform.svg"}"##).expect("format: svg"),
            example("Small transparent thumbnail", r##"{"input":"{wav2}","width":600,"height":120,"color":"#e11d48","background":"transparent","output":"{out}/thumb.png"}"##).expect("width: 600"),
        ])
        .writes()
        .aliases(aliases![
            alias("waveform-generator", "Make a waveform image from audio"),
            alias("waveform-image", "Draw the waveform of a recording"),
            alias("audio-waveform-svg", "Draw a waveform as SVG").preset(&[("format", "svg")]),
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
    check_output_ext(args, &[ext])?;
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
struct Bucket {
    min: f32,
    max: f32,
    squares: f64,
    count: u64,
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

    fn rms(&self) -> f32 {
        if self.count == 0 {
            0.0
        } else {
            (self.squares / self.count as f64).sqrt() as f32
        }
    }
}

const BUCKET: usize = 256;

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

fn audio_waveform(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let ext = match args.opt_str("format") {
        Some(format) => format.to_owned(),
        None => args
            .opt_path("output")
            .filter(|path| !path.is_dir())
            .and_then(|path| {
                path.extension()
                    .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
            })
            .filter(|ext| ext == "svg")
            .unwrap_or_else(|| "png".to_owned()),
    };
    let width = args.usize("width")?;
    let height = args.usize("height")?;
    let fg = color(args, "color")?;
    let bg = color(args, "background")?;
    let separate = args.str("channels")? == "separate";
    let path = image_target(args, &input, "waveform", &ext)?;
    let mut source = Source::open(&input)?;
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
        write_png(&path, width as u32, height as u32, &rgba)?;
    }
    let rate = f64::from(source.rate);
    Ok(Output::written(
        &[path],
        json!({
            "format": ext,
            "width": width,
            "height": height,
            "duration": seconds(frames as f64 / rate),
            "peak_dbfs": round(db(f64::from(peak)), 2),
        }),
    ))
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
