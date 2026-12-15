use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};

use super::codecs::{Mpeg4, esds_specific};
use super::demux;
use super::h264::{Clip, Frames, Picture};
use super::media_reader::MediaReader;
use super::mp4::Sample;
use super::mpeg4::{Kind, display_order, unpack};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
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

fn close_to(name: &str, luma: &[u8], reference: &[u8]) {
    assert_eq!(luma.len(), reference.len(), "{name}");
    let largest = luma
        .iter()
        .zip(reference)
        .map(|(decoded, expected)| decoded.abs_diff(*expected))
        .max()
        .unwrap_or(0);
    let squared = luma
        .iter()
        .zip(reference)
        .map(|(decoded, expected)| f64::from(decoded.abs_diff(*expected)).powi(2))
        .sum::<f64>()
        / luma.len() as f64;
    let psnr = 10.0 * (255.0 * 255.0 / squared.max(1e-9)).log10();
    assert!(
        largest <= 3 && psnr >= 45.0,
        "{name}: max {largest}, {psnr:.1} dB"
    );
}

#[test]
fn mpeg4_part2_decodes_in_display_order_from_every_container_and_every_frame_alone() {
    let reference = std::fs::read(fixture("tiny-mpeg4-luma.raw")).unwrap();
    for name in [
        "tiny-mpeg4.mp4",
        "tiny-mpeg4.mov",
        "tiny-mpeg4.mkv",
        "tiny-mpeg4-ipb.avi",
    ] {
        let clip = Clip::open(&fixture(name)).unwrap();
        assert!(
            clip.profile().starts_with("MPEG-4 Part 2"),
            "{name}: {}",
            clip.profile()
        );
        assert_eq!((clip.width, clip.height), (96, 64), "{name}");
        let all = decode(&clip, &clip.order);
        assert_eq!(all.len(), 18, "{name}");
        for (position, picture) in all.iter().enumerate() {
            let expected = &reference[position * 6144..(position + 1) * 6144];
            close_to(&format!("{name} frame {position}"), &picture.y, expected);
        }
        for (position, &index) in clip.order.iter().enumerate() {
            let alone = decode(&clip, &[index]);
            assert_eq!(alone.len(), 1, "{name} frame {position} alone");
            let expected = &reference[position * 6144..(position + 1) * 6144];
            close_to(
                &format!("{name} frame {position} alone"),
                &alone[0].y,
                expected,
            );
        }
    }
}

#[test]
fn a_layer_header_with_too_narrow_a_time_increment_is_repaired() {
    let good = Clip::open(&fixture("tiny-mpeg4.mp4")).unwrap();
    let bad = Clip::open(&fixture("tiny-mpeg4-badvol.mp4")).unwrap();
    let expected: Vec<Vec<u8>> = decode(&good, &good.order)
        .into_iter()
        .map(|picture| picture.y)
        .collect();
    let repaired: Vec<Vec<u8>> = decode(&bad, &bad.order)
        .into_iter()
        .map(|picture| picture.y)
        .collect();
    assert_eq!(repaired.len(), 18);
    assert!(
        repaired == expected,
        "the repaired stream decodes differently"
    );
}

fn samples(path: &Path) -> (Vec<u8>, Vec<Vec<u8>>) {
    let movie = demux::open(path).unwrap();
    let track = movie.tracks.iter().find(|track| track.is_video()).unwrap();
    let config = track
        .node
        .find(&[b"mdia", b"minf", b"stbl", b"stsd"])
        .and_then(|stsd| {
            let at = stsd.payload.windows(4).position(|kind| kind == b"esds")?;
            let size = u32::from_be_bytes(stsd.payload[at - 4..at].try_into().ok()?) as usize;
            esds_specific(stsd.payload.get(at + 4..at - 4 + size)?)
        })
        .unwrap_or_default();
    let mut reader = MediaReader::for_track(path, track).unwrap();
    let mut out = Vec::new();
    for sample in &track.samples {
        let mut bytes = vec![0u8; sample.size as usize];
        reader.seek(SeekFrom::Start(sample.offset)).unwrap();
        reader.read_exact(&mut bytes).unwrap();
        out.push(bytes);
    }
    (config, out)
}

#[test]
fn corrupt_and_truncated_frames_fail_without_panicking() {
    let (config, frames) = samples(&fixture("tiny-mpeg4.mp4"));
    assert!(!config.is_empty());
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for round in 0..200 {
        let mut decoder = Mpeg4::new(&config, None);
        for (index, frame) in frames.iter().enumerate() {
            let mut bytes = frame.clone();
            match round % 3 {
                0 => bytes.truncate((next() as usize) % bytes.len().max(1)),
                1 => {
                    for _ in 0..1 + next() % 16 {
                        let at = (next() as usize) % bytes.len().max(1);
                        if let Some(byte) = bytes.get_mut(at) {
                            *byte = next() as u8;
                        }
                    }
                }
                _ => {
                    let at = (next() as usize) % bytes.len().max(1);
                    bytes.splice(
                        at..at,
                        [0, 0, 1, [0xb6, 0xb3, 0x20, 0x00][(next() % 4) as usize]],
                    );
                }
            }
            drop(decoder.feed(&bytes, index));
        }
        drop(decoder.flush());
    }
}

fn vop(kind: u8, increment: u16, width: usize, coded: bool) -> Vec<u8> {
    let mut bits: Vec<u8> = vec![kind >> 1, kind & 1, 0, 1];
    bits.extend((0..width).rev().map(|bit| ((increment >> bit) & 1) as u8));
    bits.push(1);
    bits.push(u8::from(coded));
    bits.extend([0, 1, 1, 1, 1, 1, 1, 1]);
    let mut out = vec![0, 0, 1, 0xb6];
    out.extend(bits.chunks(8).map(|chunk| {
        chunk
            .iter()
            .chain(std::iter::repeat(&0))
            .take(8)
            .fold(0u8, |byte, bit| (byte << 1) | bit)
    }));
    out
}

#[test]
fn packed_b_frames_are_split_and_their_placeholders_dropped() {
    let width = 5;
    let packed = [
        vop(1, 3, width, true),
        vec![0xaa; 20],
        vop(2, 1, width, true),
    ]
    .concat();
    let heads = vec![
        vop(0, 0, width, true),
        packed.clone(),
        vop(2, 2, width, true),
        vop(1, 3, width, false),
        vop(1, 6, width, true),
    ];
    let samples: Vec<Sample> = heads
        .iter()
        .enumerate()
        .map(|(index, head)| Sample {
            offset: index as u64 * 1000,
            size: head.len() as u32,
            duration: 1,
            cts: 0,
            sync: index == 0,
        })
        .collect();
    let unpacked = unpack(&samples, &heads, width).unwrap();
    assert_eq!(unpacked.len(), 5);
    assert_eq!(unpacked[1].offset, 1000);
    assert_eq!(
        unpacked[2].offset,
        1000 + packed.len() as u64 - vop(2, 1, width, true).len() as u64
    );
    assert_eq!(unpacked[4].offset, 4000);
    assert!(unpack(&samples[..1], &heads[..1], width).is_none());
}

#[test]
fn display_order_puts_b_frames_before_their_anchor() {
    use Kind::{Bidirectional as B, Intra as I, Predicted as P};
    assert_eq!(
        display_order(&[I, P, B, B, P, B, B]),
        vec![0, 3, 1, 2, 6, 4, 5]
    );
    assert_eq!(display_order(&[I, P, P]), vec![0, 1, 2]);
}

#[test]
fn an_xvid_avi_with_mp3_sound_decodes_every_frame() {
    let clip = Clip::open(&fixture("tiny-mpeg4.avi")).unwrap();
    assert!(
        clip.profile().starts_with("MPEG-4 Part 2"),
        "{}",
        clip.profile()
    );
    assert_eq!(decode(&clip, &clip.order).len(), 20);
}
