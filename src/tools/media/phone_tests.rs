use std::io::Read as _;
use std::path::{Path, PathBuf};

use sha2::Digest as _;

use super::decode::Source;
use super::h264::{Clip, Frames, Picture};

const AMR_PCM: &str = "f3ed4c1f14f5dea1c91c803227114cc9ac7a9290cc5b25922c7546e2c80be7b1";
const LUMA: usize = 128 * 96;

fn packed(name: &str) -> Vec<u8> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(format!("{name}.gz"));
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(std::fs::File::open(source).unwrap())
        .read_to_end(&mut out)
        .unwrap();
    out
}

fn unpacked(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, packed(name)).unwrap();
    path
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
        largest <= 2 && psnr >= 45.0,
        "{name}: max {largest}, {psnr:.1} dB"
    );
}

fn pcm_digest(path: &Path) -> (u32, usize, usize, String) {
    let mut source = Source::open(path).unwrap();
    let mut hash = sha2::Sha256::new();
    let mut count = 0;
    while let Some(block) = source.next_block().unwrap() {
        for sample in block {
            hash.update(((sample * 32_768.0).round() as i16).to_le_bytes());
            count += 1;
        }
    }
    (
        source.rate,
        source.channels,
        count,
        data_encoding::HEXLOWER.encode(&hash.finalize()),
    )
}

#[test]
fn h263_from_a_phone_3gp_stays_within_the_reference_decoder() {
    let dir = tempfile::tempdir().unwrap();
    let reference = packed("tiny-h263-luma.raw");
    let clip = Clip::open(&unpacked(dir.path(), "tiny-h263-amr.3gp")).unwrap();
    assert_eq!(clip.profile(), "H.263");
    assert_eq!((clip.width, clip.height), (128, 96));
    let all = decode(&clip, &clip.order);
    assert_eq!(all.len(), reference.len() / LUMA);
    for (position, picture) in all.iter().enumerate() {
        let expected = &reference[position * LUMA..(position + 1) * LUMA];
        close_to(&format!("frame {position}"), &picture.y, expected);
    }
    for (position, &index) in clip.order.iter().enumerate() {
        let alone = decode(&clip, &[index]);
        assert_eq!(alone.len(), 1, "frame {position} alone");
        let expected = &reference[position * LUMA..(position + 1) * LUMA];
        close_to(&format!("frame {position} alone"), &alone[0].y, expected);
    }
}

#[test]
fn amr_nb_decodes_the_same_samples_from_3gp_and_amr_files() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["tiny-amr.amr", "tiny-h263-amr.3gp"] {
        let (rate, channels, count, digest) = pcm_digest(&unpacked(dir.path(), name));
        assert_eq!((rate, channels), (8_000, 1), "{name}");
        assert_eq!(count, 70 * 160, "{name}");
        assert_eq!(digest, AMR_PCM, "{name}");
    }
}

#[test]
fn amr_wb_and_h263_plus_are_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["tiny-amr-wb.awb", "tiny-h263-amrwb.3gp"] {
        let message = Source::open(&unpacked(dir.path(), name))
            .err()
            .unwrap()
            .to_string();
        assert!(message.contains("AMR-WB"), "{name}: {message}");
    }
    let wideband = Clip::open(&unpacked(dir.path(), "tiny-h263-amrwb.3gp")).unwrap();
    assert_eq!(decode(&wideband, &wideband.order).len(), 4);
    let message = Clip::open(&unpacked(dir.path(), "tiny-h263plus.mov"))
        .err()
        .unwrap()
        .to_string();
    assert!(message.contains("H.263+"), "{message}");
}

#[test]
fn damaged_amr_files_decode_what_is_left_without_panicking() {
    let dir = tempfile::tempdir().unwrap();
    let whole = packed("tiny-amr.amr");
    let cut = dir.path().join("cut.amr");
    std::fs::write(&cut, &whole[..whole.len() / 2]).unwrap();
    let (_, _, count, _) = pcm_digest(&cut);
    assert!(count > 0 && count < 70 * 160, "{count}");
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    for _ in 0..200 {
        let mut damaged = whole.clone();
        for _ in 0..4 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let at = 6 + (state % (whole.len() as u64 - 6)) as usize;
            damaged[at] = (state >> 32) as u8;
        }
        let path = dir.path().join("damaged.amr");
        std::fs::write(&path, &damaged).unwrap();
        if let Ok(mut source) = Source::open(&path) {
            while let Ok(Some(_)) = source.next_block() {}
        }
    }
}
