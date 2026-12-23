use serde_json::json;

use super::h264::Picture;
use super::h264_tests::{HEIGHT, WIDTH, decode_all, movie, ok, psnr};
use super::reencode::above_bitrate;

const SOURCE_QP: u8 = 4;
const CLEAR: f64 = 45.0;

fn grain(column: usize, row: usize, seed: usize) -> u8 {
    let mut hash = (column * 73_856_093) ^ (row * 19_349_663) ^ (seed * 83_492_791);
    hash ^= hash >> 13;
    hash = hash.wrapping_mul(1_274_126_177) & 0xffff_ffff;
    ((hash ^ (hash >> 16)) % 25) as u8
}

fn picture(luma: impl Fn(usize, usize) -> u8) -> Picture {
    Picture {
        width: WIDTH,
        height: HEIGHT,
        y: (0..WIDTH * HEIGHT)
            .map(|index| luma(index % WIDTH, index / WIDTH))
            .collect(),
        u: vec![110; WIDTH * HEIGHT / 4],
        v: vec![140; WIDTH * HEIGHT / 4],
    }
}

fn still(_: usize) -> Picture {
    picture(|column, row| 60 + (column / 4) as u8 + grain(column, row, 1))
}

fn noisy(time: usize) -> Picture {
    picture(|column, row| 60 + (column / 4) as u8 + grain(column, row, time))
}

fn text(column: usize, row: usize) -> u8 {
    let ink = row % 12 < 8 && grain(column / 3, row / 2, 7) > 12;
    if ink { 30 } else { 230 }
}

fn still_then_scrolling(time: usize) -> Picture {
    let offset = time.saturating_sub(super::h264_tests::FRAMES / 2) * 3;
    picture(|column, row| text(column, row + offset))
}

struct Compressed {
    kbps: f64,
    quality: Vec<f64>,
    warned: bool,
}

fn compress(scene: fn(usize) -> Picture, kbps: u32) -> Compressed {
    let folder = tempfile::tempdir().unwrap();
    let (input, target) = (folder.path().join("in.mp4"), folder.path().join("out.mp4"));
    movie(&input, scene, SOURCE_QP);
    let data = ok(
        "video-compress",
        json!({ "input": input, "bitrate": kbps, "output": target }),
    )
    .data;
    let sources = decode_all(&input);
    Compressed {
        kbps: data["video_kbps"].as_f64().unwrap(),
        quality: decode_all(&target)
            .iter()
            .zip(&sources)
            .map(|((_, ours), (_, source))| psnr(&ours.y, &source.y))
            .collect(),
        warned: data.get("warnings").is_some(),
    }
}

fn check(name: &str, scene: fn(usize) -> Picture, kbps: u32) {
    let found = compress(scene, kbps);
    let ratio = found.kbps / f64::from(kbps);
    let mean = found.quality.iter().sum::<f64>() / found.quality.len() as f64;
    let line = format!(
        "{name}: asked for {kbps}, got {} kbit/s at {mean:.1} dB",
        found.kbps
    );
    println!("{line}");
    assert!(ratio <= 1.1, "{line}");
    assert!(ratio >= 0.9 || mean >= CLEAR, "{line}");
    assert!(!found.warned, "{line}");
}

#[test]
fn a_still_picture_sharpens_without_spending_more_than_asked() {
    for kbps in [300, 1_000, 5_000] {
        let found = compress(still, kbps);
        let (first, last) = (found.quality[0], *found.quality.last().unwrap());
        assert!(
            found.kbps <= f64::from(kbps) * 1.1,
            "asked for {kbps}, got {} kbit/s",
            found.kbps
        );
        assert!(last >= first, "{kbps} kbit/s: {first:.1} to {last:.1} dB");
    }
}

#[test]
fn moving_pictures_meet_the_asked_bitrate_unless_they_are_clear() {
    check("noisy", noisy, 1_000);
    check("noisy", noisy, 2_000);
    check("still then scrolling", still_then_scrolling, 400);
}

#[test]
fn a_video_above_the_asked_bitrate_is_reported() {
    let warning = above_bitrate(1_200.0, 1_000_000, (WIDTH, HEIGHT)).unwrap();
    assert!(warning.contains("1200 kbit/s"), "{warning}");
    assert!(warning.contains("192x108"), "{warning}");
    assert!(!warning.contains("max_resolution"), "{warning}");
    let large = above_bitrate(150.0, 100_000, (1_280, 720)).unwrap();
    assert!(large.contains("smaller `max_resolution`"), "{large}");
    assert_eq!(above_bitrate(1_099.0, 1_000_000, (WIDTH, HEIGHT)), None);
    assert_eq!(above_bitrate(9_000.0, 0, (WIDTH, HEIGHT)), None);
}
