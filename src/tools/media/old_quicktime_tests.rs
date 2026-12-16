use std::fs;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use sha2::Digest as _;

use super::h264::{Clip, Frames};
use super::mp4;
use crate::output::Output;
use crate::spec::{Unsupported, validate};

fn run(name: &str, args: Value) -> anyhow::Result<Output> {
    let found = crate::registry::find(name).unwrap();
    let mut map: Map<String, Value> = args.as_object().cloned().unwrap();
    found.apply_preset(&mut map);
    (found.tool.run)(&validate(found.tool.params, map)?)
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

fn boxed(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = u32::try_from(body.len() + 8)
        .unwrap()
        .to_be_bytes()
        .to_vec();
    out.extend_from_slice(&kind);
    out.extend_from_slice(body);
    out
}

fn compressed_index(source: &Path, target: &Path, method: [u8; 4], damage: bool) {
    let mut bytes = fs::read(source).unwrap();
    let at = bytes
        .windows(4)
        .position(|window| window == b"moov")
        .unwrap()
        - 4;
    let size = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    let moov = bytes[at..at + size].to_vec();
    bytes[at + 4..at + 8].copy_from_slice(b"free");
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    encoder.write_all(&moov).unwrap();
    let mut packed = encoder.finish().unwrap();
    if damage {
        packed.truncate(packed.len() / 2);
    }
    let mut cmvd = u32::try_from(moov.len()).unwrap().to_be_bytes().to_vec();
    cmvd.extend_from_slice(&packed);
    let mut cmov = boxed(*b"dcom", &method);
    cmov.extend(boxed(*b"cmvd", &cmvd));
    bytes.extend(boxed(*b"moov", &boxed(*b"cmov", &cmov)));
    fs::write(target, bytes).unwrap();
}

fn pictures(path: &Path) -> Vec<Vec<u8>> {
    let clip = Clip::open(path).unwrap();
    let wanted: Vec<usize> = (0..clip.pts.len()).collect();
    let jobs = clip.sparse_jobs(&wanted).unwrap();
    clip.run(&jobs, 1, &|_, frames: &mut Frames<'_>| {
        let mut out = Vec::new();
        while let Some((_, picture)) = frames.next()? {
            let mut hash = sha2::Sha256::new();
            hash.update(&picture.y);
            hash.update(&picture.u);
            hash.update(&picture.v);
            out.push(hash.finalize().to_vec());
        }
        Ok(out)
    })
    .unwrap()
    .into_iter()
    .flatten()
    .collect()
}

#[test]
fn a_zlib_compressed_quicktime_index_reads_like_the_plain_one() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["tiny-anim-16.mov", "tiny-anim-24.mov", "tiny-anim-32.mov"] {
        let plain = unpacked(dir.path(), name);
        let packed = dir.path().join(format!("cmov-{name}"));
        compressed_index(&plain, &packed, *b"zlib", false);
        let a = mp4::read(&plain).unwrap();
        let b = mp4::read(&packed).unwrap();
        assert!(a.moov_start.is_some() && b.moov_start.is_none(), "{name}");
        assert_eq!(a.timescale, b.timescale, "{name}");
        assert_eq!(a.tracks.len(), b.tracks.len(), "{name}");
        for (left, right) in a.tracks.iter().zip(&b.tracks) {
            assert_eq!(left.codec, right.codec, "{name}");
            assert_eq!(left.samples.len(), right.samples.len(), "{name}");
            for (x, y) in left.samples.iter().zip(&right.samples) {
                assert_eq!(
                    (x.offset, x.size, x.duration, x.sync),
                    (y.offset, y.size, y.duration, y.sync)
                );
            }
        }
        assert_eq!(pictures(&plain), pictures(&packed), "{name}");
    }
}

#[test]
fn a_compressed_index_is_rewritten_plain_and_never_patched_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let plain = unpacked(dir.path(), "tiny-anim-24.mov");
    let packed = dir.path().join("cmov.mov");
    compressed_index(&plain, &packed, *b"zlib", false);
    let before = fs::read(&packed).unwrap();
    let rotated = run(
        "video-rotate",
        json!({"input": packed.display().to_string(), "rotate": "90", "output": dir.path().join("r.mov").display().to_string()}),
    );
    let error = rotated.unwrap_err();
    assert!(error.downcast_ref::<Unsupported>().is_some(), "{error:#}");
    assert!(error.to_string().contains("video-remux"), "{error}");
    assert!(!dir.path().join("r.mov").exists());
    let out = dir.path().join("plain.mov");
    run(
        "video-remux",
        json!({"input": packed.display().to_string(), "output": out.display().to_string()}),
    )
    .unwrap();
    let rewritten = mp4::read(&out).unwrap();
    assert!(rewritten.moov_start.is_some());
    assert_eq!(pictures(&out), pictures(&plain));
    assert_eq!(fs::read(&packed).unwrap(), before);
}

#[test]
fn a_damaged_or_unknown_compressed_index_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let plain = unpacked(dir.path(), "tiny-anim-24.mov");
    let damaged = dir.path().join("damaged.mov");
    compressed_index(&plain, &damaged, *b"zlib", true);
    let error = mp4::read(&damaged).unwrap_err();
    assert!(error.downcast_ref::<Unsupported>().is_some(), "{error:#}");
    assert!(
        error.to_string().contains("compressed QuickTime index"),
        "{error}"
    );
    let other = dir.path().join("other.mov");
    compressed_index(&plain, &other, *b"adec", false);
    let error = mp4::read(&other).unwrap_err();
    assert!(error.to_string().contains("\"adec\""), "{error}");
}
