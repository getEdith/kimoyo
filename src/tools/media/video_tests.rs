use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::super::decode::Source;
use super::super::mp4::{self, GENERATED, Layout, Node, OutTrack, Sample};
use super::{pcm_trak, tools};
use crate::output::Output;
use crate::spec::{Invalid, validate};

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map)?)
}

fn ok(name: &str, args: Value) -> Output {
    run(name, args).unwrap()
}

fn is_invalid(name: &str, args: Value) -> bool {
    run(name, args).is_err_and(|error| error.downcast_ref::<Invalid>().is_some())
}

fn video_trak(id: u32, timescale: u32, width: u16, height: u16) -> Node {
    let mut tkhd = vec![0, 0, 0, 3];
    tkhd.extend_from_slice(&[0; 8]);
    tkhd.extend_from_slice(&id.to_be_bytes());
    tkhd.extend_from_slice(&[0; 8]);
    tkhd.extend_from_slice(&[0; 16]);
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
    tkhd.extend_from_slice(&(u32::from(width) << 16).to_be_bytes());
    tkhd.extend_from_slice(&(u32::from(height) << 16).to_be_bytes());
    let mut mdhd = vec![0; 12];
    mdhd.extend_from_slice(&timescale.to_be_bytes());
    mdhd.extend_from_slice(&[0, 0, 0, 0, 0x55, 0xc4, 0, 0]);
    let mut hdlr = vec![0; 8];
    hdlr.extend_from_slice(b"vide");
    hdlr.extend_from_slice(&[0; 12]);
    hdlr.extend_from_slice(b"VideoHandler\0");
    let mut entry = vec![0, 0, 0, 0, 0, 0, 0, 1];
    entry.extend_from_slice(&[0; 16]);
    entry.extend_from_slice(&width.to_be_bytes());
    entry.extend_from_slice(&height.to_be_bytes());
    entry.extend_from_slice(&0x0048_0000u32.to_be_bytes());
    entry.extend_from_slice(&0x0048_0000u32.to_be_bytes());
    entry.extend_from_slice(&[0; 4]);
    entry.extend_from_slice(&1u16.to_be_bytes());
    entry.extend_from_slice(&[0; 32]);
    entry.extend_from_slice(&[0, 0x18, 0xff, 0xff]);
    let mut avc1 = Vec::new();
    Node::leaf(*b"avc1", entry).encode(&mut avc1);
    let mut stsd = vec![0, 0, 0, 0, 0, 0, 0, 1];
    stsd.extend_from_slice(&avc1);
    let mut dref = Vec::new();
    Node::leaf(
        *b"dref",
        vec![
            0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 12, b'u', b'r', b'l', b' ', 0, 0, 0, 1,
        ],
    )
    .encode(&mut dref);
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
                            Node::leaf(*b"vmhd", vec![0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0]),
                            Node::leaf(*b"dinf", dref),
                            Node::parent(*b"stbl", vec![Node::leaf(*b"stsd", stsd)]),
                        ],
                    ),
                ],
            ),
        ],
    )
}

fn mvhd(timescale: u32) -> Node {
    let mut payload = vec![0; 12];
    payload.extend_from_slice(&timescale.to_be_bytes());
    payload.extend_from_slice(&[0; 4]);
    payload.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    payload.extend_from_slice(&0x0100u16.to_be_bytes());
    payload.extend_from_slice(&[0; 10]);
    payload.extend_from_slice(&mp4::matrix_bytes(&[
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
    payload.extend_from_slice(&[0; 24]);
    payload.extend_from_slice(&3u32.to_be_bytes());
    Node::leaf(*b"mvhd", payload)
}

fn tone(frames: usize) -> Vec<f32> {
    (0..frames)
        .map(|index| (std::f64::consts::TAU * 440.0 * index as f64 / 8_000.0).sin() as f32 * 0.5)
        .collect()
}

fn pcm_bytes(samples: &[f32]) -> Vec<u8> {
    samples
        .iter()
        .flat_map(|sample| ((f64::from(*sample) * 32_768.0).round() as i16).to_le_bytes())
        .collect()
}

pub(crate) fn fixture(dir: &Path) -> PathBuf {
    let path = dir.join("clip.mov");
    let video: Vec<Sample> = (0..90)
        .map(|index| Sample {
            offset: GENERATED,
            size: if index % 30 == 0 { 1_000 } else { 200 },
            duration: 20,
            cts: 0,
            sync: index % 30 == 0,
        })
        .collect();
    let video_bytes: Vec<u8> = video
        .iter()
        .enumerate()
        .flat_map(|(index, sample)| std::iter::repeat_n(index as u8, sample.size as usize))
        .collect();
    let audio: Vec<Sample> = (0..6)
        .map(|_| Sample {
            offset: GENERATED,
            size: 8_000,
            duration: 4_000,
            cts: 0,
            sync: true,
        })
        .collect();
    let audio_bytes = pcm_bytes(&tone(24_000));
    let tracks = vec![
        OutTrack {
            node: video_trak(1, 600, 320, 240),
            samples: video,
            timescale: 600,
            pcm_frame: None,
            edits: vec![(1_800, 0)],
            ctts_signed: false,
        },
        OutTrack {
            node: pcm_trak(2, 8_000, 1, 24_000, 600),
            samples: audio,
            timescale: 8_000,
            pcm_frame: Some(2),
            edits: vec![(1_800, 0)],
            ctts_signed: false,
        },
    ];
    let layout = Layout {
        ftyp: mp4::ftyp_box(*b"qt  ", &[b"qt  "]),
        moov: Node::parent(*b"moov", vec![mvhd(600)]),
        timescale: 600,
        duration: None,
    };
    mp4::write(
        Path::new("unused"),
        &path,
        &layout,
        &tracks,
        &[&video_bytes, &audio_bytes],
    )
    .unwrap();
    path
}

fn inspect(path: &Path) -> Value {
    ok("video-inspector", json!({ "input": path })).data
}

fn decode(path: &Path) -> Vec<f32> {
    let mut source = Source::open(path).unwrap();
    let mut samples = Vec::new();
    while let Some(block) = source.next_block().unwrap() {
        samples.extend_from_slice(block);
    }
    samples
}

#[test]
fn inspects_a_synthetic_movie() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture(dir.path());
    let data = inspect(&input);
    assert_eq!(data["duration"], json!(3.0));
    assert_eq!(data["width"], json!(320));
    assert_eq!(data["frame_rate"], json!(30.0));
    let tracks = data["tracks"].as_array().unwrap();
    assert_eq!(tracks.len(), 2);
    assert_eq!(tracks[0]["frames"], json!(90));
    assert_eq!(tracks[0]["keyframes"], json!(3));
    assert_eq!(tracks[1]["sample_rate"], json!(8_000));
    assert_eq!(tracks[1]["codec_name"], json!("PCM"));
    assert_eq!(decode(&input).len(), 24_000);
    let bogus = dir.path().join("x.mp4");
    std::fs::write(&bogus, b"definitely not a movie").unwrap();
    assert!(is_invalid("video-inspector", json!({ "input": bogus })));
}

#[test]
fn mutes_and_rotates_losslessly() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture(dir.path());
    let muted = ok("mute-video", json!({ "input": input })).files[0].clone();
    let data = inspect(&muted);
    assert_eq!(data["tracks"].as_array().unwrap().len(), 1);
    assert_eq!(data["tracks"][0]["frames"], json!(90));
    assert_eq!(data["duration"], json!(3.0));
    assert!(is_invalid("mute-video", json!({ "input": muted })));
    let rotated = ok("video-rotate", json!({ "input": input, "rotate": "90" })).files[0].clone();
    let data = inspect(&rotated);
    assert_eq!(data["rotation"], json!(90));
    assert_eq!(data["tracks"][0]["display_width"], json!(240));
    let original = std::fs::read(&input).unwrap();
    let changed = std::fs::read(&rotated).unwrap();
    assert_eq!(original.len(), changed.len());
    assert!(
        original
            .iter()
            .zip(&changed)
            .filter(|(a, b)| a != b)
            .count()
            <= 36
    );
    let twice = ok("video-rotate", json!({ "input": rotated, "rotate": "270" })).files[0].clone();
    assert_eq!(inspect(&twice)["rotation"], json!(0));
    let mirrored = ok(
        "video-rotate",
        json!({ "input": input, "rotate": "0", "flip": "horizontal" }),
    );
    assert_eq!(mirrored.data["mirrored"], json!(true));
    assert_eq!(mirrored.data["rotation"], json!(0));
}

#[test]
fn trims_on_keyframes_with_exact_audio() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture(dir.path());
    let output = ok(
        "video-trim",
        json!({ "input": input, "start": 1.5, "end": 2.5, "output": dir.path().join("cut.mov").to_string_lossy() }),
    );
    assert_eq!(output.data["keyframe"], json!(1.0));
    assert_eq!(output.data["duration"], json!(1.0));
    let cut = output.files[0].clone();
    let movie = mp4::read(&cut).unwrap();
    let video = movie.tracks.iter().find(|track| track.is_video()).unwrap();
    assert_eq!(video.samples.len(), 45);
    assert!(video.samples[0].sync);
    assert_eq!(video.edit.media_time, 300);
    assert_eq!(video.edit.duration, Some(600));
    let audio = decode(&cut);
    assert_eq!(audio.len(), 8_000);
    let source = decode(&input);
    assert_eq!(audio, source[12_000..20_000].to_vec());
    let keyframe = ok(
        "video-trim",
        json!({ "input": input, "start": 1.5, "duration": 1.0, "start_mode": "keyframe", "output": dir.path().join("kf.mov").to_string_lossy() }),
    );
    assert_eq!(keyframe.data["start"], json!(1.0));
    assert_eq!(keyframe.data["duration"], json!(1.5));
    assert_eq!(inspect(&keyframe.files[0])["duration"], json!(1.5));
    assert!(is_invalid(
        "video-trim",
        json!({ "input": input, "start": 5.0 })
    ));
    assert!(is_invalid(
        "video-trim",
        json!({ "input": input, "start": 2.0, "end": 1.0 })
    ));
}

#[test]
fn changes_speed_and_extracts_audio() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture(dir.path());
    let fast = ok(
        "video-speed",
        json!({ "input": input, "speed": 2.0, "audio": "drop" }),
    );
    let data = inspect(&fast.files[0]);
    assert_eq!(data["duration"], json!(1.5));
    assert_eq!(data["frame_rate"], json!(60.0));
    assert_eq!(data["tracks"].as_array().unwrap().len(), 1);
    let slow = ok("video-speed", json!({ "input": input, "speed": 0.5 }));
    assert!(slow.files[0].to_string_lossy().ends_with(".mov"));
    let data = inspect(&slow.files[0]);
    assert_eq!(data["duration"], json!(6.0));
    assert_eq!(data["tracks"][1]["codec"], json!("sowt"));
    let audio = decode(&slow.files[0]);
    assert_eq!(audio.len(), 48_000);
    let wav = ok(
        "extract-audio",
        json!({ "input": input, "start": 1.0, "end": 2.0 }),
    );
    assert_eq!(wav.data["frames"], json!(8_000));
    assert!(is_invalid(
        "extract-audio",
        json!({ "input": input, "format": "m4a" })
    ));
}
