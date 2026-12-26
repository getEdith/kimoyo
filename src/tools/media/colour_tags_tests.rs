use std::path::{Path, PathBuf};

use rav1e::color::{
    ColorDescription, ColorPrimaries, MatrixCoefficients, PixelRange, TransferCharacteristics,
};
use serde_json::{Map, Value, json};

use super::avc_colour::tagged_avcc;
use super::h264::Clip;
use super::mkv_writer::{Block, Kind, Payload, TrackSpec, write};
use super::picture_format::{HdrMetadata, PictureFormat};
use crate::output::Output;
use crate::spec::validate;

const PATCHES: [[u8; 3]; 8] = [
    [200, 60, 60],
    [60, 180, 60],
    [60, 60, 200],
    [200, 200, 60],
    [60, 190, 190],
    [190, 60, 190],
    [128, 128, 128],
    [230, 150, 110],
];
const SIZES: [(usize, usize); 5] = [(192, 108), (640, 360), (720, 576), (1280, 720), (360, 640)];
const MEAN_LIMIT: f64 = 1.5;
const WORST_LIMIT: u8 = 5;
const BT709: u8 = 1;
const BT601: u8 = 6;

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let tool = crate::registry::find(name).unwrap().tool;
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map)?)
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/colour")
        .join(name)
}

fn planes(
    [kr, kb]: [f64; 2],
    (width, height): (usize, usize),
) -> super::wide_picture_tests::Planes10 {
    let codes = PATCHES.map(|patch| {
        let [r, g, b] = patch.map(|value| f64::from(value) / 255.0);
        let y = kr * r + (1.0 - kr - kb) * g + kb * b;
        [
            64.0 + 876.0 * y,
            512.0 + 896.0 * (b - y) / (2.0 * (1.0 - kb)),
            512.0 + 896.0 * (r - y) / (2.0 * (1.0 - kr)),
        ]
    });
    let plane = |channel: usize, width: usize, height: usize| -> Vec<u16> {
        (0..width * height)
            .map(|at| codes[at % width * PATCHES.len() / width][channel].round() as u16)
            .collect()
    };
    [
        plane(0, width, height),
        plane(1, width / 2, height / 2),
        plane(2, width / 2, height / 2),
    ]
}

fn source(dir: &Path, matrix: u8, size: (usize, usize), tagged: bool) -> PathBuf {
    let (weights, description) = if matrix == BT709 {
        (
            [0.2126, 0.0722],
            ColorDescription {
                color_primaries: ColorPrimaries::BT709,
                transfer_characteristics: TransferCharacteristics::BT709,
                matrix_coefficients: MatrixCoefficients::BT709,
            },
        )
    } else {
        (
            [0.299, 0.114],
            ColorDescription {
                color_primaries: ColorPrimaries::BT601,
                transfer_characteristics: TransferCharacteristics::BT601,
                matrix_coefficients: MatrixCoefficients::BT601,
            },
        )
    };
    let frames = [planes(weights, size), planes(weights, size)];
    let (packets, config) = super::wide_picture_tests::av1_10bit_stream(
        size,
        (tagged.then_some(description), PixelRange::Limited),
        &frames,
    );
    let path = dir.join(format!("{matrix}-{}x{}-{tagged}.mkv", size.0, size.1));
    let spec = TrackSpec {
        kind: Kind::Video {
            width: size.0,
            height: size.1,
            colour: None,
            hdr: HdrMetadata::default(),
        },
        codec_id: "V_AV1",
        private: config,
        default_duration_ns: Some(40_000_000),
        codec_delay_ns: 0,
        seek_pre_roll_ns: 0,
    };
    let blocks: Vec<Block> = packets
        .into_iter()
        .enumerate()
        .map(|(index, data)| Block {
            track: 1,
            time_ns: index as u64 * 40_000_000,
            key: index == 0,
            payload: Payload::Bytes(data),
        })
        .collect();
    write(&path, "matroska", &[spec], &blocks, &[], 80.0).unwrap();
    path
}

fn picture(video: &Path) -> image::RgbImage {
    if video.extension().is_some_and(|ext| ext == "gif") {
        return image::open(video).unwrap().to_rgb8();
    }
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("frame.png");
    run(
        "video-frames",
        json!({ "input": video, "at": ["0"], "format": "png", "output": output }),
    )
    .unwrap();
    image::open(output).unwrap().to_rgb8()
}

fn assert_colours(video: &Path, label: &str) {
    let picture = picture(video);
    let (width, height) = picture.dimensions();
    let misses: Vec<u8> = PATCHES
        .iter()
        .enumerate()
        .flat_map(|(index, patch)| {
            let x = (2 * index as u32 + 1) * width / 16;
            let seen = picture.get_pixel(x, height / 2).0;
            [0, 1, 2].map(|channel| seen[channel].abs_diff(patch[channel]))
        })
        .collect();
    let mean = misses.iter().map(|miss| f64::from(*miss)).sum::<f64>() / misses.len() as f64;
    let worst = misses.iter().max().copied().unwrap();
    assert!(
        mean <= MEAN_LIMIT && worst <= WORST_LIMIT,
        "{label}: the colours are off by {mean:.1} on average and {worst} at worst"
    );
}

fn stream_matrix(video: &Path) -> Option<u8> {
    stream_format(video).matrix
}

fn stream_format(video: &Path) -> PictureFormat {
    let movie = super::demux::open(video).unwrap();
    let track = movie.tracks.iter().find(|track| track.is_video()).unwrap();
    PictureFormat::coded(video, track)
}

fn step(tool: &str, input: &Path, output: &Path, extra: Value) {
    let mut args = extra;
    args["input"] = json!(input);
    args["output"] = json!(output);
    run(tool, args).unwrap_or_else(|error| panic!("{tool} {}: {error}", input.display()));
}

#[test]
fn colours_survive_one_two_and_three_steps_at_every_size() {
    let dir = tempfile::tempdir().unwrap();
    for matrix in [BT709, BT601] {
        for size in SIZES {
            let label = |what: &str| format!("matrix {matrix} at {size:?}, {what}");
            let input = source(dir.path(), matrix, size, true);
            assert_colours(&input, &label("source"));
            let [one, two, three] =
                ["one.mp4", "two.mkv", "three.mp4"].map(|name| dir.path().join(name));
            let mut previous = input;
            for output in [&one, &two, &three] {
                step(
                    "video-converter",
                    &previous,
                    output,
                    json!({ "codec": "h264", "quality": "high", "overwrite": true }),
                );
                let name = output.file_name().unwrap().to_string_lossy();
                assert_eq!(stream_matrix(output), Some(matrix), "{}", label(&name));
                assert_colours(output, &label(&name));
                previous = output.clone();
            }
            let gif = dir.path().join("two.gif");
            step(
                "video-to-gif",
                &one,
                &gif,
                json!({ "dither": "none", "width": size.0.min(480), "overwrite": true }),
            );
            assert_colours(&gif, &label("GIF of the first step"));
        }
    }
}

#[test]
fn untagged_videos_are_labelled_with_the_matrix_they_were_read_with() {
    let dir = tempfile::tempdir().unwrap();
    for (matrix, size) in [
        (BT601, (192, 108)),
        (BT601, (640, 360)),
        (BT601, (720, 576)),
        (BT601, (360, 640)),
        (BT709, (1280, 720)),
    ] {
        let input = source(dir.path(), matrix, size, false);
        let codecs: &[&str] = if cfg!(target_os = "macos") {
            &["h264", "hevc"]
        } else {
            &["h264"]
        };
        for codec in codecs {
            let output = dir.path().join(format!("{codec}.mp4"));
            step(
                "video-converter",
                &input,
                &output,
                json!({ "codec": codec, "quality": "high", "overwrite": true }),
            );
            let label = format!("untagged {size:?} to {codec}");
            assert_eq!(stream_matrix(&output), Some(matrix), "{label}");
            let small = size.0 <= 704 && size.1 <= 576;
            assert_eq!(
                stream_format(&output).primaries,
                Some(if small { BT601 } else { BT709 }),
                "{label}"
            );
            assert_colours(&output, &label);
        }
    }
    let large = source(dir.path(), BT709, (1280, 720), false);
    let small = dir.path().join("small.mp4");
    step(
        "video-resize",
        &large,
        &small,
        json!({ "width": 640, "height": 360, "quality": "high" }),
    );
    assert_eq!(stream_matrix(&small), Some(BT709));
    assert_colours(&small, "untagged 720p made smaller");
}

#[test]
fn files_from_older_versions_and_container_tags_are_read_correctly() {
    for name in [
        "old-709-640x360.mp4",
        "old-601-1280x720.mp4",
        "element-709.mkv",
        "box-full-range.mp4",
    ] {
        assert_eq!(stream_matrix(&fixture(name)), None, "{name}");
        assert_colours(&fixture(name), name);
    }
}

#[test]
fn the_box_wins_for_the_matrix_and_the_stream_for_the_range() {
    let dir = tempfile::tempdir().unwrap();
    for codec in ["h264", "hevc"] {
        for (name, matrix, full_range) in [
            ("box-601-stream-709.mp4", BT601, false),
            ("box-limited-stream-full.mp4", BT709, true),
            ("element-601-stream-709.mkv", BT709, false),
        ] {
            let name = format!("{codec}-{name}");
            let signal = Clip::open(&fixture(&name)).unwrap().signal;
            assert_eq!(signal.matrix, matrix, "{name}");
            assert_eq!(signal.full_range, full_range, "{name}");
            assert_colours(&fixture(&name), &name);
            let output = dir.path().join(format!("{name}.mp4"));
            step(
                "video-converter",
                &fixture(&name),
                &output,
                json!({ "codec": "h264", "quality": "high" }),
            );
            assert_eq!(stream_matrix(&output), Some(matrix), "{name}");
            assert_colours(&output, &format!("{name} written again"));
        }
    }
}

#[test]
fn copies_keep_two_different_tags_as_they_are() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["h264-box-601-stream-709.mp4", "hevc-box-601-stream-709.mp4"] {
        let output = dir.path().join(name);
        step("video-remux", &fixture(name), &output, json!({}));
        assert_eq!(stream_matrix(&output), Some(BT709), "{name}");
        assert_eq!(Clip::open(&output).unwrap().signal.matrix, BT601, "{name}");
        assert_colours(&output, name);
    }
}

#[test]
fn copies_of_older_files_carry_the_colours_in_the_stream() {
    let dir = tempfile::tempdir().unwrap();
    for (name, matrix) in [
        ("old-709-640x360.mp4", BT709),
        ("old-601-1280x720.mp4", BT601),
    ] {
        for (tool, ext) in [
            ("video-remux", "mp4"),
            ("video-remux", "mov"),
            ("video-loop", "mp4"),
        ] {
            let output = dir.path().join(format!("{tool}.{ext}"));
            let extra = if tool == "video-loop" {
                json!({ "count": 2, "overwrite": true })
            } else {
                json!({ "overwrite": true })
            };
            step(tool, &fixture(name), &output, extra);
            assert_eq!(stream_matrix(&output), Some(matrix), "{name} {tool} {ext}");
            assert_colours(&output, &format!("{name} {tool} {ext}"));
            assert_eq!(
                luma(&output)[..1],
                luma(&fixture(name))[..1],
                "{name} {tool}"
            );
        }
    }
}

fn luma(video: &Path) -> Vec<Vec<u8>> {
    let clip = Clip::open(video).unwrap();
    let jobs = clip.range_jobs(&clip.order, 1, false).unwrap();
    clip.run(&jobs, 1, &|_, frames| {
        let mut out = Vec::new();
        while let Some((_, picture)) = frames.next()? {
            out.push(picture.y);
        }
        Ok(out)
    })
    .unwrap()
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(target_os = "macos")]
fn prores_frame_matrix(video: &Path) -> Option<u8> {
    let bytes = std::fs::read(video).unwrap();
    let frame = bytes.windows(4).position(|window| window == b"icpf")?;
    bytes.get(frame + 20).copied()
}

#[cfg(target_os = "macos")]
#[test]
fn apples_encoders_label_what_they_were_given() {
    let dir = tempfile::tempdir().unwrap();
    for (matrix, size, tagged) in [
        (BT709, (192, 108), true),
        (BT601, (192, 108), true),
        (BT601, (192, 108), false),
        (BT709, (640, 360), true),
        (BT709, (1280, 720), true),
        (BT601, (1280, 720), true),
        (BT709, (1280, 720), false),
    ] {
        let input = source(dir.path(), matrix, size, tagged);
        for (codec, speed, name) in [
            ("h264", "hardware", "apple.mp4"),
            ("hevc", "balanced", "apple.mp4"),
            ("prores", "balanced", "apple.mov"),
        ] {
            let output = dir.path().join(name);
            step(
                "video-converter",
                &input,
                &output,
                json!({ "codec": codec, "speed": speed, "quality": "high", "overwrite": true }),
            );
            let label = format!("{codec}, matrix {matrix} at {size:?}, tagged {tagged}");
            let stream = if codec == "prores" {
                prores_frame_matrix(&output)
            } else {
                stream_matrix(&output)
            };
            assert_eq!(stream, Some(matrix), "{label}");
            assert_eq!(
                Clip::open(&output).unwrap().signal.matrix,
                matrix,
                "{label}"
            );
            assert_colours(&output, &label);
        }
    }
}

#[test]
fn complete_headers_are_left_alone() {
    let path = fixture("h264-box-601-stream-709.mp4");
    let movie = super::demux::open(&path).unwrap();
    let track = movie.tracks.iter().find(|track| track.is_video()).unwrap();
    let entry = super::h264::sample_entry(track).unwrap();
    let record = super::h264::child_box(&entry[78..], *b"avcC").unwrap();
    let other = PictureFormat::with_codes(6, 6, 6, Some(true));
    assert_eq!(tagged_avcc(record, &other), None);
}
