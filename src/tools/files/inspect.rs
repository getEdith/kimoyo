use std::fs::{self, File};
use std::io::{BufReader, Read, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use data_encoding::HEXLOWER;
use serde_json::{Value, json};

use super::{display_name, invalid, iso, read_head};
use crate::output::{Output, human_bytes};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, file, files, flag, int, short};
use crate::tools::security::hashes::{Algo, hash_file};
use crate::{aliases, examples, params};

const SNIFF: usize = 8192;

const SAME: &[&[&str]] = &[
    &["jpg", "jpeg", "jpe", "jfif"],
    &["tif", "tiff"],
    &["htm", "html"],
    &["mid", "midi"],
    &["aif", "aiff"],
    &["gz", "tgz"],
    &["mov", "qt"],
    &["mkv", "mka", "mks"],
    &["ogg", "oga", "ogv", "opus", "ogx", "spx"],
    &["mp4", "m4v", "m4a", "m4b", "f4v"],
    &["xml", "svg", "plist", "xsd", "xsl", "rss", "atom"],
    &["exe", "dll", "sys", "scr", "efi"],
    &["msi", "doc", "xls", "ppt", "msg", "cfb"],
    &[
        "zip", "docx", "xlsx", "pptx", "jar", "apk", "aab", "epub", "odt", "ods", "odp", "xpi",
        "ipa", "whl", "aar", "kmz", "3mf", "vsix", "nupkg", "ear", "war", "xps", "oxps", "sketch",
        "crx",
    ],
    &["ai", "pdf"],
    &["heic", "heif"],
    &["ttf", "ttc"],
    &["sqlite", "sqlite3", "db"],
];

#[derive(Debug, Clone)]
pub struct Detected {
    pub mime: String,
    pub extension: String,
    pub kind: &'static str,
    pub source: &'static str,
}

fn matcher_kind(kind: infer::MatcherType) -> &'static str {
    match kind {
        infer::MatcherType::App => "application",
        infer::MatcherType::Archive => "archive",
        infer::MatcherType::Audio => "audio",
        infer::MatcherType::Book => "book",
        infer::MatcherType::Doc => "document",
        infer::MatcherType::Font => "font",
        infer::MatcherType::Image => "image",
        infer::MatcherType::Text => "text",
        infer::MatcherType::Video => "video",
        infer::MatcherType::Custom => "other",
    }
}

fn looks_text(head: &[u8]) -> bool {
    if head.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return true;
    }
    if head.contains(&0) {
        return false;
    }
    match std::str::from_utf8(head) {
        Ok(_) => true,
        Err(error) => error.error_len().is_none() && head.len() >= SNIFF,
    }
}

pub fn detect_bytes(head: &[u8], ext: &str) -> Detected {
    if let Some(kind) = infer::get(head) {
        return Detected {
            mime: kind.mime_type().to_owned(),
            extension: kind.extension().to_owned(),
            kind: matcher_kind(kind.matcher_type()),
            source: "content",
        };
    }
    if head.is_empty() {
        return Detected {
            mime: "application/x-empty".to_owned(),
            extension: String::new(),
            kind: "empty",
            source: "content",
        };
    }
    if looks_text(head) {
        let guess = mime_guess::from_ext(ext).first();
        let textual = guess.as_ref().is_some_and(|mime| {
            mime.type_() == "text"
                || matches!(
                    mime.subtype().as_str(),
                    "json" | "xml" | "javascript" | "x-sh" | "toml" | "yaml" | "x-yaml" | "svg"
                )
                || mime
                    .suffix()
                    .is_some_and(|suffix| matches!(suffix.as_str(), "xml" | "json"))
        });
        let (mime, extension) = match guess.filter(|_| textual) {
            Some(mime) => (mime.essence_str().to_owned(), ext.to_owned()),
            None => ("text/plain".to_owned(), "txt".to_owned()),
        };
        return Detected {
            mime,
            extension,
            kind: "text",
            source: "text",
        };
    }
    Detected {
        mime: "application/octet-stream".to_owned(),
        extension: String::new(),
        kind: "unknown",
        source: "unknown",
    }
}

pub fn extension_of(path: &Path) -> String {
    path.extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

pub fn mismatch(detected: &Detected, ext: &str) -> bool {
    match detected.source {
        "content" if !detected.extension.is_empty() => {
            if ext == detected.extension {
                return false;
            }
            !SAME
                .iter()
                .any(|group| group.contains(&ext) && group.contains(&detected.extension.as_str()))
        }
        "text" => {
            !ext.is_empty()
                && infer::is_supported(ext)
                && !matches!(ext, "html" | "htm" | "xml" | "sh" | "svg" | "rtf" | "ps")
        }
        _ => false,
    }
}

fn detected_json(detected: &Detected, ext: &str) -> Value {
    json!({
        "mime": detected.mime,
        "extension": detected.extension,
        "kind": detected.kind,
        "detected_by": detected.source,
        "actual_extension": ext,
        "extension_mismatch": mismatch(detected, ext),
    })
}

fn rwx(mode: u32) -> String {
    let mut text = String::with_capacity(9);
    for shift in [6, 3, 0] {
        let bits = (mode >> shift) & 7;
        text.push(if bits & 4 != 0 { 'r' } else { '-' });
        text.push(if bits & 2 != 0 { 'w' } else { '-' });
        text.push(if bits & 1 != 0 { 'x' } else { '-' });
    }
    text
}

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "file-inspector",
            Category::Files,
            "Show a file's size, real type from its content, MIME, timestamps, permissions and hashes",
            params![
                file("input", "File to inspect").pos().streamed(),
                flag("skip_hashes", "Do not hash the file (faster for very large files)"),
            ],
            file_inspector,
        )
        .examples(examples![
            example("Inspect a text file", r##"{"input":"{txt}"}"##)
                .expect("ee5f45811dfb6e6be2b2c6e9e808cf026af41849a8081de6337e66a956a2fcf9"),
            example("Inspect a large file without hashing", r##"{"input":"{image}","skip_hashes":true}"##)
                .expect("image/png (image, by content)"),
        ])
        .aliases(aliases![
            alias("file-info", "Show everything about a file"),
            alias("file-metadata-viewer", "Show a file's metadata"),
        ]),
        Tool::new(
            "file-type-detector",
            Category::Files,
            "Detect file types from magic bytes rather than the extension, and flag mismatched extensions",
            params![files("input", "Files to check").pos().streamed()],
            file_type_detector,
        )
        .examples(examples![
            example("Detect several files by content", r##"{"input":["{image}","{photo}","{pdf}","{zip}"]}"##)
                .expect("image/jpeg (image)"),
        ])
        .aliases(aliases![
            alias("mime-type-detector", "Find the real MIME type of files"),
            alias("file-signature-checker", "Check files against their magic-byte signatures"),
        ]),
        Tool::new(
            "file-compare",
            Category::Files,
            "Compare two files byte for byte and report the first difference",
            params![files("input", "The two files to compare").len(2, 2).pos().streamed()],
            file_compare,
        )
        .examples(examples![
            example("Two different files", r##"{"input":["{txt}","{md}"]}"##)
                .expect("files differ at byte 0 (0x0): 0x4b vs 0x23"),
            example("A file against itself", r##"{"input":["{txt}","{txt}"]}"##).expect("identical (137 bytes)"),
        ])
        .aliases(aliases![
            alias("binary-diff", "Compare two binary files"),
            alias("file-diff", "Check whether two files are identical"),
        ]),
        Tool::new(
            "hex-viewer",
            Category::Files,
            "Hex dump part of a file with offsets and an ASCII column, and search for text or bytes",
            params![
                file("input", "File to dump").pos().streamed(),
                int("offset", "Byte offset to start at (default: 0, or the first match when searching)", 0, 1 << 40).optional(),
                int("length", "Bytes to show", 1, 1 << 20).default("256"),
                int("width", "Bytes per row", 4, 64).default("16"),
                short("find", "Text to search for; prefix with hex: to search bytes, e.g. hex:89504e47").len(1, 512).optional(),
            ],
            hex_viewer,
        )
        .examples(examples![
            example("First 32 bytes of a PNG", r##"{"input":"{image}","length":32}"##)
                .expect("89 50 4e 47 0d 0a 1a 0a"),
            example("Jump to the first match of a word", r##"{"input":"{txt}","find":"offline","length":16}"##)
                .expect("1 match at 0x30"),
            example("Search for bytes", r##"{"input":"{image}","find":"hex:49454e44","width":8}"##)
                .expect("1 match"),
        ])
        .aliases(aliases![alias("hex-dump", "Show a hex dump of a file")]),
    ]
}

fn file_inspector(args: &Args) -> Result<Output> {
    let path = args.path("input")?;
    let meta = fs::metadata(&path).with_context(|| format!("failed to read {}", path.display()))?;
    let link = fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_symlink());
    let ext = extension_of(&path);
    let detected = detect_bytes(&read_head(&path, SNIFF)?, &ext);
    let mode = super::mode_of(&meta);
    let absolute = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
    let mut data = json!({
        "path": path.display().to_string(),
        "absolute_path": absolute.display().to_string(),
        "name": display_name(&path),
        "size": meta.len(),
        "size_human": human_bytes(meta.len()),
        "type": detected_json(&detected, &ext),
        "modified": meta.modified().ok().and_then(iso),
        "created": meta.created().ok().and_then(iso),
        "accessed": meta.accessed().ok().and_then(iso),
        "permissions": rwx(mode),
        "mode": format!("{:o}", mode & 0o7777),
        "readonly": meta.permissions().readonly(),
        "symlink": link,
    });
    if !args.bool("skip_hashes") {
        let (_, digests) = hash_file(&path, &[Algo::Md5, Algo::Sha1, Algo::Sha256])?;
        let hashes: serde_json::Map<String, Value> = digests
            .into_iter()
            .map(|(algo, bytes)| {
                (
                    algo.name().to_owned(),
                    Value::String(HEXLOWER.encode(&bytes)),
                )
            })
            .collect();
        if let Some(map) = data.as_object_mut() {
            drop(map.insert("hashes".to_owned(), Value::Object(hashes)));
        }
    }
    let mut lines = vec![
        format!("name:        {}", display_name(&path)),
        format!("path:        {}", absolute.display()),
        format!(
            "size:        {} ({} bytes)",
            human_bytes(meta.len()),
            meta.len()
        ),
        format!(
            "type:        {} ({}, by {})",
            detected.mime, detected.kind, detected.source
        ),
    ];
    if mismatch(&detected, &ext) {
        lines.push(format!(
            "warning:     the .{ext} extension does not match the content (looks like .{})",
            detected.extension
        ));
    }
    for (label, key) in [
        ("modified:", "modified"),
        ("created:", "created"),
        ("accessed:", "accessed"),
    ] {
        if let Some(value) = data[key].as_str() {
            lines.push(format!("{label:<12} {value}"));
        }
    }
    lines.push(format!("permissions: {} ({:o})", rwx(mode), mode & 0o7777));
    if let Some(hashes) = data["hashes"].as_object() {
        for (name, value) in hashes {
            lines.push(format!(
                "{:<12} {}",
                format!("{name}:"),
                value.as_str().unwrap_or_default()
            ));
        }
    }
    Ok(Output::with(lines.join("\n"), data))
}

fn file_type_detector(args: &Args) -> Result<Output> {
    let mut items = Vec::new();
    let mut lines = Vec::new();
    let mut mismatches = 0;
    for path in args.paths("input") {
        let ext = extension_of(&path);
        let detected = detect_bytes(&read_head(&path, SNIFF)?, &ext);
        let flagged = mismatch(&detected, &ext);
        if flagged {
            mismatches += 1;
        }
        lines.push(format!(
            "{}: {} ({}){}",
            path.display(),
            detected.mime,
            detected.kind,
            if flagged {
                format!(
                    "  MISMATCH: extension .{ext}, content .{}",
                    detected.extension
                )
            } else {
                String::new()
            }
        ));
        let mut item = detected_json(&detected, &ext);
        if let Some(map) = item.as_object_mut() {
            drop(map.insert("path".to_owned(), json!(path.display().to_string())));
        }
        items.push(item);
    }
    Ok(Output::with(
        lines.join("\n"),
        json!({ "files": items, "mismatches": mismatches }),
    ))
}

fn fill(reader: &mut impl Read, buffer: &mut [u8]) -> Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        match reader.read(buffer.get_mut(filled..).unwrap_or_default()) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(filled)
}

fn file_compare(args: &Args) -> Result<Output> {
    let paths = args.paths("input");
    let (Some(first), Some(second)) = (paths.first(), paths.get(1)) else {
        return Err(invalid("`input` must hold exactly two files"));
    };
    let open = |path: &PathBuf| -> Result<(BufReader<File>, u64)> {
        let file =
            File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
        let len = file.metadata()?.len();
        Ok((BufReader::with_capacity(256 * 1024, file), len))
    };
    let (mut left, left_len) = open(first)?;
    let (mut right, right_len) = open(second)?;
    let mut a = vec![0u8; 256 * 1024];
    let mut b = vec![0u8; 256 * 1024];
    let mut offset = 0u64;
    let mut first_difference: Option<(u64, Option<u8>, Option<u8>)> = None;
    let mut differing = 0u64;
    loop {
        let read_a = fill(&mut left, &mut a)?;
        let read_b = fill(&mut right, &mut b)?;
        let common = read_a.min(read_b);
        for (index, (x, y)) in a.iter().zip(b.iter()).take(common).enumerate() {
            if x != y {
                differing += 1;
                if first_difference.is_none() {
                    first_difference = Some((offset + index as u64, Some(*x), Some(*y)));
                }
            }
        }
        if read_a != read_b && first_difference.is_none() {
            first_difference = Some((
                offset + common as u64,
                a.get(common).copied().filter(|_| read_a > common),
                b.get(common).copied().filter(|_| read_b > common),
            ));
        }
        offset += common as u64;
        if read_a < a.len() || read_b < b.len() {
            break;
        }
    }
    let identical = first_difference.is_none() && left_len == right_len;
    let text = match first_difference {
        None if identical => format!("identical ({left_len} bytes)"),
        None => "identical".to_owned(),
        Some((at, x, y)) => {
            let show =
                |byte: Option<u8>| byte.map_or_else(|| "EOF".to_owned(), |b| format!("0x{b:02x}"));
            format!(
                "files differ at byte {at} (0x{at:x}): {} vs {}\n{differing} differing bytes in the shared {} bytes; sizes {} and {}",
                show(x),
                show(y),
                left_len.min(right_len),
                left_len,
                right_len
            )
        }
    };
    let difference =
        first_difference.map(|(at, x, y)| json!({ "offset": at, "first": x, "second": y }));
    Ok(Output::with(
        text,
        json!({
            "identical": identical,
            "sizes": [left_len, right_len],
            "first_difference": difference,
            "differing_bytes": differing,
        }),
    ))
}

fn needle(raw: &str) -> Result<Vec<u8>> {
    match raw.strip_prefix("hex:") {
        Some(hex) => {
            let compact: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
            let bytes = data_encoding::HEXLOWER_PERMISSIVE
                .decode(compact.as_bytes())
                .map_err(|_| invalid("`find` after hex: must be pairs of hex digits"))?;
            if bytes.is_empty() {
                return Err(invalid("`find` after hex: must not be empty"));
            }
            Ok(bytes)
        }
        None => Ok(raw.as_bytes().to_vec()),
    }
}

fn search(path: &Path, pattern: &[u8], limit: usize) -> Result<(Vec<u64>, bool)> {
    let mut file = BufReader::with_capacity(
        256 * 1024,
        File::open(path).with_context(|| format!("failed to open {}", path.display()))?,
    );
    let mut window: Vec<u8> = Vec::new();
    let mut base = 0u64;
    let mut chunk = vec![0u8; 256 * 1024];
    let mut found = Vec::new();
    loop {
        let read = fill(&mut file, &mut chunk)?;
        if read == 0 {
            break;
        }
        window.extend_from_slice(chunk.get(..read).unwrap_or_default());
        let mut start = 0;
        while let Some(position) = window
            .get(start..)
            .and_then(|rest| rest.windows(pattern.len()).position(|part| part == pattern))
        {
            found.push(base + (start + position) as u64);
            if found.len() > limit {
                found.truncate(limit);
                return Ok((found, true));
            }
            start += position + 1;
        }
        let keep = (pattern.len() - 1).min(window.len());
        let drop_count = window.len() - keep;
        let _ = window.drain(..drop_count);
        base += drop_count as u64;
    }
    Ok((found, false))
}

fn hex_viewer(args: &Args) -> Result<Output> {
    let path = args.path("input")?;
    let length = args.usize("length")?;
    let width = args.usize("width")?;
    let size = fs::metadata(&path)?.len();
    let mut matches = Vec::new();
    let mut more = false;
    if let Some(raw) = args.opt_str("find") {
        let pattern = needle(raw)?;
        (matches, more) = search(&path, &pattern, 1000)?;
    }
    let offset = match args.opt_int("offset") {
        Some(value) => value as u64,
        None => matches
            .first()
            .map_or(0, |first| first - first % width as u64),
    };
    if offset > size || (offset == size && size > 0) {
        return Err(invalid(format!(
            "`offset` {offset} is past the end of the file ({size} bytes)"
        )));
    }
    let mut file =
        File::open(&path).with_context(|| format!("failed to open {}", path.display()))?;
    let _ = file.seek(SeekFrom::Start(offset))?;
    let mut bytes = Vec::with_capacity(length);
    let _ = file.take(length as u64).read_to_end(&mut bytes)?;
    let digits = format!("{:x}", (offset + bytes.len() as u64).max(1))
        .len()
        .max(8);
    let mut rows = Vec::new();
    let mut lines = Vec::new();
    for (index, row) in bytes.chunks(width).enumerate() {
        let at = offset + (index * width) as u64;
        let hex: Vec<String> = row.iter().map(|byte| format!("{byte:02x}")).collect();
        let ascii: String = row
            .iter()
            .map(|byte| {
                if byte.is_ascii_graphic() || *byte == b' ' {
                    char::from(*byte)
                } else {
                    '.'
                }
            })
            .collect();
        let mut groups = String::new();
        for (position, pair) in hex.iter().enumerate() {
            if position > 0 {
                groups.push(' ');
                if position % 8 == 0 {
                    groups.push(' ');
                }
            }
            groups.push_str(pair);
        }
        let pad = width * 3 - 1 + (width - 1) / 8;
        lines.push(format!("{at:0digits$x}  {groups:<pad$}  |{ascii}|"));
        rows.push(json!({ "offset": at, "hex": hex.join(" "), "ascii": ascii }));
    }
    let mut text = lines.join("\n");
    if args.has("find") {
        let listed: Vec<String> = matches
            .iter()
            .take(20)
            .map(|at| format!("0x{at:x}"))
            .collect();
        text.push_str(&format!(
            "\n{} match{}{}{}",
            if more {
                format!("{}+", matches.len())
            } else {
                matches.len().to_string()
            },
            if matches.len() == 1 { "" } else { "es" },
            if listed.is_empty() {
                String::new()
            } else {
                format!(" at {}", listed.join(", "))
            },
            if matches.len() > 20 { ", ..." } else { "" }
        ));
    }
    Ok(Output::with(
        text,
        json!({
            "offset": offset,
            "length": bytes.len(),
            "file_size": size,
            "rows": rows,
            "matches": matches,
            "more_matches": more,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::validate;

    fn run(name: &str, value: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map = value.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    const PNG: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0,
        0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0,
    ];

    #[test]
    fn empty_files_everywhere() {
        let dir = tempfile::tempdir().unwrap();
        let empty = dir.path().join("empty file.txt");
        fs::write(&empty, "").unwrap();
        let other = dir.path().join("one.txt");
        fs::write(&other, "x").unwrap();
        let path = empty.display().to_string();
        let info = run("file-inspector", json!({ "input": path })).unwrap();
        assert_eq!(info.data["size"], 0);
        assert_eq!(
            info.data["hashes"]["sha256"],
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        let kind = run("file-type-detector", json!({ "input": [path] })).unwrap();
        assert_eq!(kind.data["files"][0]["mime"], "application/x-empty");
        let dump = run("hex-viewer", json!({ "input": path })).unwrap();
        assert_eq!(dump.text, "");
        assert!(run("hex-viewer", json!({ "input": path, "offset": 1 })).is_err());
        let found = run("hex-viewer", json!({ "input": path, "find": "x" })).unwrap();
        assert!(found.text.contains("0 matches"));
        let compare = run(
            "file-compare",
            json!({ "input": [path, other.display().to_string()] }),
        )
        .unwrap();
        assert_eq!(compare.data["identical"], false);
        assert_eq!(compare.data["first_difference"]["offset"], 0);
        assert_eq!(compare.data["first_difference"]["first"], Value::Null);
        assert!(compare.text.contains("EOF vs 0x78"));
    }

    #[test]
    fn finds_matches_across_read_boundaries() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.bin");
        let mut data = vec![b'.'; 600 * 1024];
        let needle = b"NEEDLE";
        for at in [0, 256 * 1024 - 3, 512 * 1024 - 1, data.len() - needle.len()] {
            data[at..at + needle.len()].copy_from_slice(needle);
        }
        fs::write(&path, &data).unwrap();
        let (found, more) = search(&path, needle, 1000).unwrap();
        assert_eq!(
            found,
            vec![
                0,
                256 * 1024 - 3,
                512 * 1024 - 1,
                (data.len() - needle.len()) as u64
            ]
        );
        assert!(!more);
        let (found, more) = search(&path, b".", 5).unwrap();
        assert_eq!(found.len(), 5);
        assert!(more);
        let output = run(
            "hex-viewer",
            json!({ "input": path.display().to_string(), "find": "hex:4e 45 45 44 4c 45", "length": 16 }),
        )
        .unwrap();
        assert!(output.text.starts_with("00000000  4e 45 45 44 4c 45 2e 2e"));
        assert!(
            output
                .text
                .contains("4 matches at 0x0, 0x3fffd, 0x7ffff, 0x95ffa")
        );
        assert!(
            run(
                "hex-viewer",
                json!({ "input": path.display().to_string(), "find": "hex:zz" })
            )
            .is_err()
        );
    }

    #[test]
    fn detects_types_and_mismatches() {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("photo.txt");
        fs::write(&fake, PNG).unwrap();
        let real = dir.path().join("photo.png");
        fs::write(&real, PNG).unwrap();
        let notes = dir.path().join("notes.md");
        fs::write(&notes, "# hello\n").unwrap();
        let output = run(
            "file-type-detector",
            json!({ "input": [fake.display().to_string(), real.display().to_string(), notes.display().to_string()] }),
        )
        .unwrap();
        assert_eq!(output.data["mismatches"], 1);
        assert_eq!(output.data["files"][0]["mime"], "image/png");
        assert_eq!(output.data["files"][0]["extension_mismatch"], true);
        assert_eq!(output.data["files"][1]["extension_mismatch"], false);
        assert_eq!(output.data["files"][2]["mime"], "text/markdown");
        let jpeg = Detected {
            mime: "image/jpeg".to_owned(),
            extension: "jpg".to_owned(),
            kind: "image",
            source: "content",
        };
        assert!(!mismatch(&jpeg, "jpeg"));
        assert!(mismatch(&jpeg, "png"));
    }

    #[test]
    fn inspects_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("abc.txt");
        fs::write(&path, "abc").unwrap();
        let output = run(
            "file-inspector",
            json!({ "input": path.display().to_string() }),
        )
        .unwrap();
        assert_eq!(output.data["size"], 3);
        assert_eq!(
            output.data["hashes"]["md5"],
            "900150983cd24fb0d6963f7d28e17f72"
        );
        assert_eq!(output.data["type"]["mime"], "text/plain");
        assert!(output.data["modified"].as_str().unwrap().ends_with('Z'));
    }

    #[test]
    fn compares_files() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.bin");
        let b = dir.path().join("b.bin");
        let c = dir.path().join("c.bin");
        let mut data: Vec<u8> = (0..600_000u32).map(|n| (n % 256) as u8).collect();
        fs::write(&a, &data).unwrap();
        fs::write(&c, &data).unwrap();
        data[300_000] ^= 0xff;
        fs::write(&b, &data).unwrap();
        let paths = |x: &Path, y: &Path| json!({ "input": [x.display().to_string(), y.display().to_string()] });
        let same = run("file-compare", paths(&a, &c)).unwrap();
        assert_eq!(same.data["identical"], true);
        let differ = run("file-compare", paths(&a, &b)).unwrap();
        assert_eq!(differ.data["first_difference"]["offset"], 300_000);
        assert_eq!(differ.data["differing_bytes"], 1);
        data.truncate(1000);
        fs::write(&b, &data).unwrap();
        let shorter = run("file-compare", paths(&a, &b)).unwrap();
        assert_eq!(shorter.data["first_difference"]["offset"], 1000);
        assert!(shorter.data["first_difference"]["second"].is_null());
        assert!(
            run(
                "file-compare",
                json!({ "input": [a.display().to_string()] })
            )
            .is_err()
        );
    }

    #[test]
    fn dumps_and_searches() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.bin");
        let mut data = vec![0u8; 300_000];
        data.extend_from_slice(b"Hello, world");
        data.extend(vec![1u8; 300_000]);
        fs::write(&path, &data).unwrap();
        let output = run(
            "hex-viewer",
            json!({ "input": path.display().to_string(), "find": "Hello", "length": 32 }),
        )
        .unwrap();
        assert_eq!(output.data["matches"], json!([300_000]));
        assert_eq!(output.data["offset"], 300_000);
        assert!(output.text.contains("|Hello, world"));
        let output = run(
            "hex-viewer",
            json!({ "input": path.display().to_string(), "find": "hex:6f2c20", "offset": 0, "length": 16 }),
        )
        .unwrap();
        assert_eq!(output.data["matches"], json!([300_004]));
        assert!(output.text.starts_with("00000000  00 00"));
        assert!(
            run(
                "hex-viewer",
                json!({ "input": path.display().to_string(), "offset": 10_000_000 })
            )
            .is_err()
        );
    }
}
