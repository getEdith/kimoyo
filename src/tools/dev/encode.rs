use std::path::Path;

use anyhow::Result;
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use data_encoding::{
    BASE32, BASE32_NOPAD, BASE32HEX, BASE32HEX_NOPAD, Encoding, HEXLOWER, HEXUPPER, Specification,
};
use serde_json::{Value, json};

use super::{detect_mime, extension_for, invalid, read_input};
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, file, flag, int, out, short, text};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "base64-encode",
            Category::Developer,
            "Encode text or any file as base64, standard or URL-safe, optionally as a data URL",
            params![
                text("text", "Text to encode").optional().pos(),
                file("input", "File to encode instead of text").optional(),
                choice("variant", "Alphabet: standard (+/) or url (-_)", &["standard", "url"]).default("standard"),
                flag("no_padding", "Leave out trailing = padding"),
                flag("data_url", "Produce a data: URL with the detected MIME type"),
                int("wrap", "Break lines after this many characters (76 for MIME, 0 for none)", 0, 1000).default("0"),
            ],
            base64_encode,
        )
        .examples(examples![
            example("Encode text", r##"{"text":"Hello, Zoë"}"##).expect("SGVsbG8sIFpvw6s="),
            example("URL-safe without padding", r##"{"text":"<<???>>","variant":"url","no_padding":true}"##).expect("PDw_Pz8-Pg"),
            example("Image as a data URL", r##"{"input":"{image}","data_url":true}"##).expect("data:image/png;base64,iVBORw0KGgo"),
        ])
        .aliases(aliases![
            alias("base64", "Encode text or files as base64"),
            alias("base64-encoder", "Encode to base64"),
            alias("base64-url-encode", "URL-safe base64 without padding").preset(&[("variant", "url"), ("no_padding", "true")]),
        ]),
        Tool::new(
            "base64-decode",
            Category::Developer,
            "Decode base64 or a data: URL; text is printed, binary data is saved to a file with the right extension",
            params![
                text("text", "Base64 (standard or URL-safe, padding optional) or a data: URL").pos(),
                flag("to_file", "Always save the decoded bytes to a file, even when they are text"),
                out("File to write binary output to"),
            ],
            base64_decode,
        )
        .examples(examples![
            example("Save a data URL as an image", r##"{"text":"data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==","output":"{out}/pixel.png"}"##).expect("\"mime\":\"image/png\""),
            example("Decode text", r##"{"text":"SGVsbG8sIFpvw6s="}"##).expect("Hello, Zoë"),
            example("URL-safe input", r##"{"text":"PDw_Pz8-Pg"}"##).expect("<<???>>"),
        ])
        .writes()
        .aliases(aliases![
            alias("base64-decoder", "Decode base64 back to text or a file"),
            alias("base64-to-file", "Turn base64 or a data URL back into a file").preset(&[("to_file", "true")]),
            alias("base64-to-image", "Turn a base64 image back into an image file").preset(&[("to_file", "true")]),
        ]),
        Tool::new(
            "data-uri",
            Category::Developer,
            "Turn any file into a base64 data URI with its MIME type detected, ready for HTML, CSS or Markdown",
            params![
                file("input", "File to embed").pos(),
                short("mime", "MIME type to use instead of the detected one").len(3, 255).optional(),
                choice("format", "Output form", &["data-uri", "css", "html", "markdown", "base64"]).default("data-uri"),
            ],
            data_uri,
        )
        .examples(examples![
            example("Image to a data URI", r##"{"input":"{image}"}"##).expect("data:image/png;base64,iVBORw0KGgo"),
            example("SVG as a CSS url()", r##"{"input":"{svg}","format":"css"}"##).expect("url(\"data:image/svg+xml;base64,"),
            example("Markdown image", r##"{"input":"{image}","format":"markdown"}"##).expect("![photo](data:image/png;base64,"),
        ])
        .aliases(aliases![
            alias("image-to-base64", "Image to a base64 data URI"),
            alias("file-to-base64", "Any file to base64"),
            alias("data-uri-generator", "Build a data URI from a file"),
        ]),
        Tool::new(
            "base32",
            Category::Developer,
            "Encode or decode base32 (RFC 4648 standard or extended hex, or Crockford)",
            params![
                text("text", "Text to encode, or base32 to decode").optional().pos(),
                file("input", "File to encode instead of text").optional(),
                choice("direction", "Encode or decode", &["encode", "decode"]).default("encode"),
                choice("variant", "Alphabet", &["standard", "hex", "crockford"]).default("standard"),
                flag("no_padding", "Leave out trailing = padding when encoding"),
            ],
            base32,
        )
        .examples(examples![
            example("Encode text", r##"{"text":"foobar"}"##).expect("MZXW6YTBOI======"),
            example("Decode", r##"{"text":"MZXW6YTBOI======","direction":"decode"}"##).expect("foobar"),
            example("Crockford alphabet", r##"{"text":"hello","variant":"crockford"}"##).expect("D1JPRV3F"),
        ])
        .aliases(aliases![
            alias("base32-encoder", "Encode to base32"),
            alias("base32-decoder", "Decode base32").preset(&[("direction", "decode")]),
        ]),
        Tool::new(
            "hex-encode",
            Category::Developer,
            "Encode text or a file as hexadecimal bytes",
            params![
                text("text", "Text to encode").optional().pos(),
                file("input", "File to encode instead of text").optional(),
                choice("separator", "Between bytes", &["none", "space", "colon", "comma"]).default("none"),
                flag("uppercase", "Use A-F instead of a-f"),
                flag("prefix", "Prefix every byte with 0x"),
            ],
            hex_encode,
        )
        .examples(examples![
            example("Bytes with 0x prefixes", r##"{"text":"Hi!","separator":"space","prefix":true}"##).expect("0x48 0x69 0x21"),
            example("Uppercase UTF-8 bytes", r##"{"text":"Zoë","uppercase":true}"##).expect("5A6FC3AB"),
            example("Encode a file with colons", r##"{"input":"{txt}","separator":"colon"}"##).expect("4b:69:6d:6f:79:6f"),
        ])
        .aliases(aliases![
            alias("hex-encoder", "Text to hex"),
            alias("text-to-hex", "Convert text to hexadecimal"),
        ]),
        Tool::new(
            "hex-decode",
            Category::Developer,
            "Decode hexadecimal bytes (any spacing, 0x or \\x prefixes) back to text or a file",
            params![
                text("text", "Hex digits; spaces, colons, commas, 0x and \\x are ignored").pos(),
                flag("to_file", "Always save the bytes to a file"),
                out("File to write binary output to"),
            ],
            hex_decode,
        )
        .examples(examples![
            example("Save raw bytes", r##"{"text":"de ad be ef","output":"{out}/bytes.bin"}"##).expect("Wrote "),
            example("Hex to text", r##"{"text":"48 65 6c 6c 6f"}"##).expect("Hello"),
            example("Escaped bytes", r##"{"text":"\\x5a\\x6f\\xc3\\xab"}"##).expect("Zoë"),
        ])
        .writes()
        .aliases(aliases![
            alias("hex-decoder", "Hex to text"),
            alias("hex-to-text", "Convert hexadecimal back to text"),
        ]),
    ]
}

fn wrap_lines(text: &str, width: usize) -> String {
    if width == 0 {
        return text.to_owned();
    }
    text.as_bytes()
        .chunks(width)
        .map(|chunk| String::from_utf8_lossy(chunk).into_owned())
        .collect::<Vec<_>>()
        .join("\n")
}

fn base64_encode(args: &Args) -> Result<Output> {
    let (bytes, path) = read_input(args, "text", "input")?;
    let url = args.str("variant")? == "url";
    let engine = match (url, args.bool("no_padding")) {
        (false, false) => &STANDARD,
        (false, true) => &STANDARD_NO_PAD,
        (true, false) => &URL_SAFE,
        (true, true) => &URL_SAFE_NO_PAD,
    };
    let encoded = engine.encode(&bytes);
    if args.bool("data_url") {
        let mime = detect_mime(&bytes, path.as_deref().map(Path::new));
        let uri = format!("data:{mime};base64,{}", STANDARD.encode(&bytes));
        return Ok(Output::with(
            uri.clone(),
            json!({ "result": uri, "mime": mime, "bytes": bytes.len() }),
        ));
    }
    let wrapped = wrap_lines(&encoded, args.usize("wrap")?);
    Ok(Output::with(
        wrapped.clone(),
        json!({ "result": wrapped, "bytes": bytes.len(), "length": encoded.len() }),
    ))
}

pub(super) fn decode_base64(raw: &str) -> Result<(Vec<u8>, Option<String>)> {
    let trimmed = raw.trim();
    let (mime, body) = match trimmed.strip_prefix("data:") {
        Some(rest) => {
            let (meta, payload) = rest
                .split_once(',')
                .ok_or_else(|| invalid("the data URL has no comma before its payload"))?;
            if !meta.ends_with(";base64") {
                let decoded = super::web::percent_decode(payload, false);
                let mime = if meta.is_empty() {
                    "text/plain".to_owned()
                } else {
                    meta.to_owned()
                };
                return Ok((decoded, Some(mime)));
            }
            let mime = meta.trim_end_matches(";base64");
            (
                Some(if mime.is_empty() {
                    "text/plain".to_owned()
                } else {
                    mime.to_owned()
                }),
                payload,
            )
        }
        None => (None, trimmed),
    };
    let cleaned: String = body
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            other => other,
        })
        .collect();
    let unpadded = cleaned.trim_end_matches('=');
    if let Some(bad) = unpadded
        .chars()
        .find(|c| !(c.is_ascii_alphanumeric() || *c == '+' || *c == '/'))
    {
        return Err(invalid(format!("`{bad}` is not a base64 character")));
    }
    let bytes = STANDARD_NO_PAD
        .decode(unpadded)
        .map_err(|error| invalid(format!("not valid base64: {error}")))?;
    Ok((bytes, mime))
}

fn emit_bytes(
    args: &Args,
    bytes: &[u8],
    mime: Option<&str>,
    base: &str,
    extra: Value,
) -> Result<Output> {
    let text = std::str::from_utf8(bytes).ok().filter(|text| {
        !text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    });
    let binary_mime = mime.is_some_and(|mime| {
        !mime.starts_with("text/") && !mime.contains("json") && !mime.contains("xml")
    });
    if let (Some(text), false, false, false) =
        (text, args.bool("to_file"), args.has("output"), binary_mime)
    {
        let mut data = json!({ "result": text, "bytes": bytes.len() });
        if let (Some(target), Value::Object(source)) = (data.as_object_mut(), extra) {
            target.extend(source);
        }
        return Ok(Output::with(text.to_owned(), data));
    }
    let detected = mime.map_or_else(|| detect_mime(bytes, None), str::to_owned);
    let ext = extension_for(bytes, Some(&detected));
    let path = output::target(args, None, base, "", &ext);
    output::write(&path, bytes)?;
    let mut data = json!({ "mime": detected, "bytes": bytes.len() });
    if let (Some(target), Value::Object(source)) = (data.as_object_mut(), extra) {
        target.extend(source);
    }
    Ok(Output::written(&[path], data))
}

fn base64_decode(args: &Args) -> Result<Output> {
    let (bytes, mime) = decode_base64(args.str("text")?)?;
    emit_bytes(args, &bytes, mime.as_deref(), "decoded", json!({}))
}

fn data_uri(args: &Args) -> Result<Output> {
    let path = args.path("input")?;
    let bytes = std::fs::read(&path)
        .map_err(|error| invalid(format!("cannot read {}: {error}", path.display())))?;
    let mime = match args.opt_str("mime") {
        Some(mime) => mime.to_owned(),
        None => detect_mime(&bytes, Some(&path)),
    };
    let encoded = STANDARD.encode(&bytes);
    let uri = format!("data:{mime};base64,{encoded}");
    let name = path.file_stem().map_or_else(
        || "file".to_owned(),
        |stem| stem.to_string_lossy().into_owned(),
    );
    let result = match args.str("format")? {
        "css" => format!("url(\"{uri}\")"),
        "html" if mime.starts_with("image/") => format!("<img src=\"{uri}\" alt=\"{name}\">"),
        "html" => format!("<a href=\"{uri}\" download=\"{name}\">{name}</a>"),
        "markdown" => format!("![{name}]({uri})"),
        "base64" => encoded,
        _ => uri.clone(),
    };
    Ok(Output::with(
        result.clone(),
        json!({ "result": result, "mime": mime, "bytes": bytes.len(), "data_uri_length": uri.len() }),
    ))
}

fn base32_encoding(variant: &str, padding: bool) -> Result<Encoding> {
    Ok(match (variant, padding) {
        ("hex", true) => BASE32HEX.clone(),
        ("hex", false) => BASE32HEX_NOPAD.clone(),
        ("crockford", _) => {
            let mut spec = Specification::new();
            spec.symbols.push_str("0123456789ABCDEFGHJKMNPQRSTVWXYZ");
            spec.translate.from.push_str("abcdefghjkmnpqrstvwxyzOoIiLl");
            spec.translate.to.push_str("ABCDEFGHJKMNPQRSTVWXYZ001111");
            spec.encoding()?
        }
        (_, true) => BASE32.clone(),
        _ => BASE32_NOPAD.clone(),
    })
}

fn base32(args: &Args) -> Result<Output> {
    let variant = args.str("variant")?;
    if args.str("direction")? == "decode" {
        let raw = args
            .opt_str("text")
            .ok_or_else(|| invalid("pass the base32 `text` to decode"))?;
        let mut cleaned: String = raw
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .collect();
        if variant != "crockford" {
            cleaned = cleaned.trim_end_matches('=').to_ascii_uppercase();
        }
        let encoding = base32_encoding(variant, false)?;
        let bytes = encoding
            .decode(cleaned.as_bytes())
            .map_err(|error| invalid(format!("not valid base32: {error}")))?;
        let (result, binary) = match String::from_utf8(bytes.clone()) {
            Ok(text) => (text, false),
            Err(_) => (HEXLOWER.encode(&bytes), true),
        };
        let shown = if binary {
            format!("(binary data, shown as hex)\n{result}")
        } else {
            result.clone()
        };
        return Ok(Output::with(
            shown,
            json!({ "result": result, "binary": binary, "bytes": bytes.len() }),
        ));
    }
    let (bytes, _) = read_input(args, "text", "input")?;
    let encoded = base32_encoding(variant, !args.bool("no_padding"))?.encode(&bytes);
    Ok(Output::with(
        encoded.clone(),
        json!({ "result": encoded, "bytes": bytes.len() }),
    ))
}

fn hex_encode(args: &Args) -> Result<Output> {
    let (bytes, _) = read_input(args, "text", "input")?;
    let encoding = if args.bool("uppercase") {
        &HEXUPPER
    } else {
        &HEXLOWER
    };
    let prefix = if args.bool("prefix") { "0x" } else { "" };
    let separator = match args.str("separator")? {
        "space" => " ",
        "colon" => ":",
        "comma" => ", ",
        _ => "",
    };
    let result = if prefix.is_empty() && separator.is_empty() {
        encoding.encode(&bytes)
    } else {
        bytes
            .iter()
            .map(|byte| format!("{prefix}{}", encoding.encode(&[*byte])))
            .collect::<Vec<_>>()
            .join(separator)
    };
    Ok(Output::with(
        result.clone(),
        json!({ "result": result, "bytes": bytes.len() }),
    ))
}

pub(super) fn clean_hex(raw: &str) -> Result<Vec<u8>> {
    let lowered = raw
        .to_ascii_lowercase()
        .replace("0x", "")
        .replace("\\x", "");
    let digits: String = lowered
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, ':' | ',' | '-' | ';'))
        .collect();
    if let Some(bad) = digits.chars().find(|c| !c.is_ascii_hexdigit()) {
        return Err(invalid(format!("`{bad}` is not a hex digit")));
    }
    if digits.len() % 2 == 1 {
        return Err(invalid(format!(
            "hex needs an even number of digits, got {}",
            digits.len()
        )));
    }
    HEXLOWER
        .decode(digits.as_bytes())
        .map_err(|error| invalid(format!("not valid hex: {error}")))
}

fn hex_decode(args: &Args) -> Result<Output> {
    let bytes = clean_hex(args.str("text")?)?;
    emit_bytes(args, &bytes, None, "decoded", json!({}))
}

#[cfg(test)]
mod tests {
    use serde_json::Map;

    use super::*;
    use crate::spec::validate;

    fn run(name: &str, args: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    const RFC4648: [(&str, &str, &str, &str); 7] = [
        ("", "", "", ""),
        ("f", "Zg==", "MY======", "CO======"),
        ("fo", "Zm8=", "MZXQ====", "CPNG===="),
        ("foo", "Zm9v", "MZXW6===", "CPNMU==="),
        ("foob", "Zm9vYg==", "MZXW6YQ=", "CPNMUOG="),
        ("fooba", "Zm9vYmE=", "MZXW6YTB", "CPNMUOJ1"),
        ("foobar", "Zm9vYmFy", "MZXW6YTBOI======", "CPNMUOJ1E8======"),
    ];

    #[test]
    fn rfc4648_vectors() {
        for (plain, b64, b32, b32hex) in RFC4648.iter().skip(1) {
            assert_eq!(
                run("base64-encode", json!({ "text": plain })).unwrap().text,
                *b64
            );
            assert_eq!(
                run("base64-decode", json!({ "text": b64 })).unwrap().text,
                *plain
            );
            assert_eq!(run("base32", json!({ "text": plain })).unwrap().text, *b32);
            assert_eq!(
                run("base32", json!({ "text": plain, "variant": "hex" }))
                    .unwrap()
                    .text,
                *b32hex
            );
            assert_eq!(
                run("base32", json!({ "text": b32, "direction": "decode" }))
                    .unwrap()
                    .text,
                *plain
            );
            assert_eq!(
                run(
                    "base32",
                    json!({ "text": b32hex, "direction": "decode", "variant": "hex" })
                )
                .unwrap()
                .text,
                *plain
            );
        }
        assert_eq!(RFC4648[0].1, "");
    }

    #[test]
    fn url_safe_and_data_urls() {
        let out = run(
            "base64-encode",
            json!({ "text": "<<???>>", "variant": "url", "no_padding": true }),
        )
        .unwrap();
        assert_eq!(out.text, "PDw_Pz8-Pg");
        assert_eq!(
            run("base64-decode", json!({ "text": "PDw_Pz8-Pg" }))
                .unwrap()
                .text,
            "<<???>>"
        );
        assert_eq!(
            run(
                "base64-decode",
                json!({ "text": "data:text/plain;base64,aGk=" })
            )
            .unwrap()
            .text,
            "hi"
        );
        assert_eq!(
            run("base64-decode", json!({ "text": "data:,a%20b" }))
                .unwrap()
                .text,
            "a b"
        );
        let out = run(
            "base64-encode",
            json!({ "text": "hello", "data_url": true }),
        )
        .unwrap();
        assert_eq!(out.text, "data:text/plain;base64,aGVsbG8=");
        assert!(run("base64-decode", json!({ "text": "a$b" })).is_err());
    }

    #[test]
    fn decodes_binary_to_file() {
        let dir = tempfile::tempdir().unwrap();
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
        let target = dir.path().join("out/");
        let out = run(
            "base64-decode",
            json!({ "text": png, "output": format!("{}/", target.display()) }),
        )
        .unwrap();
        assert_eq!(out.files.len(), 1);
        assert_eq!(out.files[0].extension().unwrap(), "png");
        assert_eq!(out.data["mime"], "image/png");
        let input = dir.path().join("pixel.png");
        std::fs::write(&input, STANDARD.decode(png).unwrap()).unwrap();
        let out = run("data-uri", json!({ "input": input.display().to_string() })).unwrap();
        assert_eq!(out.text, format!("data:image/png;base64,{png}"));
    }

    #[test]
    fn hex_round_trip() {
        let out = run(
            "hex-encode",
            json!({ "text": "Hi!", "separator": "space", "prefix": true }),
        )
        .unwrap();
        assert_eq!(out.text, "0x48 0x69 0x21");
        assert_eq!(
            run("hex-decode", json!({ "text": "0x48 0x69 0x21" }))
                .unwrap()
                .text,
            "Hi!"
        );
        assert_eq!(
            run("hex-decode", json!({ "text": "\\x48\\x69" }))
                .unwrap()
                .text,
            "Hi"
        );
        assert!(run("hex-decode", json!({ "text": "abc" })).is_err());
        let out = run("base32", json!({ "text": "hello", "variant": "crockford" })).unwrap();
        assert_eq!(out.text, "D1JPRV3F");
        assert_eq!(
            run(
                "base32",
                json!({ "text": "d1jprv3f", "variant": "crockford", "direction": "decode" })
            )
            .unwrap()
            .text,
            "hello"
        );
    }

    fn bytes_file(dir: &std::path::Path, name: &str, bytes: &[u8]) -> String {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path.display().to_string()
    }

    #[test]
    fn encodes_invalid_utf8_files() {
        let dir = tempfile::tempdir().unwrap();
        let input = bytes_file(dir.path(), "bad.bin", &[0xFF, 0xFE, 0x00, b'a', b'b', b'c']);
        assert_eq!(
            run("base64-encode", json!({ "input": input }))
                .unwrap()
                .text,
            "//4AYWJj"
        );
        assert_eq!(
            run(
                "base64-encode",
                json!({ "input": input, "variant": "url", "no_padding": true })
            )
            .unwrap()
            .text,
            "__4AYWJj"
        );
        assert_eq!(
            run(
                "hex-encode",
                json!({ "input": input, "separator": "comma" })
            )
            .unwrap()
            .text,
            "ff, fe, 00, 61, 62, 63"
        );
        assert_eq!(
            run("base32", json!({ "input": input })).unwrap().text,
            "777AAYLCMM======"
        );
        let out = run("base64-encode", json!({ "input": input, "data_url": true })).unwrap();
        assert_eq!(out.text, "data:application/octet-stream;base64,//4AYWJj");
        assert!(run("base64-encode", json!({ "text": "a", "input": input })).is_err());
    }

    #[test]
    fn decodes_binary_with_bin_extension() {
        let dir = tempfile::tempdir().unwrap();
        let out = run(
            "base64-decode",
            json!({ "text": "//4AYWJj", "output": format!("{}/", dir.path().display()) }),
        )
        .unwrap();
        assert_eq!(out.files[0], dir.path().join("decoded.bin"));
        assert_eq!(
            std::fs::read(&out.files[0]).unwrap(),
            [0xFF, 0xFE, 0x00, b'a', b'b', b'c']
        );
        assert_eq!(out.data["mime"], "application/octet-stream");
        let target = dir.path().join("raw.dat");
        let out = run(
            "hex-decode",
            json!({ "text": "00 01 ff", "output": target.display().to_string() }),
        )
        .unwrap();
        assert_eq!(out.files, std::slice::from_ref(&target));
        assert_eq!(std::fs::read(&target).unwrap(), [0, 1, 255]);
        let out = run(
            "base64-decode",
            json!({ "text": "aGk=", "to_file": true, "output": dir.path().join("hi.txt").display().to_string() }),
        )
        .unwrap();
        assert_eq!(std::fs::read(&out.files[0]).unwrap(), b"hi");
    }

    #[test]
    fn tolerant_base64_input() {
        assert_eq!(
            run("base64-encode", json!({ "text": "Zoë", "wrap": 4 }))
                .unwrap()
                .text,
            "Wm/D\nqw=="
        );
        assert_eq!(
            run("base64-decode", json!({ "text": "  Wm/D\nqw  " }))
                .unwrap()
                .text,
            "Zoë"
        );
        assert_eq!(
            run("base64-decode", json!({ "text": "8J+YgA" }))
                .unwrap()
                .text,
            "😀"
        );
        assert_eq!(
            run(
                "base64-decode",
                json!({ "text": "data:application/json;base64,eyJhIjoxfQ==" })
            )
            .unwrap()
            .text,
            "{\"a\":1}"
        );
        for bad in ["a$b", "data:text/plain;base64", "A"] {
            let error = run("base64-decode", json!({ "text": bad })).unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{bad}"
            );
        }
    }

    #[test]
    fn base32_and_hex_edges() {
        assert_eq!(
            run("base32", json!({ "text": "fooba", "no_padding": true }))
                .unwrap()
                .text,
            "MZXW6YTB"
        );
        assert_eq!(
            run(
                "base32",
                json!({ "text": "mzxw6yq", "direction": "decode" })
            )
            .unwrap()
            .text,
            "foob"
        );
        let out = run(
            "base32",
            json!({ "text": "74======", "direction": "decode" }),
        )
        .unwrap();
        assert_eq!(out.text, "(binary data, shown as hex)\nff");
        assert_eq!(out.data["binary"], true);
        assert!(
            run("base32", json!({ "text": "zz", "direction": "decode" }))
                .unwrap_err()
                .downcast_ref::<crate::spec::Invalid>()
                .is_some()
        );
        assert!(run("base32", json!({ "direction": "decode" })).is_err());
        assert_eq!(
            run(
                "hex-encode",
                json!({ "text": "Zoë", "uppercase": true, "separator": "colon" })
            )
            .unwrap()
            .text,
            "5A:6F:C3:AB"
        );
        assert_eq!(
            run("hex-decode", json!({ "text": "0x5A,0x6F;c3-ab" }))
                .unwrap()
                .text,
            "Zoë"
        );
        assert!(run("hex-decode", json!({ "text": "zz" })).is_err());
    }

    #[test]
    fn data_uri_forms() {
        let dir = tempfile::tempdir().unwrap();
        let input = bytes_file(dir.path(), "notes.txt", b"hello");
        assert_eq!(
            run("data-uri", json!({ "input": input, "format": "html" }))
                .unwrap()
                .text,
            "<a href=\"data:text/plain;base64,aGVsbG8=\" download=\"notes\">notes</a>"
        );
        assert_eq!(
            run(
                "data-uri",
                json!({ "input": input, "mime": "text/markdown", "format": "css" })
            )
            .unwrap()
            .text,
            "url(\"data:text/markdown;base64,aGVsbG8=\")"
        );
        assert_eq!(
            run("data-uri", json!({ "input": input, "format": "base64" }))
                .unwrap()
                .text,
            "aGVsbG8="
        );
    }
}
