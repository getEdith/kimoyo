use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use serde_json::{Value, json};

use crate::spec::Args;

#[derive(Debug, Clone)]
pub struct Output {
    pub text: String,
    pub data: Value,
    pub files: Vec<PathBuf>,
    pub elapsed: Duration,
}

impl Output {
    pub fn text(text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            data: json!({ "result": text }),
            text,
            files: Vec::new(),
            elapsed: Duration::ZERO,
        }
    }

    pub fn with(text: impl Into<String>, data: Value) -> Self {
        Self {
            text: text.into(),
            data,
            files: Vec::new(),
            elapsed: Duration::ZERO,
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
            elapsed: Duration::ZERO,
        }
    }
}

impl Output {
    pub fn note(&mut self, notes: &[String]) {
        if notes.is_empty() {
            return;
        }
        for note in notes {
            self.text.push_str(&format!("\nNote: {note}"));
        }
        if let Some(object) = self.data.as_object_mut() {
            drop(object.insert("notes".to_owned(), json!(notes)));
        }
    }

    pub fn finish(&mut self, elapsed: Duration) {
        self.elapsed = elapsed;
        let millis = (elapsed.as_secs_f64() * 100_000.0).round() / 100.0;
        if let Some(object) = self.data.as_object_mut() {
            drop(object.insert("elapsed_ms".to_owned(), json!(millis)));
        }
        if self.files.is_empty() || !self.text.starts_with("Wrote ") {
            return;
        }
        let took = format!(" in {}", elapsed_text(elapsed));
        let end = self.text.find('\n').unwrap_or(self.text.len());
        let insert_at = if self.text[..end].ends_with(':') {
            end - 1
        } else {
            end
        };
        self.text.insert_str(insert_at, &took);
    }
}

pub fn elapsed(duration: Duration) -> String {
    elapsed_text(duration)
}

fn elapsed_text(duration: Duration) -> String {
    let millis = duration.as_secs_f64() * 1000.0;
    if millis < 10.0 {
        format!("{millis:.1}ms")
    } else if millis < 1000.0 {
        format!("{millis:.0}ms")
    } else {
        format!("{:.2}s", millis / 1000.0)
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

pub fn save_result(output: &Output, path: &Path) -> Result<Output> {
    let json = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
    let mut bytes = if json {
        serde_json::to_vec_pretty(&output.data)?
    } else {
        output.text.clone().into_bytes()
    };
    if !bytes.ends_with(b"\n") {
        bytes.push(b'\n');
    }
    write(path, &bytes)?;
    Ok(Output::written(&[path.to_path_buf()], Value::Null))
}

pub struct Staged {
    file: tempfile::TempPath,
    target: PathBuf,
}

impl Staged {
    pub fn near(target: &Path) -> Result<Self> {
        let folder = target
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(folder)
            .with_context(|| format!("failed to create {}", folder.display()))?;
        let file = tempfile::Builder::new()
            .prefix(".kimoyo-")
            .suffix(".part")
            .tempfile_in(folder)
            .with_context(|| format!("failed to write {}", target.display()))?
            .into_temp_path();
        Ok(Self {
            file,
            target: target.to_path_buf(),
        })
    }

    pub fn path(&self) -> &Path {
        &self.file
    }

    pub fn persist(self) -> Result<()> {
        let existing = fs::metadata(&self.target)
            .ok()
            .map(|meta| meta.permissions());
        #[cfg(unix)]
        let fallback =
            Some(<fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o644));
        #[cfg(not(unix))]
        let fallback = None;
        if let Some(permissions) = existing.or(fallback) {
            fs::set_permissions(&self.file, permissions)
                .with_context(|| format!("failed to write {}", self.target.display()))?;
        }
        self.file
            .persist(&self.target)
            .map_err(|error| error.error)
            .with_context(|| format!("failed to write {}", self.target.display()))
    }
}

pub fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    let staged = Staged::near(path)?;
    fs::write(staged.path(), bytes)
        .with_context(|| format!("failed to write {}", path.display()))?;
    staged.persist()
}

fn unique(path: PathBuf) -> PathBuf {
    unique_among(path, &std::collections::HashSet::new())
}

fn unique_among(path: PathBuf, taken: &std::collections::HashSet<PathBuf>) -> PathBuf {
    let free = |candidate: &PathBuf| !candidate.exists() && !taken.contains(candidate);
    if free(&path) {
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
        .find(|candidate| free(candidate))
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

fn looks_like_folder(args: &Args, path: &Path) -> bool {
    path.is_dir()
        || args
            .opt_str("output")
            .is_some_and(|raw| raw.ends_with('/') || raw.ends_with('\\'))
}

pub fn target(args: &Args, input: Option<&Path>, base: &str, suffix: &str, ext: &str) -> PathBuf {
    let (folder, name) = derived(input, base, suffix, ext);
    match args.opt_path("output") {
        Some(path) if looks_like_folder(args, &path) => unique(path.join(name)),
        Some(path) if path.extension().is_none() && !ext.is_empty() => {
            let mut named = path.into_os_string();
            named.push(".");
            named.push(ext);
            PathBuf::from(named)
        }
        Some(path) => path,
        None => unique(folder.join(name)),
    }
}

pub fn require_folder(output: &Path, count: usize) -> Result<()> {
    if count > 1 && output.extension().is_some() && !output.is_dir() {
        return Err(crate::spec::invalid(format!(
            "`output` must be a folder because {count} files will be written; got {}",
            output.display()
        )));
    }
    Ok(())
}

pub fn targets(
    args: &Args,
    inputs: &[PathBuf],
    suffix: &str,
    ext: &dyn Fn(&Path) -> String,
) -> Result<Vec<PathBuf>> {
    if inputs.len() == 1 {
        return Ok(inputs
            .iter()
            .map(|input| target(args, Some(input), "output", suffix, &ext(input)))
            .collect());
    }
    let folder = args.opt_path("output");
    if let Some(folder) = &folder {
        require_folder(folder, inputs.len())?;
    }
    let mut taken = std::collections::HashSet::new();
    Ok(inputs
        .iter()
        .map(|input| {
            let (default_folder, name) = derived(Some(input), "output", suffix, &ext(input));
            let folder = folder.clone().unwrap_or(default_folder);
            let path = unique_among(folder.join(name), &taken);
            taken.insert(path.clone());
            path
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_names_never_collide() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("a").join("photo.jpg");
        let second = dir.path().join("b").join("photo.jpg");
        let out = dir.path().join("out");
        let mut map = serde_json::Map::new();
        drop(map.insert(
            "output".to_owned(),
            Value::String(out.display().to_string()),
        ));
        let args = Args::from_map(map);
        let paths = targets(&args, &[first.clone(), second, first], "small", &|_| {
            "jpg".to_owned()
        })
        .unwrap();
        assert_eq!(paths[0], out.join("photo-small.jpg"));
        assert_eq!(paths[1], out.join("photo-small-2.jpg"));
        assert_eq!(paths[2], out.join("photo-small-3.jpg"));
    }

    #[test]
    fn appends_elapsed_time() {
        let dir = tempfile::tempdir().unwrap();
        let one = dir.path().join("a.png");
        fs::write(&one, b"x").unwrap();
        let mut output = Output::written(std::slice::from_ref(&one), Value::Null);
        output.finish(Duration::from_millis(98));
        assert!(
            output.text.starts_with("Wrote ") && output.text.ends_with(" in 98ms"),
            "{}",
            output.text
        );
        assert_eq!(output.data["elapsed_ms"], 98.0);
        let mut many = Output::written(&[one.clone(), one], Value::Null);
        many.finish(Duration::from_millis(3_390));
        assert!(
            many.text.starts_with("Wrote 2 files in 3.39s:"),
            "{}",
            many.text
        );
        let mut text = Output::text("hi");
        text.finish(Duration::from_micros(400));
        assert_eq!(text.text, "hi");
        assert_eq!(elapsed(Duration::from_micros(400)), "0.4ms");
    }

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
