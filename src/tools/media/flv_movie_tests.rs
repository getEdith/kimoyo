use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::super::mp4::{self, Track};
use crate::output::Output;
use crate::spec::validate;

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let tool = crate::registry::find(name).unwrap().tool;
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map)?)
}

fn ok(name: &str, args: Value) -> Output {
    run(name, args).unwrap()
}

fn tag(out: &mut Vec<u8>, kind: u8, millis: u32, body: &[u8]) {
    let length = body.len() as u32;
    out.push(kind);
    out.extend_from_slice(&length.to_be_bytes()[1..]);
    out.extend_from_slice(&millis.to_be_bytes()[1..]);
    out.push((millis >> 24) as u8);
    out.extend_from_slice(&[0, 0, 0]);
    out.extend_from_slice(body);
    out.extend_from_slice(&(length + 11).to_be_bytes());
}

fn samples(path: &Path, track: &Track) -> Vec<(f64, f64, bool, Vec<u8>)> {
    let data = std::fs::read(path).unwrap();
    let mut time = 0u64;
    track
        .samples
        .iter()
        .map(|sample| {
            let start = usize::try_from(sample.offset).unwrap();
            let bytes = data[start..start + sample.size as usize].to_vec();
            let at = time as f64 / f64::from(track.timescale);
            time += u64::from(sample.duration);
            let shift = f64::from(sample.cts) / f64::from(track.timescale);
            (at, shift, sample.sync, bytes)
        })
        .collect()
}

fn flv_from(dir: &Path, video_mp4: &Path, audio_m4a: &Path) -> PathBuf {
    let video = mp4::read(video_mp4).unwrap();
    let video = video.tracks.iter().find(|track| track.is_video()).unwrap();
    let entry = super::super::h264::sample_entry(video).unwrap();
    let avcc = super::super::h264::child_box(&entry[78..], *b"avcC")
        .unwrap()
        .to_vec();
    let audio = mp4::read(audio_m4a).unwrap();
    let audio = audio.tracks.iter().find(|track| track.is_audio()).unwrap();
    let specific = mp4::sound_entry(audio).unwrap().decoder_config().unwrap();
    let mut events: Vec<(u32, u8, Vec<u8>)> = Vec::new();
    for (at, shift, sync, bytes) in samples(video_mp4, video) {
        let cts = ((shift * 1000.0).round() as u32).to_be_bytes();
        let mut body = vec![if sync { 0x17 } else { 0x27 }, 1, cts[1], cts[2], cts[3]];
        body.extend_from_slice(&bytes);
        events.push(((at * 1000.0).round() as u32, 9, body));
    }
    for (at, _, _, bytes) in samples(audio_m4a, audio) {
        let mut body = vec![0xaf, 1];
        body.extend_from_slice(&bytes);
        events.push(((at * 1000.0).round() as u32, 8, body));
    }
    events.sort_by_key(|(millis, kind, _)| (*millis, *kind));
    let mut out = b"FLV\x01\x05\x00\x00\x00\x09\x00\x00\x00\x00".to_vec();
    let mut header = vec![0x17, 0, 0, 0, 0];
    header.extend_from_slice(&avcc);
    tag(&mut out, 9, 0, &header);
    let mut config = vec![0xaf, 0];
    config.extend_from_slice(&specific);
    tag(&mut out, 8, 0, &config);
    for (millis, kind, body) in events {
        tag(&mut out, kind, millis, &body);
    }
    let path = dir.join("clip.flv");
    std::fs::write(&path, out).unwrap();
    path
}

fn sources(dir: &Path) -> (PathBuf, PathBuf) {
    let video = dir.join("video.mp4");
    super::super::h264_fixture(&video);
    let wav = dir.join("tone.wav");
    let rate = 48_000u32;
    let mut pcm = Vec::new();
    for index in 0..rate * 2 {
        let value = (f64::from(index) * 440.0 * std::f64::consts::TAU / f64::from(rate)).sin();
        pcm.extend_from_slice(&((value * 8_000.0) as i16).to_le_bytes());
    }
    let mut file = b"RIFF".to_vec();
    file.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16u32.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&rate.to_le_bytes());
    file.extend_from_slice(&(rate * 2).to_le_bytes());
    file.extend_from_slice(&2u16.to_le_bytes());
    file.extend_from_slice(&16u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    file.extend_from_slice(&pcm);
    std::fs::write(&wav, file).unwrap();
    let m4a = dir.join("tone.m4a");
    ok(
        "audio-converter",
        json!({ "input": wav, "format": "m4a", "output": m4a }),
    );
    (video, m4a)
}

#[test]
fn h264_and_aac_in_flv_read_like_the_mp4_they_came_from() {
    let dir = tempfile::tempdir().unwrap();
    let (video, m4a) = sources(dir.path());
    let flv = flv_from(dir.path(), &video, &m4a);
    let movie = super::super::demux::open(&flv).unwrap();
    assert_eq!(movie.container, Some("FLV"));
    assert_eq!(movie.tracks.len(), 2);
    let inspected = ok("video-inspector", json!({ "input": flv })).data;
    let source = ok("video-inspector", json!({ "input": video })).data;
    assert_eq!(inspected["width"], source["width"], "{inspected}");
    assert_eq!(inspected["height"], source["height"], "{inspected}");
    assert_eq!(
        inspected["tracks"][0]["frames"], source["tracks"][0]["frames"],
        "{inspected}"
    );
    let frame = |input: &Path, name: &str| {
        let target = dir.path().join(name);
        ok(
            "video-frames",
            json!({ "input": input, "at": ["1"], "format": "png", "output": target }),
        );
        image::open(&target).unwrap().to_rgb8()
    };
    assert_eq!(frame(&flv, "flv.png"), frame(&video, "mp4.png"));
    let copied = dir.path().join("copied.mp4");
    ok("video-remux", json!({ "input": flv, "output": copied }));
    let report = ok("video-inspector", json!({ "input": copied })).data;
    assert_eq!(report["tracks"].as_array().unwrap().len(), 2, "{report}");
    let sound = dir.path().join("sound.wav");
    ok(
        "extract-audio",
        json!({ "input": flv, "format": "wav", "output": sound }),
    );
    let duration = ok("audio-inspector", json!({ "input": sound })).data["duration"]
        .as_f64()
        .unwrap();
    assert!((duration - 2.0).abs() < 0.05, "{duration}");
}

#[test]
fn mp3_sound_in_flv_is_decoded() {
    use super::super::mpeg_frames::mpeg_audio;
    let dir = tempfile::tempdir().unwrap();
    let (_, m4a) = sources(dir.path());
    let mp3 = dir.path().join("tone.mp3");
    ok(
        "audio-converter",
        json!({ "input": m4a, "format": "mp3", "output": mp3 }),
    );
    let data = std::fs::read(&mp3).unwrap();
    let mut out = b"FLV\x01\x04\x00\x00\x00\x09\x00\x00\x00\x00".to_vec();
    let (mut at, mut millis) = (0, 0.0);
    while at + 4 <= data.len() {
        let Some(frame) = mpeg_audio(&data[at..]) else {
            at += 1;
            continue;
        };
        let end = (at + frame.length).min(data.len());
        let mut body = vec![0x2f];
        body.extend_from_slice(&data[at..end]);
        tag(&mut out, 8, millis as u32, &body);
        millis += f64::from(frame.samples) * 1000.0 / f64::from(frame.rate);
        at = end;
    }
    let flv = dir.path().join("sound.flv");
    std::fs::write(&flv, out).unwrap();
    let sound = dir.path().join("sound.wav");
    ok(
        "extract-audio",
        json!({ "input": flv, "format": "wav", "output": sound }),
    );
    let duration = ok("audio-inspector", json!({ "input": sound })).data["duration"]
        .as_f64()
        .unwrap();
    assert!((duration - 2.0).abs() < 0.1, "{duration}");
}

#[test]
fn flv_files_from_ffmpeg_keep_their_picture_and_sound() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["tiny-h264-aac", "tiny-h264-mp3"] {
        let flv = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(format!("{name}.flv"));
        let report = ok("video-inspector", json!({ "input": flv })).data;
        assert_eq!(report["width"], 96, "{name}: {report}");
        assert_eq!(report["height"], 64, "{name}: {report}");
        assert_eq!(report["tracks"][0]["frames"], 12, "{name}: {report}");
        let movie = dir.path().join(format!("{name}.mp4"));
        let data = ok(
            "video-converter",
            json!({ "input": flv, "codec": "h264", "output": movie }),
        )
        .data;
        assert_eq!(data["frames"], 12, "{name}: {data}");
        let report = ok("video-inspector", json!({ "input": movie })).data;
        assert_eq!(
            report["tracks"].as_array().unwrap().len(),
            2,
            "{name}: {report}"
        );
        let sound = dir.path().join(format!("{name}.wav"));
        ok(
            "extract-audio",
            json!({ "input": flv, "format": "wav", "output": sound }),
        );
        let heard = ok("audio-inspector", json!({ "input": sound })).data;
        assert_eq!(heard["sample_rate"], 44_100, "{name}: {heard}");
        let duration = heard["duration"].as_f64().unwrap();
        assert!((duration - 1.0).abs() < 0.12, "{name}: {duration}");
    }
}

#[test]
fn flv_with_a_codec_kimoyo_cannot_decode_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut out = b"FLV\x01\x01\x00\x00\x00\x09\x00\x00\x00\x00".to_vec();
    tag(&mut out, 9, 0, &[0x14, 0, 1, 2, 3]);
    let path = dir.path().join("vp6.flv");
    std::fs::write(&path, out).unwrap();
    let error = format!("{:#}", super::super::demux::open(&path).unwrap_err());
    assert!(
        error.contains("On2 VP6") && error.contains("H.264"),
        "{error}"
    );
}
