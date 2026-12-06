use std::collections::HashMap;
use std::fmt::Write as _;

use anyhow::Result;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Map, Value, json};
use sha2::{Digest as _, Sha256};

use super::{invalid, read_input};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, file, flag, text};
use crate::{aliases, examples, params};

const CODEC_MAX: usize = 16 * 1024 * 1024;
const Z85: &[u8; 85] =
    b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ.-:+=^!/*?&<>()[]{}@%$#";
const RFC1924: &[u8; 85] =
    b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz!#$%&()*+-;<=>?@^_`{|}~";

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "base58",
            Category::Developer,
            "Encode or decode Base58 (Bitcoin, Ripple or Flickr alphabet), optionally with a Base58Check checksum",
            params![
                text("text", "Text to encode, or Base58 to decode").optional().pos().len(1, CODEC_MAX),
                file("input", "File to encode instead of text").optional(),
                choice("direction", "Encode or decode", &["encode", "decode"]).default("encode"),
                choice("alphabet", "Base58 alphabet", &["bitcoin", "ripple", "flickr"]).default("bitcoin"),
                flag("check", "Base58Check: append or verify a 4-byte double SHA-256 checksum"),
                flag("from_hex", "When encoding, read the text as hex bytes"),
            ],
            base58,
        )
        .examples(examples![
            example("Encode text", r##"{"text":"Hello World!"}"##).expect("2NEpo7TZRRrLZSi2U"),
            example("Decode", r##"{"text":"2NEpo7TZRRrLZSi2U","direction":"decode"}"##).expect("Hello World!"),
            example("Base58Check from hex", r##"{"text":"00f54a5851e9372b87810a8e60cdd2e7cfd80b6e31","from_hex":true,"check":true}"##).expect("1PMycacnJaSqwwJqjawXBErnLsZ7RkXUAs"),
        ])
        .aliases(aliases![
            alias("base58-encode", "Encode to Base58"),
            alias("base58-decode", "Decode Base58").preset(&[("direction", "decode")]),
            alias("base58check", "Encode or decode Base58Check").preset(&[("check", "true")]),
        ]),
        Tool::new(
            "base85",
            Category::Developer,
            "Encode or decode Base85: Ascii85 (Adobe, with z for zero groups), ZeroMQ Z85 or RFC 1924 (git, Python b85)",
            params![
                text("text", "Text to encode, or Base85 to decode").optional().pos().len(1, CODEC_MAX),
                file("input", "File to encode instead of text").optional(),
                choice("direction", "Encode or decode", &["encode", "decode"]).default("encode"),
                choice("variant", "Alphabet and framing", &["ascii85", "z85", "rfc1924"]).default("ascii85"),
                flag("delimiters", "Wrap Ascii85 output in <~ ~>"),
            ],
            base85,
        )
        .examples(examples![
            example("Ascii85 with delimiters", r##"{"text":"Hello, World!","delimiters":true}"##).expect("<~87cURD_*#4DfTZ)+T~>"),
            example("Decode Z85", r##"{"text":"HelloWorld","variant":"z85","direction":"decode"}"##).expect("864fd26fb559f75b"),
            example("RFC 1924 like Python b85encode", r##"{"text":"hello","variant":"rfc1924"}"##).expect("Xk~0{Zv"),
        ])
        .aliases(aliases![
            alias("ascii85", "Encode or decode Ascii85"),
            alias("z85", "Encode or decode ZeroMQ Z85").preset(&[("variant", "z85")]),
            alias("base85-decode", "Decode Base85").preset(&[("direction", "decode")]),
        ]),
        Tool::new(
            "punycode",
            Category::Developer,
            "Convert internationalized domain names and URLs to Punycode (xn--) and back, using IDNA (UTS 46) rules",
            params![
                text("text", "Domains, URLs or labels, one per line").pos().len(1, 100_000),
                choice("direction", "auto encodes Unicode and decodes xn-- names", &["auto", "encode", "decode"]).default("auto"),
                flag("raw", "Convert a bare Punycode string with no IDNA rules and no xn-- prefix"),
                flag("strict", "Apply STD3 hostname rules and DNS length limits when encoding"),
            ],
            punycode,
        )
        .examples(examples![
            example("Domain to ASCII", r##"{"text":"münchen.de"}"##).expect("xn--mnchen-3ya.de"),
            example("Decode a URL", r##"{"text":"https://xn--bcher-kva.example/path?q=1","direction":"decode"}"##).expect("https://bücher.example/path?q=1"),
            example("Raw Punycode label", r##"{"text":"mnchen-3ya","raw":true}"##).expect("münchen"),
        ])
        .aliases(aliases![
            alias("idn", "Convert internationalized domain names"),
            alias("idn-to-ascii", "Convert a Unicode domain to Punycode").preset(&[("direction", "encode")]),
            alias("punycode-decode", "Convert Punycode back to Unicode").preset(&[("direction", "decode")]),
        ]),
        Tool::new(
            "jwk-inspect",
            Category::Developer,
            "Inspect a JWK or JWKS: key type, size, curve, use, algorithm, private parts, RFC 7638 thumbprints and problems",
            params![text("text", "A JWK object or a JWKS {\"keys\": [...]} document").pos().len(2, 4 * 1024 * 1024)],
            jwk_inspect,
        )
        .examples(examples![
            example("RFC 7638 thumbprint", r##"{"text":"{\"kty\":\"RSA\",\"n\":\"0vx7agoebGcQSuuPiLJXZptN9nndrQmbXEps2aiAFbWhM78LhWx4cbbfAAtVT86zwu1RK7aPFFxuhDR1L6tSoc_BJECPebWKRXjBZCiFV4n3oknjhMstn64tZ_2W-5JsGY4Hc5n9yBXArwl93lqt7_RN5w6Cf0h4QyQ5v-65YGjQR0_FDW2QvzqY368QQMicAtaSqzs8KJZgnYb9c7d0zgdAZHzu6qMQvRL5hajrn1n91CbOpbISD08qNLyrdkt-bFTWhAI4vMQFh6WeZu0fM4lFd2NcRwr3XPksINHaQ-G_xBniIqbw0Ls1jF44-csFCur-kEgU8awapJzKnqDKgw\",\"e\":\"AQAB\",\"alg\":\"RS256\",\"kid\":\"2011-04-29\"}"}"##).expect("NzbLsXh8uDCcd-6MNwXF4W_7noWXFZAfHkxZsRGC9Xs"),
            example("A key set", r##"{"text":"{\"keys\":[{\"kty\":\"EC\",\"crv\":\"P-256\",\"x\":\"MKBCTNIcKUSDii11ySs3526iDZ8AiTo7Tu6KPAqv7D4\",\"y\":\"4Etl6SRW2YiLUrN5vfvVHuhp7x8PxltmWWlbbM4IFyM\",\"use\":\"enc\",\"kid\":\"1\"},{\"kty\":\"OKP\",\"crv\":\"Ed25519\",\"x\":\"11qYAYKxCrfVS_7TyWQHOg7hcvPapiMlrwIaaPcHURo\"}]}"}"##).expect("2 keys"),
        ])
        .aliases(aliases![
            alias("jwks-inspect", "Inspect a JSON Web Key Set"),
            alias("jwk-thumbprint", "Compute RFC 7638 JWK thumbprints"),
        ]),
    ]
}

fn hex_bytes(text: &str) -> Result<Vec<u8>> {
    let cleaned: String = text
        .trim()
        .trim_start_matches("0x")
        .chars()
        .filter(|c| !c.is_whitespace() && *c != ':')
        .collect();
    if !cleaned.len().is_multiple_of(2) || !cleaned.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(invalid("`from_hex` needs an even number of hex digits"));
    }
    (0..cleaned.len())
        .step_by(2)
        .map(|index| {
            u8::from_str_radix(&cleaned[index..index + 2], 16)
                .map_err(|_| invalid("`from_hex` needs hex digits"))
        })
        .collect()
}

fn hex_text(bytes: &[u8]) -> String {
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })
}

fn decoded_output(bytes: Vec<u8>, mut extra: Map<String, Value>) -> Output {
    let hex = hex_text(&bytes);
    let (shown, binary) = match String::from_utf8(bytes.clone()) {
        Ok(text) if !text.chars().any(|c| c.is_control() && !c.is_whitespace()) => (text, false),
        _ => (format!("(binary data, shown as hex)\n{hex}"), true),
    };
    let result = if binary { hex.clone() } else { shown.clone() };
    drop(extra.insert("result".to_owned(), json!(result)));
    drop(extra.insert("hex".to_owned(), json!(hex)));
    drop(extra.insert("binary".to_owned(), json!(binary)));
    drop(extra.insert("bytes".to_owned(), json!(bytes.len())));
    Output::with(shown, Value::Object(extra))
}

fn checksum(payload: &[u8]) -> [u8; 4] {
    let digest = Sha256::digest(Sha256::digest(payload));
    [digest[0], digest[1], digest[2], digest[3]]
}

fn alphabet(name: &str) -> &'static bs58::Alphabet {
    match name {
        "ripple" => bs58::Alphabet::RIPPLE,
        "flickr" => bs58::Alphabet::FLICKR,
        _ => bs58::Alphabet::BITCOIN,
    }
}

fn base58(args: &Args) -> Result<Output> {
    let letters = alphabet(args.str("alphabet")?);
    let check = args.bool("check");
    if args.str("direction")? == "decode" {
        let raw = args
            .opt_str("text")
            .ok_or_else(|| invalid("pass the Base58 `text` to decode"))?;
        let cleaned: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
        let mut bytes = bs58::decode(cleaned.as_str())
            .with_alphabet(letters)
            .into_vec()
            .map_err(|error| invalid(format!("not valid Base58: {error}")))?;
        let mut extra = Map::new();
        if check {
            if bytes.len() < 4 {
                return Err(invalid("too short for a Base58Check checksum"));
            }
            let split = bytes.len() - 4;
            if checksum(&bytes[..split]) != bytes[split..] {
                return Err(invalid("the Base58Check checksum does not match"));
            }
            bytes.truncate(split);
            if let Some(version) = bytes.first() {
                drop(extra.insert("version".to_owned(), json!(version)));
            }
        }
        return Ok(decoded_output(bytes, extra));
    }
    let mut bytes = if args.bool("from_hex") {
        hex_bytes(
            args.opt_str("text")
                .ok_or_else(|| invalid("`from_hex` reads hex from `text`"))?,
        )?
    } else {
        read_input(args, "text", "input")?.0
    };
    let payload = bytes.len();
    if check {
        let sum = checksum(&bytes);
        bytes.extend_from_slice(&sum);
    }
    let encoded = bs58::encode(&bytes).with_alphabet(letters).into_string();
    Ok(Output::with(
        encoded.clone(),
        json!({ "result": encoded, "bytes": payload }),
    ))
}

fn encode_groups(bytes: &[u8], letters: &[u8; 85], zero_shortcut: bool) -> String {
    let mut out = String::with_capacity(bytes.len() * 5 / 4 + 5);
    for chunk in bytes.chunks(4) {
        let mut block = [0u8; 4];
        block[..chunk.len()].copy_from_slice(chunk);
        let mut value = u32::from_be_bytes(block);
        if zero_shortcut && chunk.len() == 4 && value == 0 {
            out.push('z');
            continue;
        }
        let mut digits = [0u8; 5];
        for digit in digits.iter_mut().rev() {
            *digit = letters[(value % 85) as usize];
            value /= 85;
        }
        for digit in &digits[..=chunk.len()] {
            out.push(char::from(*digit));
        }
    }
    out
}

fn decode_groups(text: &str, letters: &[u8; 85], zero_shortcut: bool) -> Result<Vec<u8>> {
    let mut lookup = [u8::MAX; 256];
    for (index, letter) in letters.iter().enumerate() {
        lookup[*letter as usize] = index as u8;
    }
    let mut out = Vec::with_capacity(text.len() * 4 / 5 + 4);
    let mut group: Vec<u8> = Vec::with_capacity(5);
    for (position, c) in text.chars().enumerate() {
        if c.is_whitespace() {
            continue;
        }
        if zero_shortcut && c == 'z' {
            if !group.is_empty() {
                return Err(invalid(format!(
                    "`z` at position {} is inside a group",
                    position + 1
                )));
            }
            out.extend_from_slice(&[0, 0, 0, 0]);
            continue;
        }
        let digit = u8::try_from(c)
            .ok()
            .map(|byte| lookup[byte as usize])
            .filter(|digit| *digit != u8::MAX)
            .ok_or_else(|| {
                invalid(format!(
                    "`{c}` at position {} is not a Base85 character",
                    position + 1
                ))
            })?;
        group.push(digit);
        if group.len() == 5 {
            out.extend_from_slice(&group_value(&group)?.to_be_bytes());
            group.clear();
        }
    }
    match group.len() {
        0 => {}
        1 => {
            return Err(invalid(
                "the last group has a single character; it is truncated",
            ));
        }
        count => {
            let mut padded = group.clone();
            padded.resize(5, 84);
            let bytes = group_value(&padded)?.to_be_bytes();
            out.extend_from_slice(&bytes[..count - 1]);
        }
    }
    Ok(out)
}

fn group_value(group: &[u8]) -> Result<u32> {
    let value = group
        .iter()
        .fold(0u64, |total, digit| total * 85 + u64::from(*digit));
    u32::try_from(value).map_err(|_| invalid("a five-character group is larger than 32 bits"))
}

fn base85(args: &Args) -> Result<Output> {
    let variant = args.str("variant")?;
    let ascii85: [u8; 85] = std::array::from_fn(|index| b'!' + index as u8);
    let letters: &[u8; 85] = match variant {
        "z85" => Z85,
        "rfc1924" => RFC1924,
        _ => &ascii85,
    };
    if args.str("direction")? == "decode" {
        let raw = args
            .opt_str("text")
            .ok_or_else(|| invalid("pass the Base85 `text` to decode"))?;
        let mut body = raw.trim();
        if variant == "ascii85" {
            body = body.strip_prefix("<~").unwrap_or(body);
            body = body.strip_suffix("~>").unwrap_or(body);
        }
        if variant == "z85"
            && !body
                .chars()
                .filter(|c| !c.is_whitespace())
                .count()
                .is_multiple_of(5)
        {
            return Err(invalid("Z85 text must be a multiple of 5 characters long"));
        }
        let bytes = decode_groups(body, letters, variant == "ascii85")?;
        return Ok(decoded_output(bytes, Map::new()));
    }
    let (bytes, _) = read_input(args, "text", "input")?;
    if variant == "z85" && !bytes.len().is_multiple_of(4) {
        return Err(invalid(format!(
            "Z85 encodes multiples of 4 bytes; the input has {}",
            bytes.len()
        )));
    }
    let mut encoded = encode_groups(&bytes, letters, variant == "ascii85");
    if variant == "ascii85" && args.bool("delimiters") {
        encoded = format!("<~{encoded}~>");
    }
    Ok(Output::with(
        encoded.clone(),
        json!({ "result": encoded, "bytes": bytes.len() }),
    ))
}

fn has_ace(text: &str) -> bool {
    text.to_ascii_lowercase()
        .split(['.', '/', ':'])
        .any(|label| label.starts_with("xn--"))
}

fn idna_error(line: &str) -> anyhow::Error {
    invalid(format!(
        "`{line}` is not a valid internationalized domain name"
    ))
}

fn convert_domain(domain: &str, encode: bool, strict: bool) -> Result<String> {
    if encode {
        let converted = if strict {
            idna::domain_to_ascii_strict(domain)
        } else {
            idna::domain_to_ascii(domain)
        };
        converted.map_err(|_| idna_error(domain))
    } else {
        let (unicode, outcome) = idna::domain_to_unicode(domain);
        outcome.map_err(|_| idna_error(domain))?;
        Ok(unicode)
    }
}

fn convert_url(line: &str, encode: bool, strict: bool) -> Result<String> {
    let parsed = url::Url::parse(line)
        .map_err(|error| invalid(format!("`{line}` is not a valid URL: {error}")))?;
    let Some(host) = parsed.host_str() else {
        return Ok(parsed.to_string());
    };
    if encode {
        if strict {
            convert_domain(host, true, true)?;
        }
        return Ok(parsed.to_string());
    }
    let unicode = convert_domain(host, false, false)?;
    let serialized = parsed.to_string();
    Ok(serialized.replacen(host, &unicode, 1))
}

fn convert_line(line: &str, direction: &str, raw: bool, strict: bool) -> Result<String> {
    let encode = match direction {
        "encode" => true,
        "decode" => false,
        _ if raw => !line.is_ascii(),
        _ => !has_ace(line),
    };
    if raw {
        return if encode {
            idna::punycode::encode_str(line)
                .ok_or_else(|| invalid(format!("`{line}` cannot be encoded as Punycode")))
        } else {
            idna::punycode::decode_to_string(line)
                .ok_or_else(|| invalid(format!("`{line}` is not valid Punycode")))
        };
    }
    if line.contains("://") {
        convert_url(line, encode, strict)
    } else {
        convert_domain(line, encode, strict)
    }
}

fn punycode(args: &Args) -> Result<Output> {
    let direction = args.str("direction")?;
    let raw = args.bool("raw");
    let strict = args.bool("strict");
    let mut results = Vec::new();
    let mut lines = Vec::new();
    for line in args.str("text")?.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let converted = convert_line(line, direction, raw, strict)?;
        results.push(json!({ "input": line, "output": converted }));
        lines.push(converted);
    }
    if lines.is_empty() {
        return Err(invalid("pass at least one domain, URL or label"));
    }
    let text = lines.join("\n");
    Ok(Output::with(
        text.clone(),
        json!({ "result": text, "count": lines.len(), "items": results }),
    ))
}

fn b64url(value: &Value, member: &str, problems: &mut Vec<String>) -> Option<Vec<u8>> {
    match value.get(member) {
        None => {
            problems.push(format!("missing required member `{member}`"));
            None
        }
        Some(Value::String(text)) => {
            let decoded = URL_SAFE_NO_PAD.decode(text.trim_end_matches('=')).ok();
            if decoded.is_none() {
                problems.push(format!("`{member}` is not base64url"));
            }
            decoded
        }
        Some(_) => {
            problems.push(format!("`{member}` must be a string"));
            None
        }
    }
}

fn bit_length(bytes: &[u8]) -> usize {
    let trimmed: &[u8] = match bytes.iter().position(|byte| *byte != 0) {
        Some(start) => &bytes[start..],
        None => &[],
    };
    trimmed.first().map_or(0, |first| {
        (trimmed.len() - 1) * 8 + (8 - first.leading_zeros() as usize)
    })
}

fn curve_bits(curve: &str) -> Option<usize> {
    match curve {
        "P-256" | "secp256k1" | "Ed25519" | "X25519" => Some(256),
        "P-384" => Some(384),
        "P-521" => Some(521),
        "Ed448" => Some(456),
        "X448" => Some(448),
        _ => None,
    }
}

fn alg_fits(alg: &str, kty: &str, crv: &str) -> bool {
    match alg {
        a if a.starts_with("RS") || a.starts_with("PS") || a.starts_with("RSA") => kty == "RSA",
        "ES256" => kty == "EC" && crv == "P-256",
        "ES384" => kty == "EC" && crv == "P-384",
        "ES512" => kty == "EC" && crv == "P-521",
        "ES256K" => kty == "EC" && crv == "secp256k1",
        "EdDSA" | "Ed25519" | "Ed448" => kty == "OKP" && crv.starts_with("Ed"),
        a if a.starts_with("HS") || a.starts_with('A') || a == "dir" => kty == "oct",
        a if a.starts_with("ECDH") => kty == "EC" || (kty == "OKP" && crv.starts_with('X')),
        _ => true,
    }
}

fn thumbprint(key: &Value, members: &[&str]) -> Option<String> {
    let mut canonical = String::from("{");
    for (index, member) in members.iter().enumerate() {
        let value = key.get(*member)?.as_str()?;
        if !matches!(*member, "kty" | "crv") && URL_SAFE_NO_PAD.decode(value).is_err() {
            return None;
        }
        if index > 0 {
            canonical.push(',');
        }
        let _ = write!(
            canonical,
            "{}:{}",
            serde_json::to_string(member).ok()?,
            serde_json::to_string(value).ok()?
        );
    }
    canonical.push('}');
    Some(URL_SAFE_NO_PAD.encode(Sha256::digest(canonical.as_bytes())))
}

fn inspect_key(key: &Value) -> Value {
    let mut problems = Vec::new();
    let text_member = |name: &str| {
        key.get(name)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let kty = text_member("kty");
    let crv = text_member("crv");
    let alg = text_member("alg");
    let usage = text_member("use");
    let (members, bits, private): (&[&str], Option<usize>, bool) = match kty.as_str() {
        "RSA" => {
            let n = b64url(key, "n", &mut problems);
            b64url(key, "e", &mut problems);
            let bits = n.as_deref().map(bit_length);
            if bits.is_some_and(|bits| bits < 2048) {
                problems.push("RSA keys shorter than 2048 bits are weak".to_owned());
            }
            (&["e", "kty", "n"], bits, key.get("d").is_some())
        }
        "EC" => {
            let bits = curve_bits(&crv)
                .filter(|_| matches!(crv.as_str(), "P-256" | "P-384" | "P-521" | "secp256k1"));
            if bits.is_none() {
                problems.push(format!("unknown EC curve `{crv}`"));
            }
            for member in ["x", "y"] {
                if let (Some(bytes), Some(bits)) = (b64url(key, member, &mut problems), bits) {
                    if bytes.len() != bits.div_ceil(8) {
                        problems.push(format!(
                            "`{member}` is {} bytes; {crv} needs {}",
                            bytes.len(),
                            bits.div_ceil(8)
                        ));
                    }
                }
            }
            (&["crv", "kty", "x", "y"], bits, key.get("d").is_some())
        }
        "OKP" => {
            let bits = curve_bits(&crv)
                .filter(|_| matches!(crv.as_str(), "Ed25519" | "Ed448" | "X25519" | "X448"));
            if bits.is_none() {
                problems.push(format!("unknown OKP curve `{crv}`"));
            }
            if let (Some(bytes), Some(bits)) = (b64url(key, "x", &mut problems), bits) {
                if bytes.len() != bits.div_ceil(8) {
                    problems.push(format!(
                        "`x` is {} bytes; {crv} needs {}",
                        bytes.len(),
                        bits.div_ceil(8)
                    ));
                }
            }
            (&["crv", "kty", "x"], bits, key.get("d").is_some())
        }
        "oct" => {
            let bits = b64url(key, "k", &mut problems).map(|bytes| bytes.len() * 8);
            (&["k", "kty"], bits, true)
        }
        "" => {
            problems.push("missing required member `kty`".to_owned());
            (&[], None, false)
        }
        other => {
            problems.push(format!("unknown key type `{other}`"));
            (&[], None, false)
        }
    };
    if !alg.is_empty() && !kty.is_empty() && !alg_fits(&alg, &kty, &crv) {
        problems.push(format!("`alg` {alg} does not fit a {kty} {crv} key").replace("  ", " "));
    }
    if !usage.is_empty() && usage != "sig" && usage != "enc" {
        problems.push(format!("`use` should be sig or enc, not {usage}"));
    }
    let thumb = if members.is_empty() {
        None
    } else {
        thumbprint(key, members)
    };
    json!({
        "kty": kty,
        "kid": key.get("kid").cloned().unwrap_or(Value::Null),
        "alg": if alg.is_empty() { Value::Null } else { json!(alg) },
        "use": if usage.is_empty() { Value::Null } else { json!(usage) },
        "key_ops": key.get("key_ops").cloned().unwrap_or(Value::Null),
        "crv": if crv.is_empty() { Value::Null } else { json!(crv) },
        "bits": bits,
        "private": private,
        "thumbprint": thumb,
        "x5c": key.get("x5c").and_then(Value::as_array).map_or(0, Vec::len),
        "problems": problems,
    })
}

fn describe_key(index: usize, info: &Value) -> String {
    let kty = info["kty"].as_str().unwrap_or("?");
    let mut line = format!("{}. ", index + 1);
    line.push_str(if kty.is_empty() { "unknown" } else { kty });
    if let Some(crv) = info["crv"].as_str() {
        let _ = write!(line, " {crv}");
    }
    if let Some(bits) = info["bits"].as_u64() {
        let _ = write!(line, " {bits}-bit");
    }
    line.push_str(if kty == "oct" {
        " secret key"
    } else if info["private"] == true {
        " private key"
    } else {
        " public key"
    });
    for (label, field) in [("kid", "kid"), ("alg", "alg"), ("use", "use")] {
        match &info[field] {
            Value::Null => {}
            Value::String(text) => {
                let _ = write!(line, ", {label} {text}");
            }
            other => {
                let _ = write!(line, ", {label} {other}");
            }
        }
    }
    if let Some(thumb) = info["thumbprint"].as_str() {
        let _ = write!(line, "\n   thumbprint (SHA-256): {thumb}");
    }
    if let Some(count) = info["x5c"].as_u64().filter(|count| *count > 0) {
        let _ = write!(line, "\n   certificates in x5c: {count}");
    }
    for problem in info["problems"].as_array().into_iter().flatten() {
        let _ = write!(
            line,
            "\n   problem: {}",
            problem.as_str().unwrap_or_default()
        );
    }
    line
}

fn jwk_inspect(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let document: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|error| invalid(format!("not valid JSON: {error}")))?;
    let keys: Vec<Value> = match &document {
        Value::Object(map) if map.contains_key("keys") => match map.get("keys") {
            Some(Value::Array(keys)) => keys.clone(),
            _ => return Err(invalid("`keys` must be an array of JWKs")),
        },
        Value::Object(_) => vec![document.clone()],
        Value::Array(keys) => keys.clone(),
        _ => {
            return Err(invalid(
                "a JWK is a JSON object, and a JWKS is {\"keys\": [...]}",
            ));
        }
    };
    if keys.is_empty() {
        return Err(invalid("the key set holds no keys"));
    }
    let mut infos: Vec<Value> = keys
        .iter()
        .map(|key| {
            if key.is_object() {
                inspect_key(key)
            } else {
                json!({ "kty": "", "problems": ["not a JSON object"] })
            }
        })
        .collect();
    let mut seen: HashMap<String, usize> = HashMap::new();
    for info in &infos {
        if let Some(kid) = info["kid"].as_str() {
            *seen.entry(kid.to_owned()).or_insert(0) += 1;
        }
    }
    for info in &mut infos {
        if let Some(kid) = info["kid"].as_str().map(str::to_owned) {
            if seen.get(&kid).copied().unwrap_or(0) > 1 {
                if let Some(problems) = info["problems"].as_array_mut() {
                    problems.push(json!(format!("kid {kid} is used by more than one key")));
                }
            }
        }
    }
    let mut lines = vec![format!(
        "{} key{}",
        infos.len(),
        if infos.len() == 1 { "" } else { "s" }
    )];
    lines.extend(
        infos
            .iter()
            .enumerate()
            .map(|(index, info)| describe_key(index, info)),
    );
    let problems: usize = infos
        .iter()
        .map(|info| info["problems"].as_array().map_or(0, Vec::len))
        .sum();
    Ok(Output::with(
        lines.join("\n"),
        json!({ "count": infos.len(), "problems": problems, "keys": infos }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(name: &str, args: Value) -> Result<Output> {
        let found = crate::registry::find(name).unwrap();
        let mut map = args.as_object().cloned().unwrap();
        found.apply_preset(&mut map);
        (found.tool.run)(&crate::spec::validate(found.tool.params, map)?)
    }

    fn is_invalid(error: &anyhow::Error) -> bool {
        error.downcast_ref::<crate::spec::Invalid>().is_some()
    }

    #[test]
    fn base58_vectors() {
        assert_eq!(
            run("base58", json!({ "text": "Hello World!" }))
                .unwrap()
                .text,
            "2NEpo7TZRRrLZSi2U"
        );
        assert_eq!(
            run(
                "base58",
                json!({ "text": "0000287fb4cd", "from_hex": true })
            )
            .unwrap()
            .text,
            "11233QC4"
        );
        let decoded = run("base58-decode", json!({ "text": "11233QC4" })).unwrap();
        assert_eq!(decoded.data["hex"], "0000287fb4cd");
        assert_eq!(decoded.data["binary"], true);
        let address = run(
            "base58check",
            json!({ "text": "00f54a5851e9372b87810a8e60cdd2e7cfd80b6e31", "from_hex": true }),
        )
        .unwrap();
        assert_eq!(address.text, "1PMycacnJaSqwwJqjawXBErnLsZ7RkXUAs");
        let back = run(
            "base58check",
            json!({ "text": "1PMycacnJaSqwwJqjawXBErnLsZ7RkXUAs", "direction": "decode" }),
        )
        .unwrap();
        assert_eq!(
            back.data["hex"],
            "00f54a5851e9372b87810a8e60cdd2e7cfd80b6e31"
        );
        assert_eq!(back.data["version"], 0);
        let tampered = run(
            "base58check",
            json!({ "text": "1PMycacnJaSqwwJqjawXBErnLsZ7RkXUAt", "direction": "decode" }),
        )
        .unwrap_err();
        assert_eq!(
            tampered.to_string(),
            "the Base58Check checksum does not match"
        );
        let ripple = run("base58", json!({ "text": "Zoë", "alphabet": "ripple" })).unwrap();
        let round = run(
            "base58-decode",
            json!({ "text": ripple.text, "alphabet": "ripple" }),
        )
        .unwrap();
        assert_eq!(round.text, "Zoë");
        let bad = run("base58-decode", json!({ "text": "0OIl" })).unwrap_err();
        assert!(is_invalid(&bad));
        let odd = run("base58", json!({ "text": "abc", "from_hex": true })).unwrap_err();
        assert!(is_invalid(&odd));
    }

    #[test]
    fn base85_vectors() {
        let cases = [
            ("ascii85", "Hello, World!", "87cURD_*#4DfTZ)+T"),
            ("rfc1924", "hello", "Xk~0{Zv"),
            ("rfc1924", "Hello, World!", "NM&qnZ!92JZ*pv8Ap"),
        ];
        for (variant, plain, encoded) in cases {
            let out = run("base85", json!({ "text": plain, "variant": variant })).unwrap();
            assert_eq!(out.text, encoded);
            let back = run(
                "base85-decode",
                json!({ "text": encoded, "variant": variant }),
            )
            .unwrap();
            assert_eq!(back.text, plain);
        }
        let zeros = run("base85", json!({ "text": "\u{0}\u{0}\u{0}\u{0}ab" })).unwrap();
        assert_eq!(zeros.text, "z@:B");
        let back = run("base85-decode", json!({ "text": "<~z@:B~>" })).unwrap();
        assert_eq!(back.data["hex"], "000000006162");
        let z85 = run(
            "z85",
            json!({ "text": "HelloWorld", "direction": "decode" }),
        )
        .unwrap();
        assert_eq!(z85.data["hex"], "864fd26fb559f75b");
        let wrapped = run(
            "base85-decode",
            json!({ "text": "<~87cURD_*#4\n DfTZ)+T~>" }),
        )
        .unwrap();
        assert_eq!(wrapped.text, "Hello, World!");
        for (args, message) in [
            (
                json!({ "text": "abc", "variant": "z85" }),
                "Z85 encodes multiples of 4 bytes; the input has 3",
            ),
            (
                json!({ "text": "Hell", "variant": "z85", "direction": "decode", "input": null }),
                "Z85 text must be a multiple of 5 characters long",
            ),
            (
                json!({ "text": "8", "direction": "decode" }),
                "the last group has a single character; it is truncated",
            ),
            (
                json!({ "text": "87z", "direction": "decode" }),
                "`z` at position 3 is inside a group",
            ),
            (
                json!({ "text": "s8W-\"", "direction": "decode" }),
                "a five-character group is larger than 32 bits",
            ),
            (
                json!({ "text": "87cU~", "direction": "decode", "variant": "ascii85" }),
                "`~` at position 5 is not a Base85 character",
            ),
        ] {
            let error = run("base85", args).unwrap_err();
            assert!(is_invalid(&error));
            assert_eq!(error.to_string(), message);
        }
    }

    #[test]
    fn punycode_lines() {
        let out = run(
            "punycode",
            json!({ "text": "münchen.de\nfaß.de\n☕.us\n\nexample.com\nhttps://bücher.example/ä?q=ü" }),
        )
        .unwrap();
        assert_eq!(
            out.text,
            "xn--mnchen-3ya.de\nxn--fa-hia.de\nxn--53h.us\nexample.com\nhttps://xn--bcher-kva.example/%C3%A4?q=%C3%BC"
        );
        let back = run(
            "punycode",
            json!({ "text": "xn--mnchen-3ya.de\nXN--53H.US\nhttps://xn--bcher-kva.example/x" }),
        )
        .unwrap();
        assert_eq!(back.text, "münchen.de\n☕.us\nhttps://bücher.example/x");
        let raw = run("punycode", json!({ "text": "bücher", "raw": true })).unwrap();
        assert_eq!(raw.text, "bcher-kva");
        let raw_back = run("punycode", json!({ "text": "bcher-kva", "raw": true })).unwrap();
        assert_eq!(raw_back.text, "bücher");
        let strict = run(
            "punycode",
            json!({ "text": "under_score.com", "strict": true }),
        )
        .unwrap_err();
        assert!(is_invalid(&strict));
        let lenient = run("punycode", json!({ "text": "under_score.com" })).unwrap();
        assert_eq!(lenient.text, "under_score.com");
        let bad = run("punycode-decode", json!({ "text": "xn--a.com" })).unwrap_err();
        assert!(is_invalid(&bad));
        let blank = run("punycode", json!({ "text": " \n " })).unwrap_err();
        assert_eq!(blank.to_string(), "pass at least one domain, URL or label");
    }

    #[test]
    fn jwk_thumbprints_and_problems() {
        let set = r#"{"keys":[
            {"kty":"EC","crv":"P-256","x":"MKBCTNIcKUSDii11ySs3526iDZ8AiTo7Tu6KPAqv7D4","y":"4Etl6SRW2YiLUrN5vfvVHuhp7x8PxltmWWlbbM4IFyM","use":"enc","kid":"1"},
            {"kty":"OKP","crv":"Ed25519","x":"11qYAYKxCrfVS_7TyWQHOg7hcvPapiMlrwIaaPcHURo","d":"nWGxne_9WmC6hEr0kuwsxERJxWl7MmkZcDusAxyuf2A","alg":"EdDSA"},
            {"kty":"oct","k":"AyM1SysPpbyDfgZld3umj1qzKObwVMkoqQ-EstJQLr_T-1qS0gZH75aKtMN3Yj0iPS4hcgUuTwjAzZr1Z9CAow","alg":"HS256","kid":"1"},
            {"kty":"RSA","n":"AQAB","e":"AQAB","alg":"ES256","use":"wrap"},
            {"kty":"EC","crv":"P-384","x":"AQAB","y":"!!"},
            {"crv":"P-256"},
            7
        ]}"#;
        let out = run("jwk-inspect", json!({ "text": set })).unwrap();
        assert_eq!(
            out.text,
            "7 keys
1. EC P-256 256-bit public key, kid 1, use enc
   thumbprint (SHA-256): cn-I_WNMClehiVp51i_0VpOENW1upEerA8sEam5hn-s
   problem: kid 1 is used by more than one key
2. OKP Ed25519 256-bit private key, alg EdDSA
   thumbprint (SHA-256): kPrK_qmxVWaYVA9wwBF6Iuo3vVzz7TxHCTwXBygrS4k
3. oct 512-bit secret key, kid 1, alg HS256
   thumbprint (SHA-256): y_x3gCJnL6oKGBBIXScabduwxTVy2Wd2bzRVEUbdUzc
   problem: kid 1 is used by more than one key
4. RSA 17-bit public key, alg ES256, use wrap
   thumbprint (SHA-256): fFSIqACAdZT1hI1UKd3RlrMVpjTald1WwlJtBezXa88
   problem: RSA keys shorter than 2048 bits are weak
   problem: `alg` ES256 does not fit a RSA key
   problem: `use` should be sig or enc, not wrap
5. EC P-384 384-bit public key
   problem: `x` is 3 bytes; P-384 needs 48
   problem: `y` is not base64url
6. unknown P-256 public key
   problem: missing required member `kty`
7. unknown public key
   problem: not a JSON object"
        );
        assert_eq!(out.data["count"], 7);
        assert_eq!(out.data["keys"][0]["bits"], 256);
        for bad in ["[]", "{\"keys\":{}}", "\"x\"", "{bad"] {
            let error = run("jwk-inspect", json!({ "text": bad })).unwrap_err();
            assert!(is_invalid(&error), "{bad}");
        }
    }

    #[test]
    fn helpers() {
        assert_eq!(bit_length(&[0, 0, 1]), 1);
        assert_eq!(bit_length(&[0x80, 0]), 16);
        assert_eq!(bit_length(&[]), 0);
        assert_eq!(hex_bytes("0x DE:ad").unwrap(), vec![0xde, 0xad]);
    }
}
