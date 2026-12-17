use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::super::decode::Source;
use super::super::mp4::{self, GENERATED, Layout, Node, OutTrack, Sample};
use super::{pcm_trak, tools};
use crate::output::Output;
use crate::spec::validate;

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map)?)
}

fn ok(name: &str, args: Value) -> Output {
    run(name, args).unwrap()
}

fn is_invalid(name: &str, args: Value) -> bool {
    run(name, args).is_err_and(|error| crate::spec::ErrorKind::of(&error).is_clean())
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
        &[Path::new("unused")],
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

fn frames(path: &Path, track: &mp4::Track) -> Vec<Vec<u8>> {
    let data = std::fs::read(path).unwrap();
    track
        .samples
        .iter()
        .map(|sample| {
            data[sample.offset as usize..sample.offset as usize + sample.size as usize].to_vec()
        })
        .collect()
}

#[test]
fn rotates_matroska_and_webm_by_copying_them_into_mp4() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["tiny-h264-flac.mkv", "tiny-vp9.webm"] {
        let input = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name);
        let before = std::fs::read(&input).unwrap();
        let rotated = ok(
            "video-rotate",
            json!({ "input": input, "rotate": "270", "output": format!("{}/", dir.path().display()) }),
        );
        let path = rotated.files[0].clone();
        assert_eq!(path.extension().unwrap(), "mp4", "{name}");
        assert_eq!(rotated.data["rotation"], json!(270), "{name}");
        assert_eq!(rotated.data["re_encoded"], json!(false), "{name}");
        let data = inspect(&path);
        assert_eq!(data["rotation"], json!(270), "{name}");
        assert_eq!(data["tracks"][0]["display_width"], json!(96), "{name}");
        let source = super::open_movie(&input).unwrap();
        let written = mp4::read(&path).unwrap();
        assert!(written.moov_start.is_some(), "{name}");
        assert_eq!(written.tracks.len(), source.tracks.len(), "{name}");
        for (old, new) in source.tracks.iter().zip(&written.tracks) {
            assert_eq!(frames(&input, old), frames(&path, new), "{name}");
        }
        let mirrored = ok(
            "video-rotate",
            json!({ "input": input, "rotate": "0", "flip": "horizontal", "output": dir.path().join(format!("{name}.mov")) }),
        );
        assert_eq!(mirrored.data["mirrored"], json!(true), "{name}");
        assert_eq!(mp4::read(&mirrored.files[0]).unwrap().brand, "qt", "{name}");
        assert!(is_invalid(
            "video-rotate",
            json!({ "input": input, "rotate": "90", "output": dir.path().join("rotated.mkv") }),
        ));
        assert_eq!(std::fs::read(&input).unwrap(), before, "{name}");
    }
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
    let m4a = ok("extract-audio", json!({ "input": input, "format": "m4a" }));
    assert_eq!(m4a.data["re_encoded"], json!(true));
    assert!(m4a.files[0].to_string_lossy().ends_with(".m4a"));
}

#[test]
fn concatenates_movies_losslessly() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture(dir.path());
    let source = decode(&input);
    let joined = ok(
        "video-concat",
        json!({ "input": [input, input], "output": dir.path().join("twice.mov").to_string_lossy() }),
    );
    assert_eq!(joined.data["duration"], json!(6.0));
    assert_eq!(joined.data["input_durations"], json!([3.0, 3.0]));
    let data = inspect(&joined.files[0]);
    assert_eq!(data["duration"], json!(6.0));
    assert_eq!(data["tracks"][0]["frames"], json!(180));
    assert_eq!(data["tracks"][0]["keyframes"], json!(6));
    assert_eq!(data["frame_rate"], json!(30.0));
    let movie = mp4::read(&joined.files[0]).unwrap();
    let video = movie.tracks.iter().find(|track| track.is_video()).unwrap();
    let original = mp4::read(&input).unwrap();
    let first = original
        .tracks
        .iter()
        .find(|track| track.is_video())
        .unwrap();
    let bytes = std::fs::read(&joined.files[0]).unwrap();
    let source_bytes = std::fs::read(&input).unwrap();
    for (index, sample) in video.samples.iter().enumerate() {
        let from = &first.samples[index % 90];
        assert_eq!(
            &bytes[sample.offset as usize..sample.offset as usize + sample.size as usize],
            &source_bytes[from.offset as usize..from.offset as usize + from.size as usize]
        );
    }
    let audio = decode(&joined.files[0]);
    assert_eq!(audio.len(), 48_000);
    assert_eq!(audio[..24_000], source[..]);
    assert_eq!(audio[24_000..], source[..]);
    let cut = ok(
        "video-trim",
        json!({ "input": input, "start": 1.5, "end": 2.5, "output": dir.path().join("cut.mov").to_string_lossy() }),
    )
    .files[0]
        .clone();
    let mixed = ok(
        "video-concat",
        json!({ "input": [cut, input], "output": dir.path().join("mixed.mov").to_string_lossy() }),
    );
    assert_eq!(mixed.data["duration"], json!(4.0));
    let movie = mp4::read(&mixed.files[0]).unwrap();
    let video = movie.tracks.iter().find(|track| track.is_video()).unwrap();
    assert_eq!(video.samples.len(), 135);
    assert_eq!(video.edit.media_time, 300);
    assert_eq!(video.edit.duration, Some(2_400));
    let audio = decode(&mixed.files[0]);
    assert_eq!(audio.len(), 32_000);
    assert_eq!(audio[..8_000], source[12_000..20_000]);
    assert_eq!(audio[8_000..], source[..]);
    let muted = ok("mute-video", json!({ "input": input })).files[0].clone();
    assert!(is_invalid(
        "video-concat",
        json!({ "input": [input, muted] })
    ));
    assert!(is_invalid(
        "video-concat",
        json!({ "input": [input, input], "output": input })
    ));
}

#[test]
fn videos_without_audio_are_handled() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture(dir.path());
    let muted = ok("mute-video", json!({ "input": input })).files[0].clone();
    assert!(is_invalid("extract-audio", json!({ "input": muted })));
    assert!(is_invalid(
        "extract-audio",
        json!({ "input": muted, "format": "m4a" })
    ));
    assert!(is_invalid("mute-video", json!({ "input": muted })));
    let fast = ok("video-speed", json!({ "input": muted, "speed": 2.0 }));
    assert_eq!(fast.data["audio"], json!("none"));
    let data = inspect(&fast.files[0]);
    assert_eq!(data["duration"], json!(1.5));
    assert_eq!(data["tracks"].as_array().unwrap().len(), 1);
    let cut = ok(
        "video-trim",
        json!({ "input": muted, "start": 0.0, "end": 1.0 }),
    );
    assert_eq!(cut.data["tracks"], json!(1));
    assert_eq!(inspect(&cut.files[0])["tracks"][0]["frames"], json!(30));
    let joined = ok("video-concat", json!({ "input": [muted, muted] }));
    assert_eq!(inspect(&joined.files[0])["tracks"][0]["frames"], json!(180));
}

#[test]
fn damaged_movies_give_clean_errors() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture(dir.path());
    let bytes = std::fs::read(&input).unwrap();
    let truncated = dir.path().join("truncated.mov");
    std::fs::write(&truncated, &bytes[..bytes.len() / 2]).unwrap();
    let info = run("video-inspector", json!({ "input": truncated }));
    assert!(info.is_ok() || info.is_err_and(|error| crate::spec::ErrorKind::of(&error).is_clean()));
    for (name, args) in [
        ("mute-video", json!({ "input": truncated })),
        ("video-trim", json!({ "input": truncated, "start": 0.5 })),
        (
            "video-speed",
            json!({ "input": truncated, "speed": 2.0, "audio": "drop" }),
        ),
        ("video-concat", json!({ "input": [input, truncated] })),
    ] {
        assert!(is_invalid(name, args.clone()), "{name} {args}");
    }
    let result = run("extract-audio", json!({ "input": truncated }));
    if let Err(error) = result {
        assert!(crate::spec::ErrorKind::of(&error).is_clean(), "{error:#}");
    }
    let header_only = dir.path().join("header.mov");
    std::fs::write(&header_only, &bytes[..24]).unwrap();
    assert!(is_invalid(
        "video-inspector",
        json!({ "input": header_only })
    ));
    let mut broken = bytes.clone();
    let moov = broken
        .windows(4)
        .position(|window| window == b"moov")
        .unwrap();
    for byte in &mut broken[moov + 4..moov + 200] {
        *byte = 0xff;
    }
    let damaged = dir.path().join("damaged.mov");
    std::fs::write(&damaged, &broken).unwrap();
    assert!(is_invalid("video-inspector", json!({ "input": damaged })));
    assert!(is_invalid("extract-audio", json!({ "input": damaged })));
}

#[test]
fn unicode_movie_paths_work() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Vïdéo 動画");
    std::fs::create_dir_all(&folder).unwrap();
    let input = folder.join("клип 🎬.mov");
    std::fs::rename(fixture(dir.path()), &input).unwrap();
    let trimmed = ok("video-trim", json!({ "input": input, "start": 1.0 }));
    assert_eq!(trimmed.files[0], folder.join("клип 🎬-trimmed.mov"));
    let joined = ok(
        "video-concat",
        json!({ "input": [input, trimmed.files[0]] }),
    );
    assert_eq!(joined.files[0], folder.join("клип 🎬-joined.mov"));
    assert_eq!(joined.data["duration"], json!(5.0));
    let audio = ok("extract-audio", json!({ "input": input, "format": "aiff" }));
    assert_eq!(audio.data["frames"], json!(24_000));
    assert_eq!(audio.data["format"], json!("AIFF 16-bit"));
}

fn with_language(mut trak: Node, version: u8, code: [u8; 3]) -> Node {
    let packed = code
        .iter()
        .fold(0u16, |acc, &letter| (acc << 5) | u16::from(letter - 0x60));
    let mdhd = trak.find_mut(&[b"mdia", b"mdhd"]).unwrap();
    let mut payload = vec![version, 0, 0, 0];
    if version == 1 {
        payload.extend_from_slice(&[0; 16]);
        payload.extend_from_slice(&600u32.to_be_bytes());
        payload.extend_from_slice(&0x0102_0304_0506_0708u64.to_be_bytes());
    } else {
        payload.extend_from_slice(&[0; 8]);
        payload.extend_from_slice(&600u32.to_be_bytes());
        payload.extend_from_slice(&0x0102_0304u32.to_be_bytes());
    }
    payload.extend_from_slice(&packed.to_be_bytes());
    payload.extend_from_slice(&[0, 0]);
    mdhd.payload = payload;
    trak
}

#[test]
fn reads_track_languages_for_both_mdhd_versions() {
    let dir = tempfile::tempdir().unwrap();
    for (version, code) in [(0u8, b"fra"), (1u8, b"jpn")] {
        let path = dir.path().join(format!("lang-v{version}.mp4"));
        let samples: Vec<Sample> = (0..30)
            .map(|_| Sample {
                offset: GENERATED,
                size: 100,
                duration: 20,
                cts: 0,
                sync: true,
            })
            .collect();
        let track = OutTrack {
            node: with_language(video_trak(1, 600, 64, 48), version, *code),
            samples,
            timescale: 600,
            pcm_frame: None,
            edits: Vec::new(),
            ctts_signed: false,
        };
        let layout = Layout {
            ftyp: mp4::ftyp_box(*b"isom", &[b"isom"]),
            moov: Node::parent(*b"moov", vec![mvhd(600)]),
            timescale: 600,
            duration: None,
        };
        mp4::write(
            &[Path::new("unused")],
            &path,
            &layout,
            &[track],
            &[&vec![7u8; 3_000]],
        )
        .unwrap();
        let movie = mp4::read(&path).unwrap();
        assert_eq!(
            movie.tracks[0].language,
            String::from_utf8(code.to_vec()).unwrap()
        );
        assert_eq!(movie.tracks[0].timescale, 600);
        let data = inspect(&path);
        assert_eq!(
            data["tracks"][0]["language"],
            json!(std::str::from_utf8(code).unwrap())
        );
        assert_eq!(data["duration"], json!(1.0));
    }
    let input = fixture(dir.path());
    assert_eq!(inspect(&input)["tracks"][0].get("language"), None);
}
