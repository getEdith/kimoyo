use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use anyhow::{Context, Result};
use serde_json::json;
use tar::{Archive, Builder, EntryType, Header};

use super::compress::{Encoder, Format, open_any};
use super::{
    apply_mode, collect_sources, create_new, inside, invalid, is_root_entry, iso, mode_of,
    output_folder, safe_relative, unsupported,
};
use crate::output::{self, Output, human_bytes};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, PATH_MAX, choice, file, flag, int, list, out};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "tar-create",
            Category::Files,
            "Create a .tar, .tar.gz, .tar.xz, .tar.bz2 or .tar.zst archive from files and folders",
            params![
                list("input", "Files and folders to add").len(1, 1000).item_len(PATH_MAX).pos(),
                choice("compression", "gzip for .tar.gz, xz for .tar.xz, bzip2 for .tar.bz2, zstd for .tar.zst, none for a plain .tar", &["gzip", "xz", "bzip2", "zstd", "none"]).default("gzip"),
                int("level", "Compression level from 1 (fastest) to 9 (smallest)", 1, 9).default("6"),
                out("Archive to write (default: next to the first input, named after it)"),
            ],
            tar_create,
        )
        .writes()
        .examples(examples![
            example("Pack a folder as .tar.gz", r##"{"input":["{dir}"],"output":"{out}/project.tar.gz"}"##)
                .expect("entries: 8"),
            example("Plain .tar of loose files", r##"{"input":["{txt}","{csv}"],"compression":"none","output":"{out}/docs.tar"}"##)
                .expect("entries: 2"),
        ])
        .aliases(aliases![
            alias("tar-gz-create", "Create a .tar.gz archive").preset(&[("compression", "gzip")]),
            alias("tar-xz-create", "Create a .tar.xz archive").preset(&[("compression", "xz")]),
            alias("tar-zst-create", "Create a .tar.zst archive").preset(&[("compression", "zstd")]),
            alias("tarball", "Pack files into a tarball"),
        ]),
        Tool::new(
            "tar-list",
            Category::Files,
            "List the entries of a tar archive, plain or compressed with gzip, xz, bzip2 or zstd, and check that it reads cleanly",
            params![file("input", "Tar archive, plain or compressed with gzip, xz, bzip2 or zstd").pos().streamed()],
            tar_list,
        )
        .examples(examples![
            example("List a tarball", r##"{"input":"{tar}"}"##).expect("8 entries"),
        ])
        .aliases(aliases![alias("tar-browser", "Browse the contents of a tar archive")]),
        Tool::new(
            "tar-extract",
            Category::Files,
            "Extract a tar archive (plain, .tar.gz, .tar.xz, .tar.bz2 or .tar.zst) safely: entries that escape the folder are refused and existing files are kept unless overwrite is set",
            params![
                file("input", "Tar archive, plain or compressed with gzip, xz, bzip2 or zstd").pos().streamed(),
                flag("overwrite", "Replace files that already exist in the destination"),
                out("Destination folder (default: next to the archive, named after it)"),
            ],
            tar_extract,
        )
        .writes()
        .examples(examples![
            example("Extract into a folder", r##"{"input":"{tar}","output":"{out}/unpacked"}"##)
                .expect("Extracted 5 files and 3 folders"),
        ])
        .aliases(aliases![alias("untar", "Extract a tar or tar.gz archive")]),
    ]
}

fn open(path: &Path) -> Result<Archive<Box<dyn Read>>> {
    let (_, reader) = open_any(path)?;
    Ok(Archive::new(reader))
}

fn bad_tar(error: &io::Error) -> anyhow::Error {
    unsupported(format!("not a readable tar archive: {error}"))
}

fn finish_builder<W: Write>(builder: Builder<W>) -> Result<W> {
    builder.into_inner().context("failed to finish the archive")
}

fn tar_create(args: &Args) -> Result<Output> {
    let inputs = args.strings("input");
    let format = Format::parse(args.str("compression")?);
    let first = PathBuf::from(inputs.first().map_or("archive", String::as_str));
    let first = if first.file_name().is_some() {
        first
    } else {
        fs::canonicalize(&first).unwrap_or(first)
    };
    let target = output::target(
        args,
        Some(&first),
        "archive",
        "",
        &format.map_or_else(
            || "tar".to_owned(),
            |format| format!("tar.{}", format.extension()),
        ),
    );
    let (sources, skipped) = collect_sources(&inputs, Some(&target))?;
    let file = BufWriter::new(
        File::create(&target).with_context(|| format!("failed to create {}", target.display()))?,
    );
    let level = args.uint("level")?;
    let mut original = 0u64;
    let mut append = |builder: &mut Builder<&mut dyn Write>| -> Result<()> {
        for source in &sources {
            let meta = fs::metadata(&source.path)
                .with_context(|| format!("failed to read {}", source.path.display()))?;
            let mut header = Header::new_gnu();
            header.set_metadata(&meta);
            header.set_mode(mode_of(&meta));
            if source.is_dir {
                header.set_entry_type(EntryType::Directory);
                header.set_size(0);
                builder
                    .append_data(&mut header, format!("{}/", source.name), io::empty())
                    .with_context(|| format!("failed to add {}", source.name))?;
            } else {
                original += meta.len();
                let reader = BufReader::new(
                    File::open(&source.path)
                        .with_context(|| format!("failed to open {}", source.path.display()))?,
                );
                builder
                    .append_data(&mut header, &source.name, reader)
                    .with_context(|| format!("failed to add {}", source.name))?;
            }
        }
        Ok(())
    };
    if let Some(format) = format {
        let mut encoder = Encoder::new(format, level, None, file)
            .with_context(|| format!("failed to start the {} stream", format.name()))?;
        let mut builder: Builder<&mut dyn Write> = Builder::new(&mut encoder as &mut dyn Write);
        append(&mut builder)?;
        let _ = finish_builder(builder)?;
        encoder
            .finish()
            .with_context(|| format!("failed to finish the {} stream", format.name()))?
            .flush()?;
    } else {
        let mut file = file;
        let mut builder: Builder<&mut dyn Write> = Builder::new(&mut file as &mut dyn Write);
        append(&mut builder)?;
        let _ = finish_builder(builder)?;
        file.flush()?;
    }
    Ok(Output::written(
        &[target],
        json!({ "entries": sources.len(), "original_bytes": original, "skipped_links": skipped }),
    ))
}

fn kind_name(kind: EntryType) -> &'static str {
    match kind {
        EntryType::Regular | EntryType::Continuous => "file",
        EntryType::Directory => "directory",
        EntryType::Symlink => "symlink",
        EntryType::Link => "hardlink",
        EntryType::Char | EntryType::Block => "device",
        EntryType::Fifo => "fifo",
        _ => "other",
    }
}

fn tar_list(args: &Args) -> Result<Output> {
    let path = args.path("input")?;
    let mut archive = open(&path)?;
    let mut items = Vec::new();
    let mut lines = Vec::new();
    let mut total = 0u64;
    for entry in archive.entries().map_err(|error| bad_tar(&error))? {
        let mut entry = entry.map_err(|error| bad_tar(&error))?;
        let name = entry
            .path()
            .map_err(|error| bad_tar(&error))?
            .display()
            .to_string();
        let header = entry.header();
        let size = header.size().unwrap_or_default();
        let kind = kind_name(header.entry_type());
        let mode = header.mode().unwrap_or_default() & 0o7777;
        let modified = header
            .mtime()
            .ok()
            .and_then(|seconds| iso(UNIX_EPOCH + Duration::from_secs(seconds)));
        let link = entry
            .link_name()
            .ok()
            .flatten()
            .map(|link| link.display().to_string());
        let _ = io::copy(&mut entry, &mut io::sink()).map_err(|error| bad_tar(&error))?;
        total += size;
        lines.push(format!(
            "{:>12}  {:o}  {:<9}  {}{}",
            size,
            mode,
            kind,
            name,
            link.as_deref()
                .map(|link| format!(" -> {link}"))
                .unwrap_or_default()
        ));
        items.push(json!({
            "name": name,
            "size": size,
            "type": kind,
            "mode": format!("{mode:o}"),
            "modified": modified,
            "link": link,
            "safe_path": safe_relative(&name).is_some(),
        }));
    }
    let text = format!(
        "{}\n{} entries, {} unpacked; archive read cleanly",
        lines.join("\n"),
        items.len(),
        human_bytes(total)
    );
    Ok(Output::with(
        text,
        json!({ "entries": items, "count": items.len(), "total_size": total, "ok": true }),
    ))
}

fn tar_extract(args: &Args) -> Result<Output> {
    let path = args.path("input")?;
    let overwrite = args.bool("overwrite");
    let dest = output_folder(args, &path);
    let mut skipped = Vec::new();
    let mut conflicts = None;
    {
        let mut archive = open(&path)?;
        for entry in archive.entries().map_err(|error| bad_tar(&error))? {
            let entry = entry.map_err(|error| bad_tar(&error))?;
            let raw = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
            if is_root_entry(&raw) {
                continue;
            }
            let relative = safe_relative(&raw).ok_or_else(|| {
                unsupported(format!(
                    "refusing to extract: entry `{raw}` points outside the destination folder"
                ))
            })?;
            let kind = entry.header().entry_type();
            if !matches!(
                kind,
                EntryType::Regular | EntryType::Continuous | EntryType::Directory
            ) {
                if !matches!(
                    kind,
                    EntryType::XGlobalHeader
                        | EntryType::XHeader
                        | EntryType::GNULongName
                        | EntryType::GNULongLink
                ) {
                    skipped.push(raw);
                }
                continue;
            }
            if conflicts.is_none()
                && !overwrite
                && kind != EntryType::Directory
                && fs::symlink_metadata(dest.join(&relative)).is_ok()
            {
                conflicts = Some(dest.join(&relative));
            }
        }
    }
    if let Some(existing) = conflicts {
        return Err(invalid(format!(
            "{} already exists; pass overwrite to replace existing files",
            existing.display()
        )));
    }
    fs::create_dir_all(&dest).with_context(|| format!("failed to create {}", dest.display()))?;
    let root =
        fs::canonicalize(&dest).with_context(|| format!("failed to resolve {}", dest.display()))?;
    let mut archive = open(&path)?;
    let mut files = 0usize;
    let mut folders = 0usize;
    let mut bytes = 0u64;
    for entry in archive.entries().map_err(|error| bad_tar(&error))? {
        let mut entry = entry.map_err(|error| bad_tar(&error))?;
        let raw = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
        if is_root_entry(&raw) {
            continue;
        }
        let Some(relative) = safe_relative(&raw) else {
            return Err(unsupported(format!("refusing to extract `{raw}`")));
        };
        let kind = entry.header().entry_type();
        let target = root.join(&relative);
        let mode = entry.header().mode().ok();
        if kind == EntryType::Directory {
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
        if !matches!(kind, EntryType::Regular | EntryType::Continuous) {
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
        bytes += io::copy(&mut entry, &mut out).map_err(|error| bad_tar(&error))?;
        if let Ok(seconds) = entry.header().mtime() {
            let _ = out.set_modified(UNIX_EPOCH + Duration::from_secs(seconds));
        }
        drop(out);
        if let Some(mode) = mode {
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
            "\nskipped {} links and special entries: {}",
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
            "skipped": skipped,
        }),
        files: vec![dest],
        elapsed: std::time::Duration::ZERO,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::spec::validate;
    use crate::tools::files::zips::tests::sample;

    fn run(name: &str, value: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map = value.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn round_trips_both_formats() {
        let dir = tempfile::tempdir().unwrap();
        let folder = sample(dir.path());
        for compression in ["gzip", "none"] {
            let created = run(
                "tar-create",
                json!({ "input": [folder.display().to_string()], "compression": compression }),
            )
            .unwrap();
            let archive = PathBuf::from(created.data["files"][0]["path"].as_str().unwrap());
            let listed = run(
                "tar-list",
                json!({ "input": archive.display().to_string() }),
            )
            .unwrap();
            assert_eq!(listed.data["count"], 6);
            let dest = dir.path().join(format!("out-{compression}"));
            let extracted = run(
                "tar-extract",
                json!({ "input": archive.display().to_string(), "output": dest.display().to_string() }),
            )
            .unwrap();
            assert_eq!(extracted.data["file_count"], 3);
            assert_eq!(
                fs::read(dest.join("project/src/data.bin")).unwrap(),
                fs::read(folder.join("src/data.bin")).unwrap()
            );
            let again = run(
                "tar-extract",
                json!({ "input": archive.display().to_string(), "output": dest.display().to_string() }),
            );
            assert!(again.unwrap_err().to_string().contains("already exists"));
        }
        assert!(dir.path().join("project.tar.gz").exists());
        assert!(dir.path().join("project.tar").exists());
    }

    #[test]
    fn rejects_escaping_entries() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("evil.tar");
        let mut bytes = Vec::new();
        {
            let mut builder = Builder::new(&mut bytes);
            let mut header = Header::new_gnu();
            header.set_size(3);
            header.set_mode(0o644);
            header.set_entry_type(EntryType::Regular);
            {
                let name = &mut header.as_old_mut().name;
                name[..13].copy_from_slice(b"../escape.txt");
            }
            header.set_cksum();
            builder.append(&header, &b"bad"[..]).unwrap();
            builder.finish().unwrap();
        }
        fs::write(&archive, bytes).unwrap();
        let dest = dir.path().join("dest");
        let error = run(
            "tar-extract",
            json!({ "input": archive.display().to_string(), "output": dest.display().to_string() }),
        )
        .unwrap_err();
        assert!(error.to_string().contains("outside the destination"));
        assert!(error.downcast_ref::<crate::spec::Unsupported>().is_some());
        assert!(!dir.path().join("escape.txt").exists());
    }
}
