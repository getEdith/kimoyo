use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufReader, Read as _};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::thread;

use anyhow::{Context, Result, anyhow};
use serde_json::{Value, json};

use super::http::{Request, Response};
use super::job::clean_name;
use crate::spec;

const COPIES_MAX: u32 = 1000;

pub const REVEAL_LABEL: &str = if cfg!(target_os = "macos") {
    "Show in Finder"
} else if cfg!(windows) {
    "Show in Explorer"
} else {
    "Show in folder"
};

#[derive(Default)]
pub struct Saved(Mutex<HashSet<PathBuf>>);

impl Saved {
    fn remember(&self, path: PathBuf) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(path);
    }

    fn knows(&self, path: &Path) -> bool {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(path)
    }
}

fn downloads() -> Result<PathBuf> {
    dirs::download_dir()
        .or_else(|| dirs::home_dir().map(|home| home.join("Downloads")))
        .ok_or_else(|| anyhow!("could not find the Downloads folder"))
}

fn numbered(name: &str, copy: u32) -> String {
    if copy == 0 {
        return name.to_owned();
    }
    let path = Path::new(name);
    match (path.file_stem(), path.extension()) {
        (Some(stem), Some(extension)) => format!(
            "{} ({copy}).{}",
            stem.to_string_lossy(),
            extension.to_string_lossy()
        ),
        _ => format!("{name} ({copy})"),
    }
}

fn create_unique(folder: &Path, name: &str) -> Result<(PathBuf, File)> {
    for copy in 0..COPIES_MAX {
        let path = folder.join(numbered(name, copy));
        match File::options().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => {
                return Err(error).with_context(|| format!("failed to create {}", path.display()));
            }
        }
    }
    Err(spec::invalid(format!(
        "{} already holds too many files named {name}",
        folder.display()
    )))
}

pub fn save(
    saved: &Saved,
    request: &Request,
    reader: &mut BufReader<TcpStream>,
) -> Result<Response> {
    let folder = downloads()?;
    fs::create_dir_all(&folder)
        .with_context(|| format!("failed to create {}", folder.display()))?;
    let (path, mut file) = create_unique(
        &folder,
        &clean_name(request.param("name").unwrap_or("file")),
    )?;
    let copied = io::copy(&mut reader.take(request.length), &mut file);
    drop(file);
    match copied {
        Ok(length) if length == request.length => {}
        other => {
            drop(fs::remove_file(&path));
            other.context("failed to receive the file")?;
            return Err(anyhow!("the upload ended early"));
        }
    }
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let shown = path.display().to_string();
    saved.remember(path);
    Ok(Response::json(
        200,
        &json!({ "path": shown, "name": name, "folder": folder.display().to_string() }),
    ))
}

pub fn save_file(saved: &Saved, source: &Path, name: &str) -> Result<PathBuf> {
    let folder = downloads()?;
    fs::create_dir_all(&folder)
        .with_context(|| format!("failed to create {}", folder.display()))?;
    let (path, file) = create_unique(&folder, &clean_name(name))?;
    drop(file);
    if let Err(error) = fs::copy(source, &path) {
        drop(fs::remove_file(&path));
        return Err(error).with_context(|| format!("failed to save {}", path.display()));
    }
    saved.remember(path.clone());
    Ok(path)
}

pub fn show(path: &Path) -> Result<()> {
    if !path.exists() {
        return Err(spec::invalid(format!(
            "{} has been moved or deleted",
            path.display()
        )));
    }
    let mut child = reveal_command(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("failed to open the file manager")?;
    drop(thread::spawn(move || child.wait()));
    Ok(())
}

pub fn reveal(
    saved: &Saved,
    request: &Request,
    reader: &mut BufReader<TcpStream>,
) -> Result<Response> {
    let body = super::read_json(request, reader)?;
    let path = PathBuf::from(
        body.get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| spec::invalid("`path` must name a saved file"))?,
    );
    if !saved.knows(&path) {
        return Err(spec::invalid(
            "only files saved from this page can be shown",
        ));
    }
    show(&path)?;
    Ok(Response::json(200, &json!({ "revealed": true })))
}

#[cfg(target_os = "macos")]
fn reveal_command(path: &Path) -> Command {
    let mut command = Command::new("open");
    command.arg("-R").arg(path);
    command
}

#[cfg(windows)]
fn reveal_command(path: &Path) -> Command {
    use std::os::windows::process::CommandExt as _;
    let mut command = Command::new("explorer");
    command.raw_arg(format!("/select,\"{}\"", path.display()));
    command
}

#[cfg(not(any(target_os = "macos", windows)))]
fn reveal_command(path: &Path) -> Command {
    let mut command = Command::new("xdg-open");
    command.arg(path.parent().unwrap_or(path));
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_are_numbered_before_the_extension() {
        assert_eq!(numbered("photo.png", 0), "photo.png");
        assert_eq!(numbered("photo.png", 2), "photo (2).png");
        assert_eq!(numbered("notes", 1), "notes (1)");
        assert_eq!(numbered(".env", 1), ".env (1)");
    }

    #[test]
    fn saving_never_replaces_an_existing_file() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let (first, _) = create_unique(folder.path(), "a.txt")?;
        let (second, _) = create_unique(folder.path(), "a.txt")?;
        assert_eq!(first, folder.path().join("a.txt"));
        assert_eq!(second, folder.path().join("a (1).txt"));
        Ok(())
    }
}
