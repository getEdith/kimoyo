use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::{Value, json};

use crate::spec::Args;

#[derive(Debug, Clone)]
pub struct Output {
    pub text: String,
    pub data: Value,
    pub files: Vec<PathBuf>,
}

impl Output {
    pub fn text(text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            data: json!({ "result": text }),
            text,
            files: Vec::new(),
        }
    }

    pub fn json(data: Value) -> Self {
        let text = match &data {
            Value::String(text) => text.clone(),
            other => serde_json::to_string_pretty(other).unwrap_or_default(),
        };
        Self {
            text,
            data,
            files: Vec::new(),
        }
    }

    pub fn with(text: impl Into<String>, data: Value) -> Self {
        Self {
            text: text.into(),
            data,
            files: Vec::new(),
        }
    }

    pub fn written(files: &[PathBuf], extra: Value) -> Self {
        let mut lines = Vec::new();
        let mut entries = Vec::new();
        for path in files {
            let bytes = fs::metadata(path)
                .map(|meta| meta.len())
                .unwrap_or_default();
            lines.push(format!("{} ({})", path.display(), human_bytes(bytes)));
            entries.push(json!({ "path": path.display().to_string(), "bytes": bytes }));
        }
        let mut text = match files.len() {
            0 => "Wrote nothing".to_owned(),
            1 => format!("Wrote {}", lines.join("")),
            count => format!("Wrote {count} files:\n{}", lines.join("\n")),
        };
        let mut data = json!({ "files": entries });
        if let (Some(target), Value::Object(source)) = (data.as_object_mut(), &extra) {
            for (key, value) in source {
                drop(target.insert(key.clone(), value.clone()));
            }
            let details: Vec<String> = source
                .iter()
                .map(|(key, value)| match value {
                    Value::String(text) => format!("{key}: {text}"),
                    other => format!("{key}: {other}"),
                })
                .collect();
            if !details.is_empty() {
                text.push('\n');
                text.push_str(&details.join("\n"));
            }
        }
        Self {
            text,
            data,
            files: files.to_vec(),
        }
    }

    pub fn file(path: &Path) -> Self {
        Self::written(&[path.to_path_buf()], Value::Null)
    }
}

pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit + 1 < UNITS.len() {
        size /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{size:.1} {}", UNITS.get(unit).copied().unwrap_or("B"))
    }
}

pub fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    fs::write(path, bytes).with_context(|| format!("failed to write {}", path.display()))
}

fn unique(path: PathBuf) -> PathBuf {
    if !path.exists() {
        return path;
    }
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|ext| format!(".{}", ext.to_string_lossy()))
        .unwrap_or_default();
    let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
    (2..10_000)
        .map(|index| parent.join(format!("{stem}-{index}{ext}")))
        .find(|candidate| !candidate.exists())
        .unwrap_or(path)
}

fn derived(input: Option<&Path>, base: &str, suffix: &str, ext: &str) -> (PathBuf, String) {
    let stem = input.and_then(Path::file_stem).map_or_else(
        || base.to_owned(),
        |stem| stem.to_string_lossy().into_owned(),
    );
    let name = if suffix.is_empty() {
        format!("{stem}.{ext}")
    } else {
        format!("{stem}-{suffix}.{ext}")
    };
    let folder = input
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_default();
    (folder, name)
}

pub fn target(args: &Args, input: Option<&Path>, base: &str, suffix: &str, ext: &str) -> PathBuf {
    let (folder, name) = derived(input, base, suffix, ext);
    match args.opt_path("output") {
        Some(path)
            if path.is_dir() || args.opt_str("output").is_some_and(|raw| raw.ends_with('/')) =>
        {
            unique(path.join(name))
        }
        Some(path) => path,
        None => unique(folder.join(name)),
    }
}

pub fn targets(
    args: &Args,
    inputs: &[PathBuf],
    suffix: &str,
    ext: &dyn Fn(&Path) -> String,
) -> Vec<PathBuf> {
    if inputs.len() == 1 {
        return inputs
            .iter()
            .map(|input| target(args, Some(input), "output", suffix, &ext(input)))
            .collect();
    }
    let folder = args.opt_path("output");
    inputs
        .iter()
        .map(|input| {
            let (default_folder, name) = derived(Some(input), "output", suffix, &ext(input));
            let folder = folder.clone().unwrap_or(default_folder);
            unique(folder.join(name))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_sizes() {
        assert_eq!(human_bytes(12), "12 B");
        assert_eq!(human_bytes(2048), "2.0 KB");
    }

    #[test]
    fn derives_unique_names() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("photo.jpg");
        fs::write(&input, b"x").unwrap();
        let args = Args::default();
        let first = target(&args, Some(&input), "out", "small", "png");
        assert_eq!(first, dir.path().join("photo-small.png"));
        fs::write(&first, b"x").unwrap();
        let second = target(&args, Some(&input), "out", "small", "png");
        assert_eq!(second, dir.path().join("photo-small-2.png"));
    }
}
