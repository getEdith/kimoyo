use std::collections::HashSet;

use anyhow::Result;
use rand::Rng as _;
use serde_json::json;
use uuid::Uuid;

use super::invalid;
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, int, short};
use crate::{aliases, examples, params};

const NANOID_ALPHABET: &str = "_-0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "uuid",
            Category::Developer,
            "Generate UUIDs: random v4, time-ordered v7, name-based v5, nil or max, in several formats",
            params![
                choice("version", "UUID version", &["v4", "v7", "v5", "nil", "max"]).default("v4"),
                int("count", "How many to generate", 1, 10_000).default("1"),
                short("namespace", "v5 namespace: dns, url, oid, x500 or any UUID").len(1, 64).default("dns"),
                short("name", "v5 name to hash, such as example.com").len(1, 2000).optional(),
                choice("format", "Output format", &["standard", "uppercase", "braces", "urn", "compact"]).default("standard"),
            ],
            uuid_generate,
        )
        .examples(examples![
            example("Name-based v5", r##"{"version":"v5","namespace":"dns","name":"example.com"}"##).expect("cfbff0d1-9375-5685-968c-48ce8b15ae17"),
            example("Five time-ordered v7", r##"{"version":"v7","count":5}"##).expect("\"count\":5"),
            example("Nil UUID in braces", r##"{"version":"nil","format":"braces"}"##).expect("{00000000-0000-0000-0000-000000000000}"),
        ])
        .aliases(aliases![
            alias("uuid-generator", "Generate UUIDs"),
            alias("guid-generator", "Generate GUIDs"),
            alias("uuid-v4", "Random UUID v4").preset(&[("version", "v4")]),
            alias("uuid-v7", "Time-ordered UUID v7").preset(&[("version", "v7")]),
            alias("uuid-v5", "Name-based UUID v5").preset(&[("version", "v5")]),
        ]),
        Tool::new(
            "uuid-inspect",
            Category::Developer,
            "Validate a UUID and show its version, variant, embedded timestamp and other forms",
            params![short("uuid", "UUID in any common form (hyphens, braces, urn:uuid:, no hyphens)").len(32, 64).pos()],
            uuid_inspect,
        )
        .examples(examples![
            example("Read a v7 timestamp", r##"{"uuid":"017F22E2-79B0-7CC3-98C4-DC0C0C07398F"}"##).expect("Time:     2022-02-22T19:22:22Z"),
            example("URN form", r##"{"uuid":"urn:uuid:cfbff0d1-9375-5685-968c-48ce8b15ae17"}"##).expect("name-based SHA-1 (v5)"),
        ])
        .aliases(aliases![
            alias("uuid-validator", "Check whether a UUID is valid"),
            alias("uuid-parser", "Parse a UUID and read its version and time"),
        ]),
        Tool::new(
            "nanoid",
            Category::Developer,
            "Generate compact, URL-safe Nano IDs with a custom size or alphabet",
            params![
                int("size", "Characters per ID", 2, 256).default("21"),
                int("count", "How many to generate", 1, 10_000).default("1"),
                short("alphabet", "Characters to draw from").len(2, 256).default(NANOID_ALPHABET),
            ],
            nanoid,
        )
        .examples(examples![
            example("Default Nano ID", r##"{}"##).expect("\"count\":1"),
            example("Short numeric codes", r##"{"size":6,"count":3,"alphabet":"0123456789"}"##).expect("\"count\":3"),
        ])
        .aliases(aliases![alias("nanoid-generator", "Generate Nano IDs")]),
        Tool::new(
            "random-string",
            Category::Developer,
            "Generate random strings from letters, digits, hex, symbols or your own alphabet",
            params![
                int("length", "Characters per string", 1, 4096).default("16"),
                int("count", "How many strings", 1, 1000).default("1"),
                choice(
                    "charset",
                    "Characters to use",
                    &["alphanumeric", "letters", "lowercase", "uppercase", "digits", "hex", "base64url", "symbols"]
                )
                .default("alphanumeric"),
                short("alphabet", "Custom characters to use instead of `charset`").len(2, 1024).optional(),
                flag("exclude_similar", "Leave out look-alike characters such as 0 O o 1 l I"),
            ],
            random_string,
        )
        .examples(examples![
            example("128-bit hex token", r##"{"length":32,"charset":"hex"}"##).expect("\"entropy_bits\":128.0"),
            example("Readable codes", r##"{"length":10,"count":3,"charset":"uppercase","exclude_similar":true}"##).expect("\"alphabet_size\":24"),
        ])
        .aliases(aliases![
            alias("random-string-generator", "Random strings of any length"),
            alias("random-token", "Random token for API keys or secrets"),
        ]),
    ]
}

fn format_uuid(id: &Uuid, format: &str) -> String {
    match format {
        "uppercase" => id.hyphenated().to_string().to_uppercase(),
        "braces" => id.braced().to_string(),
        "urn" => id.urn().to_string(),
        "compact" => id.simple().to_string(),
        _ => id.hyphenated().to_string(),
    }
}

fn namespace(raw: &str) -> Result<Uuid> {
    Ok(match raw.to_ascii_lowercase().as_str() {
        "dns" => Uuid::NAMESPACE_DNS,
        "url" => Uuid::NAMESPACE_URL,
        "oid" => Uuid::NAMESPACE_OID,
        "x500" => Uuid::NAMESPACE_X500,
        _ => Uuid::parse_str(raw)
            .map_err(|_| invalid("`namespace` must be dns, url, oid, x500 or a UUID"))?,
    })
}

fn uuid_generate(args: &Args) -> Result<Output> {
    let version = args.str("version")?;
    let count = args.usize("count")?;
    let format = args.str("format")?;
    let ids: Vec<String> = match version {
        "v5" => {
            let name = args
                .opt_str("name")
                .ok_or_else(|| invalid("v5 UUIDs need `name`, the value to hash"))?;
            let id = Uuid::new_v5(&namespace(args.str("namespace")?)?, name.as_bytes());
            vec![format_uuid(&id, format); count]
        }
        "nil" => vec![format_uuid(&Uuid::nil(), format); count],
        "max" => vec![format_uuid(&Uuid::max(), format); count],
        "v7" => (0..count)
            .map(|_| format_uuid(&Uuid::now_v7(), format))
            .collect(),
        _ => (0..count)
            .map(|_| format_uuid(&Uuid::new_v4(), format))
            .collect(),
    };
    Ok(Output::with(
        ids.join("\n"),
        json!({ "version": version, "count": ids.len(), "uuids": ids }),
    ))
}

fn uuid_inspect(args: &Args) -> Result<Output> {
    let raw = args.str("uuid")?.trim();
    let id = Uuid::parse_str(raw).map_err(|error| invalid(format!("not a valid UUID: {error}")))?;
    let version = id.get_version_num();
    let variant = format!("{:?}", id.get_variant());
    let timestamp = id.get_timestamp().map(|ts| {
        let (seconds, nanos) = ts.to_unix();
        let millis = seconds as i64 * 1000 + i64::from(nanos / 1_000_000);
        let iso = jiff::Timestamp::from_millisecond(millis)
            .map_or_else(|_| String::new(), |t| t.to_string());
        json!({ "unix_milliseconds": millis, "utc": iso })
    });
    let kind = match version {
        0 if id.is_nil() => "nil",
        1 => "time-based (v1)",
        2 => "DCE security (v2)",
        3 => "name-based MD5 (v3)",
        4 => "random (v4)",
        5 => "name-based SHA-1 (v5)",
        6 => "reordered time (v6)",
        7 => "Unix time-ordered (v7)",
        8 => "custom (v8)",
        _ if id.is_max() => "max",
        _ => "unknown",
    };
    let mut text = format!(
        "Valid UUID\nStandard: {}\nVersion:  {version} {kind}\nVariant:  {variant}\nURN:      {}\nCompact:  {}",
        id.hyphenated(),
        id.urn(),
        id.simple()
    );
    if let Some(ts) = &timestamp {
        text.push_str(&format!(
            "\nTime:     {}",
            ts["utc"].as_str().unwrap_or_default()
        ));
    }
    Ok(Output::with(
        text,
        json!({
            "valid": true,
            "uuid": id.hyphenated().to_string(),
            "version": version,
            "kind": kind,
            "variant": variant,
            "urn": id.urn().to_string(),
            "compact": id.simple().to_string(),
            "timestamp": timestamp,
        }),
    ))
}

fn draw(alphabet: &[char], length: usize, count: usize) -> Vec<String> {
    let mut rng = rand::rng();
    (0..count)
        .map(|_| {
            (0..length)
                .map(|_| alphabet[rng.random_range(0..alphabet.len())])
                .collect()
        })
        .collect()
}

fn unique_chars(text: &str) -> Vec<char> {
    let mut seen = HashSet::new();
    text.chars().filter(|c| seen.insert(*c)).collect()
}

fn nanoid(args: &Args) -> Result<Output> {
    let alphabet = unique_chars(args.str("alphabet")?);
    if alphabet.len() < 2 {
        return Err(invalid(
            "`alphabet` needs at least two different characters",
        ));
    }
    let ids = draw(&alphabet, args.usize("size")?, args.usize("count")?);
    Ok(Output::with(
        ids.join("\n"),
        json!({ "count": ids.len(), "ids": ids }),
    ))
}

fn random_string(args: &Args) -> Result<Output> {
    let source = match args.opt_str("alphabet") {
        Some(custom) => custom.to_owned(),
        None => match args.str("charset")? {
            "letters" => "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ".to_owned(),
            "lowercase" => "abcdefghijklmnopqrstuvwxyz".to_owned(),
            "uppercase" => "ABCDEFGHIJKLMNOPQRSTUVWXYZ".to_owned(),
            "digits" => "0123456789".to_owned(),
            "hex" => "0123456789abcdef".to_owned(),
            "base64url" => NANOID_ALPHABET.to_owned(),
            "symbols" => (33u8..=126).map(char::from).collect(),
            _ => "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789".to_owned(),
        },
    };
    let mut alphabet = unique_chars(&source);
    if args.bool("exclude_similar") {
        alphabet.retain(|c| !"0Oo1lI|`'\"".contains(*c));
    }
    if alphabet.len() < 2 {
        return Err(invalid(
            "the alphabet needs at least two different characters",
        ));
    }
    let length = args.usize("length")?;
    let strings = draw(&alphabet, length, args.usize("count")?);
    let entropy = (length as f64 * (alphabet.len() as f64).log2() * 10.0).round() / 10.0;
    Ok(Output::with(
        strings.join("\n"),
        json!({ "count": strings.len(), "strings": strings, "entropy_bits": entropy, "alphabet_size": alphabet.len() }),
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::{Map, Value};

    use super::*;
    use crate::spec::validate;

    fn run(name: &str, args: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn generates_uuids() {
        let out = run("uuid", json!({ "count": 3, "version": "v7" })).unwrap();
        let ids: Vec<&str> = out.text.lines().collect();
        assert_eq!(ids.len(), 3);
        assert!(
            ids.iter()
                .all(|id| id.len() == 36 && id.as_bytes()[14] == b'7')
        );
        let out = run(
            "uuid",
            json!({ "version": "v5", "namespace": "dns", "name": "example.com" }),
        )
        .unwrap();
        assert_eq!(out.text, "cfbff0d1-9375-5685-968c-48ce8b15ae17");
        let out = run("uuid", json!({ "version": "nil", "format": "braces" })).unwrap();
        assert_eq!(out.text, "{00000000-0000-0000-0000-000000000000}");
        assert!(run("uuid", json!({ "version": "v5" })).is_err());
    }

    #[test]
    fn inspects_uuids() {
        let out = run(
            "uuid-inspect",
            json!({ "uuid": "urn:uuid:017F22E2-79B0-7CC3-98C4-DC0C0C07398F" }),
        )
        .unwrap();
        assert_eq!(out.data["version"], 7);
        assert_eq!(
            out.data["timestamp"]["unix_milliseconds"],
            1_645_557_742_000_i64
        );
        assert!(
            run(
                "uuid-inspect",
                json!({ "uuid": "not-a-uuid-not-a-uuid-not-a-uuid-xx" })
            )
            .is_err()
        );
    }

    #[test]
    fn generates_ids_and_strings() {
        let out = run("nanoid", json!({ "count": 5 })).unwrap();
        assert!(
            out.text
                .lines()
                .all(|id| id.len() == 21 && id.chars().all(|c| NANOID_ALPHABET.contains(c)))
        );
        let out = run(
            "random-string",
            json!({ "length": 40, "charset": "hex", "count": 2 }),
        )
        .unwrap();
        assert!(
            out.text
                .lines()
                .all(|s| s.len() == 40 && s.chars().all(|c| c.is_ascii_hexdigit()))
        );
        assert_eq!(out.data["entropy_bits"], 160.0);
        let out = run(
            "random-string",
            json!({ "length": 200, "exclude_similar": true }),
        )
        .unwrap();
        assert!(!out.text.contains(['0', 'O', 'l', '1', 'I']));
    }

    #[test]
    fn uuid_formats_and_namespaces() {
        let v5 = |namespace: &str, format: &str| {
            run(
                "uuid",
                json!({ "version": "v5", "namespace": namespace, "name": "example.com", "format": format }),
            )
            .unwrap()
            .text
        };
        assert_eq!(
            v5("dns", "uppercase"),
            "CFBFF0D1-9375-5685-968C-48CE8B15AE17"
        );
        assert_eq!(v5("DNS", "compact"), "cfbff0d193755685968c48ce8b15ae17");
        assert_eq!(
            v5("dns", "urn"),
            "urn:uuid:cfbff0d1-9375-5685-968c-48ce8b15ae17"
        );
        assert_eq!(
            v5("6ba7b810-9dad-11d1-80b4-00c04fd430c8", "standard"),
            "cfbff0d1-9375-5685-968c-48ce8b15ae17"
        );
        let error = run(
            "uuid",
            json!({ "version": "v5", "namespace": "nope", "name": "x" }),
        )
        .unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
        let out = run("uuid", json!({ "version": "max", "count": 2 })).unwrap();
        assert_eq!(
            out.text,
            "ffffffff-ffff-ffff-ffff-ffffffffffff\nffffffff-ffff-ffff-ffff-ffffffffffff"
        );
        let out = run("uuid", json!({ "count": 500 })).unwrap();
        let unique: std::collections::HashSet<&str> = out.text.lines().collect();
        assert_eq!(unique.len(), 500);
    }

    #[test]
    fn inspects_v1_nil_and_max() {
        let out = run(
            "uuid-inspect",
            json!({ "uuid": "{C232AB00-9414-11EC-B3C8-9F6BDECED846}" }),
        )
        .unwrap();
        assert_eq!(out.data["version"], 1);
        assert_eq!(out.data["timestamp"]["utc"], "2022-02-22T19:22:22Z");
        let out = run(
            "uuid-inspect",
            json!({ "uuid": "00000000000000000000000000000000" }),
        )
        .unwrap();
        assert_eq!(out.data["kind"], "nil");
        assert!(out.data["timestamp"].is_null());
        let out = run(
            "uuid-inspect",
            json!({ "uuid": "ffffffff-ffff-ffff-ffff-ffffffffffff" }),
        )
        .unwrap();
        assert_eq!(out.data["kind"], "max");
        let out = run(
            "uuid-inspect",
            json!({ "uuid": "cfbff0d1-9375-5685-968c-48ce8b15ae17" }),
        )
        .unwrap();
        assert_eq!(out.data["kind"], "name-based SHA-1 (v5)");
        assert_eq!(out.data["variant"], "RFC4122");
    }

    #[test]
    fn custom_alphabets() {
        let out = run(
            "nanoid",
            json!({ "size": 8, "count": 20, "alphabet": "ab" }),
        )
        .unwrap();
        assert!(
            out.text
                .lines()
                .all(|id| id.chars().count() == 8 && id.chars().all(|c| c == 'a' || c == 'b'))
        );
        let out = run(
            "random-string",
            json!({ "length": 12, "alphabet": "αβγ😀" }),
        )
        .unwrap();
        assert_eq!(out.text.chars().count(), 12);
        assert!(out.text.chars().all(|c| "αβγ😀".contains(c)));
        assert_eq!(out.data["alphabet_size"], 4);
        assert_eq!(out.data["entropy_bits"], 24.0);
        let error = run("nanoid", json!({ "alphabet": "aaaa" })).unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
        let error = run(
            "random-string",
            json!({ "alphabet": "0O", "exclude_similar": true }),
        )
        .unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
        let out = run(
            "random-string",
            json!({ "length": 64, "charset": "symbols" }),
        )
        .unwrap();
        assert!(out.text.chars().all(|c| ('!'..='~').contains(&c)));
        assert_eq!(out.data["alphabet_size"], 94);
    }
}
