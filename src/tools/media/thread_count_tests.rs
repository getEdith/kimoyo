use std::path::Path;
use std::process::Command;

use rusty_h264_common::YuvFrame;

use super::av1_encoder::{self, Settings};
use super::h264::{Picture, Signal};
use super::h264_encoder::{Encoder, EncoderConfig};

const PROBE: &str = "KIMOYO_ENCODE_PROBE";
const NAME: &str =
    "tools::media::thread_count_tests::encoders_write_the_same_bytes_with_any_thread_count";
const WIDTH: usize = 192;
const HEIGHT: usize = 112;
const FRAMES: usize = 40;

fn planes(time: usize) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let y = (0..WIDTH * HEIGHT)
        .map(|at| {
            let (x, row) = (at % WIDTH, at / WIDTH);
            (16 + (x * 3 + row * 2 + time * 7 + (x * row) % 23) % 220) as u8
        })
        .collect();
    let chroma = (WIDTH / 2) * (HEIGHT / 2);
    let u = (0..chroma)
        .map(|at| (60 + (at + time * 5) % 120) as u8)
        .collect();
    let v = (0..chroma)
        .map(|at| (90 + (at * 3 + time * 2) % 100) as u8)
        .collect();
    (y, u, v)
}

fn h264(bframes: u32) -> Vec<u8> {
    let frames: Vec<YuvFrame> = (0..FRAMES)
        .map(|time| {
            let (y, u, v) = planes(time);
            YuvFrame {
                width: WIDTH,
                height: HEIGHT,
                y,
                u,
                v,
            }
        })
        .collect();
    let mut config = EncoderConfig::new(WIDTH, HEIGHT);
    config.gop_size = 8;
    config.min_keyint = 8;
    config.bframes = bframes;
    Encoder::new(config)
        .unwrap()
        .encode_all(&frames)
        .unwrap()
        .concat()
}

fn unchanged(picture: Picture) -> anyhow::Result<Picture> {
    Ok(picture)
}

fn av1(folder: &Path) -> Vec<u8> {
    let settings = Settings {
        width: WIDTH,
        height: HEIGHT,
        quantizer: av1_encoder::quantizer("medium"),
        speed: av1_encoder::speed("fast"),
        fps: 25.0,
        signal: Signal {
            primaries: 1,
            transfer: 1,
            matrix: 1,
            full_range: false,
        },
        tiles: 2,
        threads: crate::cpu::threads(),
    };
    let mut time = 0;
    let mut next = || -> anyhow::Result<Option<(usize, Picture)>> {
        if time == FRAMES {
            return Ok(None);
        }
        let (y, u, v) = planes(time);
        time += 1;
        Ok(Some((
            time - 1,
            Picture {
                width: WIDTH,
                height: HEIGHT,
                y,
                u,
                v,
            },
        )))
    };
    let part = folder.join("av1.part");
    let segment = av1_encoder::encode_pictures(&mut next, &settings, &part, &unchanged).unwrap();
    std::fs::read(segment.part).unwrap()
}

fn encode_with(threads: &str, folder: &Path) {
    let status = Command::new(std::env::current_exe().unwrap())
        .env(PROBE, folder)
        .env("KIMOYO_THREADS", threads)
        .args(["--exact", NAME, "--test-threads=1"])
        .status()
        .unwrap();
    assert!(status.success(), "the encode with {threads} threads failed");
}

#[test]
fn encoders_write_the_same_bytes_with_any_thread_count() {
    if let Some(folder) = std::env::var_os(PROBE) {
        let folder = Path::new(&folder);
        std::fs::write(folder.join("h264.bin"), h264(0)).unwrap();
        std::fs::write(folder.join("h264-bframes.bin"), h264(2)).unwrap();
        std::fs::write(folder.join("av1.bin"), av1(folder)).unwrap();
        return;
    }
    let (one, four) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    encode_with("1", one.path());
    encode_with("4", four.path());
    for name in ["h264.bin", "h264-bframes.bin", "av1.bin"] {
        let (left, right) = (
            std::fs::read(one.path().join(name)).unwrap(),
            std::fs::read(four.path().join(name)).unwrap(),
        );
        assert!(!left.is_empty(), "{name} is empty");
        assert!(left == right, "{name} differs between 1 and 4 threads");
    }
}
