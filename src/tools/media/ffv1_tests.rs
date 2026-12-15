use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};

use sha2::Digest as _;

use super::codecs::{Ffv1, ffv1_keyframe};
use super::h264::{Clip, Frames, Picture};

const FIXTURES: [(&str, &[&str], &str, &str); 5] = [
    (
        "v0",
        &["mkv", "avi"],
        "4:2:0 8-bit",
        "6c9cb43ea0550426827c0cc47638aed9fc59f61e5ded94fc40dd800d38a36052",
    ),
    (
        "v1-10bit",
        &["mkv", "avi"],
        "4:2:2 10-bit",
        "07d320df187f129398916b60166484efeea880c242cb69cb0503b745e31f5f82",
    ),
    (
        "v3-slices",
        &["mkv", "avi", "mov"],
        "4:2:0 8-bit",
        "6c9cb43ea0550426827c0cc47638aed9fc59f61e5ded94fc40dd800d38a36052",
    ),
    (
        "v3-16bit",
        &["mkv"],
        "4:4:4 16-bit",
        "74656a19cf77560469aaba79caf0084e8684673e4c4682cc5fd456c9654c2044",
    ),
    (
        "v3-rgb",
        &["mkv", "avi"],
        "RGB 8-bit",
        "9a650022f1f3ebbc92088772a105935d1e090a2169692d5108f43de2487cccd6",
    ),
];

fn unpacked(dir: &Path, name: &str) -> PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(format!("{name}.gz"));
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(std::fs::File::open(source).unwrap())
        .read_to_end(&mut out)
        .unwrap();
    let path = dir.join(name);
    std::fs::write(&path, out).unwrap();
    path
}

struct Demuxed {
    config: Vec<u8>,
    size: (usize, usize),
    samples: Vec<Vec<u8>>,
}

fn demuxed(path: &Path) -> Demuxed {
    let movie = super::demux::open(path).unwrap();
    let track = movie.tracks.iter().find(|track| track.is_video()).unwrap();
    let (width, height) = track.coded_size.unwrap();
    let config = super::h264::global_config(track);
    let mut file = std::fs::File::open(path).unwrap();
    let samples = track
        .samples
        .iter()
        .map(|sample| {
            file.seek(SeekFrom::Start(sample.offset)).unwrap();
            let mut bytes = vec![0u8; sample.size as usize];
            file.read_exact(&mut bytes).unwrap();
            bytes
        })
        .collect();
    Demuxed {
        config,
        size: (usize::from(width), usize::from(height)),
        samples,
    }
}

fn decode_all(path: &Path) -> Vec<(usize, Picture)> {
    let clip = Clip::open(path).unwrap();
    let jobs = clip.range_jobs(&clip.order, 1, false).unwrap();
    let parts = clip
        .run(&jobs, 1, &|_, frames: &mut Frames<'_>| {
            let mut out = Vec::new();
            while let Some(item) = frames.next()? {
                out.push(item);
            }
            Ok(out)
        })
        .unwrap();
    parts.into_iter().flatten().collect()
}

#[test]
fn ffv1_versions_slices_and_depths_decode_exactly_like_the_reference() {
    let dir = tempfile::tempdir().unwrap();
    for (variant, containers, _, digest) in FIXTURES {
        for container in containers {
            let name = format!("tiny-ffv1-{variant}.{container}");
            let path = unpacked(dir.path(), &name);
            let Demuxed {
                config,
                size,
                samples,
            } = demuxed(&path);
            assert_eq!(size, (64, 36), "{name}");
            let mut decoder = Ffv1::new(&config, size).unwrap();
            let mut hash = sha2::Sha256::new();
            let mut frames = 0;
            for bytes in &samples {
                let frame = decoder.planes(bytes).unwrap().unwrap();
                for (values, _, _) in &frame.planes {
                    for value in values {
                        if frame.depth > 8 {
                            hash.update(value.to_le_bytes());
                        } else {
                            hash.update([*value as u8]);
                        }
                    }
                }
                frames += 1;
            }
            assert_eq!(frames, 3, "{name}");
            assert_eq!(
                data_encoding::HEXLOWER.encode(&hash.finalize()),
                digest,
                "{name}"
            );
        }
    }
}

#[test]
fn ffv1_opens_from_mkv_avi_and_mov_and_finds_its_keyframes() {
    let dir = tempfile::tempdir().unwrap();
    for (variant, containers, profile, _) in FIXTURES {
        let mut first: Option<Vec<Picture>> = None;
        for container in containers {
            let name = format!("tiny-ffv1-{variant}.{container}");
            let path = unpacked(dir.path(), &name);
            let keyframes: Vec<bool> = demuxed(&path)
                .samples
                .iter()
                .map(|bytes| ffv1_keyframe(bytes))
                .collect();
            assert_eq!(keyframes, [true, false, true], "{name}");
            let clip = Clip::open(&path).unwrap();
            assert_eq!(clip.profile(), profile, "{name}");
            assert_eq!((clip.width, clip.height), (64, 36), "{name}");
            let pictures: Vec<Picture> = decode_all(&path)
                .into_iter()
                .map(|(_, picture)| picture)
                .collect();
            assert_eq!(pictures.len(), 3, "{name}");
            match &first {
                Some(first) => {
                    for (a, b) in first.iter().zip(&pictures) {
                        assert!(a.y == b.y && a.u == b.u && a.v == b.v, "{name}");
                    }
                }
                None => first = Some(pictures),
            }
        }
    }
}

#[test]
fn damaged_ffv1_frames_fail_or_decode_without_panicking() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for (variant, containers, _, _) in FIXTURES {
        let path = unpacked(
            dir.path(),
            &format!("tiny-ffv1-{variant}.{}", containers[0]),
        );
        let Demuxed {
            config,
            size,
            samples,
        } = demuxed(&path);
        for trial in 0..60 {
            let mut decoder = Ffv1::new(&config, size).unwrap();
            for bytes in &samples {
                let mut damaged = bytes.clone();
                let at = (next() % damaged.len() as u64) as usize;
                match trial % 3 {
                    0 => damaged[at] ^= 1 << (next() % 8),
                    1 => damaged.truncate(at),
                    _ => damaged[at..]
                        .iter_mut()
                        .take(16)
                        .for_each(|byte| *byte = next() as u8),
                }
                drop(decoder.planes(&damaged));
            }
        }
    }
}
