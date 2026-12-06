use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use data_encoding::BASE32_NOPAD;
use serde_json::json;

use super::hashes::{Algo, hmac};
use super::{invalid, random_bytes};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, int, short};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "totp-generator",
            Category::Security,
            "Show the current TOTP two-factor code from a Base32 secret or otpauth:// URI, or create a new secret",
            params![
                short("secret", "Base32 secret or a full otpauth://totp/ URI").len(1, 2000).optional(),
                flag("new", "Create a new random secret and its otpauth:// URI"),
                choice("algorithm", "HMAC algorithm (default: from the URI, else sha1)", &["sha1", "sha256", "sha512"]).optional(),
                int("digits", "Code length (default: from the URI, else 6)", 6, 8).optional(),
                int("period", "Seconds each code is valid (default: from the URI, else 30)", 5, 300).optional(),
                short("issuer", "Issuer shown in authenticator apps, for new secrets").len(1, 100).optional(),
                short("account", "Account name shown in authenticator apps, for new secrets").len(1, 200).optional(),
                int("time", "Unix time in seconds to compute the code for (default: now)", 0, 32_503_680_000).optional(),
            ],
            totp_generator,
        )
        .examples(examples![
            example("Code for a Base32 secret at a fixed time", r##"{"secret":"GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ","time":59,"digits":8}"##)
                .expect("94287082"),
            example(
                "Code from an otpauth:// URI",
                r##"{"secret":"otpauth://totp/ACME%20Co:alice@example.com?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=ACME%20Co&digits=8","time":1111111109}"##
            )
            .expect("07081804"),
            example("Create a new secret", r##"{"new":true,"issuer":"Kimoyo","account":"ada@example.com"}"##)
                .expect("otpauth://totp/Kimoyo:ada%40example.com?secret="),
        ])
        .aliases(aliases![
            alias("2fa-code-generator", "Get the current two-factor authentication code"),
            alias("otp-generator", "Generate one-time passwords"),
        ]),
    ]
}

pub fn hotp(secret: &[u8], counter: u64, algo: Algo, digits: u32) -> Result<String> {
    let mac = hmac(algo, secret, &counter.to_be_bytes())?;
    let offset = usize::from(mac.last().copied().unwrap_or_default() & 0x0f);
    let window = mac
        .get(offset..offset + 4)
        .and_then(|slice| <[u8; 4]>::try_from(slice).ok())
        .context("HMAC output too short")?;
    let binary = u32::from_be_bytes(window) & 0x7fff_ffff;
    let code = binary % 10u32.pow(digits);
    Ok(format!("{code:0width$}", width = digits as usize))
}

fn algo(name: &str) -> Result<Algo> {
    match name.to_ascii_lowercase().as_str() {
        "sha1" => Ok(Algo::Sha1),
        "sha256" => Ok(Algo::Sha256),
        "sha512" => Ok(Algo::Sha512),
        other => Err(invalid(format!(
            "unsupported TOTP algorithm `{other}`; use SHA1, SHA256 or SHA512"
        ))),
    }
}

fn decode_secret(text: &str) -> Result<Vec<u8>> {
    let cleaned: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != '=')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let bytes = BASE32_NOPAD
        .decode(cleaned.as_bytes())
        .map_err(|_| invalid("`secret` is not valid Base32 (letters A to Z and digits 2 to 7)"))?;
    if bytes.is_empty() {
        return Err(invalid("`secret` decodes to zero bytes"));
    }
    Ok(bytes)
}

fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[derive(Debug, Default)]
struct UriParts {
    secret: Option<String>,
    algorithm: Option<String>,
    digits: Option<u32>,
    period: Option<u64>,
    issuer: Option<String>,
    label: Option<String>,
}

fn parse_uri(text: &str) -> Result<UriParts> {
    let url = url::Url::parse(text)
        .map_err(|error| invalid(format!("`secret` is not a valid otpauth:// URI: {error}")))?;
    if url.scheme() != "otpauth" {
        return Err(invalid("`secret` URI must start with otpauth://"));
    }
    if url.host_str() != Some("totp") {
        return Err(invalid(
            "only otpauth://totp/ URIs are supported (HOTP counters are not)",
        ));
    }
    let mut parts = UriParts {
        label: Some(percent_decode(url.path().trim_start_matches('/')))
            .filter(|label| !label.is_empty()),
        ..UriParts::default()
    };
    for (key, value) in url.query_pairs() {
        let value = value.into_owned();
        match key.to_ascii_lowercase().as_str() {
            "secret" => parts.secret = Some(value),
            "algorithm" => parts.algorithm = Some(value),
            "digits" => {
                parts.digits = Some(
                    value
                        .parse()
                        .ok()
                        .filter(|digits| (6..=8).contains(digits))
                        .ok_or_else(|| {
                            invalid(format!("URI digits `{value}` must be 6, 7 or 8"))
                        })?,
                );
            }
            "period" => {
                parts.period = Some(
                    value
                        .parse()
                        .ok()
                        .filter(|period| (5..=300).contains(period))
                        .ok_or_else(|| {
                            invalid(format!("URI period `{value}` must be 5 to 300 seconds"))
                        })?,
                );
            }
            "issuer" => parts.issuer = Some(value),
            _ => {}
        }
    }
    if parts.secret.is_none() {
        return Err(invalid("the otpauth:// URI has no secret parameter"));
    }
    Ok(parts)
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        let decoded = (byte == b'%')
            .then(|| bytes.get(index + 1..index + 3))
            .flatten()
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        if let Some(value) = decoded {
            out.push(value);
            index += 3;
        } else {
            out.push(byte);
            index += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn now() -> Result<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("the system clock is before 1970")?
        .as_secs())
}

fn totp_generator(args: &Args) -> Result<Output> {
    let creating = args.bool("new");
    let given = args.opt_str("secret");
    if creating == given.is_some() {
        return Err(invalid(
            "pass either `secret` to read a code or `new` to create a secret",
        ));
    }
    let mut parts = UriParts::default();
    if let Some(text) = given {
        if text
            .trim_start()
            .to_ascii_lowercase()
            .starts_with("otpauth:")
        {
            parts = parse_uri(text.trim())?;
        } else {
            parts.secret = Some(text.to_owned());
        }
    }
    let algorithm_name = args
        .opt_str("algorithm")
        .map(str::to_owned)
        .or(parts.algorithm.clone())
        .unwrap_or_else(|| "sha1".to_owned());
    let algo = algo(&algorithm_name)?;
    let digits = args
        .opt_int("digits")
        .map(|value| value as u32)
        .or(parts.digits)
        .unwrap_or(6);
    let period = args
        .opt_int("period")
        .map(|value| value as u64)
        .or(parts.period)
        .unwrap_or(30);
    let secret = if creating {
        random_bytes(algo.digest_len())?
    } else {
        decode_secret(parts.secret.as_deref().unwrap_or_default())?
    };
    let time = args
        .opt_int("time")
        .map_or_else(now, |value| Ok(value as u64))?;
    let counter = time / period;
    let code = hotp(&secret, counter, algo, digits)?;
    let next = hotp(&secret, counter + 1, algo, digits)?;
    let remaining = period - time % period;
    let algorithm = algo.name().to_ascii_uppercase();
    let mut data = json!({
        "code": code,
        "next_code": next,
        "seconds_remaining": remaining,
        "period": period,
        "digits": digits,
        "algorithm": algorithm,
        "time": time,
    });
    let mut text = format!("{code}  ({remaining}s left, next {next})");
    if creating {
        let encoded = BASE32_NOPAD.encode(&secret);
        let issuer = args.opt_str("issuer");
        let account = args.opt_str("account").unwrap_or("user");
        let label = issuer.map_or_else(
            || percent_encode(account),
            |issuer| format!("{}:{}", percent_encode(issuer), percent_encode(account)),
        );
        let mut uri = format!(
            "otpauth://totp/{label}?secret={encoded}&algorithm={algorithm}&digits={digits}&period={period}"
        );
        if let Some(issuer) = issuer {
            uri.push_str(&format!("&issuer={}", percent_encode(issuer)));
        }
        text = format!("secret: {encoded}\nuri: {uri}\ncode: {text}");
        if let Some(map) = data.as_object_mut() {
            drop(map.insert("secret".to_owned(), json!(encoded)));
            drop(map.insert("uri".to_owned(), json!(uri)));
        }
    } else if let Some(map) = data.as_object_mut() {
        if let Some(issuer) = parts.issuer {
            drop(map.insert("issuer".to_owned(), json!(issuer)));
        }
        if let Some(label) = parts.label {
            drop(map.insert("label".to_owned(), json!(label)));
        }
    }
    Ok(Output::with(text, data))
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::spec::validate;

    fn run(value: Value) -> Result<Output> {
        let tool = tools().into_iter().next().unwrap();
        let map = value.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn rfc_6238_vectors() {
        let sha1 = b"12345678901234567890";
        let sha256 = b"12345678901234567890123456789012";
        let sha512 = b"1234567890123456789012345678901234567890123456789012345678901234";
        let cases: [(u64, &str, &str, &str); 6] = [
            (59, "94287082", "46119246", "90693936"),
            (1111111109, "07081804", "68084774", "25091201"),
            (1111111111, "14050471", "67062674", "99943326"),
            (1234567890, "89005924", "91819424", "93441116"),
            (2000000000, "69279037", "90698825", "38618901"),
            (20000000000, "65353130", "77737706", "47863826"),
        ];
        for (time, one, two, five) in cases {
            assert_eq!(hotp(sha1, time / 30, Algo::Sha1, 8).unwrap(), one);
            assert_eq!(hotp(sha256, time / 30, Algo::Sha256, 8).unwrap(), two);
            assert_eq!(hotp(sha512, time / 30, Algo::Sha512, 8).unwrap(), five);
        }
    }

    #[test]
    fn reads_secrets_and_uris() {
        let secret = BASE32_NOPAD.encode(b"12345678901234567890");
        let output = run(json!({ "secret": secret, "time": 59, "digits": 8 })).unwrap();
        assert_eq!(output.data["code"], "94287082");
        assert_eq!(output.data["seconds_remaining"], 1);
        let uri = format!(
            "otpauth://totp/ACME%20Co:alice@example.com?secret={secret}&issuer=ACME%20Co&digits=8&algorithm=SHA1"
        );
        let output = run(json!({ "secret": uri, "time": 1111111109 })).unwrap();
        assert_eq!(output.data["code"], "07081804");
        assert_eq!(output.data["issuer"], "ACME Co");
        assert_eq!(output.data["label"], "ACME Co:alice@example.com");
        assert!(run(json!({ "secret": "not base32!" })).is_err());
        assert!(run(json!({})).is_err());
    }

    #[test]
    fn creates_new_secrets() {
        let output = run(json!({ "new": true, "issuer": "My Site", "account": "bob" })).unwrap();
        let uri = output.data["uri"].as_str().unwrap().to_owned();
        assert!(uri.starts_with("otpauth://totp/My%20Site:bob?secret="));
        let time = output.data["time"].as_i64().unwrap();
        let again = run(json!({ "secret": uri, "time": time })).unwrap();
        assert_eq!(again.data["code"], output.data["code"]);
        assert_eq!(output.data["secret"].as_str().unwrap().len(), 32);
    }
}
