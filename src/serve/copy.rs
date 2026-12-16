use std::fs::{self, File};
use std::io::{self, BufReader, Read as _};
use std::net::TcpStream;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use serde_json::{Value, json};

use super::http::{Request, Response};
use super::job::clean_name;
use crate::spec;

const FOLDER: &str = "kimoyo-clipboard";

fn fresh_folder(root: &Path) -> Result<PathBuf> {
    match fs::remove_dir_all(root) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            return Err(error).with_context(|| format!("failed to clear {}", root.display()));
        }
        _ => {}
    }
    let folder = root.join(uuid::Uuid::new_v4().simple().to_string());
    fs::create_dir_all(&folder)
        .with_context(|| format!("failed to create {}", folder.display()))?;
    Ok(folder)
}

const MANIFEST_MAX: u32 = 1024 * 1024;
const FILES_MAX: usize = 1000;

struct Item {
    name: String,
    size: u64,
}

fn manifest(reader: &mut BufReader<TcpStream>) -> Result<(u64, Vec<Item>)> {
    let mut prefix = [0_u8; 4];
    reader
        .read_exact(&mut prefix)
        .context("the request ended early")?;
    let length = u32::from_be_bytes(prefix);
    if length > MANIFEST_MAX {
        return Err(spec::invalid("the request manifest is too large"));
    }
    let mut bytes = vec![0_u8; length as usize];
    reader
        .read_exact(&mut bytes)
        .context("the request ended early")?;
    let value: Value = serde_json::from_slice(&bytes).map_err(|error| {
        spec::invalid(format!("the request manifest is not valid JSON: {error}"))
    })?;
    let items = value
        .get("files")
        .and_then(Value::as_array)
        .filter(|items| !items.is_empty() && items.len() <= FILES_MAX)
        .ok_or_else(|| spec::invalid(format!("`files` must list 1 to {FILES_MAX} files")))?
        .iter()
        .map(|item| {
            Ok(Item {
                name: clean_name(item.get("name").and_then(Value::as_str).unwrap_or("file")),
                size: item
                    .get("size")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| spec::invalid("every file needs a `size`"))?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok((4 + u64::from(length), items))
}

pub fn copy(request: &Request, reader: &mut BufReader<TcpStream>) -> Result<Response> {
    let (head, items) = manifest(reader)?;
    let total = items
        .iter()
        .fold(head, |sum, item| sum.saturating_add(item.size));
    if total != request.length {
        return Err(spec::invalid(
            "the request size does not match its manifest",
        ));
    }
    if items.iter().any(|item| item.size > spec::FILE_MAX) {
        return Err(spec::invalid("files larger than 2 GB are not supported"));
    }
    let folder = fresh_folder(&std::env::temp_dir().join(FOLDER))?;
    let mut paths = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let place = folder.join(index.to_string());
        fs::create_dir_all(&place)
            .with_context(|| format!("failed to create {}", place.display()))?;
        let path = place.join(&item.name);
        let mut file =
            File::create(&path).with_context(|| format!("failed to create {}", path.display()))?;
        let copied = io::copy(&mut reader.take(item.size), &mut file)
            .context("failed to receive the files")?;
        if copied != item.size {
            return Err(anyhow!("the upload ended early"));
        }
        paths.push(path);
    }
    arboard::Clipboard::new()
        .and_then(|mut clipboard| clipboard.set().file_list(&paths))
        .map_err(|error| anyhow!("could not put the files on the clipboard: {error}"))?;
    let names: Vec<&str> = items.iter().map(|item| item.name.as_str()).collect();
    Ok(Response::json(200, &json!({ "copied": names })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_copy_replaces_the_previous_one() -> Result<()> {
        let root = tempfile::tempdir()?;
        let first = fresh_folder(root.path())?;
        fs::write(first.join("a.mp4"), b"old")?;
        let second = fresh_folder(root.path())?;
        assert!(!first.exists());
        assert!(second.is_dir());
        assert_eq!(fs::read_dir(root.path())?.count(), 1);
        Ok(())
    }
}
