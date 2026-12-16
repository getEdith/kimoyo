use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use sha2::Digest as _;

use super::h264::{Clip, Frames};
use super::mp4::{self, Movie, Track};
use crate::output::Output;
use crate::spec::{Unsupported, validate};

fn run(args: Value) -> anyhow::Result<Output> {
    let found = crate::registry::find("video-repair").unwrap();
    let mut map: Map<String, Value> = args.as_object().cloned().unwrap();
    found.apply_preset(&mut map);
    (found.tool.run)(&validate(found.tool.params, map)?)
}

fn refusal(args: Value) -> String {
    let error = run(args).unwrap_err();
    assert!(
        error.downcast_ref::<Unsupported>().is_some(),
        "not Unsupported: {error:#}"
    );
    error.to_string()
}

fn unpacked(dir: &Path, name: &str) -> PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(format!("{name}.gz"));
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(fs::File::open(source).unwrap())
        .read_to_end(&mut out)
        .unwrap();
    let path = dir.join(name);
    fs::write(&path, out).unwrap();
    path
}

fn cut(dir: &Path, source: &Path, length: usize) -> PathBuf {
    let bytes = fs::read(source).unwrap();
    let path = dir.join(format!(
        "cut-{}",
        source.file_name().unwrap().to_string_lossy()
    ));
    fs::write(&path, &bytes[..length]).unwrap();
    path
}

fn text(path: &Path) -> String {
    path.display().to_string()
}

fn moov_at(path: &Path) -> usize {
    let bytes = fs::read(path).unwrap();
    bytes
        .windows(4)
        .position(|window| window == b"moov")
        .unwrap()
        - 4
}

fn samples(path: &Path, track: &Track) -> Vec<(Vec<u8>, i64)> {
    let bytes = fs::read(path).unwrap();
    let mut dts = 0i64;
    track
        .samples
        .iter()
        .map(|sample| {
            let start = usize::try_from(sample.offset).unwrap();
            let data = bytes[start..start + sample.size as usize].to_vec();
            let pts = dts + i64::from(sample.cts);
            dts += i64::from(sample.duration);
            (data, pts)
        })
        .collect()
}

fn track(movie: &Movie, video: bool) -> &Track {
    movie
        .tracks
        .iter()
        .find(|track| {
            if video {
                track.is_video()
            } else {
                track.is_audio()
            }
        })
        .unwrap()
}

fn display_order(samples: &[(Vec<u8>, i64)]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..samples.len()).collect();
    order.sort_by_key(|index| samples[*index].1);
    order
}

fn complete_in(original: &Path, length: usize, video: bool) -> Vec<(Vec<u8>, i64)> {
    let movie = mp4::read(original).unwrap();
    let track = track(&movie, video);
    let all = samples(original, track);
    track
        .samples
        .iter()
        .zip(all)
        .take_while(|(sample, _)| (sample.offset + u64::from(sample.size)) as usize <= length)
        .map(|(_, sample)| sample)
        .collect()
}

fn luma_hashes(path: &Path) -> Vec<Vec<u8>> {
    let clip = Clip::open(path).unwrap();
    let wanted: Vec<usize> = (0..clip.pts.len()).collect();
    let jobs = clip.sparse_jobs(&wanted).unwrap();
    clip.run(&jobs, 1, &|_, frames: &mut Frames<'_>| {
        let mut out = Vec::new();
        while let Some((_, picture)) = frames.next()? {
            out.push(sha2::Sha256::digest(&picture.y).to_vec());
        }
        Ok(out)
    })
    .unwrap()
    .into_iter()
    .flatten()
    .collect()
}

fn assert_recovers(original: &Path, damaged: &Path, repaired: &Path, length: usize) {
    let movie = mp4::read(repaired).unwrap();
    for video in [true, false] {
        let expected = complete_in(original, length, video);
        let got = samples(repaired, track(&movie, video));
        assert_eq!(
            got.len(),
            expected.len(),
            "{} video={video}",
            damaged.display()
        );
        for (index, (got, expected)) in got.iter().zip(&expected).enumerate() {
            assert!(got.0 == expected.0, "sample {index} differs, video={video}");
        }
        assert_eq!(
            display_order(&got),
            display_order(&expected),
            "video={video}"
        );
    }
    let whole = luma_hashes(original);
    let recovered = luma_hashes(repaired);
    assert_eq!(recovered.len(), complete_in(original, length, true).len());
    let mut remaining = whole.iter();
    assert!(
        recovered
            .iter()
            .all(|hash| remaining.any(|other| other == hash)),
        "recovered pictures are not the original's pictures in display order"
    );
}

#[test]
fn rebuilds_a_missing_index_from_the_media_data_with_a_reference() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["tiny-repair-h264.mp4", "tiny-repair-hevc.mp4"] {
        let original = unpacked(dir.path(), name);
        let length = moov_at(&original) * 7 / 10;
        let damaged = cut(dir.path(), &original, length);
        let before = fs::read(&damaged).unwrap();
        let repaired = dir.path().join(format!("fixed-{name}"));
        let output = run(json!({
            "input": text(&damaged),
            "reference": text(&original),
            "output": text(&repaired),
        }))
        .unwrap();
        assert_eq!(
            output.data["method"],
            "rebuilt the missing index from the media data"
        );
        assert_eq!(output.data["skipped_bytes"], 0, "{name}");
        assert!(output.data["cut_off_bytes"].as_u64().unwrap() > 0, "{name}");
        assert!(
            output.data["recovered_seconds"].as_f64().unwrap() > 0.3,
            "{name}"
        );
        assert_eq!(output.data["re_encoded"], false);
        assert_recovers(&original, &damaged, &repaired, length);
        assert_eq!(fs::read(&damaged).unwrap(), before, "the input changed");
    }
}

#[test]
fn rebuilds_from_parameter_sets_carried_in_the_stream() {
    let dir = tempfile::tempdir().unwrap();
    let original = unpacked(dir.path(), "tiny-repair-inband.mp4");
    let length = moov_at(&original) * 6 / 10;
    let damaged = cut(dir.path(), &original, length);
    let repaired = dir.path().join("fixed.mp4");
    let output = run(json!({"input": text(&damaged), "output": text(&repaired)})).unwrap();
    assert_eq!(output.data["sample_rate_assumed"], true);
    assert_eq!(output.data["audio_sample_rate"], 48_000);
    assert_eq!(output.data["skipped_bytes"], 0);
    assert_recovers(&original, &damaged, &repaired, length);
    let audio = mp4::read(&repaired).unwrap();
    let audio = track(&audio, false);
    assert_eq!(audio.timescale, 48_000);
}

#[test]
fn trims_an_index_that_points_past_the_end_of_the_data() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["tiny-repair-front.mp4", "tiny-repair-frag.mp4"] {
        let original = unpacked(dir.path(), name);
        let size = fs::metadata(&original).unwrap().len() as usize;
        let length = size * 7 / 10;
        let damaged = cut(dir.path(), &original, length);
        let repaired = dir.path().join(format!("fixed-{name}"));
        let output = run(json!({"input": text(&damaged), "output": text(&repaired)})).unwrap();
        assert_eq!(
            output.data["method"],
            "trimmed the index to the complete frames"
        );
        assert!(
            output.data["dropped_samples"].as_u64().unwrap() > 0,
            "{name}"
        );
        let movie = mp4::read(&repaired).unwrap();
        let video = samples(&repaired, track(&movie, true));
        assert!(video.len() >= 10, "{name}: {} frames", video.len());
        let whole = luma_hashes(&original);
        let recovered = luma_hashes(&repaired);
        assert_eq!(recovered.len(), video.len(), "{name}");
        let mut remaining = whole.iter();
        assert!(
            recovered
                .iter()
                .all(|hash| remaining.any(|other| other == hash)),
            "{name}"
        );
    }
}

#[test]
fn refuses_what_it_cannot_or_need_not_repair() {
    let dir = tempfile::tempdir().unwrap();
    let h264 = unpacked(dir.path(), "tiny-repair-h264.mp4");
    let hevc = unpacked(dir.path(), "tiny-repair-hevc.mp4");
    let intact = refusal(json!({"input": text(&h264), "output": text(&dir.path().join("a.mp4"))}));
    assert!(intact.contains("nothing to repair"), "{intact}");
    let damaged = cut(dir.path(), &h264, moov_at(&h264) / 2);
    let lost = refusal(json!({"input": text(&damaged), "output": text(&dir.path().join("b.mp4"))}));
    assert!(lost.contains("`reference`"), "{lost}");
    let wrong = refusal(json!({
        "input": text(&damaged),
        "reference": text(&hevc),
        "output": text(&dir.path().join("c.mp4")),
    }));
    assert!(
        wrong.contains("reference") || wrong.contains("HEVC"),
        "{wrong}"
    );
    let same = run(json!({
        "input": text(&damaged),
        "reference": text(&h264),
        "output": text(&damaged),
    }));
    assert!(same.is_err());
    let reference_before = fs::read(&h264).unwrap();
    let onto_reference = run(json!({
        "input": text(&damaged),
        "reference": text(&h264),
        "output": text(&h264),
        "overwrite": true,
    }));
    assert!(onto_reference.is_err());
    assert!(
        fs::read(&h264).unwrap() == reference_before,
        "the reference changed"
    );
    let onto_input = run(json!({
        "input": text(&damaged),
        "reference": text(&h264),
        "output": text(&damaged),
        "overwrite": true,
    }));
    assert!(onto_input.is_err());
    let as_mov = run(json!({
        "input": text(&damaged),
        "reference": text(&h264),
        "output": text(&dir.path().join("e.mov")),
    }))
    .unwrap();
    let movie = mp4::read(&as_mov.files[0]).unwrap();
    assert_eq!(movie.brand.trim(), "qt");
    assert_eq!(movie.tracks.len(), 2);
    assert_eq!(
        fs::metadata(&damaged).unwrap().len() as usize,
        moov_at(&h264) / 2
    );
    let empty = dir.path().join("empty.mp4");
    fs::write(&empty, b"not a video at all").unwrap();
    let none = refusal(json!({"input": text(&empty), "output": text(&dir.path().join("d.mp4"))}));
    assert!(none.contains("not an MP4 or MOV"), "{none}");
}

#[test]
fn damaged_media_never_panics() {
    let dir = tempfile::tempdir().unwrap();
    let original = unpacked(dir.path(), "tiny-repair-h264.mp4");
    let mut bytes = fs::read(&original).unwrap();
    let end = moov_at(&original);
    bytes.truncate(end);
    let mut seed = 0x2545_f491_u32;
    for round in 0..24 {
        let mut damaged = bytes.clone();
        for _ in 0..8 {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let at = 48 + seed as usize % (end - 48);
            damaged[at] = damaged[at].wrapping_add(((seed >> 24) as u8).max(1));
        }
        let path = dir.path().join(format!("noisy-{round}.mp4"));
        fs::write(&path, &damaged).unwrap();
        let out = dir.path().join(format!("noisy-out-{round}.mp4"));
        drop(run(
            json!({"input": text(&path), "reference": text(&original), "output": text(&out)}),
        ));
    }
}
