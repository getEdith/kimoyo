use std::fs;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use sha2::Digest as _;

use super::h264::{Clip, Frames};
use super::lossless::{Animation, animation_palette};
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
    let target = dir.path().join("r.mov");
    let rotated = run(
        "video-rotate",
        json!({"input": packed.display().to_string(), "rotate": "90", "output": target.display().to_string()}),
    )
    .unwrap();
    assert_eq!(rotated.data["rotation"], json!(90));
    let turned = mp4::read(&target).unwrap();
    assert!(turned.moov_start.is_some());
    assert_eq!(turned.tracks[0].rotation(), 90);
    let source = mp4::read(&plain).unwrap();
    let stored = |path: &Path, movie: &mp4::Movie| -> Vec<Vec<u8>> {
        let data = fs::read(path).unwrap();
        movie.tracks[0]
            .samples
            .iter()
            .map(|sample| data[sample.offset as usize..][..sample.size as usize].to_vec())
            .collect()
    };
    assert_eq!(stored(&target, &turned), stored(&plain, &source));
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

const LOW_DEPTH: &[(&str, &[&str])] = &[
    (
        "tiny-rle-d2-c-1-w64.mov",
        &[
            "01b6dbc7edb70b2a2110231daff8238bde3fa391376b220f8b38f2c62edcacff",
            "79390ec5c959908beb64a459f1ffe18f99ac0e91a4399a327a6f1e18d255673a",
        ],
    ),
    (
        "tiny-rle-d4-c-1-w64.mov",
        &[
            "7eaeccaa651a93a286088fa8390c5ea10a8a2da58c2a82c748aff7e4571504d6",
            "81ed36e419bd067246c3dcf08d05777fe4af00e1f6d34500465688d300c0567c",
        ],
    ),
    (
        "tiny-rle-d4-c-1-w60.mov",
        &[
            "d93a6b2718644ed5d66c55d30744d660bfc07bb78e6ccadb7cc97baa4968a2e8",
            "b42cbbdbd134147b87c2e4a0889f985d906d887bb4c690552c5b1525c04e583b",
        ],
    ),
    (
        "tiny-rle-d8-c-1-w64.mov",
        &[
            "5573aa2c08c254b990abaa3d324d75536a02ccd164c140deb0b5e52599cf1793",
            "64e6f219288bb9436588ad00697dfbb84a27db26f46307bc56076a18dfe81017",
        ],
    ),
    (
        "tiny-rle-d34-c34-w64.mov",
        &[
            "c649b2a3f2d65e81b9fa4a47128b792ed0f67f2c1faaa37f64592ad16e173c52",
            "ec1391c92c7ef7052ad9539f4aaffe438ae290cb82a5e9a4cc466d77dac385c1",
        ],
    ),
    (
        "tiny-rle-d36-c36-w64.mov",
        &[
            "df76de098aaa2925dba1d33f4ac756bf318044824051dd5d57ff771fe2e43238",
            "26492c6e70af0621cf59a3624e4af49d966a7cb95c5dcd8ce8226211ffba6e2c",
        ],
    ),
    (
        "tiny-rle-d40-c40-w64.mov",
        &[
            "3c72028b327d151d7dddd0e70d7e2b32b2fde0840c886241ee99e8526c9b270e",
            "b75eced3ade85fcc5d9aec22b360d209ffef50754af888b8f3e9f0339db75f09",
        ],
    ),
    (
        "tiny-rle-d8-c8-w64.mov",
        &[
            "5573aa2c08c254b990abaa3d324d75536a02ccd164c140deb0b5e52599cf1793",
            "64e6f219288bb9436588ad00697dfbb84a27db26f46307bc56076a18dfe81017",
        ],
    ),
    (
        "tiny-rle-d4-c4-w64.mov",
        &[
            "7eaeccaa651a93a286088fa8390c5ea10a8a2da58c2a82c748aff7e4571504d6",
            "81ed36e419bd067246c3dcf08d05777fe4af00e1f6d34500465688d300c0567c",
        ],
    ),
    (
        "tiny-rle-d8-embedded.mov",
        &[
            "67e780b9cff89c1789421e5e7bbbf84f5d96368e389ea403cd482a9787150f43",
            "6edb75faf3166b1e5de7f6b3c07df14ef81bbeddba8cdea99504fc33c1d8836a",
        ],
    ),
    (
        "tiny-rle-d36-embedded.mov",
        &[
            "86b15d11d1322a8f54f52ca59f77b51cd7b0a60e66978222efbc7f74ff0bd9d4",
            "a1aefe0951031bc879ada0b80526732e54d3fdee705d33ef70ab754d72a7cc10",
        ],
    ),
    (
        "tiny-rle-d1-w64.mov",
        &[
            "d039d8f01096bd4bc4119f172a57d5e55be766cf22833f6b5f42fb34163aaf2c",
            "3dadb37aaf12570ffed47a94398ef093c1c6301975a1cbb9f4ce00b0e4dd4aa1",
        ],
    ),
    (
        "tiny-rle-d1-w50.mov",
        &[
            "6925688d0038fe64f0baee07dfe7232756ebeff96185749ea0827c3756f68e70",
            "e17485320827fbe1321edf83697b047f4c2aeaf393aa3ae3cc78480a49b7f3c2",
        ],
    ),
    (
        "tiny-rle-d33-w64.mov",
        &[
            "d039d8f01096bd4bc4119f172a57d5e55be766cf22833f6b5f42fb34163aaf2c",
            "3dadb37aaf12570ffed47a94398ef093c1c6301975a1cbb9f4ce00b0e4dd4aa1",
        ],
    ),
    (
        "tiny-anim-gray.mov",
        &["eafcd59e1d415be85d758c195b1d91438fea2a86748b27f53e01ebabc9b1f2f4"],
    ),
];

fn rgb_hashes(path: &Path) -> Vec<String> {
    let movie = mp4::read(path).unwrap();
    let track = movie.tracks.iter().find(|track| track.is_video()).unwrap();
    let stsd = track
        .node
        .find(&[b"mdia", b"minf", b"stbl", b"stsd"])
        .unwrap();
    let mut animation = Animation::new(
        super::h264::animation_depth(track),
        super::h264::coded_or_display(track),
        animation_palette(&stsd.payload[16..]),
    )
    .unwrap();
    let bytes = fs::read(path).unwrap();
    track
        .samples
        .iter()
        .map(|sample| {
            let start = usize::try_from(sample.offset).unwrap();
            animation
                .decode(&bytes[start..start + sample.size as usize])
                .unwrap();
            let [r, g, b] = animation.rgb();
            let mut frame = Vec::with_capacity(r.len() * 3);
            for at in 0..r.len() {
                frame.extend_from_slice(&[r[at] as u8, g[at] as u8, b[at] as u8]);
            }
            data_encoding::HEXLOWER.encode(&sha2::Sha256::digest(&frame))
        })
        .collect()
}

#[test]
fn paletted_grayscale_and_one_bit_animation_decode_exactly_like_the_reference() {
    let dir = tempfile::tempdir().unwrap();
    for (name, expected) in LOW_DEPTH {
        let path = unpacked(dir.path(), name);
        assert_eq!(rgb_hashes(&path), *expected, "{name}");
    }
}

#[test]
fn low_depth_animation_plays_through_the_decoder() {
    let dir = tempfile::tempdir().unwrap();
    for (name, expected) in LOW_DEPTH {
        let path = unpacked(dir.path(), name);
        let clip = Clip::open(&path).unwrap();
        assert_eq!(pictures(&path).len(), expected.len(), "{name}");
        let profile = clip.profile();
        let depth = super::h264::animation_depth(clip.video());
        let wanted = match depth {
            1 => "1-bit black and white".to_owned(),
            33..=40 => format!("{}-bit grayscale", depth - 32),
            _ => format!("{depth}-bit paletted"),
        };
        assert_eq!(profile, wanted, "{name}");
    }
}

#[test]
fn an_undefined_animation_depth_is_refused_by_name() {
    let error = Animation::new(12, (64, 16), Vec::new())
        .err()
        .unwrap()
        .to_string();
    assert!(error.contains("12-bit Apple Animation"), "{error}");
}

fn wav_samples(path: &Path) -> (u32, Vec<i16>) {
    let bytes = fs::read(path).unwrap();
    let rate = u32::from_le_bytes(bytes[24..28].try_into().unwrap());
    let data = bytes
        .windows(4)
        .position(|window| window == b"data")
        .unwrap();
    let length = u32::from_le_bytes(bytes[data + 4..data + 8].try_into().unwrap()) as usize;
    let samples = bytes[data + 8..data + 8 + length]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| i16::from_le_bytes(*pair))
        .collect();
    (rate, samples)
}

#[test]
fn eight_bit_quicktime_sound_decodes_every_sample() {
    let dir = tempfile::tempdir().unwrap();
    let movie = unpacked(dir.path(), "tiny-qt-raw8.mov");
    let wav = dir.path().join("sound.wav");
    run(
        "extract-audio",
        json!({"input": movie.display().to_string(), "format": "wav", "output": wav.display().to_string()}),
    )
    .unwrap();
    let (rate, samples) = wav_samples(&wav);
    assert_eq!(rate, 22_254);
    let expected: Vec<i16> = (0..11_127)
        .map(|index: i32| {
            let value = (128 + (100.0 * (f64::from(index) * 0.05).sin()) as i32) & 255;
            ((value - 128) * 256) as i16
        })
        .collect();
    assert!(samples == expected, "{} samples", samples.len());
}

#[test]
fn old_quicktime_sound_is_reencoded_for_mp4_or_named_when_it_cannot_be() {
    let dir = tempfile::tempdir().unwrap();
    let movie = unpacked(dir.path(), "tiny-qt-raw8.mov");
    let out = dir.path().join("with-sound.mp4");
    let converted = run(
        "video-converter",
        json!({"input": movie.display().to_string(), "output": out.display().to_string()}),
    )
    .unwrap();
    assert_eq!(converted.data["audio"], "re-encoded");
    let written = mp4::read(&out).unwrap();
    let sound = written
        .tracks
        .iter()
        .find(|track| track.is_audio())
        .unwrap();
    assert_eq!(&sound.codec, b"mp4a");
    let kept = dir.path().join("with-sound.mov");
    let copied = run(
        "video-converter",
        json!({"input": movie.display().to_string(), "output": kept.display().to_string()}),
    )
    .unwrap();
    assert_eq!(copied.data["audio"], "copied");
    let mace = unpacked(dir.path(), "tiny-qt-mace.mov");
    let error = run(
        "video-converter",
        json!({"input": mace.display().to_string(), "output": dir.path().join("mace.mp4").display().to_string()}),
    )
    .unwrap_err()
    .to_string();
    assert!(
        error.contains("MACE 6:1") && error.contains("`audio` to drop"),
        "{error}"
    );
}
