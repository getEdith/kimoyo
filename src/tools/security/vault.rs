use std::io::{self, Read, Write};

use aes_gcm::aead::array::Array;
use aes_gcm::{AeadInOut, Aes256Gcm, KeyInit, Nonce, Tag};
use anyhow::{Context, Result, anyhow};
use argon2::{Algorithm, Argon2, Params, Version};
use data_encoding::{BASE64, BASE64_NOPAD, BASE64URL, BASE64URL_NOPAD};
use serde_json::json;

use super::{invalid, random_bytes};
use crate::output::Output;
use crate::params;
use crate::registry::{Category, Tool};
use crate::spec::{Args, Param, text};

pub const MAGIC: &[u8; 6] = b"KIMOYO";
pub const VERSION: u8 = 1;
pub const CHUNK: usize = 64 * 1024;
const TAG_LEN: usize = 16;
const SALT_LEN: usize = 16;
const PREFIX_LEN: usize = 7;
pub const HEADER_LEN: usize = 6 + 1 + 4 + 4 + 4 + 4 + SALT_LEN + PREFIX_LEN;
const M_COST: u32 = 64 * 1024;
const T_COST: u32 = 3;
const P_COST: u32 = 1;

pub const SCHEME: &str = "AES-256-GCM, Argon2id (64 MiB, 3 passes), 64 KiB chunks";

pub const ENCRYPT_PASSWORD: Param = text(
    "password",
    "Password to encrypt with, 8 to 1024 characters; a trailing newline is ignored",
)
.len(8, 1024);

pub const DECRYPT_PASSWORD: Param = text(
    "password",
    "Password the data was encrypted with; a trailing newline is ignored",
)
.len(1, 1024);

pub fn password(args: &Args) -> Result<Vec<u8>> {
    let raw = args.str("password")?;
    let trimmed = raw
        .strip_suffix("\r\n")
        .or_else(|| raw.strip_suffix('\n'))
        .unwrap_or(raw);
    if trimmed.is_empty() {
        return Err(invalid("`password` must not be empty"));
    }
    Ok(trimmed.as_bytes().to_vec())
}

struct Header {
    bytes: [u8; HEADER_LEN],
    m_cost: u32,
    t_cost: u32,
    p_cost: u32,
    chunk: usize,
}

impl Header {
    fn create() -> Result<Self> {
        let mut bytes = [0u8; HEADER_LEN];
        let mut fields = Vec::with_capacity(HEADER_LEN);
        fields.extend_from_slice(MAGIC);
        fields.push(VERSION);
        fields.extend_from_slice(&M_COST.to_le_bytes());
        fields.extend_from_slice(&T_COST.to_le_bytes());
        fields.extend_from_slice(&P_COST.to_le_bytes());
        fields.extend_from_slice(&(CHUNK as u32).to_le_bytes());
        fields.extend_from_slice(&random_bytes(SALT_LEN + PREFIX_LEN)?);
        bytes.copy_from_slice(&fields);
        Ok(Self {
            bytes,
            m_cost: M_COST,
            t_cost: T_COST,
            p_cost: P_COST,
            chunk: CHUNK,
        })
    }

    fn parse(bytes: [u8; HEADER_LEN]) -> Result<Self> {
        if !bytes.starts_with(MAGIC) {
            return Err(invalid(
                "this is not data encrypted by Kimoyo (the header is missing)",
            ));
        }
        let version = bytes.get(6).copied().unwrap_or_default();
        if version != VERSION {
            return Err(invalid(format!(
                "unsupported encryption format version {version}; this build reads version {VERSION}"
            )));
        }
        let field = |index: usize| -> u32 {
            let start = 7 + index * 4;
            bytes
                .get(start..start + 4)
                .and_then(|slice| <[u8; 4]>::try_from(slice).ok())
                .map_or(0, u32::from_le_bytes)
        };
        let (m_cost, t_cost, p_cost, chunk) = (field(0), field(1), field(2), field(3));
        if !(8 * 1024..=1024 * 1024).contains(&m_cost)
            || !(1..=16).contains(&t_cost)
            || !(1..=16).contains(&p_cost)
            || !(1024..=16 * 1024 * 1024).contains(&chunk)
        {
            return Err(invalid("the encryption header has out-of-range parameters"));
        }
        Ok(Self {
            bytes,
            m_cost,
            t_cost,
            p_cost,
            chunk: chunk as usize,
        })
    }

    fn salt(&self) -> &[u8] {
        self.bytes.get(23..23 + SALT_LEN).unwrap_or_default()
    }

    fn prefix(&self) -> &[u8] {
        self.bytes.get(23 + SALT_LEN..).unwrap_or_default()
    }

    fn cipher(&self, password: &[u8]) -> Result<Aes256Gcm> {
        let params = Params::new(self.m_cost, self.t_cost, self.p_cost, Some(32))
            .map_err(|error| anyhow!("bad Argon2 parameters: {error}"))?;
        let mut key = [0u8; 32];
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into(password, self.salt(), &mut key)
            .map_err(|error| anyhow!("key derivation failed: {error}"))?;
        let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| anyhow!("bad key length"))?;
        key.fill(0);
        Ok(cipher)
    }

    fn nonce(&self, counter: u32, last: bool) -> Nonce<aes_gcm::aead::consts::U12> {
        let mut nonce = [0u8; 12];
        if let Some(head) = nonce.get_mut(..PREFIX_LEN) {
            head.copy_from_slice(self.prefix());
        }
        if let Some(middle) = nonce.get_mut(PREFIX_LEN..PREFIX_LEN + 4) {
            middle.copy_from_slice(&counter.to_be_bytes());
        }
        if let Some(flag) = nonce.get_mut(11) {
            *flag = u8::from(last);
        }
        Array::from(nonce)
    }
}

fn read_full(reader: &mut impl Read, buffer: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        let Some(rest) = buffer.get_mut(filled..) else {
            break;
        };
        match reader.read(rest) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(filled)
}

pub fn encrypt(mut reader: impl Read, mut writer: impl Write, password: &[u8]) -> Result<u64> {
    let header = Header::create()?;
    let cipher = header.cipher(password)?;
    writer
        .write_all(&header.bytes)
        .context("failed to write the encrypted output")?;
    let mut buffer = vec![0u8; header.chunk];
    let mut counter = 0u32;
    let mut total = 0u64;
    loop {
        let read = read_full(&mut reader, &mut buffer).context("failed to read the input")?;
        total += read as u64;
        let last = read < header.chunk;
        let chunk = buffer.get_mut(..read).context("chunk out of range")?;
        let tag = cipher
            .encrypt_inout_detached(&header.nonce(counter, last), &header.bytes, chunk.into())
            .map_err(|_| anyhow!("encryption failed"))?;
        writer
            .write_all(chunk)
            .and_then(|()| writer.write_all(&tag))
            .context("failed to write the encrypted output")?;
        if last {
            break;
        }
        counter = counter
            .checked_add(1)
            .ok_or_else(|| invalid("the input is too large to encrypt"))?;
    }
    writer
        .flush()
        .context("failed to write the encrypted output")?;
    Ok(total)
}

pub fn decrypt(mut reader: impl Read, mut writer: impl Write, password: &[u8]) -> Result<u64> {
    let mut head = [0u8; HEADER_LEN];
    let read = read_full(&mut reader, &mut head).context("failed to read the input")?;
    if read < HEADER_LEN {
        if head.starts_with(MAGIC) || read < MAGIC.len() && MAGIC.starts_with(&head[..read]) {
            return Err(invalid("the encrypted data is truncated"));
        }
        return Err(invalid(
            "this is not data encrypted by Kimoyo (the header is missing)",
        ));
    }
    let header = Header::parse(head)?;
    let cipher = header.cipher(password)?;
    let block = header.chunk + TAG_LEN;
    let mut buffer = vec![0u8; block];
    let mut counter = 0u32;
    let mut total = 0u64;
    loop {
        let read = read_full(&mut reader, &mut buffer).context("failed to read the input")?;
        if read < TAG_LEN {
            return Err(invalid("the encrypted data is truncated"));
        }
        let last = read < block;
        let (data, tag) = buffer
            .get_mut(..read)
            .context("chunk out of range")?
            .split_at_mut(read - TAG_LEN);
        let tag = Tag::try_from(&*tag).map_err(|_| anyhow!("bad tag length"))?;
        if cipher
            .decrypt_inout_detached(
                &header.nonce(counter, last),
                &header.bytes,
                data.into(),
                &tag,
            )
            .is_err()
        {
            return Err(invalid(if counter == 0 {
                "wrong password, or the encrypted data was modified"
            } else {
                "the encrypted data is corrupted or truncated"
            }));
        }
        total += data.len() as u64;
        writer
            .write_all(data)
            .context("failed to write the decrypted output")?;
        if last {
            break;
        }
        counter = counter
            .checked_add(1)
            .ok_or_else(|| invalid("the encrypted data is corrupted"))?;
    }
    writer
        .flush()
        .context("failed to write the decrypted output")?;
    Ok(total)
}

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "encrypt-text",
            Category::Security,
            "Encrypt text with a password (AES-256-GCM, Argon2id) into Base64 that decrypt-text reverses",
            params![text("text", "The text to encrypt").pos(), ENCRYPT_PASSWORD,],
            encrypt_text,
        ),
        Tool::new(
            "decrypt-text",
            Category::Security,
            "Decrypt Base64 produced by encrypt-text or encrypt-file back into text",
            params![
                text("text", "The Base64 encrypted text").pos(),
                DECRYPT_PASSWORD,
            ],
            decrypt_text,
        ),
    ]
}

fn encrypt_text(args: &Args) -> Result<Output> {
    let plain = args.str("text")?;
    let mut sealed = Vec::with_capacity(HEADER_LEN + plain.len() + 2 * TAG_LEN);
    let _ = encrypt(plain.as_bytes(), &mut sealed, &password(args)?)?;
    let armored = BASE64.encode(&sealed);
    Ok(Output::with(
        armored.clone(),
        json!({ "result": armored, "scheme": SCHEME, "bytes": plain.len() }),
    ))
}

fn decode_armor(text: &str) -> Result<Vec<u8>> {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    [BASE64, BASE64_NOPAD, BASE64URL, BASE64URL_NOPAD]
        .iter()
        .find_map(|encoding| encoding.decode(compact.as_bytes()).ok())
        .ok_or_else(|| invalid("`text` is not valid Base64"))
}

fn decrypt_text(args: &Args) -> Result<Output> {
    let sealed = decode_armor(args.str("text")?)?;
    let mut plain = Vec::new();
    let _ = decrypt(sealed.as_slice(), &mut plain, &password(args)?)?;
    let text = String::from_utf8(plain).map_err(|_| {
        invalid("the decrypted data is binary, not UTF-8 text; use decrypt-file instead")
    })?;
    Ok(Output::with(
        text.clone(),
        json!({ "result": text, "scheme": SCHEME }),
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::spec::validate;

    fn run(name: &str, value: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map = value.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn round_trips_across_chunk_boundaries() {
        for size in [0, 1, CHUNK - 1, CHUNK, CHUNK + 1, 3 * CHUNK] {
            let plain: Vec<u8> = (0..size).map(|index| (index % 251) as u8).collect();
            let mut sealed = Vec::new();
            encrypt(plain.as_slice(), &mut sealed, b"password").unwrap();
            let chunks = size / CHUNK + 1;
            assert_eq!(sealed.len(), HEADER_LEN + size + chunks * TAG_LEN);
            let mut opened = Vec::new();
            decrypt(sealed.as_slice(), &mut opened, b"password").unwrap();
            assert_eq!(opened, plain);
        }
    }

    #[test]
    fn rejects_wrong_password_truncation_and_tampering() {
        let plain = vec![7u8; CHUNK * 2 + 10];
        let mut sealed = Vec::new();
        encrypt(plain.as_slice(), &mut sealed, b"right password").unwrap();
        let error = decrypt(sealed.as_slice(), io::sink(), b"wrong password").unwrap_err();
        assert!(error.to_string().contains("wrong password"));
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
        let cut = &sealed[..HEADER_LEN + CHUNK + TAG_LEN];
        assert!(decrypt(cut, io::sink(), b"right password").is_err());
        let cut = &sealed[..sealed.len() - 1];
        assert!(decrypt(cut, io::sink(), b"right password").is_err());
        let mut flipped = sealed.clone();
        let index = HEADER_LEN + CHUNK + 100;
        flipped[index] ^= 1;
        let error = decrypt(flipped.as_slice(), io::sink(), b"right password").unwrap_err();
        assert!(error.to_string().contains("corrupted"));
        let mut header = sealed.clone();
        header[8] ^= 1;
        assert!(decrypt(header.as_slice(), io::sink(), b"right password").is_err());
        assert!(decrypt(&b"hello world"[..], io::sink(), b"x").is_err());
    }

    #[test]
    fn text_round_trip() {
        let sealed = run(
            "encrypt-text",
            json!({ "text": "secret note ✓", "password": "hunter22\n" }),
        )
        .unwrap();
        let opened = run(
            "decrypt-text",
            json!({ "text": sealed.text, "password": "hunter22" }),
        )
        .unwrap();
        assert_eq!(opened.text, "secret note ✓");
        let wrong = run(
            "decrypt-text",
            json!({ "text": sealed.text, "password": "hunter23" }),
        );
        assert!(wrong.unwrap_err().to_string().contains("wrong password"));
        assert!(run("encrypt-text", json!({ "text": "x", "password": "short" })).is_err());
    }
}
