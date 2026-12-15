use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};

use super::codecs::unpack_uncompressed;
use super::h264::{Clip, Frames, Picture};

fn packed(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(format!("{name}.gz"));
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(std::fs::File::open(path).unwrap())
        .read_to_end(&mut out)
        .unwrap();
    out
}

fn unpacked(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, packed(name)).unwrap();
    path
}

fn first_frame(path: &Path) -> ([u8; 4], (usize, usize), Vec<u8>) {
    let movie = super::demux::open(path).unwrap();
    let track = movie.tracks.iter().find(|track| track.is_video()).unwrap();
    let (width, height) = track.coded_size.unwrap();
    let sample = track.samples[0];
    let mut file = std::fs::File::open(path).unwrap();
    file.seek(SeekFrom::Start(sample.offset)).unwrap();
    let mut bytes = vec![0u8; sample.size as usize];
    file.read_exact(&mut bytes).unwrap();
    (
        track.codec,
        (usize::from(width), usize::from(height)),
        bytes,
    )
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
fn v210_and_2vuy_unpack_exactly_like_the_reference() {
    let dir = tempfile::tempdir().unwrap();
    for (name, reference) in [
        ("tiny-v210.mov", "tiny-v210-ref.yuv"),
        ("tiny-2vuy.mov", "tiny-2vuy-ref.yuv"),
    ] {
        let (codec, size, bytes) = first_frame(&unpacked(dir.path(), name));
        assert_eq!(size, (90, 48), "{name}");
        let planes = unpack_uncompressed(codec, &bytes, size).unwrap();
        let decoded: Vec<u8> = planes
            .iter()
            .flatten()
            .flat_map(|value| {
                if &codec == b"v210" {
                    value.to_le_bytes().to_vec()
                } else {
                    vec![*value as u8]
                }
            })
            .collect();
        assert_eq!(decoded, packed(reference), "{name}");
    }
}

#[test]
fn v210_and_2vuy_decode_the_same_picture_from_mov_avi_and_mkv() {
    let dir = tempfile::tempdir().unwrap();
    for (codec, profile) in [
        ("v210", "Uncompressed 10-bit 4:2:2 (v210)"),
        ("2vuy", "Uncompressed 8-bit 4:2:2 (2vuy)"),
    ] {
        let mut first: Option<Picture> = None;
        for container in ["mov", "avi", "mkv"] {
            let name = format!("tiny-{codec}.{container}");
            let path = unpacked(dir.path(), &name);
            let clip = Clip::open(&path).unwrap();
            assert_eq!(clip.profile(), profile, "{name}");
            assert_eq!((clip.width, clip.height), (90, 48), "{name}");
            let decoded = decode_all(&path);
            assert_eq!(decoded.len(), 1, "{name}");
            let picture = decoded.into_iter().next().unwrap().1;
            match &first {
                Some(first) => assert!(
                    first.y == picture.y && first.u == picture.u && first.v == picture.v,
                    "{name}"
                ),
                None => first = Some(picture),
            }
        }
    }
}

#[test]
fn short_or_odd_uncompressed_frames_are_refused() {
    let row = 256;
    assert!(unpack_uncompressed(*b"v210", &vec![0; row * 47], (90, 48)).is_err());
    assert!(unpack_uncompressed(*b"v210", &vec![0; row * 48], (90, 48)).is_ok());
    assert!(unpack_uncompressed(*b"2vuy", &vec![0; 91 * 2 * 48], (91, 48)).is_err());
    assert!(unpack_uncompressed(*b"2vuy", &vec![0; 90 * 2 * 47], (90, 48)).is_err());
}
