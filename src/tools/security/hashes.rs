use std::fs::File;
use std::hash::Hasher as _;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result};
use data_encoding::{BASE64, HEXLOWER};
use hmac::{Hmac, KeyInit, Mac, SimpleHmac};
use serde_json::{Map, Value, json};
use sha2::Digest as _;

use super::invalid;
use crate::output::Output;
use crate::registry::{Category, Tool, example};
use crate::spec::{Args, choice, short, text};
use crate::{examples, params};

pub const ALGORITHM_CHOICES: &[&str] = &[
    "md5",
    "sha1",
    "sha224",
    "sha256",
    "sha384",
    "sha512",
    "sha512-256",
    "sha3-256",
    "sha3-384",
    "sha3-512",
    "blake3",
    "crc32",
    "xxh64",
    "xxh3-64",
    "xxh3-128",
    "all",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Algo {
    Md5,
    Sha1,
    Sha224,
    Sha256,
    Sha384,
    Sha512,
    Sha512_256,
    Sha3_256,
    Sha3_384,
    Sha3_512,
    Blake3,
    Crc32,
    Xxh64,
    Xxh3_64,
    Xxh3_128,
}

impl Algo {
    pub const ALL: [Self; 15] = [
        Self::Md5,
        Self::Sha1,
        Self::Sha224,
        Self::Sha256,
        Self::Sha384,
        Self::Sha512,
        Self::Sha512_256,
        Self::Sha3_256,
        Self::Sha3_384,
        Self::Sha3_512,
        Self::Blake3,
        Self::Crc32,
        Self::Xxh64,
        Self::Xxh3_64,
        Self::Xxh3_128,
    ];

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|algo| algo.name() == name)
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Md5 => "md5",
            Self::Sha1 => "sha1",
            Self::Sha224 => "sha224",
            Self::Sha256 => "sha256",
            Self::Sha384 => "sha384",
            Self::Sha512 => "sha512",
            Self::Sha512_256 => "sha512-256",
            Self::Sha3_256 => "sha3-256",
            Self::Sha3_384 => "sha3-384",
            Self::Sha3_512 => "sha3-512",
            Self::Blake3 => "blake3",
            Self::Crc32 => "crc32",
            Self::Xxh64 => "xxh64",
            Self::Xxh3_64 => "xxh3-64",
            Self::Xxh3_128 => "xxh3-128",
        }
    }

    pub const fn digest_len(self) -> usize {
        match self {
            Self::Md5 | Self::Xxh3_128 => 16,
            Self::Sha1 => 20,
            Self::Sha224 => 28,
            Self::Sha256 | Self::Sha512_256 | Self::Sha3_256 | Self::Blake3 => 32,
            Self::Sha384 | Self::Sha3_384 => 48,
            Self::Sha512 | Self::Sha3_512 => 64,
            Self::Crc32 => 4,
            Self::Xxh64 | Self::Xxh3_64 => 8,
        }
    }

    pub const fn keyed(self) -> bool {
        !matches!(
            self,
            Self::Blake3 | Self::Crc32 | Self::Xxh64 | Self::Xxh3_64 | Self::Xxh3_128
        )
    }

    pub fn selection(name: &str) -> Vec<Self> {
        if name == "all" {
            Self::ALL.to_vec()
        } else {
            Self::parse(name).into_iter().collect()
        }
    }
}

enum State {
    Md5(md5::Md5),
    Sha1(sha1::Sha1),
    Sha224(sha2::Sha224),
    Sha256(sha2::Sha256),
    Sha384(sha2::Sha384),
    Sha512(sha2::Sha512),
    Sha512_256(sha2::Sha512_256),
    Sha3_256(sha3::Sha3_256),
    Sha3_384(sha3::Sha3_384),
    Sha3_512(sha3::Sha3_512),
    Blake3(Box<blake3::Hasher>),
    Crc32(crc32fast::Hasher),
    Xxh64(twox_hash::XxHash64),
    Xxh3_64(Box<twox_hash::XxHash3_64>),
    Xxh3_128(Box<twox_hash::XxHash3_128>),
}

impl State {
    fn new(algo: Algo) -> Self {
        match algo {
            Algo::Md5 => Self::Md5(md5::Md5::new()),
            Algo::Sha1 => Self::Sha1(sha1::Sha1::new()),
            Algo::Sha224 => Self::Sha224(sha2::Sha224::new()),
            Algo::Sha256 => Self::Sha256(sha2::Sha256::new()),
            Algo::Sha384 => Self::Sha384(sha2::Sha384::new()),
            Algo::Sha512 => Self::Sha512(sha2::Sha512::new()),
            Algo::Sha512_256 => Self::Sha512_256(sha2::Sha512_256::new()),
            Algo::Sha3_256 => Self::Sha3_256(sha3::Sha3_256::new()),
            Algo::Sha3_384 => Self::Sha3_384(sha3::Sha3_384::new()),
            Algo::Sha3_512 => Self::Sha3_512(sha3::Sha3_512::new()),
            Algo::Blake3 => Self::Blake3(Box::new(blake3::Hasher::new())),
            Algo::Crc32 => Self::Crc32(crc32fast::Hasher::new()),
            Algo::Xxh64 => Self::Xxh64(twox_hash::XxHash64::with_seed(0)),
            Algo::Xxh3_64 => Self::Xxh3_64(Box::new(twox_hash::XxHash3_64::new())),
            Algo::Xxh3_128 => Self::Xxh3_128(Box::new(twox_hash::XxHash3_128::new())),
        }
    }

    fn update(&mut self, data: &[u8]) {
        match self {
            Self::Md5(state) => state.update(data),
            Self::Sha1(state) => state.update(data),
            Self::Sha224(state) => state.update(data),
            Self::Sha256(state) => state.update(data),
            Self::Sha384(state) => state.update(data),
            Self::Sha512(state) => state.update(data),
            Self::Sha512_256(state) => state.update(data),
            Self::Sha3_256(state) => state.update(data),
            Self::Sha3_384(state) => state.update(data),
            Self::Sha3_512(state) => state.update(data),
            Self::Blake3(state) => {
                state.update(data);
            }
            Self::Crc32(state) => state.update(data),
            Self::Xxh64(state) => state.write(data),
            Self::Xxh3_64(state) => state.write(data),
            Self::Xxh3_128(state) => state.write(data),
        }
    }

    fn finish(self) -> Vec<u8> {
        match self {
            Self::Md5(state) => state.finalize().to_vec(),
            Self::Sha1(state) => state.finalize().to_vec(),
            Self::Sha224(state) => state.finalize().to_vec(),
            Self::Sha256(state) => state.finalize().to_vec(),
            Self::Sha384(state) => state.finalize().to_vec(),
            Self::Sha512(state) => state.finalize().to_vec(),
            Self::Sha512_256(state) => state.finalize().to_vec(),
            Self::Sha3_256(state) => state.finalize().to_vec(),
            Self::Sha3_384(state) => state.finalize().to_vec(),
            Self::Sha3_512(state) => state.finalize().to_vec(),
            Self::Blake3(state) => state.finalize().as_bytes().to_vec(),
            Self::Crc32(state) => state.finalize().to_be_bytes().to_vec(),
            Self::Xxh64(state) => state.finish().to_be_bytes().to_vec(),
            Self::Xxh3_64(state) => state.finish().to_be_bytes().to_vec(),
            Self::Xxh3_128(state) => state.finish_128().to_be_bytes().to_vec(),
        }
    }
}

pub type Digests = Vec<(Algo, Vec<u8>)>;

type Hashed = Result<(u64, Digests)>;

pub struct MultiHasher {
    states: Vec<(Algo, State)>,
}

impl MultiHasher {
    pub fn new(algos: &[Algo]) -> Self {
        Self {
            states: algos
                .iter()
                .map(|algo| (*algo, State::new(*algo)))
                .collect(),
        }
    }

    pub fn update(&mut self, data: &[u8]) {
        for (_, state) in &mut self.states {
            state.update(data);
        }
    }

    pub fn finish(self) -> Vec<(Algo, Vec<u8>)> {
        self.states
            .into_iter()
            .map(|(algo, state)| (algo, state.finish()))
            .collect()
    }
}

pub fn digest(algo: Algo, data: &[u8]) -> Vec<u8> {
    let mut state = State::new(algo);
    state.update(data);
    state.finish()
}

pub fn hash_reader(mut reader: impl Read, algos: &[Algo]) -> Result<(u64, Digests)> {
    let mut hasher = MultiHasher::new(algos);
    let mut buffer = vec![0u8; 256 * 1024];
    let mut total = 0u64;
    loop {
        let read = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        };
        total += read as u64;
        hasher.update(buffer.get(..read).unwrap_or_default());
    }
    Ok((total, hasher.finish()))
}

pub fn hash_file(path: &Path, algos: &[Algo]) -> Result<(u64, Digests)> {
    let file = File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    hash_reader(file, algos).with_context(|| format!("failed to read {}", path.display()))
}

pub fn hash_files(paths: &[PathBuf], algos: &[Algo]) -> Vec<Result<(u64, Digests)>> {
    let workers = std::thread::available_parallelism()
        .map_or(2, std::num::NonZero::get)
        .clamp(1, 8)
        .min(paths.len());
    if workers <= 1 {
        return paths.iter().map(|path| hash_file(path, algos)).collect();
    }
    let slots: Vec<Mutex<Option<Hashed>>> = paths.iter().map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let (Some(path), Some(slot)) = (paths.get(index), slots.get(index)) else {
                        break;
                    };
                    let result = hash_file(path, algos);
                    if let Ok(mut slot) = slot.lock() {
                        *slot = Some(result);
                    }
                }
            });
        }
    });
    slots
        .into_iter()
        .zip(paths)
        .map(|(slot, path)| {
            slot.into_inner()
                .ok()
                .flatten()
                .unwrap_or_else(|| hash_file(path, algos))
        })
        .collect()
}

fn mac<M: Mac + KeyInit>(key: &[u8], data: &[u8]) -> Result<Vec<u8>> {
    let mut state =
        <M as KeyInit>::new_from_slice(key).map_err(|_| invalid("the HMAC key is not usable"))?;
    state.update(data);
    Ok(state.finalize().into_bytes().to_vec())
}

pub fn hmac(algo: Algo, key: &[u8], data: &[u8]) -> Result<Vec<u8>> {
    match algo {
        Algo::Md5 => mac::<Hmac<md5::Md5>>(key, data),
        Algo::Sha1 => mac::<Hmac<sha1::Sha1>>(key, data),
        Algo::Sha224 => mac::<Hmac<sha2::Sha224>>(key, data),
        Algo::Sha256 => mac::<Hmac<sha2::Sha256>>(key, data),
        Algo::Sha384 => mac::<Hmac<sha2::Sha384>>(key, data),
        Algo::Sha512 => mac::<Hmac<sha2::Sha512>>(key, data),
        Algo::Sha512_256 => mac::<Hmac<sha2::Sha512_256>>(key, data),
        Algo::Sha3_256 => mac::<SimpleHmac<sha3::Sha3_256>>(key, data),
        Algo::Sha3_384 => mac::<SimpleHmac<sha3::Sha3_384>>(key, data),
        Algo::Sha3_512 => mac::<SimpleHmac<sha3::Sha3_512>>(key, data),
        Algo::Blake3 | Algo::Crc32 | Algo::Xxh64 | Algo::Xxh3_64 | Algo::Xxh3_128 => {
            Err(invalid(format!(
                "HMAC is not defined for {}; pick an MD5, SHA-1, SHA-2 or SHA-3 algorithm",
                algo.name()
            )))
        }
    }
}

pub fn decode_key(key: &str, encoding: &str) -> Result<Vec<u8>> {
    match encoding {
        "hex" => data_encoding::HEXLOWER_PERMISSIVE
            .decode(key.trim().as_bytes())
            .map_err(|error| invalid(format!("`key` is not valid hex: {error}"))),
        "base64" => BASE64
            .decode(key.trim().as_bytes())
            .map_err(|error| invalid(format!("`key` is not valid Base64: {error}"))),
        _ => Ok(key.as_bytes().to_vec()),
    }
}

pub fn encode(bytes: &[u8], encoding: &str) -> String {
    if encoding == "base64" {
        BASE64.encode(bytes)
    } else {
        HEXLOWER.encode(bytes)
    }
}

pub fn tools() -> Vec<Tool> {
    vec![Tool::new(
        "hash-generator",
        Category::Security,
        "Hash text with MD5, SHA-1, SHA-2, SHA-3, BLAKE3, CRC32 or xxHash, or compute an HMAC with a key",
        params![
            text("text", "The text to hash (as UTF-8 bytes)").pos(),
            choice(
                "algorithm",
                "Hash algorithm, or all of them",
                ALGORITHM_CHOICES
            )
            .default("all"),
            short(
                "key",
                "Secret key: computes an HMAC instead of a plain hash"
            )
            .len(1, 1024)
            .optional(),
            choice(
                "key_encoding",
                "How the key is written",
                &["utf8", "hex", "base64"]
            )
            .default("utf8"),
            choice("encoding", "Digest encoding", &["hex", "base64"]).default("hex"),
        ],
        hash_generator,
    )
    .examples(examples![
        example("SHA-256 of a string", r##"{"text":"hello","algorithm":"sha256"}"##)
            .expect("2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"),
        example("Every algorithm at once", r##"{"text":"hello"}"##)
            .expect("md5       5d41402abc4b2a76b9719d911017c592"),
        example(
            "HMAC-SHA256 with a secret key",
            r##"{"text":"The quick brown fox jumps over the lazy dog","algorithm":"sha256","key":"key"}"##
        )
        .expect("f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8"),
    ])]
}

fn hash_generator(args: &Args) -> Result<Output> {
    let data = args.str("text")?.as_bytes();
    let name = args.str("algorithm")?;
    let encoding = args.str("encoding")?;
    let key = args
        .opt_str("key")
        .map(|key| decode_key(key, args.str("key_encoding").unwrap_or("utf8")))
        .transpose()?;
    if key.as_ref().is_some_and(Vec::is_empty) {
        return Err(invalid("`key` must not decode to zero bytes"));
    }
    let mut algos = Algo::selection(name);
    if key.is_some() && name == "all" {
        algos.retain(|algo| algo.keyed());
    }
    let mut digests = Map::new();
    let mut lines = Vec::new();
    for algo in algos {
        let bytes = match &key {
            Some(key) => hmac(algo, key, data)?,
            None => digest(algo, data),
        };
        let encoded = encode(&bytes, encoding);
        lines.push(format!("{:<9} {encoded}", algo.name()));
        drop(digests.insert(algo.name().to_owned(), Value::String(encoded)));
    }
    let kind = if key.is_some() { "hmac" } else { "hash" };
    if digests.len() == 1 {
        let (algorithm, value) = digests
            .iter()
            .next()
            .map(|(name, value)| (name.clone(), value.clone()))
            .context("no digest computed")?;
        return Ok(Output::with(
            value.as_str().unwrap_or_default().to_owned(),
            json!({ "kind": kind, "algorithm": algorithm, "encoding": encoding, "digest": value }),
        ));
    }
    Ok(Output::with(
        lines.join("\n"),
        json!({ "kind": kind, "encoding": encoding, "digests": digests }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::validate;

    fn hex(algo: Algo, data: &[u8]) -> String {
        HEXLOWER.encode(&digest(algo, data))
    }

    #[test]
    fn known_answer_vectors() {
        assert_eq!(hex(Algo::Md5, b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            hex(Algo::Sha1, b"abc"),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        assert_eq!(
            hex(Algo::Sha224, b"abc"),
            "23097d223405d8228642a477bda255b32aadbce4bda0b3f7e36c9da7"
        );
        assert_eq!(
            hex(Algo::Sha256, b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex(Algo::Sha384, b"abc"),
            "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7"
        );
        assert_eq!(
            hex(Algo::Sha512, b"abc"),
            "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
        );
        assert_eq!(
            hex(Algo::Sha3_256, b"abc"),
            "3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532"
        );
        assert_eq!(
            hex(Algo::Blake3, b""),
            "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262"
        );
        assert_eq!(hex(Algo::Crc32, b"123456789"), "cbf43926");
        assert_eq!(
            hex(Algo::Sha512_256, b"abc"),
            "53048e2681941ef99b2e29b76b4c7dabe4c2d0c634fc6d46e0e2f13107e7af23"
        );
        assert_eq!(hex(Algo::Xxh64, b""), "ef46db3751d8e999");
        assert_eq!(hex(Algo::Xxh3_64, b""), "2d06800538d394c2");
        assert_eq!(hex(Algo::Xxh3_128, b""), "99aa06d3014798d86001c324468d497f");
        for algo in Algo::ALL {
            assert_eq!(
                digest(algo, b"kimoyo").len(),
                algo.digest_len(),
                "{}",
                algo.name()
            );
            assert_eq!(Algo::parse(algo.name()), Some(algo));
            assert!(ALGORITHM_CHOICES.contains(&algo.name()));
        }
    }

    #[test]
    fn streaming_matches_one_shot_across_buffer_sizes() {
        let data: Vec<u8> = (0..700_001u32).map(|n| (n % 251) as u8).collect();
        for algo in Algo::ALL {
            let (size, streamed) = hash_reader(data.as_slice(), &[algo]).unwrap();
            assert_eq!(size, data.len() as u64);
            assert_eq!(streamed[0].1, digest(algo, &data), "{}", algo.name());
        }
    }

    #[test]
    fn hashes_files_in_parallel_in_input_order() {
        let dir = tempfile::tempdir().unwrap();
        let mut paths = Vec::new();
        for index in 0..20u8 {
            let path = dir.path().join(format!("{index}.bin"));
            std::fs::write(&path, vec![index; 1000 + usize::from(index) * 5000]).unwrap();
            paths.push(path);
        }
        paths.push(dir.path().join("missing.bin"));
        let results = hash_files(&paths, &[Algo::Sha256, Algo::Blake3]);
        assert_eq!(results.len(), 21);
        for (index, result) in results.iter().take(20).enumerate() {
            let (size, digests) = result.as_ref().unwrap();
            let expected = vec![index as u8; 1000 + index * 5000];
            assert_eq!(*size, expected.len() as u64);
            assert_eq!(digests[0].1, digest(Algo::Sha256, &expected));
            assert_eq!(digests[1].1, digest(Algo::Blake3, &expected));
        }
        assert!(results[20].is_err());
        assert!(hash_files(&[], &[Algo::Md5]).is_empty());
    }

    #[test]
    fn hmac_vectors() {
        let mac = hmac(
            Algo::Sha256,
            b"key",
            b"The quick brown fox jumps over the lazy dog",
        )
        .unwrap();
        assert_eq!(
            HEXLOWER.encode(&mac),
            "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8"
        );
        let mac = hmac(
            Algo::Md5,
            b"key",
            b"The quick brown fox jumps over the lazy dog",
        )
        .unwrap();
        assert_eq!(HEXLOWER.encode(&mac), "80070713463e7749b90c2dc24911e275");
        assert!(hmac(Algo::Crc32, b"key", b"x").is_err());
    }

    #[test]
    fn tool_outputs() {
        let tool = tools().into_iter().next().unwrap();
        let run = |value: Value| {
            let map = value.as_object().cloned().unwrap();
            (tool.run)(&validate(tool.params, map).unwrap()).unwrap()
        };
        let single = run(json!({ "text": "abc", "algorithm": "sha1" }));
        assert_eq!(single.text, "a9993e364706816aba3e25717850c26c9cd0d89d");
        let all = run(json!({ "text": "abc" }));
        assert_eq!(all.data["digests"].as_object().unwrap().len(), 15);
        let keyed = run(json!({ "text": "abc", "key": "k" }));
        assert_eq!(keyed.data["kind"], "hmac");
        assert_eq!(keyed.data["digests"].as_object().unwrap().len(), 10);
    }
}
