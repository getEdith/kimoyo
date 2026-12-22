use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::h264::Clip;
use super::picture_format::PictureFormat;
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
    let movie = super::demux::open(video).unwrap();
    let track = movie.tracks.iter().find(|track| track.is_video()).unwrap();
    PictureFormat::coded(video, track).matrix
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
        }
    }
}
