use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use sha2::Digest as _;

use super::h264::{Clip, Frames};
use super::mp4;
use super::retro::Decoder;
use crate::output::Output;
use crate::spec::validate;

const VIDEO: &[(&str, &[&str])] = &[
    (
        "tiny-cvid-rgb.avi",
        &[
            "f0619d1333c442ea7ec1d58f6b318d12ae669634b8481340debd90c60d4faa60",
            "f0619d1333c442ea7ec1d58f6b318d12ae669634b8481340debd90c60d4faa60",
            "7ef8643b108fb759192d93a2c688c953a0ea01481c83c80c845536571e95fdcd",
            "7ef8643b108fb759192d93a2c688c953a0ea01481c83c80c845536571e95fdcd",
            "7c20dff8bf96cfd5c93bacf99127b17299e9d378ef40c1da1f05e65e4fe48877",
            "7c20dff8bf96cfd5c93bacf99127b17299e9d378ef40c1da1f05e65e4fe48877",
            "8c7f9eea75c864d1f968b5234c2f7a63a34f3460b8089070ab2da9d0d7f1bda1",
            "d78e13e96a245a830986bb8d5ea214f486c3320971a8686fd9ba5a85e859c98a",
            "5789b692d421dc7e8001420f771d60c4dad27ab442c59d470ebd308a57260866",
            "d4eeafda7e8b48cc22fba2130fa8ed476bdb2c108deca89e7b1a729e3624341e",
            "56c616dd8ee23f67b5c3fcc84e4e9d85ad73a7a0c1d9565a8dc1779dee8dbcbd",
            "29dd5d2ec059c25aa70f18cf59b2453037e54c66c724b737f81aab4ec0a03d8d",
        ],
    ),
    (
        "tiny-cvid-gray.avi",
        &[
            "eafcd59e1d415be85d758c195b1d91438fea2a86748b27f53e01ebabc9b1f2f4",
            "eafcd59e1d415be85d758c195b1d91438fea2a86748b27f53e01ebabc9b1f2f4",
            "21e027b885022573a6405c3d8b5b45c1b08f0ed2dcf9e0accf78475daab6dfa6",
            "21e027b885022573a6405c3d8b5b45c1b08f0ed2dcf9e0accf78475daab6dfa6",
            "21e027b885022573a6405c3d8b5b45c1b08f0ed2dcf9e0accf78475daab6dfa6",
            "21e027b885022573a6405c3d8b5b45c1b08f0ed2dcf9e0accf78475daab6dfa6",
            "edc98a35188118ce42a6dbbb3f1363df13be5d22a4930664297dcf6198d27a8c",
            "d7bc5006f3ce365f42119ead3c842480cd33303b0d9a987ecbfbc35fecf3954c",
            "95253fbfb1ac2b7933f41c7df354bb4987785410ae85b6f165aab77622a53016",
            "738b5dd05c2494939dcab5c84a5d966305655a6e816021be83ca5dfb0083c464",
            "3167a4521b925d8c5ee935d3e4a9468daa154d53be69e19bdf24c78bb51d568b",
            "7937e38bc563eb8a252e30499dfa8c9a6cd6f3932619df525319b9f25627de22",
        ],
    ),
    (
        "tiny-cvid.mov",
        &[
            "f0619d1333c442ea7ec1d58f6b318d12ae669634b8481340debd90c60d4faa60",
            "f0619d1333c442ea7ec1d58f6b318d12ae669634b8481340debd90c60d4faa60",
            "7ef8643b108fb759192d93a2c688c953a0ea01481c83c80c845536571e95fdcd",
            "7ef8643b108fb759192d93a2c688c953a0ea01481c83c80c845536571e95fdcd",
            "7c20dff8bf96cfd5c93bacf99127b17299e9d378ef40c1da1f05e65e4fe48877",
            "7c20dff8bf96cfd5c93bacf99127b17299e9d378ef40c1da1f05e65e4fe48877",
            "8c7f9eea75c864d1f968b5234c2f7a63a34f3460b8089070ab2da9d0d7f1bda1",
            "d78e13e96a245a830986bb8d5ea214f486c3320971a8686fd9ba5a85e859c98a",
            "5789b692d421dc7e8001420f771d60c4dad27ab442c59d470ebd308a57260866",
            "d4eeafda7e8b48cc22fba2130fa8ed476bdb2c108deca89e7b1a729e3624341e",
            "56c616dd8ee23f67b5c3fcc84e4e9d85ad73a7a0c1d9565a8dc1779dee8dbcbd",
            "29dd5d2ec059c25aa70f18cf59b2453037e54c66c724b737f81aab4ec0a03d8d",
        ],
    ),
    (
        "tiny-cram16.avi",
        &[
            "1da2cfc07b994eb5a4cdb0f99c298c0df9a24e858818dcb00edb76578b9ad661",
            "1da2cfc07b994eb5a4cdb0f99c298c0df9a24e858818dcb00edb76578b9ad661",
            "76c4ddbdfa884b7a9c3c6dfe91ba70e276418bf2edda206526bb522df76dda64",
            "76c4ddbdfa884b7a9c3c6dfe91ba70e276418bf2edda206526bb522df76dda64",
            "ae54e60e178277e34bde65abb3d82bdf3058e1e4a973436518dd2bc5693b2493",
            "ae54e60e178277e34bde65abb3d82bdf3058e1e4a973436518dd2bc5693b2493",
            "96aa471315d6a07f603ae5137eb00fb586de1b0e44891c9d8f4da7b36e201517",
            "96aa471315d6a07f603ae5137eb00fb586de1b0e44891c9d8f4da7b36e201517",
            "96aa471315d6a07f603ae5137eb00fb586de1b0e44891c9d8f4da7b36e201517",
            "4c20dc8204ad0d05e2b39e36755d5f593556f7f2968c0533185ec06df7f62620",
            "e018987b6d7313da2fddc70c73035b54337025a4d9af4ba6b59d81725248acce",
            "520766a79a799d841b8f58d2b3d9f8d01c760d10049e0b9a85cbe4a20805e659",
        ],
    ),
    (
        "tiny-rle8.avi",
        &[
            "d526de896827fa97dde682a5d6b60626b1e8fcc06a768bbf12204b0559e05017",
            "d526de896827fa97dde682a5d6b60626b1e8fcc06a768bbf12204b0559e05017",
            "300f9db916ef840dfaa5d5d9ee0492e0fb84a82c34a8710de0fcddfb2024d2c3",
            "300f9db916ef840dfaa5d5d9ee0492e0fb84a82c34a8710de0fcddfb2024d2c3",
            "9b589e80a40f2e73bd41ecb9e43913773f494b0b5ee7cb643ee680b8b8a80a2a",
            "9b589e80a40f2e73bd41ecb9e43913773f494b0b5ee7cb643ee680b8b8a80a2a",
            "4507018c1dea8a4e41aafca7bfed1df069cb5474c8c08333f58d97ca0dd1f739",
            "2e9a64c7c52280cba4ad31e958cafee4890eaec35497df1a2342cc0b143942cd",
            "93ef552c80836912d60c144ef790cbb966a8b0604ded5a0ec2d7a746714317b6",
            "4808da7fb1e8966fc9f64fac2e5ba94c5ba32ffc5cfd65eb438badd96d3beeec",
            "ab9b9bbef3ca0ac58b9ef6ef8cb1b9ffaf29c27dffcf563eecffacee8491bfd9",
            "2782c844abed419fd559b70fea7d8245ea0f682b5dee00d650ed2851f7fa6617",
        ],
    ),
    (
        "tiny-cvid-pal.avi",
        &[
            "f0dd00eb363304c6a87a5e391bdf1da561a3a5626bec2363d072cf07d426c911",
            "f0dd00eb363304c6a87a5e391bdf1da561a3a5626bec2363d072cf07d426c911",
            "3afccadf9b51e86270c607e58537836a2910db72e77f4faa9d3cab12c32cf29e",
            "3afccadf9b51e86270c607e58537836a2910db72e77f4faa9d3cab12c32cf29e",
            "3afccadf9b51e86270c607e58537836a2910db72e77f4faa9d3cab12c32cf29e",
            "3afccadf9b51e86270c607e58537836a2910db72e77f4faa9d3cab12c32cf29e",
            "19f142335ccc733c46d3f49f07d9a09f1adfc012df295bd3f7e901a3a08ae20b",
            "601b7c791d174b147722ef7463b101494e61276c4fcc27212ff83e8d8fbc21f8",
            "55afbdfd1f61fa3ead25662de37afbed4f5fefd8830363dbe82fc32fe853f1ce",
            "8f746528183a2df8e29549d81747a04909009dbb11a0ff8a3a5b2346250ea662",
            "3b464a21826fa7ee81aa09e31ed201f3bde0138374385d53d510f7e0322e9831",
            "286562e3d1089d139650fb5845da8d9b91c79b71c46d7d030680fcf7e547b755",
        ],
    ),
    (
        "tiny-cram8.avi",
        &[
            "698c31ea3e034daffb6451a2dc22e3a10c377f9740cab2eaa2d4b96425dbbd42",
            "f1ca4265276076f42c76f5497d3be455619016606c51440cea6803b396b8bed8",
        ],
    ),
    (
        "tiny-rle4.avi",
        &[
            "129da6371ff0f9b01573ae5e34c773b2c8ad3d6b74b43db0e31c89f9816da648",
            "83dcd9368fac0d31949ba770bfda0305896a7e4249be8ef1bbeaad47e131e3a9",
        ],
    ),
];

const AUDIO: &[(&str, usize, &str)] = &[
    (
        "tiny-ima4.mov",
        22050,
        "a5f3fff0d5d7a5d99d010e66e5ad0dd178dfe8415582987864b61c9a89b1692e",
    ),
    (
        "tiny-alaw.mov",
        11025,
        "444ac86dc1c642bd2e9232b331fc66337798cdd21cf1c134d358edb6db33bceb",
    ),
    (
        "tiny-ulaw.mov",
        11025,
        "c68ec51f5dec41b0bf81f08db11ea5f8c1142c09890b47d3593ba3ec046fac30",
    ),
    (
        "tiny-cvid-u8.avi",
        11025,
        "77d68b472eb0fb57f8731207f598504d798461bc0f69c331a823acb3202cc205",
    ),
];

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

fn samples(path: &Path) -> (mp4::Track, Vec<Vec<u8>>) {
    let movie = super::demux::open(path).unwrap();
    let track = movie.tracks.into_iter().find(mp4::Track::is_video).unwrap();
    let bytes = fs::read(path).unwrap();
    let data = track
        .samples
        .iter()
        .map(|sample| {
            let start = usize::try_from(sample.offset).unwrap();
            bytes[start..start + sample.size as usize].to_vec()
        })
        .collect();
    (track, data)
}

fn decoder(track: &mp4::Track) -> Decoder {
    Decoder::new(
        track.codec,
        super::h264::coded_or_display(track),
        super::h264::retro_bitmap(track),
    )
}

#[test]
fn cinepak_ms_video_1_and_ms_rle_decode_exactly_like_the_reference() {
    let dir = tempfile::tempdir().unwrap();
    for (name, expected) in VIDEO {
        let (track, data) = samples(&unpacked(dir.path(), name));
        let mut decoder = decoder(&track);
        let mut hashes = Vec::new();
        for sample in data.iter().filter(|sample| !sample.is_empty()) {
            if decoder.decode(sample) {
                hashes.push(data_encoding::HEXLOWER.encode(&sha2::Sha256::digest(decoder.rgb())));
            }
        }
        assert_eq!(hashes, *expected, "{name}");
    }
}

#[test]
fn every_fixture_plays_through_the_decoder_with_its_name() {
    let dir = tempfile::tempdir().unwrap();
    for (name, expected) in VIDEO {
        let path = unpacked(dir.path(), name);
        let clip = Clip::open(&path).unwrap();
        let wanted = match &clip.video().codec {
            b"cvid" => "Cinepak",
            b"cram" => "Microsoft Video 1",
            _ => "Microsoft RLE",
        };
        assert_eq!(mp4::codec_name(clip.video().codec), wanted, "{name}");
        let frames: Vec<usize> = (0..clip.pts.len()).collect();
        let jobs = clip.sparse_jobs(&frames).unwrap();
        let pictures: usize = clip
            .run(&jobs, 1, &|_, frames: &mut Frames<'_>| {
                let mut count = 0;
                while frames.next()?.is_some() {
                    count += 1;
                }
                Ok(count)
            })
            .unwrap()
            .into_iter()
            .sum();
        assert_eq!(pictures, expected.len(), "{name}");
    }
}

fn wav_samples(path: &Path) -> Vec<u8> {
    let bytes = fs::read(path).unwrap();
    let data = bytes
        .windows(4)
        .position(|window| window == b"data")
        .unwrap();
    let length = u32::from_le_bytes(bytes[data + 4..data + 8].try_into().unwrap()) as usize;
    bytes[data + 8..data + 8 + length].to_vec()
}

#[test]
fn ima4_a_law_mu_law_and_eight_bit_avi_sound_decode_every_sample() {
    let dir = tempfile::tempdir().unwrap();
    for (name, count, digest) in AUDIO {
        let input = unpacked(dir.path(), name);
        let wav = dir.path().join(format!("{name}.wav"));
        run(
            "extract-audio",
            json!({"input": input.display().to_string(), "format": "wav", "output": wav.display().to_string()}),
        )
        .unwrap();
        let samples = wav_samples(&wav);
        assert_eq!(samples.len() / 2, *count, "{name}");
        assert_eq!(
            data_encoding::HEXLOWER.encode(&sha2::Sha256::digest(&samples)),
            *digest,
            "{name}"
        );
    }
    let input = unpacked(dir.path(), "tiny-ima4.mov");
    let out = dir.path().join("ima4.m4a");
    let converted = run(
        "video-converter",
        json!({"input": unpacked(dir.path(), "tiny-cvid.mov").display().to_string(), "output": dir.path().join("plain.mp4").display().to_string()}),
    )
    .unwrap();
    assert_eq!(converted.data["frames"], 12);
    let extracted = run(
        "extract-audio",
        json!({"input": input.display().to_string(), "format": "m4a", "output": out.display().to_string()}),
    )
    .unwrap();
    assert_ne!(extracted.files.len(), 0);
}

#[test]
fn damaged_frames_never_panic() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for (name, _) in VIDEO {
        let (track, data) = samples(&unpacked(dir.path(), name));
        for _ in 0..20 {
            let mut decoder = decoder(&track);
            for sample in &data {
                let mut damaged = sample.clone();
                if damaged.is_empty() {
                    continue;
                }
                let at = (next() % damaged.len() as u64) as usize;
                if next() % 2 == 0 {
                    damaged.truncate(at);
                } else {
                    damaged[at] ^= 1 << (next() % 8);
                }
                decoder.decode(&damaged);
            }
        }
    }
}
