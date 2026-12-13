use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use image::{Rgb, RgbImage};
use rusty_h264_common::YuvPlanes;
use rusty_h264_encoder::{Encoder, EncoderConfig, Preset};
use serde_json::json;

use super::common::{invalid, same_file, seconds};
use super::decode::Source;
use super::dsp::{Chain, Channels, Mapping, Resample};
use super::encode::Writer;
use super::h264::{Picture, annexb_nals, avcc_record, bt709_colr, video_trak};
use super::mp4::{self, GENERATED, Layout, Node, OutTrack, Sample};
use super::soundtrack::{Temp, aac_track, planes, spec};
use super::video::{VIDEO_OUT, video_target};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, file, files, float, int, short};
use crate::{aliases, examples, params};

const SIZE_MAX: i64 = 3840;
const MUSIC_RATE: u32 = 48_000;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "images-to-video",
            Category::Media,
            "Make a slideshow MP4 from pictures, with crossfades and optional music",
            params![
                files("input", "Pictures, shown in this order").pos(),
                float("seconds", "How long each picture stays on screen, in seconds", 0.5, 60.0).default("3"),
                float("crossfade", "Crossfade length in seconds; 0 cuts straight between pictures. Defaults to a third of each picture's time, at most 1 second", 0.0, 10.0).optional(),
                int("width", "Video width in pixels", 64, SIZE_MAX).default("1920"),
                int("height", "Video height in pixels", 64, SIZE_MAX).default("1080"),
                choice("fit", "fit shows each whole picture on the background; fill crops it to fill the frame", &["fit", "fill"]).default("fit"),
                short("background", "Color behind fitted pictures, as a name or hex code").len(1, 32).default("#000000"),
                file("audio", "Music to play under the pictures; padded or trimmed to fit and faded out at the end").optional(),
                int("fps", "Frames per second", 1, 60).default("30"),
                int("bitrate", "AAC bitrate in kbps for the music", 32, 320).default("192"),
                VIDEO_OUT,
            ],
            images_to_video,
        )
        .examples(examples![
            example("Three photos with crossfades", r##"{"input":["{image}","{image}","{image}"],"seconds":1.5,"width":1280,"height":720,"output":"{out}/slideshow.mp4"}"##).expect("duration: 3.5"),
        ])
        .writes()
        .aliases(aliases![
            alias("slideshow", "Turn photos into a slideshow video"),
            alias("photos-to-video", "Make a video from a set of photos"),
        ]),
    ]
}

struct Plan {
    count: usize,
    each: f64,
    fade: f64,
    total: f64,
}

impl Plan {
    fn new(count: usize, each: f64, crossfade: Option<f64>) -> Result<Self> {
        let fade = if count < 2 {
            0.0
        } else {
            crossfade.unwrap_or_else(|| (each / 3.0).min(1.0))
        };
        if fade >= each {
            return Err(invalid("`crossfade` must be shorter than `seconds`"));
        }
        let total = count as f64 * each - (count - 1) as f64 * fade;
        Ok(Self {
            count,
            each,
            fade,
            total,
        })
    }

    fn at(&self, time: f64) -> (usize, Option<(usize, f32)>) {
        let step = self.each - self.fade;
        let index = ((time / step).floor().max(0.0) as usize).min(self.count - 1);
        if index > 0 && self.fade > 0.0 {
            let start = index as f64 * step;
            if time < start + self.fade {
                let progress = (1.0 - (time - start) / self.fade).clamp(0.0, 1.0) as f32;
                return (index - 1, Some((index, progress)));
            }
        }
        (index, None)
    }
}

fn compose(image: &RgbImage, width: u32, height: u32, fill: bool, background: Rgb<u8>) -> RgbImage {
    let (source_w, source_h) = (f64::from(image.width()), f64::from(image.height()));
    let ratio_w = f64::from(width) / source_w;
    let ratio_h = f64::from(height) / source_h;
    let scale = if fill {
        ratio_w.max(ratio_h)
    } else {
        ratio_w.min(ratio_h)
    };
    let w = ((source_w * scale).round() as u32).max(1);
    let h = ((source_h * scale).round() as u32).max(1);
    let scaled = image::imageops::resize(image, w, h, image::imageops::FilterType::Lanczos3);
    let mut canvas = RgbImage::from_pixel(width, height, background);
    image::imageops::overlay(
        &mut canvas,
        &scaled,
        (i64::from(width) - i64::from(w)) / 2,
        (i64::from(height) - i64::from(h)) / 2,
    );
    canvas
}

fn blend(from: &[u8], to: &[u8], progress: f32, out: &mut Vec<u8>) {
    out.clear();
    out.extend(
        from.iter()
            .zip(to)
            .map(|(&a, &b)| (f32::from(a) * progress + f32::from(b) * (1.0 - progress)) as u8),
    );
}

struct Slides {
    paths: Vec<PathBuf>,
    width: u32,
    height: u32,
    fill: bool,
    background: Rgb<u8>,
    cache: Vec<(usize, Picture)>,
}

impl Slides {
    fn get(&mut self, index: usize) -> Result<&Picture> {
        if let Some(position) = self.cache.iter().position(|(at, _)| *at == index) {
            return Ok(&self.cache[position].1);
        }
        let path = &self.paths[index];
        let image = crate::tools::image::load(path)
            .with_context(|| format!("cannot read {}", path.display()))?
            .to_rgb8();
        let picture = planes(&compose(
            &image,
            self.width,
            self.height,
            self.fill,
            self.background,
        ));
        self.cache.retain(|(at, _)| at + 1 >= index);
        self.cache.push((index, picture));
        Ok(&self.cache[self.cache.len() - 1].1)
    }

    fn frame(&mut self, shown: (usize, Option<(usize, f32)>), mixed: &mut Picture) -> Result<bool> {
        let (first, blend_with) = shown;
        let Some((second, progress)) = blend_with else {
            return Ok(false);
        };
        self.get(first)?;
        self.get(second)?;
        let a = self
            .cache
            .iter()
            .find(|(at, _)| *at == first)
            .map(|(_, picture)| picture)
            .context("a slide went missing")?;
        let b = self
            .cache
            .iter()
            .find(|(at, _)| *at == second)
            .map(|(_, picture)| picture)
            .context("a slide went missing")?;
        mixed.width = a.width;
        mixed.height = a.height;
        blend(&a.y, &b.y, progress, &mut mixed.y);
        blend(&a.u, &b.u, progress, &mut mixed.u);
        blend(&a.v, &b.v, progress, &mut mixed.v);
        Ok(true)
    }
}

fn music_track(audio: &Path, temp: &Temp, args: &Args, length: f64) -> Result<()> {
    let mut source = Source::open(audio)?;
    let channels = source.channels;
    let mut stages: Vec<Box<dyn super::dsp::Stage>> =
        vec![Box::new(Channels::new(channels, 2, Mapping::Fit))];
    if source.rate != MUSIC_RATE {
        stages.push(Box::new(Resample::new(
            2,
            f64::from(MUSIC_RATE) / f64::from(source.rate),
        )?));
    }
    let mut chain = Chain::new(stages);
    let total = (length * f64::from(MUSIC_RATE)).round() as u64;
    let tail = (length / 4.0).min(2.0);
    let fade_from = total.saturating_sub((tail * f64::from(MUSIC_RATE)).round() as u64);
    let fade_length = (total - fade_from).max(1) as f64;
    let mut writer = Writer::create(&temp.0, spec(args)?, MUSIC_RATE, 2)?;
    let mut written = 0u64;
    let mut batch = Vec::new();
    let mut emit = |samples: &[f32], writer: &mut Writer, written: &mut u64| -> Result<()> {
        let (pairs, _) = samples.as_chunks::<2>();
        let take = pairs.len().min((total - *written) as usize);
        batch.clear();
        for (offset, pair) in pairs[..take].iter().enumerate() {
            let at = *written + offset as u64;
            let gain = if at >= fade_from {
                (1.0 - (at - fade_from) as f64 / fade_length).clamp(0.0, 1.0) as f32
            } else {
                1.0
            };
            batch.extend(pair.iter().map(|sample| sample * gain));
        }
        writer.write(&batch)?;
        *written += take as u64;
        Ok(())
    };
    while written < total {
        let Some(block) = source.next_block()? else {
            break;
        };
        let processed = chain.push(block)?.to_vec();
        emit(&processed, &mut writer, &mut written)?;
    }
    if written < total {
        let rest = chain.finish()?.to_vec();
        emit(&rest, &mut writer, &mut written)?;
    }
    let silence = vec![0.0f32; 2 * MUSIC_RATE as usize];
    while written < total {
        let take = (total - written).min(u64::from(MUSIC_RATE));
        writer.write(&silence[..2 * take as usize])?;
        written += take;
    }
    writer.finish()?;
    Ok(())
}

fn images_to_video(args: &Args) -> Result<Output> {
    let inputs = args.paths("input");
    let Some(first) = inputs.first().cloned() else {
        return Err(invalid("give at least one picture"));
    };
    let plan = Plan::new(
        inputs.len(),
        args.f64("seconds")?,
        args.opt_f64("crossfade"),
    )?;
    let fps = args.uint("fps")?;
    let width = (args.usize("width")? / 2 * 2) as u32;
    let height = (args.usize("height")? / 2 * 2) as u32;
    let fill = args.str("fit")? == "fill";
    let background = crate::tools::image::parse_color(args.str("background")?)?;
    let background = Rgb([background[0], background[1], background[2]]);
    let audio = args.opt_path("audio");
    let path = video_target(args, &first, "slideshow", "mp4", &["mp4"])?;
    if inputs
        .iter()
        .chain(audio.iter())
        .any(|input| same_file(input, &path))
    {
        return Err(invalid("`output` must not be one of the inputs"));
    }
    let music = match &audio {
        Some(audio) => {
            let temp = Temp::near(&path);
            music_track(audio, &temp, args, plan.total)?;
            Some(temp)
        }
        None => None,
    };
    let frames = (plan.total * f64::from(fps)).round().max(1.0) as usize;
    let mut slides = Slides {
        paths: inputs.clone(),
        width,
        height,
        fill,
        background,
        cache: Vec::new(),
    };
    let (w, h) = (width as usize, height as usize);
    let mut config = EncoderConfig::new(w, h);
    config.qp = 22;
    config.bframes = 0;
    config.mbtree = false;
    config.preset = Preset::Fast;
    config.framerate = f64::from(fps) as _;
    config.gop_size = (fps * 10) as _;
    let mut encoder = Encoder::new(config).context("failed to start the H.264 encoder")?;
    let timescale = 600 * fps;
    let tick = 600;
    let tracker = crate::progress::Tracker::new(frames as u64, "frames");
    let mut data = Vec::new();
    let mut samples = Vec::with_capacity(frames);
    let (mut sps, mut pps) = (Vec::new(), Vec::new());
    let mut mixed = Picture {
        width: w,
        height: h,
        y: Vec::new(),
        u: Vec::new(),
        v: Vec::new(),
    };
    for index in 0..frames {
        let shown = plan.at(index as f64 / f64::from(fps));
        let picture = if slides.frame(shown, &mut mixed)? {
            &mixed
        } else {
            slides.get(shown.0)?
        };
        let planes = YuvPlanes::new(w, h, &picture.y, &picture.u, &picture.v, w, w.div_ceil(2))
            .context("the slide has an unusable size")?;
        let unit = encoder
            .encode_planes(&planes)
            .context("the H.264 encoder failed")?;
        let mut size = 0u32;
        let mut sync = false;
        for nal in annexb_nals(&unit) {
            match nal.first().map(|byte| byte & 0x1f) {
                Some(7) if sps.is_empty() => sps = nal.to_vec(),
                Some(8) if pps.is_empty() => pps = nal.to_vec(),
                Some(kind @ (1 | 5)) => {
                    sync |= kind == 5;
                    data.extend_from_slice(&(nal.len() as u32).to_be_bytes());
                    data.extend_from_slice(nal);
                    size += 4 + nal.len() as u32;
                }
                _ => {}
            }
        }
        samples.push(Sample {
            offset: GENERATED,
            size,
            duration: tick,
            cts: 0,
            sync,
        });
        tracker.advance(1)?;
    }
    let length = frames as f64 / f64::from(fps);
    let video = OutTrack {
        node: video_trak(
            1,
            timescale,
            w,
            h,
            avcc_record(&sps, &pps)?,
            bt709_colr(),
            false,
        ),
        samples,
        timescale,
        pcm_frame: None,
        edits: vec![((length * 1000.0).round() as u64, 0)],
        ctts_signed: false,
    };
    let layout = Layout {
        ftyp: mp4::ftyp_box(*b"isom", &[b"isom", b"iso2", b"avc1", b"mp41"]),
        moov: Node::parent(*b"moov", vec![super::lossy::mvhd(1000, 3)]),
        timescale: 1000,
        duration: None,
    };
    match &music {
        Some(temp) => {
            let audio_track = aac_track(&temp.0, 0, 2, 1000)?;
            mp4::write(
                &[&temp.0],
                &path,
                &layout,
                &[video, audio_track],
                &[&data, &[]],
            )?;
        }
        None => {
            mp4::write(&[], &path, &layout, &[video], &[&data])?;
        }
    }
    Ok(Output::written(
        &[path],
        json!({
            "duration": seconds(length),
            "width": w,
            "height": h,
            "fps": fps,
            "frames": frames,
            "pictures": inputs.len(),
            "crossfade": seconds(plan.fade),
            "music": music.is_some(),
        }),
    ))
}

#[cfg(test)]
#[path = "slideshow_tests.rs"]
mod tests;
