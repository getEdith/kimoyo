use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};

use sha2::Digest as _;

use super::codecs::{Theora, theora_keyframe};
use super::h264::{Clip, Frames, Picture};

const DIGEST_420: &str = "cac3b0ab8f700f12d95240456b34b7bb25bbccd407165f8cca81c43d08b6a520";

const FIXTURES: [(&str, &str, (usize, usize), &str); 6] = [
    ("tiny-theora-420.ogv", "4:2:0", (64, 48), DIGEST_420),
    ("tiny-theora-420.mkv", "4:2:0", (64, 48), DIGEST_420),
    ("tiny-theora-vorbis.ogg", "4:2:0", (64, 48), DIGEST_420),
    (
        "tiny-theora-422.ogv",
        "4:2:2",
        (64, 48),
        "bc8e29a74da91c1b07c5b2957041b1b1f87dd6e343c5e4c25871624c07c1dcd5",
    ),
    (
        "tiny-theora-444.ogv",
        "4:4:4",
        (64, 48),
        "e1202d72dffabd65fc757fb969923d4363054b58fb36fa97e11e0bab395ee3a4",
    ),
    (
        "tiny-theora-offset.ogv",
        "4:2:0",
        (53, 37),
        "091fb5fea4a4c7c46fe9c453b4640a702371aeb032586bd210d2adda604c8fab",
    ),
];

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

fn video_samples(path: &Path) -> (Vec<u8>, Vec<(Vec<u8>, bool)>) {
    let movie = super::demux::open(path).unwrap();
    let track = movie.tracks.iter().find(|track| track.is_video()).unwrap();
    let mut reader = super::media_reader::MediaReader::for_track(path, track).unwrap();
    let samples = track
        .samples
        .iter()
        .map(|sample| {
            reader.seek(SeekFrom::Start(sample.offset)).unwrap();
            let mut bytes = vec![0u8; sample.size as usize];
            reader.read_exact(&mut bytes).unwrap();
            (bytes, sample.sync)
        })
        .collect();
    (super::h264::global_config(track), samples)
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
fn theora_decodes_exactly_like_the_reference_from_ogg_and_mkv() {
    let dir = tempfile::tempdir().unwrap();
    for (name, _, size, digest) in FIXTURES {
        let path = unpacked(dir.path(), name);
        let (config, samples) = video_samples(&path);
        let mut decoder = Theora::new(&config).unwrap();
        let mut hash = sha2::Sha256::new();
        for (bytes, _) in samples.iter().filter(|(bytes, _)| !bytes.is_empty()) {
            let planes = decoder.planes(bytes).unwrap();
            assert_eq!((planes[0].1, planes[0].2), size, "{name}");
            for (data, _, _) in &planes {
                hash.update(data);
            }
        }
        assert_eq!(
            data_encoding::HEXLOWER.encode(&hash.finalize()),
            digest,
            "{name}"
        );
    }
}

#[test]
fn theora_opens_with_its_keyframes_duplicates_and_sound() {
    let dir = tempfile::tempdir().unwrap();
    for (name, profile, size, _) in FIXTURES {
        let path = unpacked(dir.path(), name);
        let clip = Clip::open(&path).unwrap();
        assert_eq!(clip.profile(), profile, "{name}");
        assert_eq!((clip.width, clip.height), size, "{name}");
        let (_, samples) = video_samples(&path);
        let marked: Vec<bool> = samples.iter().map(|(_, sync)| *sync).collect();
        let read: Vec<bool> = samples
            .iter()
            .map(|(bytes, _)| theora_keyframe(bytes))
            .collect();
        assert_eq!(marked, read, "{name}");
        assert_eq!(decode_all(&path).len(), samples.len(), "{name}");
    }
    let path = unpacked(dir.path(), "tiny-theora-420.ogv");
    let (_, samples) = video_samples(&path);
    let sizes: Vec<bool> = samples.iter().map(|(bytes, _)| bytes.is_empty()).collect();
    assert_eq!(
        sizes,
        [false, false, false, true, false, false, false, false, false]
    );
    let pictures = decode_all(&path);
    let (repeated, original) = (&pictures[3].1, &pictures[2].1);
    assert!(repeated.y == original.y && repeated.u == original.u && repeated.v == original.v);
    let movie = super::demux::open(&unpacked(dir.path(), "tiny-theora-vorbis.ogg")).unwrap();
    let sound = movie.tracks.iter().find(|track| track.is_audio()).unwrap();
    assert_eq!(&sound.codec, b"vorb");
    assert_eq!(sound.sample_rate, Some(44_100));
    assert!(sound.scattered.is_some() && !sound.samples.is_empty());
}

#[test]
fn damaged_or_cut_ogg_pages_are_skipped_without_losing_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let whole = packed("tiny-theora-420.ogv");
    let complete = super::ogg_movie::scan(&unpacked(dir.path(), "tiny-theora-420.ogv")).unwrap();
    assert_eq!(complete.damaged, 0);
    let mut flipped = whole.clone();
    flipped[whole.len() / 2] ^= 0x10;
    let path = dir.path().join("flipped.ogv");
    std::fs::write(&path, &flipped).unwrap();
    let scan = super::ogg_movie::scan(&path).unwrap();
    assert_eq!(scan.damaged, 1);
    let (_, kept) = video_samples(&path);
    assert!(!kept.is_empty() && kept.len() < 9, "{}", kept.len());
    drop(Clip::open(&path).map(|_| decode_all(&path)));
    let cut = dir.path().join("cut.ogv");
    std::fs::write(&cut, &whole[..whole.len() - 20]).unwrap();
    let (_, kept) = video_samples(&cut);
    assert!(!kept.is_empty() && kept.len() < 9, "{}", kept.len());
    assert_eq!(decode_all(&cut).len(), kept.len());
}

#[test]
fn xiph_lacing_round_trips_the_three_headers() {
    let headers = vec![vec![1u8; 300], vec![2u8; 4], vec![3u8; 600]];
    let laced = super::ogg_movie::xiph_laced(&headers);
    assert_eq!(&laced[..5], &[2, 255, 45, 4, 1]);
    assert_eq!(super::ogg_movie::xiph_unlaced(&laced).unwrap(), headers);
    assert!(super::ogg_movie::xiph_unlaced(&laced[..100]).is_none());
}
