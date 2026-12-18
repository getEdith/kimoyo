use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write as _};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use serde_json::{Value, json};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::{
    apply_mode, collect_sources, create_new, from_local, inside, invalid, local_parts, mode_of,
    output_folder, read_head, safe_relative, unsupported,
};
use crate::output::{self, Output, human_bytes};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, PATH_MAX, file, flag, int, list, out};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "zip-create",
            Category::Files,
            "Create a ZIP archive from files and folders, keeping folder structure, permissions and dates",
            params![
                list("input", "Files and folders to add").len(1, 1000).item_len(PATH_MAX).pos(),
                int("level", "Deflate level from 1 (fastest) to 9 (smallest); 0 stores without compression", 0, 9).default("6"),
                out("Archive to write (default: next to the first input, named after it)"),
            ],
            zip_create,
        )
        .writes()
        .examples(examples![
            example("Zip a folder", r##"{"input":["{dir}"],"output":"{out}/project.zip"}"##).expect("entries: 8"),
            example("Smallest archive of two files", r##"{"input":["{txt}","{csv}"],"level":9,"output":"{out}/docs.zip"}"##)
                .expect("entries: 2"),
            example("Store without compression", r##"{"input":["{image}"],"level":0,"output":"{out}/photo.zip"}"##)
                .expect("stored_entries: 1"),
        ])
        .aliases(aliases![
            alias("zip-files", "Compress files into a ZIP"),
            alias("zip-folder", "Compress a folder into a ZIP"),
        ]),
        Tool::new(
            "zip-list",
            Category::Files,
            "List the entries of a ZIP archive with sizes and compression ratios, and test their integrity",
            params![
                file("input", "ZIP archive").pos().streamed(),
                flag("test", "Decompress every entry and check its CRC-32"),
            ],
            zip_list,
        )
        .examples(examples![
            example("List a ZIP", r##"{"input":"{zip}"}"##).expect("project/src/main.rs"),
            example("Test every entry's CRC", r##"{"input":"{zip}","test":true}"##)
                .expect("integrity: all entries OK"),
        ])
        .aliases(aliases![
            alias("zip-tool", "Inspect and test ZIP archives"),
            alias("zip-browser", "Browse the contents of a ZIP archive"),
            alias("zip-test", "Test a ZIP archive for corruption").preset(&[("test", "true")]),
        ]),
        Tool::new(
            "zip-extract",
            Category::Files,
            "Extract a ZIP archive safely: entries that escape the folder are refused and existing files are kept unless overwrite is set",
            params![
                file("input", "ZIP archive").pos().streamed(),
                flag("overwrite", "Replace files that already exist in the destination"),
                out("Destination folder (default: next to the archive, named after it)"),
            ],
            zip_extract,
        )
        .writes()
        .examples(examples![
            example("Extract into a folder", r##"{"input":"{zip}","output":"{out}/unpacked"}"##)
                .expect("Extracted 5 files and 3 folders"),
        ])
        .aliases(aliases![
            alias("unzip", "Extract a ZIP archive"),
            alias("zip-extractor", "Extract files from a ZIP"),
        ]),
    ]
}

fn zip_time(meta: &fs::Metadata) -> Option<zip::DateTime> {
    let [year, month, day, hour, minute, second] = local_parts(meta.modified().ok()?)?;
    zip::DateTime::from_date_and_time(
        u16::try_from(year).ok()?,
        month as u8,
        day as u8,
        hour as u8,
        minute as u8,
        second as u8,
    )
    .ok()
}

fn entry_time<R: std::io::Read>(entry: &zip::read::ZipFile<'_, R>) -> Option<String> {
    let utc = entry.extra_data_fields().find_map(|field| match field {
        zip::ExtraField::ExtendedTimestamp(stamp) => stamp.mod_time(),
        _ => None,
    });
    if let Some(seconds) = utc {
        return jiff::Timestamp::from_second(i64::from(seconds))
            .ok()
            .map(|stamp| stamp.strftime("%Y-%m-%dT%H:%M:%SZ").to_string());
    }
    let time = entry.last_modified()?;
    let civil = jiff::civil::DateTime::new(
        time.year() as i16,
        time.month() as i8,
        time.day() as i8,
        time.hour() as i8,
        time.minute() as i8,
        time.second() as i8,
        0,
    )
    .ok()?;
    let zoned = civil.to_zoned_datetime(jiff::tz::TimeZone::system()).ok()?;
    Some(zoned.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string())
}

const SAMPLE: usize = 64 * 1024;
const SAMPLE_FROM: u64 = 16 * 1024;

pub fn incompressible(path: &Path, len: u64) -> bool {
    if len < SAMPLE_FROM {
        return false;
    }
    let Ok(sample) = read_head(path, SAMPLE) else {
        return false;
    };
    let mut encoder = flate2::write::DeflateEncoder::new(
        Vec::with_capacity(sample.len() + 1024),
        flate2::Compression::fast(),
    );
    if encoder.write_all(&sample).is_err() {
        return false;
    }
    encoder
        .finish()
        .is_ok_and(|packed| packed.len() * 100 >= sample.len() * 97)
}

fn bad_zip(error: zip::result::ZipError) -> anyhow::Error {
    match error {
        zip::result::ZipError::Io(error) => anyhow!(error),
        other => unsupported(format!("not a readable ZIP archive: {other}")),
    }
}

fn zip_create(args: &Args) -> Result<Output> {
    let inputs = args.strings("input");
    let level = args.int("level")?;
    let first = PathBuf::from(inputs.first().map_or("archive", String::as_str));
    let first = if first.file_name().is_some() {
        first
    } else {
        fs::canonicalize(&first).unwrap_or(first)
    };
    let target = output::target(args, Some(&first), "archive", "", "zip");
    let (sources, skipped) = collect_sources(&inputs, Some(&target))?;
    let file =
        File::create(&target).with_context(|| format!("failed to create {}", target.display()))?;
    let mut writer = ZipWriter::new(BufWriter::new(file));
    let base = if level == 0 {
        SimpleFileOptions::default().compression_method(CompressionMethod::Stored)
    } else {
        SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .compression_level(Some(level))
    };
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let mut entries = 0usize;
    let mut stored_entries = 0usize;
    let mut original = 0u64;
    for source in &sources {
        let meta = fs::metadata(&source.path)
            .with_context(|| format!("failed to read {}", source.path.display()))?;
        let store = level == 0 || (!source.is_dir && incompressible(&source.path, meta.len()));
        let mut options = if store { stored } else { base }.unix_permissions(mode_of(&meta));
        if let Some(time) = zip_time(&meta) {
            options = options.last_modified_time(time);
        }
        if source.is_dir {
            writer
                .add_directory(format!("{}/", source.name), options)
                .with_context(|| format!("failed to add {}", source.name))?;
        } else {
            options = options.large_file(meta.len() >= u64::from(u32::MAX));
            writer
                .start_file(source.name.as_str(), options)
                .with_context(|| format!("failed to add {}", source.name))?;
            let mut reader = BufReader::new(
                File::open(&source.path)
                    .with_context(|| format!("failed to open {}", source.path.display()))?,
            );
            original += io::copy(&mut reader, &mut writer)
                .with_context(|| format!("failed to compress {}", source.path.display()))?;
            if store {
                stored_entries += 1;
            }
        }
        entries += 1;
    }
    let _ = writer.finish().context("failed to finish the archive")?;
    let size = fs::metadata(&target)
        .map(|meta| meta.len())
        .unwrap_or_default();
    Ok(Output::written(
        &[target],
        json!({
            "entries": entries,
            "stored_entries": stored_entries,
            "original_bytes": original,
            "ratio": ratio(size, original),
            "skipped_links": skipped,
        }),
    ))
}

fn ratio(compressed: u64, size: u64) -> f64 {
    if size == 0 {
        0.0
    } else {
        ((1.0 - compressed as f64 / size as f64) * 1000.0).round() / 10.0
    }
}

fn zip_list(args: &Args) -> Result<Output> {
    let path = args.path("input")?;
    let test = args.bool("test");
    let file = File::open(&path).with_context(|| format!("failed to open {}", path.display()))?;
    let mut archive = ZipArchive::new(BufReader::new(file)).map_err(bad_zip)?;
    let mut items = Vec::new();
    let mut lines = Vec::new();
    let mut total = 0u64;
    let mut packed = 0u64;
    let mut failures = Vec::new();
    for index in 0..archive.len() {
        let (name, item, encrypted, is_dir) = {
            let entry = archive.by_index_raw(index).map_err(bad_zip)?;
            let name = entry.name().map_err(bad_zip)?.into_owned();
            total += entry.size();
            packed += entry.compressed_size();
            let modified = entry_time(&entry);
            lines.push(format!(
                "{:>12}  {:>12}  {:>5.1}%  {:<25}  {}",
                entry.size(),
                entry.compressed_size(),
                ratio(entry.compressed_size(), entry.size()),
                modified.as_deref().unwrap_or_default(),
                name
            ));
            let item = json!({
                "name": name,
                "size": entry.size(),
                "compressed_size": entry.compressed_size(),
                "ratio": ratio(entry.compressed_size(), entry.size()),
                "method": entry.compression().to_string(),
                "crc32": format!("{:08x}", entry.crc32()),
                "modified": modified,
                "directory": entry.is_dir(),
                "symlink": entry.is_symlink(),
                "encrypted": entry.encrypted(),
                "unix_mode": entry.unix_mode().map(|mode| format!("{:o}", mode & 0o7777)),
                "safe_path": safe_relative(&name).is_some(),
            });
            (name, item, entry.encrypted(), entry.is_dir())
        };
        let mut item = item;
        if test && !is_dir {
            let status = if encrypted {
                "skipped (encrypted)".to_owned()
            } else {
                match archive
                    .by_index(index)
                    .map_err(|error| error.to_string())
                    .and_then(|mut entry| {
                        io::copy(&mut entry, &mut io::sink()).map_err(|error| error.to_string())
                    }) {
                    Ok(_) => "ok".to_owned(),
                    Err(error) => {
                        failures.push(format!("{name}: {error}"));
                        format!("failed: {error}")
                    }
                }
            };
            if let Some(map) = item.as_object_mut() {
                drop(map.insert("test".to_owned(), Value::String(status)));
            }
        }
        items.push(item);
    }
    let mut text = format!(
        "{:>12}  {:>12}  {:>6}  {:<25}  name\n{}\n{} entries, {} unpacked, {} packed ({:.1}% saved)",
        "size",
        "packed",
        "saved",
        "modified",
        lines.join("\n"),
        items.len(),
        human_bytes(total),
        human_bytes(packed),
        ratio(packed, total)
    );
    if test {
        if failures.is_empty() {
            text.push_str("\nintegrity: all entries OK");
        } else {
            text.push_str(&format!(
                "\nintegrity: {} entries FAILED\n{}",
                failures.len(),
                failures.join("\n")
            ));
        }
    }
    let mut data = json!({
        "entries": items,
        "count": archive.len(),
        "total_size": total,
        "compressed_size": packed,
        "ratio": ratio(packed, total),
    });
    if test {
        if let Some(map) = data.as_object_mut() {
            drop(map.insert("ok".to_owned(), json!(failures.is_empty())));
            drop(map.insert("failures".to_owned(), json!(failures)));
        }
    }
    Ok(Output::with(text, data))
}

struct Planned {
    index: usize,
    relative: PathBuf,
    is_dir: bool,
}

fn zip_extract(args: &Args) -> Result<Output> {
    let path = args.path("input")?;
    let overwrite = args.bool("overwrite");
    let file = File::open(&path).with_context(|| format!("failed to open {}", path.display()))?;
    let mut archive = ZipArchive::new(BufReader::new(file)).map_err(bad_zip)?;
    let mut planned = Vec::new();
    let mut skipped = Vec::new();
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).map_err(bad_zip)?;
        let name = entry.name().map_err(bad_zip)?.into_owned();
        if super::is_root_entry(&name) {
            continue;
        }
        let relative = safe_relative(&name)
            .filter(|_| entry.enclosed_name().is_some())
            .ok_or_else(|| {
                unsupported(format!(
                    "refusing to extract: entry `{name}` points outside the destination folder"
                ))
            })?;
        if entry.encrypted() {
            return Err(unsupported(format!(
                "entry `{name}` is password-protected; encrypted ZIP entries are not supported"
            )));
        }
        if entry.is_symlink() {
            skipped.push(name);
            continue;
        }
        planned.push(Planned {
            index,
            relative,
            is_dir: entry.is_dir(),
        });
    }
    let dest = output_folder(args, &path);
    if !overwrite {
        if let Some(existing) = planned
            .iter()
            .filter(|plan| !plan.is_dir)
            .map(|plan| dest.join(&plan.relative))
            .find(|target| fs::symlink_metadata(target).is_ok())
        {
            return Err(invalid(format!(
                "{} already exists; pass overwrite to replace existing files",
                existing.display()
            )));
        }
    }
    fs::create_dir_all(&dest).with_context(|| format!("failed to create {}", dest.display()))?;
    let root =
        fs::canonicalize(&dest).with_context(|| format!("failed to resolve {}", dest.display()))?;
    let mut files = 0usize;
    let mut folders = 0usize;
    let mut bytes = 0u64;
    for plan in &planned {
        let target = root.join(&plan.relative);
        let mut entry = archive.by_index(plan.index).map_err(bad_zip)?;
        if plan.is_dir {
            fs::create_dir_all(&target)
                .with_context(|| format!("failed to create {}", target.display()))?;
            if !inside(&root, &target.join("x"))? {
                return Err(invalid(format!(
                    "refusing to extract through a link at {}",
                    target.display()
                )));
            }
            folders += 1;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }
        if !inside(&root, &target)? {
            return Err(invalid(format!(
                "refusing to extract through a link at {}",
                target.display()
            )));
        }
        let mut out = create_new(&target, overwrite)?;
        bytes += io::copy(&mut entry, &mut out).map_err(|error| {
            unsupported(format!(
                "entry `{}` is corrupt: {error}",
                plan.relative.display()
            ))
        })?;
        if let Some(time) = entry.last_modified().and_then(|time| {
            from_local([
                i64::from(time.year()),
                i64::from(time.month()),
                i64::from(time.day()),
                i64::from(time.hour()),
                i64::from(time.minute()),
                i64::from(time.second()),
            ])
        }) {
            let _ = out.set_modified(time);
        }
        drop(out);
        if let Some(mode) = entry.unix_mode() {
            apply_mode(&target, mode)?;
        }
        files += 1;
    }
    let mut text = format!(
        "Extracted {files} files and {folders} folders ({}) to {}",
        human_bytes(bytes),
        dest.display()
    );
    if !skipped.is_empty() {
        text.push_str(&format!(
            "\nskipped {} symbolic links: {}",
            skipped.len(),
            skipped.join(", ")
        ));
    }
    Ok(Output {
        text,
        data: json!({
            "folder": dest.display().to_string(),
            "file_count": files,
            "folders": folders,
            "bytes": bytes,
            "skipped_links": skipped,
        }),
        files: vec![dest],
        elapsed: std::time::Duration::ZERO,
    })
}

#[cfg(test)]
pub mod tests {
    use std::path::Path;

    use super::*;
    use crate::spec::validate;

    pub fn run(name: &str, value: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map = value.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    pub fn sample(root: &Path) -> PathBuf {
        let folder = root.join("project");
        fs::create_dir_all(folder.join("src/empty")).unwrap();
        fs::write(folder.join("readme.md"), "hello ".repeat(1000)).unwrap();
        fs::write(folder.join("src/main.rs"), "fn main() {}\n").unwrap();
        let noise: Vec<u8> = (0..70_000u32)
            .map(|n| (n.wrapping_mul(2_654_435_761) >> 13) as u8)
            .collect();
        fs::write(folder.join("src/data.bin"), noise).unwrap();
        folder
    }

    #[test]
    fn create_list_extract_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let folder = sample(dir.path());
        let loose = dir.path().join("loose.txt");
        fs::write(&loose, "loose").unwrap();
        let archive = dir.path().join("out.zip");
        let created = run(
            "zip-create",
            json!({ "input": [folder.display().to_string(), loose.display().to_string()], "output": archive.display().to_string() }),
        )
        .unwrap();
        assert_eq!(created.data["entries"], 7);
        let listed = run(
            "zip-list",
            json!({ "input": archive.display().to_string(), "test": true }),
        )
        .unwrap();
        assert_eq!(listed.data["ok"], true);
        let names: Vec<&str> = listed.data["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["name"].as_str().unwrap())
            .collect();
        assert!(names.contains(&"project/src/main.rs"));
        assert!(names.contains(&"project/src/empty/"));
        assert!(names.contains(&"loose.txt"));
        let dest = dir.path().join("unpacked");
        let extracted = run(
            "zip-extract",
            json!({ "input": archive.display().to_string(), "output": dest.display().to_string() }),
        )
        .unwrap();
        assert_eq!(extracted.data["file_count"], 4);
        for name in ["readme.md", "src/main.rs", "src/data.bin"] {
            assert_eq!(
                fs::read(dest.join("project").join(name)).unwrap(),
                fs::read(folder.join(name)).unwrap()
            );
        }
        assert!(dest.join("project/src/empty").is_dir());
        let again = run(
            "zip-extract",
            json!({ "input": archive.display().to_string(), "output": dest.display().to_string() }),
        );
        assert!(again.unwrap_err().to_string().contains("already exists"));
        run(
            "zip-extract",
            json!({ "input": archive.display().to_string(), "output": dest.display().to_string(), "overwrite": true }),
        )
        .unwrap();
        let default = run(
            "zip-extract",
            json!({ "input": archive.display().to_string() }),
        )
        .unwrap();
        assert_eq!(
            default.data["folder"],
            dir.path().join("out").display().to_string()
        );
    }

    #[test]
    fn samples_decide_what_to_store() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let noise: Vec<u8> = (0..200_000)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state >> 32) as u8
            })
            .collect();
        let small = dir.path().join("small.bin");
        fs::write(&small, &noise[..SAMPLE_FROM as usize - 1]).unwrap();
        assert!(!incompressible(&small, SAMPLE_FROM - 1));
        let big = dir.path().join("big.bin");
        fs::write(&big, &noise).unwrap();
        assert!(incompressible(&big, noise.len() as u64));
        let text = dir.path().join("text.txt");
        fs::write(&text, "compressible words ".repeat(20_000)).unwrap();
        assert!(!incompressible(&text, 380_000));
        assert!(!incompressible(&dir.path().join("missing"), 1 << 20));
    }

    #[test]
    fn rejects_zip_slip() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("evil.zip");
        let mut writer = ZipWriter::new(File::create(&archive).unwrap());
        writer
            .start_file("fine.txt", SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"ok").unwrap();
        writer
            .start_file("../escaped.txt", SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"bad").unwrap();
        writer.finish().unwrap();
        let dest = dir.path().join("dest");
        let error = run(
            "zip-extract",
            json!({ "input": archive.display().to_string(), "output": dest.display().to_string() }),
        )
        .unwrap_err();
        assert!(error.to_string().contains("outside the destination"));
        assert!(!dir.path().join("escaped.txt").exists());
        assert!(!dest.join("fine.txt").exists());
        let listed = run(
            "zip-list",
            json!({ "input": archive.display().to_string() }),
        )
        .unwrap();
        assert_eq!(listed.data["entries"][1]["safe_path"], false);
    }

    #[test]
    fn detects_corruption() {
        let dir = tempfile::tempdir().unwrap();
        let folder = sample(dir.path());
        let archive = dir.path().join("a.zip");
        run(
            "zip-create",
            json!({ "input": [folder.join("readme.md").display().to_string()], "output": archive.display().to_string(), "level": 0 }),
        )
        .unwrap();
        let mut bytes = fs::read(&archive).unwrap();
        let at = bytes.windows(5).position(|w| w == b"hello").unwrap() + 100;
        bytes[at] ^= 0x20;
        fs::write(&archive, bytes).unwrap();
        let listed = run(
            "zip-list",
            json!({ "input": archive.display().to_string(), "test": true }),
        )
        .unwrap();
        assert_eq!(listed.data["ok"], false);
        let not_zip = dir.path().join("x.zip");
        fs::write(&not_zip, "nope").unwrap();
        let error = run(
            "zip-list",
            json!({ "input": not_zip.display().to_string() }),
        )
        .unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Unsupported>().is_some());
    }
}
