use std::path::Path;

use anyhow::Result;
use serde_json::json;

use super::common::{invalid, same_file, unsupported};
use super::h264::mp4_audio;
use super::mp4::{self, Layout, Movie, Node, OutTrack, Track};
use super::video::{VIDEO, open_movie, video_target};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, file, int, out};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "video-mux",
            Category::Media,
            "Put one file's picture and another file's sound together without re-encoding either: every packet, its timing, the encoder delay and the end padding are copied as they are",
            params![
                VIDEO,
                file("audio", "File whose first sound track is copied"),
                int("timescale", "Movie timescale in ticks per second; defaults to 1000, like FFmpeg", 1, 10_000_000).optional(),
                out("Output video (.mp4, .mov or .m4v), or a folder"),
            ],
            video_mux,
        )
        .examples(examples![
            example("Give a video another file's soundtrack", r##"{"input":"{h264}","audio":"{video}","output":"{out}/muxed.mov"}"##).expect("re_encoded: false"),
        ])
        .writes()
        .aliases(aliases![
            alias("mux-video-audio", "Combine a picture and a soundtrack without re-encoding"),
            alias("copy-audio-into-video", "Copy a soundtrack into a video untouched"),
        ]),
    ]
}

fn first(movie: &Movie, want: fn(&Track) -> bool) -> Option<&Track> {
    movie
        .tracks
        .iter()
        .find(|track| want(track) && !track.samples.is_empty())
}

fn copied(track: &Track, source: usize, id: u32, from: u32, to: u32) -> OutTrack {
    let mut out = OutTrack::from_track(track);
    for sample in &mut out.samples {
        sample.offset = mp4::from_source(source, sample.offset);
    }
    for (duration, _) in &mut out.edits {
        *duration = mp4::scale(*duration, from, to);
    }
    mp4::set_track_id(&mut out.node, id);
    out
}

fn gapless(moov: &[u8]) -> Option<(i64, u64)> {
    let tag = moov.windows(8).position(|window| window == b"iTunSMPB")?;
    let data = tag
        + moov[tag..]
            .windows(4)
            .position(|window| window == b"data")?;
    let size = u32::from_be_bytes(moov.get(data - 4..data)?.try_into().ok()?) as usize;
    let text = std::str::from_utf8(moov.get(data + 12..data - 4 + size)?).ok()?;
    let fields: Vec<u64> = text
        .split_whitespace()
        .map(|field| u64::from_str_radix(field, 16))
        .collect::<Result<_, _>>()
        .ok()?;
    let (delay, valid) = (*fields.get(1)?, *fields.get(3)?);
    (valid > 0).then_some((i64::try_from(delay).ok()?, valid))
}

fn encoded(node: &Node) -> Vec<u8> {
    let mut out = Vec::new();
    node.encode(&mut out);
    out
}

fn aac_roll(track: &mut OutTrack) {
    let samples = track.samples.len() as u32;
    let Some(stbl) = track.node.find_mut(&[b"mdia", b"minf", b"stbl"]) else {
        return;
    };
    let is_aac = stbl
        .child(*b"stsd")
        .and_then(|stsd| stsd.payload.get(12..16))
        == Some(b"mp4a".as_slice());
    if !is_aac || stbl.child(*b"sbgp").is_some() || stbl.child(*b"sgpd").is_some() {
        return;
    }
    let mut sgpd = vec![1, 0, 0, 0];
    sgpd.extend_from_slice(b"roll");
    sgpd.extend_from_slice(&[0, 0, 0, 2, 0, 0, 0, 1, 0xff, 0xff]);
    let mut sbgp = vec![0, 0, 0, 0];
    sbgp.extend_from_slice(b"roll");
    sbgp.extend_from_slice(&1u32.to_be_bytes());
    sbgp.extend_from_slice(&samples.to_be_bytes());
    sbgp.extend_from_slice(&1u32.to_be_bytes());
    stbl.children.push(Node::leaf(*b"sgpd", sgpd));
    stbl.children.push(Node::leaf(*b"sbgp", sbgp));
}

fn boxed(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    out.extend_from_slice(&kind);
    out.extend_from_slice(body);
    out
}

fn quicktime_aac(entry: &[u8]) -> Option<Vec<u8>> {
    if entry.get(4..8)? != b"mp4a" || entry.get(16..18)? != [0, 0] {
        return None;
    }
    let fields = entry.get(8..36)?;
    let mut children = entry.get(36..)?;
    let mut esds = None;
    while children.len() >= 8 {
        let size = u32::from_be_bytes(children[..4].try_into().ok()?) as usize;
        if size < 8 || size > children.len() {
            return None;
        }
        if &children[4..8] == b"esds" {
            esds = Some(&children[..size]);
        }
        children = &children[size..];
    }
    let mut body = fields[..8].to_vec();
    body.extend_from_slice(&[0, 1, 0, 0, 0, 0, 0, 0]);
    body.extend_from_slice(&fields[16..20]);
    body.extend_from_slice(&[0xff, 0xfe, 0, 0]);
    body.extend_from_slice(&fields[24..28]);
    for value in [1024u32, 0, 0, 2] {
        body.extend_from_slice(&value.to_be_bytes());
    }
    let mut wave = boxed(*b"frma", b"mp4a");
    wave.extend(boxed(*b"mp4a", &[0; 4]));
    wave.extend_from_slice(esds?);
    wave.extend_from_slice(&[0, 0, 0, 8, 0, 0, 0, 0]);
    body.extend(boxed(*b"wave", &wave));
    Some(boxed(*b"mp4a", &body))
}

fn for_quicktime(track: &mut OutTrack) {
    let Some(stsd) = track.node.find_mut(&[b"mdia", b"minf", b"stbl", b"stsd"]) else {
        return;
    };
    let Some(converted) = stsd.payload.get(8..).and_then(quicktime_aac) else {
        return;
    };
    stsd.payload.truncate(8);
    stsd.payload.extend(converted);
}

fn video_mux(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let audio = args.path("audio")?;
    let path = video_target(args, &input, "muxed", "mp4", &["mp4", "mov", "m4v"])?;
    if same_file(&audio, &path) {
        return Err(invalid("`output` must not be one of the inputs"));
    }
    let mov = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mov"));
    let picture_movie = open_movie(&input)?;
    let sound_movie = open_movie(&audio)?;
    let picture = first(&picture_movie, Track::is_video)
        .ok_or_else(|| unsupported(format!("{} has no picture track to copy", input.display())))?;
    let sound = first(&sound_movie, Track::is_audio)
        .ok_or_else(|| unsupported(format!("{} has no sound track to copy", audio.display())))?;
    if !mov && !mp4_audio(sound) {
        return Err(unsupported(format!(
            "the sound in {} cannot go into an MP4 as it is; write a .mov",
            audio.display()
        )));
    }
    let timescale = args.opt_int("timescale").map_or(1000, |value| value as u32);
    let mut tracks = [
        copied(picture, 0, 1, picture_movie.timescale, timescale),
        copied(sound, 1, 2, sound_movie.timescale, timescale),
    ];
    if tracks[1].edits.is_empty()
        && let Some((delay, valid)) = gapless(&encoded(&sound_movie.moov))
    {
        let duration = mp4::scale(valid, sound.timescale, timescale);
        tracks[1].edits = vec![(duration, delay)];
    }
    aac_roll(&mut tracks[1]);
    if mov {
        for_quicktime(&mut tracks[1]);
    }
    let layout = Layout {
        ftyp: if mov {
            mp4::ftyp_box(*b"qt  ", &[b"qt  "])
        } else {
            mp4::ftyp_box(*b"isom", &[b"isom", b"iso2", b"mp41"])
        },
        moov: Node::parent(*b"moov", vec![super::lossy::mvhd(timescale, 3)]),
        timescale,
        duration: None,
    };
    let sources: [&Path; 2] = [&input, &audio];
    let bytes = mp4::write(&sources, &path, &layout, &tracks, &[&[], &[]])?;
    let seconds = |track: &OutTrack| {
        track
            .samples
            .iter()
            .map(|sample| u64::from(sample.duration))
            .sum::<u64>() as f64
            / f64::from(track.timescale.max(1))
    };
    Ok(Output::written(
        &[path],
        json!({
            "video_codec": String::from_utf8_lossy(&picture.codec).trim().to_owned(),
            "audio_codec": String::from_utf8_lossy(&sound.codec).trim().to_owned(),
            "video_packets": tracks[0].samples.len(),
            "audio_packets": tracks[1].samples.len(),
            "video_seconds": (seconds(&tracks[0]) * 1000.0).round() / 1000.0,
            "audio_seconds": (seconds(&tracks[1]) * 1000.0).round() / 1000.0,
            "timescale": timescale,
            "container": if mov { "mov" } else { "mp4" },
            "output_bytes": bytes,
            "re_encoded": false,
        }),
    ))
}

#[cfg(test)]
#[path = "mux_tests.rs"]
mod tests;
