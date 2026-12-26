use std::path::{Path, PathBuf};

use rusty_h264_common::YuvPlanes;
use serde_json::{Map, Value, json};

use super::h264::{Clip, Frames, Picture, annexb_nals, avcc_record, video_trak};
use super::h264_encoder::{Encoder, EncoderConfig, Preset};
use super::mp4::{self, GENERATED, Layout, Node, OutTrack, Sample};
use super::out_codec::Codec;
use crate::output::Output;
use crate::spec::validate;

const TICKS: u32 = 512;
const TIMESCALE: u32 = 12_800;
const SOUND_RATE: u32 = 48_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let tool = crate::registry::find(name).unwrap().tool;
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map)?)
}

fn ok(name: &str, args: Value) -> Output {
    run(name, args).unwrap()
}

fn inspect(path: &Path) -> Value {
    ok("video-inspector", json!({ "input": path })).data
}

fn marker(width: usize, height: usize) -> Picture {
    let (chroma_width, chroma_height) = (width.div_ceil(2), height.div_ceil(2));
    let paint = |x: usize, y: usize, w: usize, h: usize| {
        if x < w / 4 && y < h / 4 {
            (81, 90, 240)
        } else if x >= w * 3 / 4 && y >= h * 3 / 4 {
            (121, 67, 52)
        } else {
            (73, 182, 105)
        }
    };
    let mut picture = Picture {
        width,
        height,
        y: Vec::with_capacity(width * height),
        u: Vec::with_capacity(chroma_width * chroma_height),
        v: Vec::with_capacity(chroma_width * chroma_height),
    };
    for y in 0..height {
        for x in 0..width {
            picture.y.push(paint(x, y, width, height).0);
        }
    }
    for y in 0..chroma_height {
        for x in 0..chroma_width {
            let (_, u, v) = paint(x, y, chroma_width, chroma_height);
            picture.u.push(u);
            picture.v.push(v);
        }
    }
    picture
}

fn mvhd() -> Node {
    let mut payload = vec![0; 12];
    payload.extend_from_slice(&1_000u32.to_be_bytes());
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

fn movie(path: &Path, (width, height): (usize, usize), frames: usize, sound: Option<f64>) {
    painted_movie(path, &marker(width, height), frames, sound);
}

fn letterboxed(width: usize, height: usize, top: usize, side: usize) -> Picture {
    let mut picture = marker(width, height);
    for row in 0..height {
        for column in 0..width {
            if row < top || row >= height - top || column < side || column >= width - side {
                picture.y[row * width + column] = 16;
            }
        }
    }
    let chroma_width = width.div_ceil(2);
    for row in 0..height.div_ceil(2) {
        for column in 0..chroma_width {
            if row < top / 2
                || row >= (height - top) / 2
                || column < side / 2
                || column >= (width - side) / 2
            {
                picture.u[row * chroma_width + column] = 128;
                picture.v[row * chroma_width + column] = 128;
            }
        }
    }
    picture
}

fn painted_movie(path: &Path, picture: &Picture, frames: usize, sound: Option<f64>) {
    let (width, height) = (picture.width, picture.height);
    let mut config = EncoderConfig::new(width, height);
    config.gop_size = 25;
    config.min_keyint = 25;
    config.scenecut = 0;
    config.qp = 20;
    config.mbtree = false;
    config.bframes = 0;
    config.preset = Preset::Fast;
    config.framerate = 25.0;
    let mut encoder = Encoder::new(config).unwrap();
    let mut data = Vec::new();
    let mut samples = Vec::new();
    let (mut sps, mut pps) = (Vec::new(), Vec::new());
    for _ in 0..frames {
        let planes = YuvPlanes::new(
            width,
            height,
            &picture.y,
            &picture.u,
            &picture.v,
            width,
            width / 2,
        )
        .unwrap();
        let unit = encoder.encode_planes(&planes).unwrap();
        let mut size = 0u32;
        let mut sync = false;
        for nal in annexb_nals(&unit) {
            match nal[0] & 0x1f {
                7 if sps.is_empty() => sps = nal.to_vec(),
                8 if pps.is_empty() => pps = nal.to_vec(),
                kind @ (1 | 5) => {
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
            duration: TICKS,
            cts: 0,
            sync,
        });
    }
    let mov = sound.is_some();
    let length = frames as u64 * u64::from(TICKS) * 1_000 / u64::from(TIMESCALE);
    let mut tracks = vec![OutTrack {
        node: video_trak(
            1,
            TIMESCALE,
            width,
            height,
            (Codec::H264, avcc_record(&sps, &pps).unwrap()),
            Default::default(),
            mov,
        ),
        samples,
        timescale: TIMESCALE,
        pcm_frame: None,
        edits: vec![(length, 0)],
        ctts_signed: false,
    }];
    let mut audio = Vec::new();
    if let Some(seconds) = sound {
        let count = (seconds * f64::from(SOUND_RATE)).round() as u32;
        audio = (0..count)
            .flat_map(|index| {
                let phase =
                    std::f64::consts::TAU * 440.0 * f64::from(index) / f64::from(SOUND_RATE);
                ((phase.sin() * 12_000.0) as i16).to_le_bytes()
            })
            .collect();
        let chunks = audio
            .chunks(SOUND_RATE as usize)
            .map(|chunk| Sample {
                offset: GENERATED,
                size: chunk.len() as u32,
                duration: chunk.len() as u32 / 2,
                cts: 0,
                sync: true,
            })
            .collect();
        tracks.push(OutTrack {
            node: super::video::pcm_trak(2, SOUND_RATE, 1, u64::from(count), 1_000),
            samples: chunks,
            timescale: SOUND_RATE,
            pcm_frame: Some(2),
            edits: vec![((seconds * 1_000.0).round() as u64, 0)],
            ctts_signed: false,
        });
    }
    let layout = Layout {
        ftyp: if mov {
            mp4::ftyp_box(*b"qt  ", &[b"qt  "])
        } else {
            mp4::ftyp_box(*b"isom", &[b"isom", b"avc1", b"mp41"])
        },
        moov: Node::parent(*b"moov", vec![mvhd()]),
        timescale: 1_000,
        duration: None,
    };
    let mut generated: Vec<&[u8]> = vec![&data];
    if mov {
        generated.push(&audio);
    }
    mp4::write(&[Path::new("unused")], path, &layout, &tracks, &generated).unwrap();
}

fn clip_in(dir: &Path, name: &str, size: (usize, usize), frames: usize) -> PathBuf {
    let path = dir.join(name);
    movie(&path, size, frames, None);
    path
}

fn odd_phone(dir: &Path) -> PathBuf {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/odd-h264-444.mp4");
    let phone = dir.join("odd-phone.mp4");
    ok(
        "video-rotate",
        json!({ "input": fixture, "rotate": "90", "output": phone }),
    );
    assert_eq!(inspect(&phone)["rotation"], json!(90));
    phone
}

fn middle_picture(path: &Path) -> Picture {
    let clip = Clip::open(path).unwrap();
    let first = clip.order[clip.order.len() / 2];
    let jobs = clip.sparse_jobs(&[first]).unwrap();
    clip.run(&jobs, 1, &|_, frames: &mut Frames<'_>| {
        let mut out = Vec::new();
        while let Some((_, picture)) = frames.next()? {
            out.push(picture);
        }
        Ok(out)
    })
    .unwrap()
    .into_iter()
    .flatten()
    .next()
    .unwrap()
}

fn corners(picture: &Picture, test: impl Fn(u8, u8) -> bool) -> Vec<Corner> {
    let (chroma_width, chroma_height) = picture.chroma();
    [
        (Corner::TopLeft, 0.1, 0.1),
        (Corner::TopRight, 0.9, 0.1),
        (Corner::BottomLeft, 0.1, 0.9),
        (Corner::BottomRight, 0.9, 0.9),
    ]
    .into_iter()
    .filter(|(_, x, y)| {
        let column = (x * chroma_width as f64) as usize;
        let row = (y * chroma_height as f64) as usize;
        let at = row * chroma_width + column;
        test(picture.u[at], picture.v[at])
    })
    .map(|(corner, _, _)| corner)
    .collect()
}

fn red(picture: &Picture) -> Vec<Corner> {
    corners(picture, |_, v| v > 180)
}

fn green(picture: &Picture) -> Vec<Corner> {
    corners(picture, |u, v| v < 90 && u < 110)
}

fn video_durations(path: &Path) -> Vec<u32> {
    mp4::read(path)
        .unwrap()
        .tracks
        .iter()
        .find(|track| track.is_video())
        .unwrap()
        .samples
        .iter()
        .map(|sample| sample.duration)
        .collect()
}

fn track_seconds(report: &Value, kind: &str) -> f64 {
    report["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|track| track["type"] == kind)
        .unwrap()["duration"]
        .as_f64()
        .unwrap()
}

fn uniform(durations: &[u32]) -> bool {
    durations.windows(2).all(|pair| pair[0] == pair[1])
}

#[test]
fn speed_writes_a_constant_frame_rate_capped_at_max_fps() {
    let dir = tempfile::tempdir().unwrap();
    let input = clip_in(dir.path(), "steady.mp4", (64, 48), 75);
    let cases = [
        (2.0, None, false, (50, 1), 75),
        (1.5, None, false, (75, 2), 75),
        (4.0, None, true, (60, 1), 45),
        (4.0, Some(24.0), true, (24, 1), 18),
        (0.5, None, false, (25, 2), 75),
    ];
    for (index, (speed, cap, reencoded, (num, den), frames)) in cases.into_iter().enumerate() {
        let target = dir.path().join(format!("speed-{index}.mp4"));
        let mut args = json!({ "input": input, "speed": speed, "output": target });
        if let Some(cap) = cap {
            args["max_fps"] = json!(cap);
        }
        let output = ok("video-speed", args);
        assert_eq!(output.data["video_re_encoded"], json!(reencoded), "{speed}");
        let report = inspect(&target);
        let video = &report["tracks"][0];
        assert_eq!(video["frame_rate_num"], json!(num), "{speed} {report}");
        assert_eq!(video["frame_rate_den"], json!(den), "{speed} {report}");
        assert_eq!(video["constant_frame_rate"], json!(true), "{speed}");
        assert_eq!(video["frames"], json!(frames), "{speed}");
        let rate = num as f64 / den as f64;
        assert!(video["frame_rate"].as_f64().unwrap() <= cap.unwrap_or(60.0) + 0.01);
        assert!((video["frame_rate"].as_f64().unwrap() - rate).abs() < 0.01);
        let seconds = 3.0 / speed;
        assert!(
            (report["duration"].as_f64().unwrap() - seconds).abs() < 0.03,
            "{speed} {report}"
        );
        assert!(uniform(&video_durations(&target)), "{speed}");
    }
}

#[test]
fn a_capped_speed_up_keeps_the_sound_in_step() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("talk.mov");
    movie(&input, (64, 48), 75, Some(3.0));
    let output = ok("video-speed", json!({ "input": input, "speed": 4.0 }));
    assert_eq!(output.data["video_re_encoded"], json!(true));
    assert_eq!(output.data["fps"], json!(60.0));
    let report = inspect(&output.files[0]);
    assert!(
        (track_seconds(&report, "video") - 0.75).abs() < 0.03,
        "{report}"
    );
    assert!(
        (track_seconds(&report, "audio") - 0.75).abs() < 0.03,
        "{report}"
    );
    assert!(uniform(&video_durations(&output.files[0])));
}

#[test]
fn rotate_pixels_turns_the_picture_and_clears_the_rotation() {
    let dir = tempfile::tempdir().unwrap();
    let input = clip_in(dir.path(), "wide.mp4", (64, 48), 10);
    let picture = middle_picture(&input);
    assert_eq!(red(&picture), vec![Corner::TopLeft]);
    assert_eq!(green(&picture), vec![Corner::BottomRight]);
    let cases = [
        ("90", "none", (48, 64), Corner::TopRight, Corner::BottomLeft),
        (
            "180",
            "none",
            (64, 48),
            Corner::BottomRight,
            Corner::TopLeft,
        ),
        (
            "270",
            "none",
            (48, 64),
            Corner::BottomLeft,
            Corner::TopRight,
        ),
        (
            "0",
            "horizontal",
            (64, 48),
            Corner::TopRight,
            Corner::BottomLeft,
        ),
        (
            "0",
            "vertical",
            (64, 48),
            Corner::BottomLeft,
            Corner::TopRight,
        ),
    ];
    for (rotate, flip, (width, height), reds, greens) in cases {
        let target = dir.path().join(format!("{rotate}-{flip}.mp4"));
        let output = ok(
            "video-rotate",
            json!({ "input": input, "rotate": rotate, "flip": flip, "mode": "pixels", "output": target }),
        );
        assert_eq!(output.data["re_encoded"], json!(true));
        let report = inspect(&target);
        assert_eq!(report["rotation"], json!(0), "{rotate} {flip}");
        assert_eq!(report["tracks"][0]["mirrored"], json!(false));
        assert_eq!(report["width"], json!(width), "{rotate} {flip}");
        assert_eq!(report["height"], json!(height), "{rotate} {flip}");
        let picture = middle_picture(&target);
        assert_eq!(red(&picture), vec![reds], "{rotate} {flip}");
        assert_eq!(green(&picture), vec![greens], "{rotate} {flip}");
    }
    let phone = dir.path().join("phone.mp4");
    ok(
        "video-rotate",
        json!({ "input": input, "rotate": "90", "output": phone }),
    );
    let turned = dir.path().join("turned.mp4");
    ok(
        "video-rotate",
        json!({ "input": phone, "rotate": "90", "mode": "pixels", "output": turned }),
    );
    let report = inspect(&turned);
    assert_eq!(report["rotation"], json!(0));
    assert_eq!(
        (report["width"].clone(), report["height"].clone()),
        (json!(64), json!(48))
    );
    assert_eq!(red(&middle_picture(&turned)), vec![Corner::BottomRight]);
    let straight = dir.path().join("straight.mp4");
    ok(
        "video-rotate",
        json!({ "input": phone, "rotate": "0", "absolute": true, "mode": "pixels", "output": straight }),
    );
    assert_eq!(red(&middle_picture(&straight)), vec![Corner::TopLeft]);
}

#[test]
fn upright_trim_and_speed_turn_odd_rotated_clips_into_even_upright_ones() {
    let dir = tempfile::tempdir().unwrap();
    let phone = odd_phone(dir.path());
    assert_eq!(red(&middle_picture(&phone)), vec![Corner::TopRight]);
    let trimmed = dir.path().join("trimmed.mp4");
    let output = ok(
        "video-trim",
        json!({ "input": phone, "start": 0.2, "end": 0.6, "upright": true, "output": trimmed }),
    );
    assert_eq!(output.data["re_encoded"], json!(true));
    assert_eq!(output.data["frames"], json!(10));
    let fast = dir.path().join("fast.mp4");
    ok(
        "video-speed",
        json!({ "input": phone, "speed": 2.0, "upright": true, "output": fast }),
    );
    for (path, seconds) in [(&trimmed, 0.4), (&fast, 0.4)] {
        let report = inspect(path);
        assert_eq!(report["rotation"], json!(0), "{report}");
        assert_eq!(report["width"], json!(54), "{report}");
        assert_eq!(report["height"], json!(96), "{report}");
        assert!((report["duration"].as_f64().unwrap() - seconds).abs() < 0.03);
        assert!(uniform(&video_durations(path)));
        assert_eq!(red(&middle_picture(path)), vec![Corner::TopRight]);
    }
    let lossless = dir.path().join("lossless.mp4");
    let output = ok(
        "video-trim",
        json!({ "input": phone, "start": 0.2, "end": 0.6, "output": lossless }),
    );
    assert_eq!(output.data["re_encoded"], json!(false));
    assert_eq!(inspect(&lossless)["rotation"], json!(90));
}

#[test]
fn reencoded_concat_fits_every_clip_and_cuts_its_sound_to_the_picture() {
    let dir = tempfile::tempdir().unwrap();
    let wide = dir.path().join("wide.mov");
    let tall = dir.path().join("tall.mov");
    movie(&wide, (64, 48), 50, Some(2.5));
    movie(&tall, (48, 64), 50, Some(2.5));
    let source = inspect(&wide);
    assert!((track_seconds(&source, "video") - 2.0).abs() < 0.01);
    assert!((track_seconds(&source, "audio") - 2.5).abs() < 0.01);
    let target = dir.path().join("joined.mov");
    let output = ok(
        "video-concat",
        json!({ "input": [wide, tall], "mode": "reencode", "output": target }),
    );
    assert_eq!(output.data["re_encoded"], json!(true));
    assert_eq!(output.data["input_durations"], json!([2.0, 2.0]));
    let report = inspect(&target);
    assert_eq!(report["width"], json!(64));
    assert_eq!(report["height"], json!(48));
    assert_eq!(report["rotation"], json!(0));
    assert!(
        (track_seconds(&report, "video") - 4.0).abs() < 0.03,
        "{report}"
    );
    assert!(
        (track_seconds(&report, "audio") - 4.0).abs() < 0.05,
        "{report}"
    );
    assert_eq!(report["tracks"][0]["frames"], json!(100));
    let copied = dir.path().join("copied.mov");
    let output = ok(
        "video-concat",
        json!({ "input": [wide, wide], "output": copied }),
    );
    assert_eq!(output.data["re_encoded"], json!(false));
}

#[test]
fn reencoded_concat_takes_the_frame_size_studio_chooses() {
    let dir = tempfile::tempdir().unwrap();
    let wide = dir.path().join("wide.mov");
    let tall = dir.path().join("tall.mov");
    movie(&wide, (64, 48), 50, Some(2.5));
    movie(&tall, (48, 64), 50, Some(2.5));
    let target = dir.path().join("sized.mp4");
    let output = ok(
        "video-concat",
        json!({ "input": [wide, tall], "mode": "reencode", "width": 97, "height": 54, "output": target }),
    );
    assert_eq!(
        (output.data["width"].clone(), output.data["height"].clone()),
        (json!(96), json!(54))
    );
    let report = inspect(&target);
    assert_eq!(report["width"], json!(96));
    assert_eq!(report["height"], json!(54));
    assert_eq!(report["tracks"][0]["frames"], json!(100));
    let half = run(
        "video-concat",
        json!({ "input": [wide, tall], "mode": "reencode", "width": 96, "output": dir.path().join("half.mp4") }),
    )
    .unwrap_err();
    assert!(format!("{half:#}").contains("together"), "{half:#}");
    let copy = run(
        "video-concat",
        json!({ "input": [wide, wide], "width": 96, "height": 54, "output": dir.path().join("copy.mp4") }),
    )
    .unwrap_err();
    assert!(format!("{copy:#}").contains("re-encoded"), "{copy:#}");
}

#[test]
fn gifs_keep_a_wide_video_at_its_full_width() {
    let dir = tempfile::tempdir().unwrap();
    let wide = dir.path().join("wide.mov");
    movie(&wide, (1600, 32), 5, None);
    let gif = dir.path().join("wide.gif");
    let made = ok(
        "video-to-gif",
        json!({ "input": wide, "width": 1600, "fps": 5, "output": gif }),
    );
    assert_eq!(made.data["width"], json!(1600));
    let converted = ok(
        "video-converter",
        json!({ "input": wide, "format": "gif", "width": 1600, "fps": 5, "output": dir.path().join("converted.gif") }),
    );
    assert_eq!(converted.data["width"], json!(1600));
}

#[test]
fn crop_finds_and_removes_black_bars() {
    let dir = tempfile::tempdir().unwrap();
    let boxed = dir.path().join("boxed.mp4");
    painted_movie(&boxed, &letterboxed(96, 64, 10, 8), 25, None);
    let target = dir.path().join("unboxed.mp4");
    let output = ok(
        "video-crop",
        json!({ "input": boxed, "remove_bars": true, "output": target }),
    );
    assert_eq!(
        [
            &output.data["x"],
            &output.data["y"],
            &output.data["width"],
            &output.data["height"]
        ],
        [&json!(8), &json!(10), &json!(80), &json!(44)],
        "{}",
        output.data
    );
    let report = inspect(&target);
    assert_eq!(
        (report["width"].clone(), report["height"].clone()),
        (json!(80), json!(44))
    );
    let plain = dir.path().join("plain.mp4");
    movie(&plain, (64, 48), 10, None);
    let error = run(
        "video-crop",
        json!({ "input": plain, "remove_bars": true, "output": dir.path().join("none.mp4") }),
    )
    .unwrap_err();
    assert!(format!("{error:#}").contains("no black bars"), "{error:#}");
    let mixed = run(
        "video-crop",
        json!({ "input": boxed, "remove_bars": true, "aspect": "1:1", "output": dir.path().join("mixed.mp4") }),
    )
    .unwrap_err();
    assert!(
        format!("{mixed:#}").contains("not more than one"),
        "{mixed:#}"
    );
}

fn hevc_fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tiny-hevc.mp4")
}

fn sample_entry(path: &Path) -> [u8; 4] {
    mp4::read(path)
        .unwrap()
        .tracks
        .iter()
        .find(|track| track.is_video())
        .unwrap()
        .codec
}

#[test]
fn converter_copies_hevc_when_it_can() {
    let dir = tempfile::tempdir().unwrap();
    let source = mp4::read(&hevc_fixture()).unwrap();
    let sizes: Vec<u32> = source.tracks[0]
        .samples
        .iter()
        .map(|sample| sample.size)
        .collect();
    for format in ["mp4", "mov"] {
        let target = dir.path().join(format!("kept.{format}"));
        let output = ok(
            "video-converter",
            json!({ "input": hevc_fixture(), "format": format, "output": target }),
        );
        assert_eq!(output.data["re_encoded"], json!(false), "{format}");
        assert_eq!(output.data["video_encoder"], json!("copy"), "{format}");
        assert_eq!(sample_entry(&target), *b"hvc1", "{format}");
        let copied: Vec<u32> = mp4::read(&target).unwrap().tracks[0]
            .samples
            .iter()
            .map(|sample| sample.size)
            .collect();
        assert_eq!(copied, sizes, "{format}");
    }
    let transport = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tiny-hevc.ts");
    let target = dir.path().join("transport.mp4");
    let output = ok(
        "video-converter",
        json!({ "input": transport, "output": target }),
    );
    assert_eq!(output.data["re_encoded"], json!(false));
    assert_eq!(output.data["audio"], json!("copied"));
    assert_eq!(sample_entry(&target), *b"hvc1");
    let chosen = dir.path().join("chosen.mp4");
    let output = ok(
        "video-converter",
        json!({ "input": hevc_fixture(), "codec": "h264", "output": chosen }),
    );
    assert_eq!(output.data["re_encoded"], json!(true));
    assert_eq!(sample_entry(&chosen), *b"avc1");
}

fn hev1_copy(dir: &Path) -> PathBuf {
    let mut bytes = std::fs::read(hevc_fixture()).unwrap();
    let at = bytes
        .windows(4)
        .position(|window| window == b"hvc1")
        .unwrap();
    bytes[at..at + 4].copy_from_slice(b"hev1");
    let path = dir.join("hev1.mp4");
    std::fs::write(&path, bytes).unwrap();
    assert_eq!(sample_entry(&path), *b"hev1");
    path
}

#[cfg(target_os = "macos")]
#[test]
fn converter_keeps_hevc_through_videotoolbox_when_it_cannot_copy() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("hevc.mp4");
    let output = ok(
        "video-converter",
        json!({ "input": hev1_copy(dir.path()), "output": target }),
    );
    assert_eq!(output.data["re_encoded"], json!(true));
    assert_eq!(output.data["video_codec"], json!("HEVC Main"));
    assert_eq!(output.data["video_encoder"], json!("videotoolbox"));
    assert_eq!(sample_entry(&target), *b"hvc1");
}

#[cfg(not(target_os = "macos"))]
#[test]
fn converter_reports_h264_when_hevc_cannot_be_copied_or_encoded() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("h264.mp4");
    let output = ok(
        "video-converter",
        json!({ "input": hev1_copy(dir.path()), "output": target }),
    );
    assert_eq!(output.data["re_encoded"], json!(true));
    assert_eq!(sample_entry(&target), *b"avc1");
    let note = output.data["codec_choice"].as_str().unwrap();
    assert!(note.contains("H.264"), "{note}");
    assert!(
        output.data["warnings"][0]
            .as_str()
            .unwrap()
            .contains("HEVC")
    );
}
