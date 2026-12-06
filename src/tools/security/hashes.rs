use std::fs::File;
use std::io::Read;
use std::path::Path;

use anyhow::{Context, Result};
use data_encoding::{BASE64, HEXLOWER};
use hmac::{Hmac, KeyInit, Mac, SimpleHmac};
use serde_json::{Map, Value, json};
use sha2::Digest as _;

use super::invalid;
use crate::output::Output;
use crate::params;
use crate::registry::{Category, Tool};
use crate::spec::{Args, choice, short, text};

pub const ALGORITHMS: &[&str] = &[
    "md5", "sha1", "sha224", "sha256", "sha384", "sha512", "sha3-256", "sha3-384", "sha3-512",
    "blake3", "crc32",
];

pub const ALGORITHM_CHOICES: &[&str] = &[
    "md5", "sha1", "sha224", "sha256", "sha384", "sha512", "sha3-256", "sha3-384", "sha3-512",
    "blake3", "crc32", "all",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Algo {
    Md5,
    Sha1,
    Sha224,
    Sha256,
    Sha384,
    Sha512,
    Sha3_256,
    Sha3_384,
    Sha3_512,
    Blake3,
    Crc32,
}

impl Algo {
    pub const ALL: [Self; 11] = [
        Self::Md5,
        Self::Sha1,
        Self::Sha224,
        Self::Sha256,
        Self::Sha384,
        Self::Sha512,
        Self::Sha3_256,
        Self::Sha3_384,
        Self::Sha3_512,
        Self::Blake3,
        Self::Crc32,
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
            Self::Sha3_256 => "sha3-256",
            Self::Sha3_384 => "sha3-384",
            Self::Sha3_512 => "sha3-512",
            Self::Blake3 => "blake3",
            Self::Crc32 => "crc32",
        }
    }

    pub const fn digest_len(self) -> usize {
        match self {
            Self::Md5 => 16,
            Self::Sha1 => 20,
            Self::Sha224 => 28,
            Self::Sha256 | Self::Sha3_256 | Self::Blake3 => 32,
            Self::Sha384 | Self::Sha3_384 => 48,
            Self::Sha512 | Self::Sha3_512 => 64,
            Self::Crc32 => 4,
        }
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
    Sha3_256(sha3::Sha3_256),
    Sha3_384(sha3::Sha3_384),
    Sha3_512(sha3::Sha3_512),
    Blake3(Box<blake3::Hasher>),
    Crc32(crc32fast::Hasher),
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
            Algo::Sha3_256 => Self::Sha3_256(sha3::Sha3_256::new()),
            Algo::Sha3_384 => Self::Sha3_384(sha3::Sha3_384::new()),
            Algo::Sha3_512 => Self::Sha3_512(sha3::Sha3_512::new()),
            Algo::Blake3 => Self::Blake3(Box::new(blake3::Hasher::new())),
            Algo::Crc32 => Self::Crc32(crc32fast::Hasher::new()),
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
            Self::Sha3_256(state) => state.update(data),
            Self::Sha3_384(state) => state.update(data),
            Self::Sha3_512(state) => state.update(data),
            Self::Blake3(state) => {
                state.update(data);
            }
            Self::Crc32(state) => state.update(data),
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
            Self::Sha3_256(state) => state.finalize().to_vec(),
            Self::Sha3_384(state) => state.finalize().to_vec(),
            Self::Sha3_512(state) => state.finalize().to_vec(),
            Self::Blake3(state) => state.finalize().as_bytes().to_vec(),
            Self::Crc32(state) => state.finalize().to_be_bytes().to_vec(),
        }
    }
}

pub type Digests = Vec<(Algo, Vec<u8>)>;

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
        Algo::Sha3_256 => mac::<SimpleHmac<sha3::Sha3_256>>(key, data),
        Algo::Sha3_384 => mac::<SimpleHmac<sha3::Sha3_384>>(key, data),
        Algo::Sha3_512 => mac::<SimpleHmac<sha3::Sha3_512>>(key, data),
        Algo::Blake3 | Algo::Crc32 => Err(invalid(format!(
            "HMAC is not defined for {}; pick an MD5, SHA-1, SHA-2 or SHA-3 algorithm",
            algo.name()
        ))),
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
        "Hash text with MD5, SHA-1, SHA-2, SHA-3, BLAKE3 or CRC32, or compute an HMAC with a key",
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
    )]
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
        algos.retain(|algo| !matches!(algo, Algo::Blake3 | Algo::Crc32));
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
        assert_eq!(all.data["digests"].as_object().unwrap().len(), 11);
        let keyed = run(json!({ "text": "abc", "key": "k" }));
        assert_eq!(keyed.data["kind"], "hmac");
        assert_eq!(keyed.data["digests"].as_object().unwrap().len(), 9);
    }
}
