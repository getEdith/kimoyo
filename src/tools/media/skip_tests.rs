use std::path::Path;

use serde_json::json;

use super::frame_encoder::{FrameEncoder, write_mp4};
use super::h264::{Clip, Picture};

const WIDTH: usize = 640;
const HEIGHT: usize = 352;

struct Noise {
    cell: f64,
    columns: usize,
    values: Vec<f64>,
}

impl Noise {
    fn new(mut seed: u32, cell: usize, width: usize) -> Self {
        let (columns, rows) = (width / cell + 3, HEIGHT / cell + 3);
        let values = (0..columns * rows)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                f64::from(seed >> 24) - 128.0
            })
            .collect();
        Self {
            cell: cell as f64,
            columns,
            values,
        }
    }

    fn at(&self, x: usize, y: usize) -> f64 {
        let (x, y) = (x as f64 / self.cell, y as f64 / self.cell);
        let (column, row) = (x as usize, y as usize);
        let (dx, dy) = (x.fract(), y.fract());
        let value = |c: usize, r: usize| self.values[r * self.columns + c];
        (value(column, row) * (1.0 - dx) + value(column + 1, row) * dx) * (1.0 - dy)
            + (value(column, row + 1) * (1.0 - dx) + value(column + 1, row + 1) * dx) * dy
    }
}

fn plane(width: usize, height: usize, value: impl Fn(usize, usize) -> f64) -> Vec<u8> {
    (0..width * height)
        .map(|index| {
            value(index % width, index / width)
                .round()
                .clamp(16.0, 235.0) as u8
        })
        .collect()
}

fn picture(luma: Vec<u8>, blue: Vec<u8>, red: Vec<u8>) -> Picture {
    Picture {
        width: WIDTH,
        height: HEIGHT,
        y: luma,
        u: blue,
        v: red,
    }
}

fn light_over_color() -> Vec<Picture> {
    let light = Noise::new(8, 60, WIDTH * 2);
    let (blue, red) = (Noise::new(7, 80, WIDTH), Noise::new(9, 80, WIDTH));
    (0..48)
        .map(|time| {
            picture(
                plane(WIDTH, HEIGHT, |x, y| {
                    126.0 + light.at(x + time * 6, y) * 0.43
                }),
                plane(WIDTH / 2, HEIGHT / 2, |x, y| 128.0 + blue.at(x, y) * 0.35),
                plane(WIDTH / 2, HEIGHT / 2, |x, y| 128.0 + red.at(x, y) * 0.35),
            )
        })
        .collect()
}

fn decoded(path: &Path) -> Vec<Picture> {
    let clip = Clip::open(path).unwrap();
    let jobs = clip.range_jobs(&clip.order, 1, false).unwrap();
    clip.run(&jobs, 1, &|_, frames| {
        let mut out = Vec::new();
        while let Some((_, picture)) = frames.next()? {
            out.push(picture);
        }
        Ok(out)
    })
    .unwrap()
    .into_iter()
    .flatten()
    .collect()
}

fn worst_block(one: &[u8], other: &[u8]) -> f64 {
    let width = WIDTH / 2;
    let gap = |x: usize, y: usize| {
        (0..64)
            .map(|index| (y + index / 8) * width + x + index % 8)
            .map(|at| f64::from(one[at].abs_diff(other[at])))
            .sum::<f64>()
            / 64.0
    };
    (0..HEIGHT / 2)
        .step_by(8)
        .flat_map(|y| (0..width).step_by(8).map(move |x| gap(x, y)))
        .fold(0.0, f64::max)
}

fn worst_color_blocks(pictures: &[Picture], fps: u32, quality: &str) -> Vec<f64> {
    let dir = tempfile::tempdir().unwrap();
    let (source, output) = (dir.path().join("source.mp4"), dir.path().join("made.mp4"));
    let mut encoder = FrameEncoder::with_rate(WIDTH, HEIGHT, (fps, 1), 4).unwrap();
    for picture in pictures {
        encoder.push(picture).unwrap();
    }
    let (video, data) = encoder
        .finish(pictures.len() as f64 / f64::from(fps))
        .unwrap();
    write_mp4(&source, video, &data, None).unwrap();
    let tool = crate::registry::find("video-converter").unwrap().tool;
    let args = json!({ "input": source, "output": output, "codec": "h264", "quality": quality });
    let args = crate::spec::validate(tool.params, args.as_object().unwrap().clone()).unwrap();
    (tool.run)(&args).unwrap();
    let made = decoded(&output);
    assert_eq!(made.len(), pictures.len());
    made.iter()
        .zip(&decoded(&source))
        .map(|(one, other)| worst_block(&one.u, &other.u).max(worst_block(&one.v, &other.v)))
        .collect()
}

#[test]
fn moving_light_keeps_the_colors_below_it() {
    let worst = worst_color_blocks(&light_over_color(), 30, "high");
    let top = worst.iter().copied().fold(0.0, f64::max);
    assert!(top <= 4.0, "a color block is {top:.1} off");
}
