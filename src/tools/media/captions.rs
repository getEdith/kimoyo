use std::fs;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use image::{Rgba, RgbaImage};
use serde_json::json;

use super::common::{invalid, unsupported};
use super::h264::Clip;
use super::mp4::{self, GENERATED, Node, OutTrack, Sample};
use super::overlay::Overlay;
use super::reencode::{
    AUDIO, Geometry, HDR_CODEC, QUALITY, SPEED, container, finish, qp_of, reencode,
};
use super::video::{VIDEO, VIDEO_EXTS, copied_ftyp, input_ext, open_movie, remux, video_target};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, file, flag, float, short};
use crate::tools::image::text_draw::{Align, Face, dilate, paint, render, wrap};
use crate::{aliases, examples, params};

pub(super) type Captions = Arc<Vec<(f64, f64, Overlay)>>;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "video-subtitles",
            Category::Media,
            "Burn SRT or WebVTT captions into a video's picture, or add them as a soft mov_text subtitle track; burned video is H.264, or HEVC Main 10 through VideoToolbox on macOS for an HDR (PQ or HLG) source, with white at SDR white",
            params![
                VIDEO,
                file("subtitles", "SRT or WebVTT captions file"),
                choice("mode", "burn draws the captions into the picture; track adds a subtitle track players can switch on", &["burn", "track"]).default("burn"),
                float("size", "Burned text height as a percentage of the video height", 1.0, 20.0).default("5.5"),
                short("color", "Burned text color").default("#FFFFFF"),
                flag("box", "Draw a dark box behind burned captions"),
                choice("position", "Where burned captions sit", &["bottom", "top"]).default("bottom"),
                HDR_CODEC,
                QUALITY,
                SPEED,
                AUDIO,
                super::reencode::OUT,
            ],
            video_subtitles,
        )
        .examples(examples![
            example("Burn captions", r##"{"input":"{h264}","subtitles":"{srt}","output":"{out}/captioned.mp4"}"##).expect("cues: 2"),
            example("Add a subtitle track", r##"{"input":"{h264}","subtitles":"{srt}","mode":"track","output":"{out}/subtitled.mp4"}"##).expect("cues: 2"),
        ])
        .writes()
        .aliases(aliases![
            alias("burn-subtitles", "Draw SRT or VTT captions into a video").preset(&[("mode", "burn")]),
            alias("add-subtitle-track", "Add SRT or VTT captions as a subtitle track").preset(&[("mode", "track")]),
        ]),
    ]
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Cue {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

fn timestamp(raw: &str) -> Option<f64> {
    let raw = raw.trim().replace(',', ".");
    let mut parts: Vec<&str> = raw.split(':').collect();
    let seconds: f64 = parts.pop()?.parse().ok()?;
    let mut total = seconds;
    let mut scale = 60.0;
    while let Some(part) = parts.pop() {
        total += part.trim().parse::<f64>().ok()? * scale;
        scale *= 60.0;
    }
    total.is_finite().then_some(total)
}

fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for character in line.chars() {
        match character {
            '<' | '{' => depth += 1,
            '>' | '}' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(character),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .trim()
        .to_owned()
}

pub(super) fn parse(text: &str) -> Vec<Cue> {
    let text = text
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let mut cues = Vec::new();
    for block in text.split("\n\n") {
        let mut lines = block
            .lines()
            .map(str::trim_end)
            .skip_while(|line| !line.contains("-->"));
        let Some(timing) = lines.next() else { continue };
        let Some((from, to)) = timing.split_once("-->") else {
            continue;
        };
        let to = to.split_whitespace().next().unwrap_or_default();
        let (Some(start), Some(end)) = (timestamp(from), timestamp(to)) else {
            continue;
        };
        let body: Vec<String> = lines.map(plain).filter(|line| !line.is_empty()).collect();
        if end > start && !body.is_empty() {
            cues.push(Cue {
                start,
                end,
                text: body.join("\n"),
            });
        }
    }
    cues.sort_by(|a, b| a.start.total_cmp(&b.start));
    cues
}

fn read_cues(path: &Path) -> Result<Vec<Cue>> {
    let bytes = fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| invalid("the captions file is not UTF-8; save it as UTF-8 and try again"))?;
    let cues = parse(&text);
    if cues.is_empty() {
        return Err(invalid("the captions file holds no SRT or WebVTT cues"));
    }
    Ok(cues)
}

fn caption_mark(args: &Args, text: &str, frame: (usize, usize)) -> Result<RgbaImage> {
    let font = Face::Bold.font()?;
    let size = (frame.1 as f64 * args.f64("size")? / 100.0).max(8.0) as f32;
    let lines: Vec<String> = text
        .lines()
        .flat_map(|line| wrap(&font, size, line, Some(frame.0 as f32 * 0.9)))
        .collect();
    let fill = render(&font, size, &lines, Align::Center);
    let color = csscolorparser::parse(args.str("color")?)
        .map_err(|_| invalid("`color` is not a CSS color; try #ffffff or white"))?
        .to_rgba8();
    if args.bool("box") {
        let pad = ((size * 0.35).round() as u32).max(2);
        let mut canvas = RgbaImage::from_pixel(
            fill.width + 2 * pad,
            fill.height + 2 * pad,
            Rgba([0, 0, 0, 150]),
        );
        paint(
            &mut canvas,
            &fill,
            i64::from(pad),
            i64::from(pad),
            Rgba(color),
            1.0,
        );
        return Ok(canvas);
    }
    let radius = ((size / 14.0).round() as u32).max(1);
    let outline = dilate(&fill, radius);
    let mut canvas = RgbaImage::new(outline.width, outline.height);
    paint(&mut canvas, &outline, 0, 0, Rgba([0, 0, 0, 255]), 0.6);
    paint(
        &mut canvas,
        &fill,
        i64::from(radius),
        i64::from(radius),
        Rgba(color),
        1.0,
    );
    Ok(canvas)
}

fn burn(args: &Args, input: &Path, cues: &[Cue]) -> Result<Output> {
    let clip = Clip::open(input)?;
    let frame = (clip.width, clip.height);
    let margin = (frame.1 as f64 * 0.06).round() as usize;
    let top = args.str("position")? == "top";
    let mut timeline = Vec::with_capacity(cues.len());
    for cue in cues {
        let mark = caption_mark(args, &cue.text, frame)?;
        let (width, height) = (mark.width() as usize, mark.height() as usize);
        let x = frame.0.saturating_sub(width) / 2;
        let y = if top {
            margin
        } else {
            frame.1.saturating_sub(height + margin)
        };
        timeline.push((cue.start, cue.end, Overlay::new(&mark, x, y, 1.0)));
    }
    let geometry = Geometry {
        crop: None,
        pad: None,
        fade: None,
        tone: None,
        captions: Some(Arc::new(timeline)),
        denoise: None,
        width: clip.width,
        height: clip.height,
        overlay: None,
    };
    let format = container(args, &clip, None)?;
    let qp = qp_of(args.str("quality")?);
    finish(
        reencode(args, &clip, &geometry, "captioned", (qp, 0), &format).map(|(path, mut extra)| {
            if let Some(map) = extra.as_object_mut() {
                drop(map.insert("cues".to_owned(), json!(cues.len())));
                drop(map.insert("mode".to_owned(), json!("burn")));
            }
            (path, extra)
        }),
    )
}

fn tx3g_trak(id: u32, frame: (u16, u16), duration: u64, movie_timescale: u32) -> Node {
    let now = mp4::now_1904() as u32;
    let movie_duration = mp4::scale(duration, 1_000, movie_timescale) as u32;
    let mut tkhd = vec![0, 0, 0, 3];
    tkhd.extend_from_slice(&now.to_be_bytes());
    tkhd.extend_from_slice(&now.to_be_bytes());
    tkhd.extend_from_slice(&id.to_be_bytes());
    tkhd.extend_from_slice(&[0; 4]);
    tkhd.extend_from_slice(&movie_duration.to_be_bytes());
    tkhd.extend_from_slice(&[0; 8]);
    tkhd.extend_from_slice(&0u16.to_be_bytes());
    tkhd.extend_from_slice(&0u16.to_be_bytes());
    tkhd.extend_from_slice(&0u16.to_be_bytes());
    tkhd.extend_from_slice(&[0; 2]);
    tkhd.extend_from_slice(&mp4::matrix_bytes(&[
        0x0001_0000,
        0,
        0,
        0,
        0x0001_0000,
        0,
        0,
        0,
        0x4000_0000,
    ]));
    tkhd.extend_from_slice(&(u32::from(frame.0) << 16).to_be_bytes());
    tkhd.extend_from_slice(&(u32::from(frame.1) << 16).to_be_bytes());
    let mut mdhd = vec![0, 0, 0, 0];
    mdhd.extend_from_slice(&now.to_be_bytes());
    mdhd.extend_from_slice(&now.to_be_bytes());
    mdhd.extend_from_slice(&1_000u32.to_be_bytes());
    mdhd.extend_from_slice(&(duration as u32).to_be_bytes());
    mdhd.extend_from_slice(&0x55c4u16.to_be_bytes());
    mdhd.extend_from_slice(&[0; 2]);
    let mut hdlr = vec![0, 0, 0, 0];
    hdlr.extend_from_slice(&[0; 4]);
    hdlr.extend_from_slice(b"sbtl");
    hdlr.extend_from_slice(&[0; 12]);
    hdlr.extend_from_slice(b"SubtitleHandler\0");
    let mut dref = vec![0, 0, 0, 0];
    dref.extend_from_slice(&1u32.to_be_bytes());
    dref.extend_from_slice(&12u32.to_be_bytes());
    dref.extend_from_slice(b"url ");
    dref.extend_from_slice(&[0, 0, 0, 1]);
    let mut entry = vec![0; 6];
    entry.extend_from_slice(&1u16.to_be_bytes());
    entry.extend_from_slice(&0u32.to_be_bytes());
    entry.extend_from_slice(&[1, 0xFF]);
    entry.extend_from_slice(&[0, 0, 0, 0xFF]);
    entry.extend_from_slice(&[0; 8]);
    entry.extend_from_slice(&[0, 0, 0, 0, 0, 1, 0, 16]);
    entry.extend_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF]);
    let mut ftab = Vec::new();
    ftab.extend_from_slice(&1u16.to_be_bytes());
    ftab.extend_from_slice(&1u16.to_be_bytes());
    ftab.push(5);
    ftab.extend_from_slice(b"Arial");
    Node::leaf(*b"ftab", ftab).encode(&mut entry);
    let mut sample_entry = Vec::new();
    Node::leaf(*b"tx3g", entry).encode(&mut sample_entry);
    let mut stsd = vec![0, 0, 0, 0];
    stsd.extend_from_slice(&1u32.to_be_bytes());
    stsd.extend_from_slice(&sample_entry);
    Node::parent(
        *b"trak",
        vec![
            Node::leaf(*b"tkhd", tkhd),
            Node::parent(
                *b"mdia",
                vec![
                    Node::leaf(*b"mdhd", mdhd),
                    Node::leaf(*b"hdlr", hdlr),
                    Node::parent(
                        *b"minf",
                        vec![
                            Node::leaf(*b"nmhd", vec![0; 4]),
                            Node::leaf(*b"dinf", {
                                let mut bytes = Vec::new();
                                Node::leaf(*b"dref", dref).encode(&mut bytes);
                                bytes
                            }),
                            Node::parent(*b"stbl", vec![Node::leaf(*b"stsd", stsd)]),
                        ],
                    ),
                ],
            ),
        ],
    )
}

fn text_samples(cues: &[Cue], length: u64) -> (Vec<Sample>, Vec<u8>) {
    let millis = |seconds: f64| (seconds * 1_000.0).round().max(0.0) as u64;
    let mut samples = Vec::new();
    let mut data = Vec::new();
    let mut clock = 0u64;
    let mut push = |text: &str, until: u64, clock: &mut u64| {
        if until <= *clock {
            return;
        }
        let bytes = text.as_bytes();
        data.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
        data.extend_from_slice(bytes);
        samples.push(Sample {
            offset: GENERATED,
            size: (bytes.len() + 2) as u32,
            duration: (until - *clock) as u32,
            cts: 0,
            sync: true,
        });
        *clock = until;
    };
    for cue in cues {
        let start = millis(cue.start).min(length);
        let end = millis(cue.end).min(length);
        push("", start, &mut clock);
        push(&cue.text, end, &mut clock);
    }
    push("", length, &mut clock);
    (samples, data)
}

fn track(args: &Args, input: &Path, cues: &[Cue]) -> Result<Output> {
    let movie = open_movie(input)?;
    let video = movie
        .tracks
        .iter()
        .find(|track| track.is_video())
        .ok_or_else(|| unsupported("the file has no video track"))?;
    let ext = match input_ext(input).as_str() {
        "mov" => "mov".to_owned(),
        "m4v" => "m4v".to_owned(),
        _ => "mp4".to_owned(),
    };
    let path = video_target(args, input, "subtitled", &ext, &VIDEO_EXTS)?;
    let mut tracks: Vec<OutTrack> = movie
        .tracks
        .iter()
        .filter(|track| !track.samples.is_empty() && (track.is_video() || track.is_audio()))
        .map(OutTrack::from_track)
        .collect();
    let seconds = (movie.duration as f64 / f64::from(movie.timescale.max(1)))
        .max(cues.iter().map(|cue| cue.end).fold(0.0, f64::max));
    let length = (seconds * 1_000.0).round() as u64;
    let (samples, data) = text_samples(cues, length);
    let id = movie.tracks.iter().map(|track| track.id).max().unwrap_or(0) + 1;
    let size = (video.width.round() as u16, video.height.round() as u16);
    tracks.push(OutTrack {
        node: tx3g_trak(id, size, length, movie.timescale),
        samples,
        timescale: 1_000,
        pcm_frame: None,
        edits: vec![(mp4::scale(length, 1_000, movie.timescale), 0)],
        ctts_signed: false,
    });
    let mut generated: Vec<&[u8]> = vec![&[]; tracks.len() - 1];
    generated.push(&data);
    remux(
        &[input],
        &path,
        &movie,
        copied_ftyp(&movie, &path),
        &tracks,
        &generated,
    )?;
    Ok(Output::written(
        &[path],
        json!({ "mode": "track", "cues": cues.len(), "codec": "mov_text", "re_encoded": false }),
    ))
}

fn video_subtitles(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let cues = read_cues(&args.path("subtitles")?)?;
    if args.str("mode")? == "track" {
        super::out_codec::reencode_only(args, "use `mode` burn")?;
        track(args, &input, &cues)
    } else {
        burn(args, &input, &cues)
    }
}

pub(super) fn active(captions: &Captions, time: f64) -> impl Iterator<Item = &Overlay> {
    captions
        .iter()
        .filter(move |(start, end, _)| *start <= time + 1e-6 && time < *end - 1e-6)
        .map(|(_, _, overlay)| overlay)
}
