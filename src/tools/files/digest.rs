use anyhow::Result;
use data_encoding::HEXLOWER;
use serde_json::{Map, Value, json};

use super::invalid;
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, files, short};
use crate::tools::security::hashes::{ALGORITHM_CHOICES, Algo, hash_files};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "file-hash",
            Category::Files,
            "Compute MD5, SHA-1, SHA-2, SHA-3, BLAKE3, CRC32 or xxHash checksums of files in parallel, and verify them against an expected digest",
            params![
                files("input", "Files to hash").pos().streamed(),
                choice("algorithm", "Hash algorithm, or all (default: sha256, or every algorithm matching the expected digest's length)", ALGORITHM_CHOICES).optional(),
                short("expected", "Expected digest in hex to verify against").len(8, 200).optional(),
            ],
            file_hash,
        )
        .examples(examples![
            example("SHA-256 of a file", r##"{"input":["{txt}"]}"##)
                .expect("ee5f45811dfb6e6be2b2c6e9e808cf026af41849a8081de6337e66a956a2fcf9"),
            example("Every checksum of several files", r##"{"input":["{txt}","{csv}"],"algorithm":"all"}"##)
                .expect("ded0a50bd9b80c3f90ad5426fa5a024e"),
            example(
                "Verify a download against its published digest",
                r##"{"input":["{txt}"],"expected":"sha256:EE5F45811DFB6E6BE2B2C6E9E808CF026AF41849A8081DE6337E66A956A2FCF9"}"##
            )
            .expect("OK (sha256 matches)"),
        ])
        .aliases(aliases![
            alias("checksum-calculator", "Calculate file checksums"),
            alias("checksum-verifier", "Verify a download against its checksum"),
            alias("md5-checksum", "Compute the MD5 of a file").preset(&[("algorithm", "md5")]),
            alias("sha256-checksum", "Compute the SHA-256 of a file").preset(&[("algorithm", "sha256")]),
        ]),
    ]
}

fn normalize(expected: &str) -> Result<(Option<Algo>, String)> {
    let (algo, body) = match expected.split_once(':') {
        Some((prefix, rest)) => {
            let algo = Algo::parse(&prefix.trim().to_ascii_lowercase()).ok_or_else(|| {
                invalid(format!("`expected` names an unknown algorithm `{prefix}`"))
            })?;
            (Some(algo), rest)
        }
        None => (None, expected),
    };
    let cleaned: String = body
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if cleaned.is_empty() || !cleaned.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(invalid("`expected` must be a digest written in hex"));
    }
    Ok((algo, cleaned))
}

fn file_hash(args: &Args) -> Result<Output> {
    let parsed = args.opt_str("expected").map(normalize).transpose()?;
    let prefixed = parsed.as_ref().and_then(|(algo, _)| *algo);
    let expected = parsed.map(|(_, hex)| hex);
    let algos: Vec<Algo> = match (args.opt_str("algorithm"), &expected) {
        (Some(name), _) => Algo::selection(name),
        (None, Some(_)) if prefixed.is_some() => prefixed.into_iter().collect(),
        (None, Some(hex)) => {
            let found: Vec<Algo> = Algo::ALL
                .into_iter()
                .filter(|algo| algo.digest_len() * 2 == hex.len())
                .collect();
            if found.is_empty() {
                return Err(invalid(format!(
                    "`expected` has {} hex digits, which matches no supported algorithm",
                    hex.len()
                )));
            }
            found
        }
        (None, None) => vec![Algo::Sha256],
    };
    if let (Some(hex), [only]) = (&expected, algos.as_slice()) {
        if only.digest_len() * 2 != hex.len() {
            return Err(invalid(format!(
                "`expected` has {} hex digits but {} digests have {}",
                hex.len(),
                only.name(),
                only.digest_len() * 2
            )));
        }
    }
    let single = algos.len() == 1;
    let mut items = Vec::new();
    let mut lines = Vec::new();
    let mut all_match = true;
    let paths = args.paths("input");
    for (path, result) in paths.iter().zip(hash_files(&paths, &algos)) {
        let (size, digests) = result?;
        let mut map = Map::new();
        let mut matched: Option<&'static str> = None;
        for (algo, bytes) in &digests {
            let hex = HEXLOWER.encode(bytes);
            if expected.as_deref() == Some(hex.as_str()) {
                matched = Some(algo.name());
            }
            if single {
                lines.push(format!("{hex}  {}", path.display()));
            } else {
                lines.push(format!("{:<9} {hex}  {}", algo.name(), path.display()));
            }
            drop(map.insert(algo.name().to_owned(), Value::String(hex)));
        }
        let mut item = json!({ "path": path.display().to_string(), "size": size, "digests": map });
        if expected.is_some() {
            all_match &= matched.is_some();
            lines.push(match matched {
                Some(name) => format!("{}: OK ({name} matches)", path.display()),
                None => format!("{}: MISMATCH", path.display()),
            });
            if let Some(object) = item.as_object_mut() {
                drop(object.insert("matches".to_owned(), json!(matched.is_some())));
                drop(object.insert("matched_algorithm".to_owned(), json!(matched)));
            }
        }
        items.push(item);
    }
    let mut data = json!({
        "algorithms": algos.iter().map(|algo| algo.name()).collect::<Vec<_>>(),
        "files": items,
    });
    if expected.is_some() {
        if let Some(object) = data.as_object_mut() {
            drop(object.insert("verified".to_owned(), json!(all_match)));
        }
    }
    Ok(Output::with(lines.join("\n"), data))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::spec::validate;

    fn run(value: Value) -> Result<Output> {
        let tool = tools().into_iter().next().unwrap();
        let map = value.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn hashes_and_verifies() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("abc.txt");
        fs::write(&path, "abc").unwrap();
        let input = path.display().to_string();
        let output = run(json!({ "input": [input] })).unwrap();
        assert!(
            output
                .text
                .starts_with("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  ")
        );
        let output = run(json!({ "input": [input], "algorithm": "all" })).unwrap();
        assert_eq!(output.data["files"][0]["digests"]["crc32"], "352441c2");
        let output = run(
            json!({ "input": [input], "expected": "A9993E364706816ABA3E25717850C26C9CD0D89D" }),
        )
        .unwrap();
        assert_eq!(output.data["verified"], true);
        assert_eq!(output.data["files"][0]["matched_algorithm"], "sha1");
        let output = run(json!({
            "input": [input],
            "expected": "sha3-256:3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532",
        }))
        .unwrap();
        assert_eq!(output.data["verified"], true);
        assert_eq!(output.data["files"][0]["matched_algorithm"], "sha3-256");
        let output = run(json!({
            "input": [input],
            "expected": "sha256:3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532",
        }))
        .unwrap();
        assert_eq!(output.data["verified"], false);
        let output = run(json!({ "input": [input], "expected": "00000000" })).unwrap();
        assert_eq!(output.data["verified"], false);
        assert!(output.text.contains("MISMATCH"));
        assert!(run(json!({ "input": [input], "expected": "abcdef0123" })).is_err());
        assert!(
            run(json!({ "input": [input], "algorithm": "md5", "expected": "00000000" })).is_err()
        );
    }
}
