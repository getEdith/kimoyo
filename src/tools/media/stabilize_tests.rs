use std::path::Path;

use crate::tools::media::h264_encoder::{Encoder, EncoderConfig, Preset};
use rusty_h264_common::YuvPlanes;
use serde_json::{Map, Value, json};

use super::super::h264::{Clip, annexb_nals, avcc_record, video_trak};
use super::super::mp4::{self, GENERATED, Layout, Node, OutTrack, Sample};
use super::{Luma, Motion, corrections, estimate, tools, warp};
use crate::output::Output;
use crate::spec::validate;

const WIDTH: usize = 320;
const HEIGHT: usize = 240;
const FRAMES: usize = 50;

fn run(args: Value) -> anyhow::Result<Output> {
    let tool = tools()
        .into_iter()
        .find(|tool| tool.name == "video-stabilize")
        .unwrap();
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map)?)
}

fn scene(x: f64, y: f64) -> f64 {
    let cell = ((x / 9.0).floor() as i64 * 7 + (y / 7.0).floor() as i64 * 13).rem_euclid(17) as f64;
    100.0 + 45.0 * (x / 23.0).sin() * (y / 17.0).cos() + cell * 4.0
}

fn view(offset: (f64, f64)) -> Vec<u8> {
    let mut plane = vec![0u8; WIDTH * HEIGHT];
    for row in 0..HEIGHT {
        for column in 0..WIDTH {
            let value = scene(
                column as f64 + 40.0 + offset.0,
                row as f64 + 30.0 + offset.1,
            );
            plane[row * WIDTH + column] = value.round().clamp(16.0, 235.0) as u8;
        }
    }
    plane
}

fn jitter(index: usize) -> (f64, f64) {
    let a = ((index * 37 + 11) % 13) as f64 - 6.0;
    let b = ((index * 53 + 5) % 11) as f64 - 5.0;
    (a, b)
}

fn shaky(path: &Path) {
    let mut config = EncoderConfig::new(WIDTH, HEIGHT);
    config.gop_size = 25;
    config.qp = 18;
    config.mbtree = false;
    config.bframes = 0;
    config.preset = Preset::Fast;
    config.framerate = 25.0;
    let mut encoder = Encoder::new(config).unwrap();
    let mut data = Vec::new();
    let mut samples = Vec::new();
    let (mut sps, mut pps) = (Vec::new(), Vec::new());
    let chroma = vec![128u8; (WIDTH / 2) * (HEIGHT / 2)];
    for index in 0..FRAMES {
        let luma = view(jitter(index));
        let planes =
            YuvPlanes::new(WIDTH, HEIGHT, &luma, &chroma, &chroma, WIDTH, WIDTH / 2).unwrap();
        let unit = encoder.encode_planes(&planes).unwrap();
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
            duration: 512,
            cts: 0,
            sync,
        });
    }
    let audio_frames = 8_000u32 * 2;
    let audio: Vec<u8> = (0..audio_frames)
        .flat_map(|index| ((index as i16).wrapping_mul(37)).to_le_bytes())
        .collect();
    let chunks = audio
        .chunks(8_000)
        .map(|chunk| Sample {
            offset: GENERATED,
            size: chunk.len() as u32,
            duration: chunk.len() as u32 / 2,
            cts: 0,
            sync: true,
        })
        .collect();
    let sound = OutTrack {
        node: super::super::video::pcm_trak(2, 8_000, 1, u64::from(audio_frames), 1_000),
        samples: chunks,
        timescale: 8_000,
        pcm_frame: Some(2),
        edits: vec![(2_000, 0)],
        ctts_signed: false,
    };
    let video = OutTrack {
        node: video_trak(
            1,
            12_800,
            WIDTH,
            HEIGHT,
            (
                super::super::out_codec::Codec::H264,
                avcc_record(&sps, &pps).unwrap(),
            ),
            Default::default(),
            true,
        ),
        samples,
        timescale: 12_800,
        pcm_frame: None,
        edits: vec![(2_000, 0)],
        ctts_signed: false,
    };
    let layout = Layout {
        ftyp: mp4::ftyp_box(*b"qt  ", &[b"qt  "]),
        moov: Node::parent(*b"moov", vec![super::super::lossy::mvhd(1_000, 3)]),
        timescale: 1_000,
        duration: None,
    };
    mp4::write(&[], path, &layout, &[video, sound], &[&data, &audio]).unwrap();
}

fn textured(width: usize, height: usize, offset: (f64, f64)) -> Luma {
    let mut plane = vec![0u8; width * height];
    for row in 0..height {
        for column in 0..width {
            plane[row * width + column] =
                scene(column as f64 + offset.0, row as f64 + offset.1).round() as u8;
        }
    }
    Luma::from_plane(&plane, width, height, 1)
}

#[test]
fn block_matching_recovers_a_known_shift() {
    let previous = textured(320, 240, (0.0, 0.0));
    let current = textured(320, 240, (-5.0, 3.0));
    let motion = estimate(&previous, &current, 12).unwrap();
    assert!((motion.dx - 5.0).abs() < 0.35, "{motion:?}");
    assert!((motion.dy + 3.0).abs() < 0.35, "{motion:?}");
    assert!(motion.angle.abs() < 0.01, "{motion:?}");
}

#[test]
fn block_matching_recovers_a_small_rotation() {
    let previous = textured(320, 240, (0.0, 0.0));
    let picture = super::super::h264::Picture {
        width: 320,
        height: 240,
        y: (0..240)
            .flat_map(|row| {
                (0..320).map(move |column| scene(column as f64, row as f64).round() as u8)
            })
            .collect(),
        u: vec![128; 160 * 120],
        v: vec![128; 160 * 120],
    };
    let turned = warp(
        &picture,
        Motion {
            dx: 0.0,
            dy: 0.0,
            angle: 0.02,
        },
    );
    let current = Luma::from_plane(&turned.y, 320, 240, 1);
    let motion = estimate(&previous, &current, 12).unwrap();
    assert!((motion.angle - 0.02).abs() < 0.006, "{motion:?}");
    assert!(motion.dx.abs() < 1.0 && motion.dy.abs() < 1.0, "{motion:?}");
}

#[test]
fn a_flat_picture_has_no_measurable_motion() {
    let flat = Luma::from_plane(&vec![120u8; 320 * 240], 320, 240, 1);
    assert!(estimate(&flat, &flat, 8).is_none());
}

#[test]
fn corrections_cancel_jitter_and_keep_a_slow_pan() {
    let motions: Vec<Motion> = (0..120)
        .map(|index| Motion {
            dx: 1.0 + if index % 2 == 0 { 4.0 } else { -4.0 },
            dy: 0.0,
            angle: 0.0,
        })
        .collect();
    let fixed = corrections(&motions, 10.0, 32.0);
    let mut path = 0.0;
    let mut corrected = Vec::new();
    for (motion, correction) in motions.iter().zip(&fixed) {
        path += motion.dx;
        corrected.push(path + correction.dx);
    }
    let steps: Vec<f64> = corrected.windows(2).map(|pair| pair[1] - pair[0]).collect();
    let middle = &steps[30..90];
    assert!(
        middle.iter().all(|step| (step - 1.0).abs() < 0.2),
        "the pan stays and the jitter goes: {middle:?}"
    );
    let clamped = corrections(&motions, 10.0, 2.0);
    assert!(clamped.iter().all(|motion| motion.dx.abs() <= 2.0));
}

#[test]
fn the_warp_moves_the_picture_and_mirrors_the_uncovered_edge() {
    let picture = super::super::h264::Picture {
        width: 64,
        height: 48,
        y: (0..48)
            .flat_map(|_| (0..64).map(|column| if column < 32 { 40 } else { 200 }))
            .collect(),
        u: vec![128; 32 * 24],
        v: vec![128; 32 * 24],
    };
    let moved = warp(
        &picture,
        Motion {
            dx: 8.0,
            dy: 0.0,
            angle: 0.0,
        },
    );
    assert_eq!(moved.y[10 * 64 + 36], 40, "the dark half moved right by 8");
    assert_eq!(moved.y[10 * 64 + 44], 200);
    assert!(moved.y.iter().all(|value| *value >= 40), "no black edge");
}

#[test]
fn a_shaky_clip_keeps_its_size_length_frames_and_sound_and_steadies() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("shaky.mov");
    shaky(&input);
    let out =
        run(json!({ "input": input, "speed": "fast", "output": dir.path().join("steady.mov") }))
            .unwrap_or_else(|error| panic!("{error:#}"));
    assert_eq!(out.data["width"], json!(320));
    assert_eq!(out.data["height"], json!(240));
    assert_eq!(out.data["frames"], json!(FRAMES));
    assert_eq!(out.data["audio"], json!("copied"));
    assert_eq!(out.data["unmeasured_frames"], json!(0));
    let clip = Clip::open(&out.files[0]).unwrap();
    assert_eq!((clip.width, clip.height), (WIDTH, HEIGHT));
    assert!((clip.duration() - 2.0).abs() < 0.05, "{}", clip.duration());
    let lumas: Vec<(usize, Vec<u8>)> =
        super::super::frames::decode_frames(&clip, &clip.order, &|_, frames| {
            let mut values = Vec::new();
            while let Some((index, picture)) = frames.next()? {
                values.push((index, picture.y.clone()));
            }
            Ok(values)
        })
        .unwrap()
        .into_iter()
        .flatten()
        .collect();
    assert_eq!(lumas.len(), FRAMES);
    let mut before = Vec::new();
    let mut after = Vec::new();
    for (at, (_, luma)) in lumas.iter().enumerate() {
        let clean = Luma::from_plane(&view((0.0, 0.0)), WIDTH, HEIGHT, 1);
        let shaken = Luma::from_plane(&view(jitter(at)), WIDTH, HEIGHT, 1);
        let steadied = Luma::from_plane(luma, WIDTH, HEIGHT, 1);
        let moved = estimate(&clean, &shaken, 12).unwrap();
        let left = estimate(&clean, &steadied, 12).unwrap();
        before.push((moved.dx, moved.dy));
        after.push((left.dx, left.dy));
    }
    let spread = |points: &[(f64, f64)]| {
        let n = points.len() as f64;
        let (mx, my) = points.iter().fold((0.0, 0.0), |(x, y), point| {
            (x + point.0 / n, y + point.1 / n)
        });
        (points
            .iter()
            .map(|point| (point.0 - mx).powi(2) + (point.1 - my).powi(2))
            .sum::<f64>()
            / n)
            .sqrt()
    };
    let (shake, left) = (spread(&before), spread(&after));
    assert!(shake > 3.0, "the fixture shakes: {shake}");
    assert!(
        left < shake * 0.35,
        "the shake drops from {shake:.2} to {left:.2} px"
    );
}
