use std::fs::{self, File};
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result};
use jiff::Timestamp;
use jiff::tz::TimeZone;

use crate::registry::Tool;

mod compare;
mod compress;
mod crypt;
mod digest;
mod folder;
mod inspect;
mod rename;
mod tars;
mod zips;

pub use super::security::{invalid, unsupported};

pub fn tools() -> Vec<Tool> {
    let mut tools = Vec::new();
    tools.extend(inspect::tools());
    tools.extend(folder::tools());
    tools.extend(compare::tools());
    tools.extend(digest::tools());
    tools.extend(rename::tools());
    tools.extend(zips::tools());
    tools.extend(tars::tools());
    tools.extend(compress::tools());
    tools.extend(crypt::tools());
    tools
}

pub fn iso(time: SystemTime) -> Option<String> {
    Timestamp::try_from(time)
        .ok()
        .map(|stamp| stamp.strftime("%Y-%m-%dT%H:%M:%SZ").to_string())
}

pub fn local_parts(time: SystemTime) -> Option<[i64; 6]> {
    let zoned = Timestamp::try_from(time)
        .ok()?
        .to_zoned_datetime(TimeZone::system());
    Some([
        i64::from(zoned.year()),
        i64::from(zoned.month()),
        i64::from(zoned.day()),
        i64::from(zoned.hour()),
        i64::from(zoned.minute()),
        i64::from(zoned.second()),
    ])
}

pub fn from_local(parts: [i64; 6]) -> Option<SystemTime> {
    let [year, month, day, hour, minute, second] = parts;
    let civil = jiff::civil::DateTime::new(
        i16::try_from(year).ok()?,
        i8::try_from(month).ok()?,
        i8::try_from(day).ok()?,
        i8::try_from(hour).ok()?,
        i8::try_from(minute).ok()?,
        i8::try_from(second).ok()?,
        0,
    )
    .ok()?;
    let zoned = civil.to_zoned_datetime(TimeZone::system()).ok()?;
    SystemTime::try_from(zoned.timestamp()).ok()
}

pub fn read_head(path: &Path, len: usize) -> Result<Vec<u8>> {
    let mut head = Vec::with_capacity(len);
    let _ = File::open(path)
        .with_context(|| format!("failed to open {}", path.display()))?
        .take(len as u64)
        .read_to_end(&mut head)
        .with_context(|| format!("failed to read {}", path.display()))?;
    Ok(head)
}

pub fn display_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

pub fn safe_relative(name: &str) -> Option<PathBuf> {
    if name.contains('\0') || name.starts_with('/') || name.starts_with('\\') {
        return None;
    }
    let mut out = PathBuf::new();
    for component in Path::new(&name.replace('\\', "/")).components() {
        match component {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

pub fn is_root_entry(name: &str) -> bool {
    !name.is_empty()
        && Path::new(name)
            .components()
            .all(|component| component == Component::CurDir)
}

pub fn unique_dir(path: PathBuf) -> PathBuf {
    if !path.exists() {
        return path;
    }
    let name = display_name(&path);
    let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
    (2..10_000)
        .map(|index| parent.join(format!("{name}-{index}")))
        .find(|candidate| !candidate.exists())
        .unwrap_or(path)
}

pub struct Source {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
}

pub fn collect_sources(inputs: &[String], skip: Option<&Path>) -> Result<(Vec<Source>, usize)> {
    let skip = skip.and_then(|path| fs::canonicalize(path).ok());
    let mut sources: Vec<Source> = Vec::new();
    let mut skipped = 0;
    for raw in inputs {
        let input = PathBuf::from(raw);
        let meta = fs::symlink_metadata(&input)
            .map_err(|error| invalid(format!("`input`: cannot read {raw}: {error}")))?;
        let canonical =
            fs::canonicalize(&input).with_context(|| format!("failed to resolve {raw}"))?;
        let root = canonical
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .ok_or_else(|| {
                invalid(format!(
                    "`input`: {raw} has no name to store in the archive"
                ))
            })?;
        if !meta.is_dir() {
            if !meta.is_file() {
                return Err(invalid(format!(
                    "`input`: {raw} is not a regular file or folder"
                )));
            }
            sources.push(Source {
                path: input,
                name: root,
                is_dir: false,
            });
            continue;
        }
        for entry in walkdir::WalkDir::new(&input).sort_by_file_name() {
            let entry = entry.with_context(|| format!("failed to walk {raw}"))?;
            let kind = entry.file_type();
            if kind.is_symlink() || !(kind.is_dir() || kind.is_file()) {
                skipped += 1;
                continue;
            }
            if kind.is_file() && skip.is_some() && fs::canonicalize(entry.path()).ok() == skip {
                continue;
            }
            let relative = entry.path().strip_prefix(&input).unwrap_or(entry.path());
            let mut name = root.clone();
            for part in relative.components() {
                name.push('/');
                name.push_str(&part.as_os_str().to_string_lossy());
            }
            sources.push(Source {
                path: entry.path().to_path_buf(),
                name,
                is_dir: kind.is_dir(),
            });
        }
    }
    let mut seen = std::collections::HashSet::new();
    for source in &sources {
        if !seen.insert(source.name.as_str()) {
            return Err(invalid(format!(
                "two inputs would be stored under the same name `{}`",
                source.name
            )));
        }
    }
    Ok((sources, skipped))
}

pub fn mode_of(meta: &fs::Metadata) -> u32 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        meta.permissions().mode() & 0o7777
    }
    #[cfg(not(unix))]
    {
        if meta.permissions().readonly() {
            0o444
        } else {
            0o644
        }
    }
}

#[cfg_attr(not(unix), expect(clippy::unnecessary_wraps))]
pub fn apply_mode(path: &Path, mode: u32) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(mode & 0o777))
            .with_context(|| format!("failed to set permissions on {}", path.display()))
    }
    #[cfg(not(unix))]
    {
        let _ = (path, mode);
        Ok(())
    }
}

pub fn inside(root: &Path, target: &Path) -> Result<bool> {
    let parent = target.parent().unwrap_or(root);
    let resolved = fs::canonicalize(parent)
        .with_context(|| format!("failed to resolve {}", parent.display()))?;
    Ok(resolved.starts_with(root))
}

pub fn create_new(path: &Path, overwrite: bool) -> Result<File> {
    if overwrite {
        if let Ok(meta) = fs::symlink_metadata(path) {
            if meta.is_dir() {
                return Err(invalid(format!(
                    "{} is a folder; cannot replace it with a file",
                    path.display()
                )));
            }
            fs::remove_file(path)
                .with_context(|| format!("failed to replace {}", path.display()))?;
        }
    }
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                invalid(format!(
                    "{} already exists; pass overwrite to replace it",
                    path.display()
                ))
            } else {
                anyhow::anyhow!("failed to create {}: {error}", path.display())
            }
        })
}

pub fn output_folder(args: &crate::spec::Args, archive: &Path) -> PathBuf {
    args.opt_path("output").unwrap_or_else(|| {
        let name = display_name(archive);
        let stem = [
            ".tar.gz", ".tgz", ".tar.xz", ".txz", ".tar.bz2", ".tbz2", ".tbz", ".tar.zst", ".tzst",
        ]
        .iter()
        .find_map(|suffix| name.strip_suffix(suffix))
        .or_else(|| name.rsplit_once('.').map(|(stem, _)| stem))
        .filter(|stem| !stem.is_empty())
        .unwrap_or(&name);
        let parent = archive.parent().map(Path::to_path_buf).unwrap_or_default();
        unique_dir(parent.join(stem))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unsafe_paths() {
        assert_eq!(safe_relative("a/b.txt"), Some(PathBuf::from("a/b.txt")));
        assert_eq!(safe_relative("./a"), Some(PathBuf::from("a")));
        assert!(safe_relative("../evil").is_none());
        assert!(safe_relative("a/../../evil").is_none());
        assert!(safe_relative("/etc/passwd").is_none());
        assert!(safe_relative("..\\evil").is_none());
        assert!(safe_relative("").is_none());
        assert!(is_root_entry("./") && is_root_entry(".") && !is_root_entry("./a"));
    }

    #[test]
    fn extraction_folders_drop_every_archive_suffix() {
        let dir = tempfile::tempdir().unwrap();
        let args = crate::spec::Args::default();
        for (name, folder) in [
            ("site.tar.gz", "site"),
            ("site.tgz", "site"),
            ("logs.tar.xz", "logs"),
            ("logs.tar.bz2", "logs"),
            ("logs.tar.zst", "logs"),
            ("bundle.zip", "bundle"),
            ("noext", "noext"),
            (".hidden", ".hidden"),
        ] {
            let archive = dir.path().join(name);
            assert_eq!(
                output_folder(&args, &archive),
                dir.path().join(folder),
                "{name}"
            );
        }
        fs::create_dir_all(dir.path().join("site")).unwrap();
        assert_eq!(
            output_folder(&args, &dir.path().join("site.tar.gz")),
            dir.path().join("site-2")
        );
    }

    #[test]
    fn local_time_round_trips() {
        let time = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        let parts = local_parts(time).unwrap();
        assert_eq!(from_local(parts), Some(time));
        assert_eq!(iso(time).unwrap(), "2023-11-14T22:13:20Z");
    }
}
