use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};

use super::decode::Source;
use super::dv;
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

fn decode_all(path: &Path) -> Vec<(usize, Picture)> {
    let clip = Clip::open(path).unwrap();
    let jobs = clip.range_jobs(&clip.order, 2, false).unwrap();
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

fn first_frame(path: &Path) -> Vec<u8> {
    let movie = super::demux::open(path).unwrap();
    let track = movie.tracks.iter().find(|track| track.is_video()).unwrap();
    let sample = track.samples[0];
    let mut file = std::fs::File::open(path).unwrap();
    file.seek(SeekFrom::Start(sample.offset)).unwrap();
    let mut bytes = vec![0u8; sample.size as usize];
    file.read_exact(&mut bytes).unwrap();
    bytes
}

fn sound(path: &Path) -> (u32, usize, Vec<f32>) {
    let mut source = Source::open(path).unwrap();
    let mut samples = Vec::new();
    while let Some(block) = source.next_block().unwrap() {
        samples.extend_from_slice(block);
    }
    (source.rate, source.channels, samples)
}

#[test]
fn dv_and_dvcpro_50_stay_within_one_of_the_reference_decoder() {
    let dir = tempfile::tempdir().unwrap();
    for (name, reference, gap) in [
        ("tiny-dv.dv", "tiny-dv-ref.yuv", 0.00369),
        ("tiny-dvcpro50.mov", "tiny-dvcpro50-ref.yuv", 0.00242),
        ("tiny-dv-pal.dv", "tiny-dv-pal-ref.yuv", 0.00147),
    ] {
        let image = dv::decode(&first_frame(&unpacked(dir.path(), name))).unwrap();
        let decoded: Vec<u8> = image
            .planes
            .iter()
            .flat_map(|plane| plane.data.iter().copied())
            .collect();
        let expected = packed(reference);
        assert_eq!(decoded.len(), expected.len(), "{name}");
        let differing = decoded
            .iter()
            .zip(&expected)
            .filter(|(mine, theirs)| mine != theirs)
            .count();
        assert!(
            decoded
                .iter()
                .zip(&expected)
                .all(|(mine, theirs)| mine.abs_diff(*theirs) <= 1),
            "{name} is more than 1 away from the reference"
        );
        let rate = differing as f64 / decoded.len() as f64;
        assert!(rate <= gap, "{name} differs in {rate} of samples");
    }
}

#[test]
fn dv_decodes_the_same_picture_from_every_container() {
    let dir = tempfile::tempdir().unwrap();
    let mut first: Option<Picture> = None;
    for (name, frames) in [
        ("tiny-dv.dv", 2),
        ("tiny-dv.avi", 1),
        ("tiny-dv-type1.avi", 2),
        ("tiny-dv.mkv", 1),
        ("tiny-dv.mov", 1),
    ] {
        let path = unpacked(dir.path(), name);
        let clip = Clip::open(&path).unwrap();
        assert_eq!(clip.profile(), "DV", "{name}");
        assert_eq!((clip.width, clip.height), (720, 480), "{name}");
        let decoded = decode_all(&path);
        assert_eq!(decoded.len(), frames, "{name}");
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

#[test]
fn pal_dvcpro_and_dvcpro_50_are_named_and_sized() {
    let dir = tempfile::tempdir().unwrap();
    for (name, profile, frames) in [
        ("tiny-dvcpro.mov", "DVCPRO", 1),
        ("tiny-dvcpro50.mov", "DVCPRO 50", 1),
        ("tiny-dv-pal.dv", "DV", 2),
    ] {
        let path = unpacked(dir.path(), name);
        let clip = Clip::open(&path).unwrap();
        assert_eq!(clip.profile(), profile, "{name}");
        assert_eq!((clip.width, clip.height), (720, 576), "{name}");
        assert_eq!(decode_all(&path).len(), frames, "{name}");
    }
}

#[test]
fn the_sound_inside_dv_frames_matches_the_separate_pcm_stream() {
    let dir = tempfile::tempdir().unwrap();
    let (rate, channels, raw) = sound(&unpacked(dir.path(), "tiny-dv.dv"));
    assert_eq!((rate, channels), (48_000, 2));
    assert_eq!(raw.len(), (1600 + 1602) * 2);
    let (_, _, type1) = sound(&unpacked(dir.path(), "tiny-dv-type1.avi"));
    assert_eq!(raw, type1);
    let (_, _, separate) = sound(&unpacked(dir.path(), "tiny-dv.avi"));
    let length = separate.len().min(raw.len());
    assert!(length >= 1600 * 2);
    assert_eq!(raw[..length], separate[..length]);
    assert!(raw.iter().any(|sample| sample.abs() > 0.08));
    let (rate, channels, pal) = sound(&unpacked(dir.path(), "tiny-dv-pal.dv"));
    assert_eq!((rate, channels, pal.len()), (48_000, 2, 1920 * 2 * 2));
    assert!(pal.iter().any(|sample| sample.abs() > 0.08));
}

fn header_frame(size: usize, lines_625: bool, application: u8) -> Vec<u8> {
    let mut frame = vec![0u8; size];
    frame[..3].copy_from_slice(&[0x1f, 0x07, 0x00]);
    frame[3] = if lines_625 { 0xbf } else { 0x3f };
    frame[4] = 0xf8 | application;
    frame[80] = 0x3f;
    frame
}

#[test]
fn dvcpro_hd_headers_name_their_system_and_size() {
    for (lines_625, signal, size, fourcc) in [
        (false, 0xd4, (1280, 1080), *b"dvh6"),
        (false, 0xd5, (1280, 1080), *b"dvh6"),
        (true, 0xf4, (1440, 1080), *b"dvh5"),
        (false, 0xd8, (960, 720), *b"dvhp"),
        (true, 0xf8, (960, 720), *b"dvhq"),
    ] {
        let mut hd = header_frame(80 * 6, lines_625, 1);
        hd[3 * 80 + 3..3 * 80 + 8].copy_from_slice(&[0x60, 0xff, 0xff, signal, 0xff]);
        let format = dv::format(&hd).unwrap();
        assert_eq!(format.name(), "DVCPRO HD");
        assert_eq!((format.width, format.height), size);
        assert_eq!(format.fourcc(), fourcc);
    }
    let mut reserved = header_frame(80 * 6, false, 1);
    reserved[3 * 80 + 3..3 * 80 + 8].copy_from_slice(&[0x60, 0xff, 0xff, 0xc1, 0xff]);
    let message = dv::format(&reserved).err().unwrap().to_string();
    assert!(message.contains("signal type 0x01"), "{message}");
}

#[test]
fn pal_consumer_dv_puts_every_block_where_its_value_says() {
    let frames = packed("tiny-dv-pal-layout.dv");
    let format = dv::format(&frames).unwrap();
    assert_eq!(format.sampling, dv::Sampling::Yuv420);
    let decoded: Vec<dv::Image> = frames
        .chunks(format.frame_size())
        .map(|frame| dv::decode(frame).unwrap())
        .collect();
    assert_eq!(decoded.len(), 4);
    let expect = |plane: &dv::Plane, value: &dyn Fn(usize, usize) -> usize, what: &str| {
        for y in 0..plane.height {
            for x in 0..plane.width {
                assert_eq!(
                    usize::from(plane.data[y * plane.width + x]),
                    value(x / 8, y / 8),
                    "{what} at {x},{y}"
                );
            }
        }
    };
    expect(&decoded[0].planes[0], &|bx, _| 20 + 2 * bx, "luma column");
    expect(&decoded[1].planes[0], &|_, by| 20 + 2 * by, "luma row");
    expect(&decoded[2].planes[1], &|bx, _| 20 + 2 * bx, "blue column");
    expect(&decoded[2].planes[2], &|_, by| 20 + 4 * by, "red row");
    expect(&decoded[3].planes[1], &|_, by| 20 + 4 * by, "blue row");
    expect(&decoded[3].planes[2], &|bx, _| 20 + 2 * bx, "red column");
}

#[test]
fn corrupt_dv_frames_decode_without_panicking() {
    let dir = tempfile::tempdir().unwrap();
    let original = first_frame(&unpacked(dir.path(), "tiny-dvcpro50.mov"));
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for round in 0..60 {
        let mut frame = original.clone();
        for _ in 0..=(next() % 4000) {
            let at = (next() % frame.len() as u64) as usize;
            frame[at] = next() as u8;
        }
        if round % 5 == 0 {
            frame.truncate((next() % frame.len() as u64) as usize);
        }
        let _ = dv::decode(&frame);
    }
}

fn reference_gap(image: &dv::Image, reference: &str) -> f64 {
    let decoded: Vec<u8> = image
        .planes
        .iter()
        .flat_map(|plane| plane.data.iter().copied())
        .collect();
    let expected = packed(reference);
    assert_eq!(decoded.len(), expected.len(), "{reference}");
    assert!(
        decoded
            .iter()
            .zip(&expected)
            .all(|(mine, theirs)| mine.abs_diff(*theirs) <= 1),
        "{reference} is more than 1 away"
    );
    let differing = decoded
        .iter()
        .zip(&expected)
        .filter(|(mine, theirs)| mine != theirs)
        .count();
    differing as f64 / decoded.len() as f64
}

#[test]
fn dvcpro_hd_stays_within_one_of_the_reference_decoder() {
    let dir = tempfile::tempdir().unwrap();
    for (name, reference, gap) in [
        (
            "tiny-dvcprohd-1080i.dv",
            "tiny-dvcprohd-1080i-ref.yuv",
            0.00112,
        ),
        (
            "tiny-dvcprohd-720p.mov",
            "tiny-dvcprohd-720p-ref.yuv",
            0.00273,
        ),
    ] {
        let image = dv::decode(&first_frame(&unpacked(dir.path(), name))).unwrap();
        let rate = reference_gap(&image, reference);
        assert!(rate <= gap, "{name} differs in {rate} of samples");
    }
}

#[test]
fn dvcpro_hd_puts_every_macroblock_where_its_value_says() {
    for (name, width, height) in [
        ("tiny-dvcprohd-1080i60-layout.dv", 1280, 1080),
        ("tiny-dvcprohd-1080i50-layout.dv", 1440, 1080),
        ("tiny-dvcprohd-720p-layout.dv", 960, 720),
    ] {
        let image = dv::decode(&packed(name)).unwrap();
        assert_eq!((image.width, image.height), (width, height), "{name}");
        let expect = |plane: &dv::Plane, value: &dyn Fn(usize, usize) -> usize, what: &str| {
            for y in 0..plane.height {
                for x in 0..plane.width {
                    assert_eq!(
                        usize::from(plane.data[y * plane.width + x]),
                        value(x, y),
                        "{name} {what} at {x},{y}"
                    );
                }
            }
        };
        expect(&image.planes[0], &|x, _| 20 + 2 * (x / 16), "luma column");
        expect(&image.planes[1], &|_, y| 20 + 2 * (y / 16), "blue row");
        expect(
            &image.planes[2],
            &|x, _| 20 + 4 * (x / 8 % 50),
            "red column",
        );
    }
}

#[test]
fn dvcpro_hd_is_named_and_sized_in_every_container() {
    let dir = tempfile::tempdir().unwrap();
    for (name, size) in [
        ("tiny-dvcprohd-1080i.dv", (1280, 1080)),
        ("tiny-dvcprohd-1080i50-layout.dv", (1440, 1080)),
        ("tiny-dvcprohd-720p-layout.dv", (960, 720)),
        ("tiny-dvcprohd-720p.mov", (960, 720)),
    ] {
        let path = unpacked(dir.path(), name);
        let clip = Clip::open(&path).unwrap();
        assert_eq!(clip.profile(), "DVCPRO HD", "{name}");
        assert_eq!((clip.width, clip.height), size, "{name}");
        assert_eq!(decode_all(&path).len(), 1, "{name}");
    }
}

#[test]
fn dvcpro_hd_sound_inside_dif_frames_matches_the_separate_pcm_stream() {
    let dir = tempfile::tempdir().unwrap();
    let (rate, channels, inside) = sound(&unpacked(dir.path(), "tiny-dvcprohd-1080i.dv"));
    assert_eq!((rate, channels, inside.len()), (48_000, 2, 1600 * 2));
    let (_, _, separate) = sound(&unpacked(dir.path(), "tiny-dvcprohd-720p.mov"));
    assert_eq!(inside[..], separate[..inside.len()]);
    assert!(inside.iter().any(|sample| sample.abs() > 0.08));
}

#[test]
fn corrupt_dvcpro_hd_frames_decode_without_panicking() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = 0x2545_f491_4f6c_dd1du64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for name in ["tiny-dvcprohd-1080i.dv", "tiny-dvcprohd-720p.mov"] {
        let original = first_frame(&unpacked(dir.path(), name));
        for round in 0..40 {
            let mut frame = original.clone();
            for _ in 0..=(next() % 8000) {
                let at = (next() % frame.len() as u64) as usize;
                frame[at] = next() as u8;
            }
            if round % 5 == 0 {
                frame.truncate((next() % frame.len() as u64) as usize);
            }
            let _ = dv::decode(&frame);
        }
    }
}
