use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};

use sha2::Digest as _;

use super::h264::{Clip, Frames, Picture, animation_depth, coded_or_display, global_config};
use super::lossless::{Animation, UtVideo, png_frame};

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
    codec: [u8; 4],
    depth: u16,
    size: (usize, usize),
    config: Vec<u8>,
    samples: Vec<(Vec<u8>, bool)>,
}

fn demuxed(path: &Path) -> Demuxed {
    let movie = super::demux::open(path).unwrap();
    let track = movie.tracks.iter().find(|track| track.is_video()).unwrap();
    let mut file = std::fs::File::open(path).unwrap();
    let samples = track
        .samples
        .iter()
        .map(|sample| {
            file.seek(SeekFrom::Start(sample.offset)).unwrap();
            let mut bytes = vec![0u8; sample.size as usize];
            file.read_exact(&mut bytes).unwrap();
            (bytes, sample.sync)
        })
        .collect();
    Demuxed {
        codec: track.codec,
        depth: animation_depth(track),
        size: coded_or_display(track),
        config: global_config(track),
        samples,
    }
}

fn hex(hash: sha2::Sha256) -> String {
    data_encoding::HEXLOWER.encode(&hash.finalize())
}

fn decode(clip: &Clip, wanted: &[usize]) -> Vec<Picture> {
    let jobs = clip.sparse_jobs(wanted).unwrap();
    clip.run(&jobs, 1, &|_, frames: &mut Frames<'_>| {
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

#[test]
fn apple_animation_decodes_exactly_like_the_reference() {
    let dir = tempfile::tempdir().unwrap();
    for (name, digest) in [
        (
            "tiny-anim-24.mov",
            "3bd34c12ec105be27aab9bfe26ae3e2bff1329b043a521538ee0ca903f707a89",
        ),
        (
            "tiny-anim-32.mov",
            "344900ce35b5cbf4a2a984d8cf401f0888b1e6b878fc94f641609629b5f5dd70",
        ),
        (
            "tiny-anim-16.mov",
            "51c3d23d207856b3224b5668a83f98aae1300cf0f3e334904df26cf6d361789c",
        ),
    ] {
        let stream = demuxed(&unpacked(dir.path(), name));
        let syncs: Vec<bool> = stream.samples.iter().map(|(_, sync)| *sync).collect();
        assert_eq!(syncs, [true, false, true], "{name}");
        let mut decoder = Animation::new(stream.depth, stream.size).unwrap();
        let mut hash = sha2::Sha256::new();
        for (bytes, _) in &stream.samples {
            decoder.decode(bytes).unwrap();
            hash.update(decoder.raw());
        }
        assert_eq!(hex(hash), digest, "{name}");
    }
}

#[test]
fn png_frames_decode_exactly_like_the_reference() {
    let dir = tempfile::tempdir().unwrap();
    for (name, digest) in [
        (
            "tiny-png-rgb.mov",
            "3bd34c12ec105be27aab9bfe26ae3e2bff1329b043a521538ee0ca903f707a89",
        ),
        (
            "tiny-png-rgba64.mov",
            "04a62abba48cfa1cc0cca602109ff2fe97f820ecafad64d0c336df89ba85bfa6",
        ),
        (
            "tiny-png-pal8.mov",
            "98de70a903ded7c6b8c6883ad5726209ee4a3f1ca8be9c69ee080e74f5c8d817",
        ),
        (
            "tiny-png-gray16.mov",
            "690232b4ce289873ffb4ca9ff7f4fb9c492e7401d3821728c26f6ddb4d36c5e5",
        ),
        (
            "tiny-png.avi",
            "3bd34c12ec105be27aab9bfe26ae3e2bff1329b043a521538ee0ca903f707a89",
        ),
    ] {
        let stream = demuxed(&unpacked(dir.path(), name));
        let mut hash = sha2::Sha256::new();
        for (bytes, _) in &stream.samples {
            let frame = png_frame(bytes).unwrap();
            for at in 0..frame.width * frame.height {
                for plane in &frame.rgb {
                    if frame.depth > 8 {
                        hash.update(plane[at].to_be_bytes());
                    } else {
                        hash.update([plane[at] as u8]);
                    }
                }
            }
        }
        assert_eq!(hex(hash), digest, "{name}");
    }
}

#[test]
fn ut_video_decodes_exactly_like_the_reference() {
    use oxideav_utvideo::PlaneLabel;
    let dir = tempfile::tempdir().unwrap();
    for (name, digest, order) in [
        (
            "tiny-ut-uly0.avi",
            "1fdceb310ec9126d3f8a1e0da543ffecb3140f7161b9e6ae461616cdfaed7cbc",
            &[PlaneLabel::Y, PlaneLabel::U, PlaneLabel::V][..],
        ),
        (
            "tiny-ut-uly2.avi",
            "ceb84810ec2bf0d31f04c2067e81d4dffda49f8eb39bbab2ac5921aadce4947c",
            &[PlaneLabel::Y, PlaneLabel::U, PlaneLabel::V][..],
        ),
        (
            "tiny-ut-uly2.mkv",
            "ceb84810ec2bf0d31f04c2067e81d4dffda49f8eb39bbab2ac5921aadce4947c",
            &[PlaneLabel::Y, PlaneLabel::U, PlaneLabel::V][..],
        ),
        (
            "tiny-ut-uly4.avi",
            "d23d59f2264422fdf6e444d1f68226e5dacfafe6148c9f4dfcb96f6658035330",
            &[PlaneLabel::Y, PlaneLabel::U, PlaneLabel::V][..],
        ),
        (
            "tiny-ut-ulrg.avi",
            "4abb7757e51d631aa5a6f6e4003e6cc9521e5aa1df559f6b19467716fd232f71",
            &[PlaneLabel::G, PlaneLabel::B, PlaneLabel::R][..],
        ),
        (
            "tiny-ut-ulra.avi",
            "74d74fb46391ea052500d03666d529a13324324e3a3e93f0a176fbe175ba8296",
            &[PlaneLabel::G, PlaneLabel::B, PlaneLabel::R, PlaneLabel::A][..],
        ),
    ] {
        let stream = demuxed(&unpacked(dir.path(), name));
        let decoder = UtVideo::new(stream.codec, &stream.config, stream.size).unwrap();
        let mut hash = sha2::Sha256::new();
        for (bytes, _) in &stream.samples {
            let frame = decoder.planes(bytes).unwrap();
            for label in order {
                let plane = frame
                    .planes
                    .iter()
                    .find(|plane| plane.label == *label)
                    .unwrap();
                hash.update(&plane.samples);
            }
        }
        assert_eq!(hex(hash), digest, "{name}");
    }
}

#[test]
fn intermediates_open_and_every_frame_decodes_alone() {
    let dir = tempfile::tempdir().unwrap();
    for (name, profile) in [
        ("tiny-anim-24.mov", "24-bit"),
        ("tiny-anim-32.mov", "32-bit with alpha"),
        ("tiny-anim-16.mov", "16-bit"),
        ("tiny-png-rgb.mov", ""),
        ("tiny-png.avi", ""),
        ("tiny-ut-uly0.avi", "4:2:0"),
        ("tiny-ut-uly2.mkv", "4:2:2"),
        ("tiny-ut-ulra.avi", "RGB with alpha"),
    ] {
        let clip = Clip::open(&unpacked(dir.path(), name)).unwrap();
        assert_eq!(clip.profile(), profile, "{name}");
        assert_eq!((clip.width, clip.height), (64, 48), "{name}");
        let all = decode(&clip, &clip.order);
        assert_eq!(all.len(), 3, "{name}");
        for (position, &index) in clip.order.iter().enumerate() {
            let alone = decode(&clip, &[index]);
            assert_eq!(alone.len(), 1, "{name} frame {position}");
            assert!(
                alone[0].y == all[position].y && alone[0].u == all[position].u,
                "{name} frame {position}"
            );
        }
    }
}

#[test]
fn low_depth_animation_is_refused_and_damage_does_not_panic() {
    let dir = tempfile::tempdir().unwrap();
    let message = Clip::open(&unpacked(dir.path(), "tiny-anim-gray.mov"))
        .err()
        .unwrap()
        .to_string();
    assert!(
        message.contains("8-bit grayscale Apple Animation"),
        "{message}"
    );
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for name in ["tiny-anim-32.mov", "tiny-png-rgb.mov", "tiny-ut-uly0.avi"] {
        let stream = demuxed(&unpacked(dir.path(), name));
        for _ in 0..40 {
            let mut animation = Animation::new(32, stream.size).unwrap();
            let ut = UtVideo::new(*b"ULY0", &stream.config, stream.size).ok();
            for (bytes, _) in &stream.samples {
                let mut damaged = bytes.clone();
                let at = (next() % damaged.len() as u64) as usize;
                if next() % 2 == 0 {
                    damaged.truncate(at);
                } else {
                    damaged[at] ^= 1 << (next() % 8);
                }
                drop(animation.decode(&damaged));
                drop(png_frame(&damaged));
                if let Some(ut) = &ut {
                    drop(ut.planes(&damaged));
                }
            }
        }
    }
}
