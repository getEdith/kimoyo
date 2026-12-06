use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use data_encoding::HEXLOWER;
use serde_json::{Value, json};
use walkdir::{DirEntry, WalkDir};

use super::iso;
use crate::output::{Output, human_bytes};
use crate::registry::{Category, Tool, alias};
use crate::spec::{Args, dir, flag, int};
use crate::tools::security::hashes::{Algo, hash_file};
use crate::{aliases, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "folder-inspector",
            Category::Files,
            "Walk a folder and report totals by type and extension, the largest files and the deepest paths",
            params![
                dir("input", "Folder to analyze").pos(),
                int("top", "How many largest files and deepest paths to list", 1, 1000).default("10"),
                int("max_depth", "Only descend this many folder levels", 1, 1000).optional(),
                flag("skip_hidden", "Ignore files and folders whose names start with a dot"),
            ],
            folder_inspector,
        )
        .aliases(aliases![
            alias("file-size-analyzer", "Find what takes up space in a folder"),
            alias("disk-usage-analyzer", "Summarize disk usage of a folder"),
        ]),
        Tool::new(
            "duplicate-files",
            Category::Files,
            "Find identical files in a folder by size, then by BLAKE3 hash",
            params![
                dir("input", "Folder to scan").pos(),
                int("min_size", "Ignore files smaller than this many bytes", 0, 1 << 40).default("1"),
                flag("skip_hidden", "Ignore files and folders whose names start with a dot"),
            ],
            duplicate_files,
        )
        .aliases(aliases![
            alias("duplicate-file-finder", "Find duplicate files"),
            alias("find-duplicates", "Group identical files"),
        ]),
    ]
}

fn hidden(entry: &DirEntry) -> bool {
    entry.depth() > 0 && entry.file_name().to_string_lossy().starts_with('.')
}

fn walker(
    root: &Path,
    skip_hidden: bool,
    max_depth: Option<usize>,
) -> impl Iterator<Item = walkdir::Result<DirEntry>> {
    let mut walk = WalkDir::new(root);
    if let Some(depth) = max_depth {
        walk = walk.max_depth(depth);
    }
    walk.into_iter()
        .filter_entry(move |entry| !(skip_hidden && hidden(entry)))
}

pub fn category(ext: &str) -> &'static str {
    match ext {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "svg" | "ico"
        | "heic" | "heif" | "avif" | "raw" | "cr2" | "nef" | "arw" | "dng" | "psd" | "jxl" => {
            "image"
        }
        "mp4" | "mov" | "mkv" | "avi" | "webm" | "m4v" | "wmv" | "flv" | "mpg" | "mpeg" | "3gp" => {
            "video"
        }
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "opus" | "wma" | "aiff" | "aif"
        | "mid" | "midi" => "audio",
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "odp"
        | "rtf" | "txt" | "md" | "csv" | "tsv" | "epub" | "pages" | "numbers" | "key" => "document",
        "zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "7z" | "rar" | "zst" | "lz4" | "dmg"
        | "iso" => "archive",
        "rs" | "js" | "mjs" | "cjs" | "ts" | "tsx" | "jsx" | "py" | "go" | "java" | "c" | "h"
        | "cc" | "cpp" | "hpp" | "cs" | "rb" | "php" | "swift" | "kt" | "sh" | "html" | "css"
        | "scss" | "json" | "yaml" | "yml" | "toml" | "xml" | "sql" | "lua" | "vue" | "svelte" => {
            "code"
        }
        "ttf" | "otf" | "woff" | "woff2" => "font",
        _ => "other",
    }
}

#[derive(Default)]
struct Tally {
    files: u64,
    bytes: u64,
}

fn tally_json(map: &BTreeMap<String, Tally>) -> Vec<Value> {
    let mut items: Vec<(&String, &Tally)> = map.iter().collect();
    items.sort_by(|a, b| b.1.bytes.cmp(&a.1.bytes).then(a.0.cmp(b.0)));
    items
        .into_iter()
        .map(|(name, tally)| json!({ "name": name, "files": tally.files, "bytes": tally.bytes }))
        .collect()
}

fn folder_inspector(args: &Args) -> Result<Output> {
    let root = args.path("input")?;
    let top = args.usize("top")?;
    let max_depth = args.opt_int("max_depth").map(|depth| depth as usize);
    let mut files = 0u64;
    let mut folders = 0u64;
    let mut symlinks = 0u64;
    let mut empty_files = 0u64;
    let mut bytes = 0u64;
    let mut errors = 0u64;
    let mut by_ext: BTreeMap<String, Tally> = BTreeMap::new();
    let mut by_type: BTreeMap<String, Tally> = BTreeMap::new();
    let mut largest: Vec<(u64, PathBuf)> = Vec::new();
    let mut deepest: Vec<(usize, PathBuf)> = Vec::new();
    let mut newest: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in walker(&root, args.bool("skip_hidden"), max_depth) {
        let Ok(entry) = entry else {
            errors += 1;
            continue;
        };
        let kind = entry.file_type();
        if kind.is_symlink() {
            symlinks += 1;
            continue;
        }
        if kind.is_dir() {
            if entry.depth() > 0 {
                folders += 1;
            }
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            errors += 1;
            continue;
        };
        let size = meta.len();
        files += 1;
        bytes += size;
        if size == 0 {
            empty_files += 1;
        }
        let ext = entry
            .path()
            .extension()
            .map(|ext| ext.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let ext_tally = by_ext
            .entry(if ext.is_empty() {
                "(none)".to_owned()
            } else {
                ext.clone()
            })
            .or_default();
        ext_tally.files += 1;
        ext_tally.bytes += size;
        let type_tally = by_type.entry(category(&ext).to_owned()).or_default();
        type_tally.files += 1;
        type_tally.bytes += size;
        let path = entry.path().to_path_buf();
        largest.push((size, path.clone()));
        if largest.len() > top * 4 {
            largest.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
            largest.truncate(top);
        }
        deepest.push((entry.depth(), path.clone()));
        if deepest.len() > top * 4 {
            deepest.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
            deepest.truncate(top);
        }
        if let Ok(modified) = meta.modified() {
            if newest.as_ref().is_none_or(|(time, _)| modified > *time) {
                newest = Some((modified, path));
            }
        }
    }
    largest.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    largest.truncate(top);
    deepest.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    deepest.truncate(top);
    let relative = |path: &Path| relative_to(&root, path);
    let mut lines = vec![
        format!(
            "{}: {files} files in {folders} folders, {}",
            root.display(),
            human_bytes(bytes)
        ),
        String::new(),
        "by type:".to_owned(),
    ];
    let types = tally_json(&by_type);
    for item in &types {
        lines.push(format!(
            "  {:<10} {:>8} files  {:>10}",
            item["name"].as_str().unwrap_or_default(),
            item["files"],
            human_bytes(item["bytes"].as_u64().unwrap_or_default())
        ));
    }
    lines.push(String::new());
    lines.push("by extension:".to_owned());
    let extensions = tally_json(&by_ext);
    for item in extensions.iter().take(top) {
        lines.push(format!(
            "  {:<10} {:>8} files  {:>10}",
            item["name"].as_str().unwrap_or_default(),
            item["files"],
            human_bytes(item["bytes"].as_u64().unwrap_or_default())
        ));
    }
    lines.push(String::new());
    lines.push("largest files:".to_owned());
    for (size, path) in &largest {
        lines.push(format!("  {:>10}  {}", human_bytes(*size), relative(path)));
    }
    lines.push(String::new());
    lines.push("deepest paths:".to_owned());
    for (depth, path) in &deepest {
        lines.push(format!("  {depth:>3}  {}", relative(path)));
    }
    Ok(Output::with(
        lines.join("\n"),
        json!({
            "path": root.display().to_string(),
            "files": files,
            "folders": folders,
            "symlinks": symlinks,
            "empty_files": empty_files,
            "bytes": bytes,
            "unreadable": errors,
            "by_type": types,
            "by_extension": extensions,
            "largest": largest.iter().map(|(size, path)| json!({ "path": relative(path), "bytes": size })).collect::<Vec<_>>(),
            "deepest": deepest.iter().map(|(depth, path)| json!({ "path": relative(path), "depth": depth })).collect::<Vec<_>>(),
            "newest": newest.map(|(time, path)| json!({ "path": relative(&path), "modified": iso(time) })),
        }),
    ))
}

fn duplicate_files(args: &Args) -> Result<Output> {
    let root = args.path("input")?;
    let min_size = args.int("min_size")? as u64;
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    let mut scanned = 0u64;
    for entry in walker(&root, args.bool("skip_hidden"), None) {
        let Ok(entry) = entry else { continue };
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        scanned += 1;
        if meta.len() >= min_size {
            by_size
                .entry(meta.len())
                .or_default()
                .push(entry.into_path());
        }
    }
    let mut groups: Vec<(u64, String, Vec<PathBuf>)> = Vec::new();
    for (size, paths) in by_size.into_iter().filter(|(_, paths)| paths.len() > 1) {
        let mut by_hash: HashMap<Vec<u8>, Vec<PathBuf>> = HashMap::new();
        for path in paths {
            let (_, digests) = hash_file(&path, &[Algo::Blake3])
                .with_context(|| format!("failed to hash {}", path.display()))?;
            let digest = digests
                .into_iter()
                .next()
                .map(|(_, bytes)| bytes)
                .unwrap_or_default();
            by_hash.entry(digest).or_default().push(path);
        }
        for (digest, mut same) in by_hash.into_iter().filter(|(_, same)| same.len() > 1) {
            same.sort();
            groups.push((size, HEXLOWER.encode(&digest), same));
        }
    }
    groups.sort_by(|a, b| {
        let wasted = |group: &(u64, String, Vec<PathBuf>)| group.0 * (group.2.len() as u64 - 1);
        wasted(b).cmp(&wasted(a)).then(a.2.cmp(&b.2))
    });
    let relative = |path: &Path| relative_to(&root, path);
    let wasted: u64 = groups
        .iter()
        .map(|(size, _, paths)| size * (paths.len() as u64 - 1))
        .sum();
    let mut lines = vec![format!(
        "{} duplicate groups among {scanned} files; {} could be freed",
        groups.len(),
        human_bytes(wasted)
    )];
    for (size, _, paths) in &groups {
        lines.push(String::new());
        lines.push(format!("{} x {}", paths.len(), human_bytes(*size)));
        for path in paths {
            lines.push(format!("  {}", relative(path)));
        }
    }
    Ok(Output::with(
        lines.join("\n"),
        json!({
            "scanned": scanned,
            "wasted_bytes": wasted,
            "groups": groups.iter().map(|(size, hash, paths)| json!({
                "size": size,
                "blake3": hash,
                "files": paths.iter().map(|path| relative(path)).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        }),
    ))
}

fn relative_to(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).map_or_else(
        |_| path.display().to_string(),
        |stripped| {
            stripped
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/")
        },
    )
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::spec::validate;

    fn run(name: &str, value: Value) -> Output {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map = value.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map).unwrap()).unwrap()
    }

    fn tree() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("a/b/c")).unwrap();
        fs::create_dir_all(root.join(".hidden")).unwrap();
        fs::write(root.join("one.txt"), "same content").unwrap();
        fs::write(root.join("a/two.txt"), "same content").unwrap();
        fs::write(root.join("a/b/c/deep.png"), vec![1u8; 5000]).unwrap();
        fs::write(root.join("a/b/other.txt"), "different!!!").unwrap();
        fs::write(root.join(".hidden/copy.txt"), "same content").unwrap();
        fs::write(root.join("empty.dat"), "").unwrap();
        dir
    }

    #[test]
    fn inspects_folders() {
        let dir = tree();
        let output = run(
            "folder-inspector",
            json!({ "input": dir.path().display().to_string(), "top": 2 }),
        );
        assert_eq!(output.data["files"], 6);
        assert_eq!(output.data["bytes"], 5000 + 12 * 4);
        assert_eq!(output.data["largest"][0]["path"], "a/b/c/deep.png");
        assert_eq!(output.data["deepest"][0]["depth"], 4);
        assert_eq!(output.data["by_extension"][0]["name"], "png");
        assert_eq!(output.data["empty_files"], 1);
        let output = run(
            "folder-inspector",
            json!({ "input": dir.path().display().to_string(), "skip_hidden": true }),
        );
        assert_eq!(output.data["files"], 5);
    }

    #[test]
    fn finds_duplicates() {
        let dir = tree();
        let output = run(
            "duplicate-files",
            json!({ "input": dir.path().display().to_string() }),
        );
        let groups = output.data["groups"].as_array().unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0]["files"].as_array().unwrap().len(), 3);
        assert_eq!(output.data["wasted_bytes"], 24);
        let output = run(
            "duplicate-files",
            json!({ "input": dir.path().display().to_string(), "skip_hidden": true }),
        );
        assert_eq!(
            output.data["groups"][0]["files"].as_array().unwrap().len(),
            2
        );
    }
}
