use std::path::Path;

use serde_json::{Map, Value, json};

use super::super::encode::{Container, Depth, Spec, Writer};
use super::super::lossy::Codec;
use super::super::mp4::{self, Movie, Track};
use super::{gapless, quicktime_aac, tools};
use crate::output::Output;
use crate::spec::validate;

fn run(args: Value) -> anyhow::Result<Output> {
    let tool = tools()
        .into_iter()
        .find(|tool| tool.name == "video-mux")
        .unwrap();
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map)?)
}

fn song(path: &Path, seconds: f64, codec: Option<Codec>) {
    let rate = 48_000u32;
    let spec = match codec {
        Some(codec) => Spec {
            container: Container::Lossy(codec),
            depth: Depth::I16,
            kbps: Some(128),
        },
        None => Spec {
            container: Container::Wav,
            depth: Depth::I16,
            kbps: None,
        },
    };
    let mut writer = Writer::create(path, spec, rate, 2).unwrap();
    let frames = (seconds * f64::from(rate)) as usize;
    let mut block = Vec::with_capacity(frames * 2);
    for index in 0..frames {
        let value =
            (std::f64::consts::TAU * 330.0 * index as f64 / f64::from(rate)).sin() as f32 * 0.3;
        block.extend_from_slice(&[value, value * 0.5]);
    }
    writer.write(&block).unwrap();
    writer.finish().unwrap();
}

fn track(movie: &Movie, want: fn(&Track) -> bool) -> &Track {
    movie.tracks.iter().find(|track| want(track)).unwrap()
}

fn packets(path: &Path, track: &Track) -> Vec<(Vec<u8>, u32, bool)> {
    let bytes = std::fs::read(path).unwrap();
    track
        .samples
        .iter()
        .map(|sample| {
            let start = sample.offset as usize;
            (
                bytes[start..start + sample.size as usize].to_vec(),
                sample.duration,
                sample.sync,
            )
        })
        .collect()
}

#[test]
fn every_packet_and_the_encoder_delay_are_copied_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let video = dir.path().join("picture.mp4");
    super::super::h264_fixture(&video);
    let sound = dir.path().join("sound.m4a");
    song(&sound, 2.37, Some(Codec::M4a));
    let out = run(json!({
        "input": video, "audio": sound, "timescale": 48_000,
        "output": dir.path().join("muxed.mp4"),
    }))
    .unwrap_or_else(|error| panic!("{error:#}"));
    assert_eq!(out.data["re_encoded"], json!(false));
    let muxed = mp4::read(&out.files[0]).unwrap();
    assert_eq!(muxed.timescale, 48_000);
    let source_sound = mp4::read(&sound).unwrap();
    let (before, after) = (
        track(&source_sound, Track::is_audio),
        track(&muxed, Track::is_audio),
    );
    assert!(before.edit.media_time > 0, "the fixture has encoder delay");
    assert_eq!(after.edit.media_time, before.edit.media_time);
    assert_eq!(after.timescale, before.timescale);
    let presented = |movie: &Movie, track: &Track| {
        track.edit.duration.unwrap() as f64 / f64::from(movie.timescale)
    };
    assert!((presented(&muxed, after) - presented(&source_sound, before)).abs() < 1e-6);
    assert_eq!(packets(&sound, before), packets(&out.files[0], after));
    let source_picture = mp4::read(&video).unwrap();
    assert_eq!(
        packets(&video, track(&source_picture, Track::is_video)),
        packets(&out.files[0], track(&muxed, Track::is_video))
    );
    let stbl = after.node.find(&[b"mdia", b"minf", b"stbl"]).unwrap();
    let roll = stbl.child(*b"sgpd").expect("the AAC roll group is written");
    assert_eq!(&roll.payload[4..8], b"roll");
    let groups = stbl.child(*b"sbgp").unwrap();
    assert_eq!(
        u32::from_be_bytes(groups.payload[12..16].try_into().unwrap()) as usize,
        after.samples.len()
    );
    let kinds: Vec<[u8; 4]> = muxed.moov.children.iter().map(|child| child.kind).collect();
    assert!(
        kinds.iter().all(|kind| kind == b"mvhd" || kind == b"trak"),
        "no metadata is carried over: {kinds:?}"
    );
}

#[test]
fn the_default_timescale_is_ffmpegs_and_a_mov_can_be_written() {
    let dir = tempfile::tempdir().unwrap();
    let video = dir.path().join("picture.mp4");
    super::super::h264_fixture(&video);
    let sound = dir.path().join("sound.m4a");
    song(&sound, 1.0, Some(Codec::M4a));
    let out =
        run(json!({ "input": video, "audio": sound, "output": dir.path().join("plain.mp4") }))
            .unwrap();
    assert_eq!(mp4::read(&out.files[0]).unwrap().timescale, 1000);
    let mov =
        run(json!({ "input": video, "audio": sound, "output": dir.path().join("plain.mov") }))
            .unwrap();
    assert_eq!(mov.data["container"], json!("mov"));
    let movie = mp4::read(&mov.files[0]).unwrap();
    assert_eq!(movie.brand.trim(), "qt");
    assert_eq!(movie.tracks.len(), 2);
    let sound = track(&movie, Track::is_audio);
    let stsd = sound
        .node
        .find(&[b"mdia", b"minf", b"stbl", b"stsd"])
        .unwrap();
    let entry = &stsd.payload[8..];
    assert_eq!(&entry[4..8], b"mp4a");
    assert_eq!(
        &entry[16..18],
        &[0, 1],
        "QuickTime sound description version 1"
    );
    assert!(entry.windows(4).any(|window| window == b"wave"));
    assert!(entry.windows(4).any(|window| window == b"esds"));
    assert_eq!(
        quicktime_aac(entry),
        None,
        "an entry is converted only once"
    );
}

#[test]
fn itunes_gapless_info_becomes_the_edit() {
    let text = b" 00000000 00000840 00000160 0000000000046E60 00000000 00000000";
    let mut moov = b"----mean....com.apple.iTunes....nameiTunSMPB".to_vec();
    moov.extend_from_slice(&((text.len() + 16) as u32).to_be_bytes());
    moov.extend_from_slice(b"data\0\0\0\x01\0\0\0\0");
    moov.extend_from_slice(text);
    assert_eq!(gapless(&moov), Some((2112, 290_400)));
    assert_eq!(gapless(b"no gapless tag here"), None);
}

#[test]
fn files_without_a_picture_or_sound_are_refused_plainly() {
    let dir = tempfile::tempdir().unwrap();
    let video = dir.path().join("picture.mp4");
    super::super::h264_fixture(&video);
    let sound = dir.path().join("sound.m4a");
    song(&sound, 1.0, Some(Codec::M4a));
    let no_sound =
        run(json!({ "input": video, "audio": video, "output": dir.path().join("a.mp4") }))
            .unwrap_err();
    assert!(
        format!("{no_sound:#}").contains("no sound track"),
        "{no_sound:#}"
    );
    let no_picture =
        run(json!({ "input": sound, "audio": sound, "output": dir.path().join("b.mp4") }))
            .unwrap_err();
    assert!(
        format!("{no_picture:#}").contains("no picture track"),
        "{no_picture:#}"
    );
}
