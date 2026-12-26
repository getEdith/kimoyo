use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File, Metadata};
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use anyhow::{Context, Result, anyhow};
use regex::Regex;
use serde::Serialize;
use serde_json::json;
use unicode_normalization::UnicodeNormalization as _;

use super::{invalid, unsupported};
use crate::output::Output;
use crate::progress::{Cancelled, Tracker};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, dir, lexical, list};
use crate::{aliases, examples, params};

const MAX_ENTRIES: usize = 100_000;
const MAX_DEPTH: usize = 256;
const MAX_PATTERNS: usize = 100;
const MAX_PATTERN_BYTES: usize = 1024;
const CHUNK_BYTES: u64 = 1024 * 1024;
const MAX_WORKERS: usize = 4;
const NEVER: &str = r"[^\s\S]";

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "folder-compare",
            Category::Files,
            "Compare two folders byte by byte and list what is only in one, changed or identical",
            params![
                dir("left", "First folder").pos(),
                dir("right", "Second folder, compared with the first"),
                list(
                    "exclude",
                    "Glob patterns to skip on both sides, each up to 1024 bytes; a pattern with a slash matches the path inside the folder, any other matches the name at every level; an empty string skips nothing",
                )
                .len(0, MAX_PATTERNS)
                .item_len(MAX_PATTERN_BYTES)
                .default(r#"[".git",".DS_Store","node_modules",".build"]"#),
            ],
            folder_compare,
        )
        .examples(examples![
            example("Compare two folders", r##"{"left":"{dir}","right":"{dir}"}"##)
                .expect("0 only in left, 0 only in right, 0 changed, 7 identical"),
            example(
                "Leave out pictures and one subfolder",
                r##"{"left":"{dir}","right":"{dir}","exclude":["*.png","src/nested"]}"##,
            )
            .expect("0 only in left, 0 only in right, 0 changed, 4 identical"),
        ])
        .aliases(aliases![
            alias("folder-diff", "Show the differences between two folders"),
            alias("compare-folders", "Check whether two folders hold the same files"),
        ]),
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Status {
    OnlyInLeft,
    OnlyInRight,
    Changed,
    Identical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Kind {
    File,
    Directory,
    Symlink,
    Other,
}

#[derive(Debug, PartialEq, Eq)]
struct Stamp {
    identity: Option<(u64, u64)>,
    size: u64,
    attributes: u32,
    times: [i128; 2],
}

#[cfg(unix)]
fn stamp(info: &Metadata) -> Stamp {
    use std::os::unix::fs::MetadataExt as _;
    let nanos = |seconds: i64, nanos: i64| i128::from(seconds) * 1_000_000_000 + i128::from(nanos);
    Stamp {
        identity: Some((info.dev(), info.ino())),
        size: info.size(),
        attributes: info.mode(),
        times: [
            nanos(info.mtime(), info.mtime_nsec()),
            nanos(info.ctime(), info.ctime_nsec()),
        ],
    }
}

#[cfg(windows)]
fn stamp(info: &Metadata) -> Stamp {
    use std::os::windows::fs::MetadataExt as _;
    Stamp {
        identity: None,
        size: info.file_size(),
        attributes: info.file_attributes(),
        times: [
            i128::from(info.last_write_time()),
            i128::from(info.creation_time()),
        ],
    }
}

#[cfg(unix)]
fn open_without_following(path: &Path) -> io::Result<File> {
    use rustix::fs::{Mode, OFlags};
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    Ok(rustix::fs::open(path, flags, Mode::empty())?.into())
}

#[cfg(windows)]
fn open_without_following(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt as _;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
}

fn unreadable(path: &Path) -> String {
    format!("{} could not be read.", path.display())
}

fn changed(path: &Path) -> anyhow::Error {
    anyhow!(
        "{} changed during the comparison. Compare again.",
        path.display()
    )
}

struct Entry {
    file: PathBuf,
    shown: String,
    kind: Kind,
    stamp: Stamp,
}

impl Entry {
    fn read(file: PathBuf, shown: String) -> Result<Self> {
        let info = fs::symlink_metadata(&file).with_context(|| unreadable(&file))?;
        let kind = info.file_type();
        let kind = if kind.is_file() {
            Kind::File
        } else if kind.is_dir() {
            Kind::Directory
        } else if kind.is_symlink() {
            Kind::Symlink
        } else {
            Kind::Other
        };
        Ok(Self {
            stamp: stamp(&info),
            file,
            shown,
            kind,
        })
    }

    fn validate(&self) -> Result<()> {
        let info = fs::symlink_metadata(&self.file).with_context(|| unreadable(&self.file))?;
        if stamp(&info) == self.stamp {
            Ok(())
        } else {
            Err(changed(&self.file))
        }
    }

    fn open(&self) -> Result<File> {
        let file = open_without_following(&self.file).with_context(|| unreadable(&self.file))?;
        let info = file.metadata().with_context(|| unreadable(&self.file))?;
        if info.is_file() && stamp(&info) == self.stamp {
            Ok(file)
        } else {
            Err(changed(&self.file))
        }
    }

    fn target(&self) -> Result<PathBuf> {
        fs::read_link(&self.file).with_context(|| unreadable(&self.file))
    }
}

struct Folder {
    root: Entry,
    entries: BTreeMap<String, Entry>,
}

impl Folder {
    fn validate(&self, tracker: &Tracker) -> Result<()> {
        for entry in self.entries.values() {
            check(tracker)?;
            entry.validate()?;
        }
        self.root.validate()
    }
}

fn check(tracker: &Tracker) -> Result<()> {
    if tracker.cancelled() {
        Err(anyhow::Error::new(Cancelled))
    } else {
        Ok(())
    }
}

struct Exclusion {
    whole_path: bool,
    regex: Regex,
}

impl Exclusion {
    fn new(pattern: &str) -> Result<Self> {
        if pattern.len() > MAX_PATTERN_BYTES || pattern.contains('\0') {
            return Err(invalid(
                "Use at most 100 exclusion patterns of up to 1024 bytes each, without NUL.",
            ));
        }
        let whole_path = pattern.contains('/');
        Ok(Self {
            whole_path,
            regex: Regex::new(&translate(pattern, whole_path))
                .map_err(|error| invalid(format!("`exclude`: bad pattern {pattern}: {error}")))?,
        })
    }

    fn matches(&self, name: &str, path: &str) -> bool {
        self.regex
            .is_match(if self.whole_path { path } else { name })
    }
}

fn translate(pattern: &str, whole_path: bool) -> String {
    let any = if whole_path { "[^/]" } else { "." };
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::from("(?s)^");
    let mut at = 0;
    while let Some(&symbol) = chars.get(at) {
        at += 1;
        match symbol {
            '*' => out.push_str(&format!("{any}*")),
            '?' => out.push_str(any),
            '[' => {
                if let Some((set, end)) = bracket(&chars, at, whole_path) {
                    out.push_str(&set);
                    at = end;
                } else {
                    out.push_str(r"\[");
                }
            }
            '\\' if at < chars.len() => {
                out.push_str(&regex::escape(&chars[at].to_string()));
                at += 1;
            }
            other => out.push_str(&regex::escape(&other.to_string())),
        }
    }
    out.push('$');
    out
}

fn bracket(chars: &[char], start: usize, whole_path: bool) -> Option<(String, usize)> {
    let negate = matches!(chars.get(start), Some('!' | '^'));
    let first = start + usize::from(negate);
    let mut at = first;
    let mut set = String::new();
    loop {
        match *chars.get(at)? {
            ']' if at > first => break,
            '/' if whole_path => return Some((NEVER.to_owned(), at)),
            '[' => {
                if let Some((class, end)) = named_class(chars, at) {
                    set.push_str(&class);
                    at = end;
                    continue;
                }
            }
            _ => {}
        }
        let low = member(chars, &mut at)?;
        let mut high = low;
        if chars.get(at) == Some(&'-') && chars.get(at + 1).is_some_and(|next| *next != ']') {
            at += 1;
            high = member(chars, &mut at)?;
        }
        if low <= high {
            set.push_str(&format!(
                r"\x{{{:x}}}-\x{{{:x}}}",
                u32::from(low),
                u32::from(high)
            ));
        }
    }
    let set = match (set.is_empty(), negate) {
        (true, true) => r"[\s\S]".to_owned(),
        (true, false) => NEVER.to_owned(),
        (false, true) => format!("[^{set}]"),
        (false, false) => format!("[{set}]"),
    };
    let set = if whole_path {
        format!("[{set}&&[^/]]")
    } else {
        set
    };
    Some((set, at + 1))
}

fn member(chars: &[char], at: &mut usize) -> Option<char> {
    if chars.get(*at) == Some(&'\\') {
        *at += 1;
    }
    let found = chars.get(*at).copied();
    *at += 1;
    found
}

fn named_class(chars: &[char], at: usize) -> Option<(String, usize)> {
    const NAMES: [&str; 12] = [
        "alnum", "alpha", "blank", "cntrl", "digit", "graph", "lower", "print", "punct", "space",
        "upper", "xdigit",
    ];
    NAMES.iter().find_map(|name| {
        let class = format!("[:{name}:]");
        let end = at + class.len();
        chars
            .get(at..end)
            .is_some_and(|found| found.iter().copied().eq(class.chars()))
            .then_some((class, end))
    })
}

fn names(folder: &Path) -> Result<Vec<(PathBuf, String)>> {
    let mut names = fs::read_dir(folder)
        .and_then(Iterator::collect::<io::Result<Vec<_>>>)
        .with_context(|| unreadable(folder))?
        .into_iter()
        .map(|entry| {
            let name = entry.file_name();
            let shown = name.to_str().map_or_else(
                || name.as_encoded_bytes().escape_ascii().to_string(),
                str::to_owned,
            );
            (entry.path(), shown)
        })
        .collect::<Vec<_>>();
    names.sort();
    Ok(names)
}

fn scan(
    root: &Path,
    exclusions: &[Exclusion],
    max_entries: usize,
    tracker: &Tracker,
) -> Result<Folder> {
    let not_a_folder =
        |path: &Path| invalid(format!("{} is not a readable folder.", path.display()));
    let root = Entry::read(root.to_path_buf(), String::new())
        .ok()
        .filter(|entry| entry.kind == Kind::Directory)
        .ok_or_else(|| not_a_folder(root))?;
    let mut entries = BTreeMap::new();
    let mut pending = vec![(root.file.clone(), String::new(), String::new(), 0)];
    while let Some((folder, key_prefix, shown_prefix, depth)) = pending.pop() {
        if depth >= MAX_DEPTH {
            return Err(not_a_folder(&folder));
        }
        let before = Entry::read(folder.clone(), String::new())?;
        if before.kind != Kind::Directory {
            return Err(changed(&folder));
        }
        let names = names(&folder)?;
        let mut composed: HashMap<String, usize> = HashMap::new();
        for (_, name) in &names {
            *composed.entry(name.nfc().collect()).or_default() += 1;
        }
        for (file, name) in names {
            let shown = format!("{shown_prefix}{name}");
            if exclusions
                .iter()
                .any(|exclusion| exclusion.matches(&name, &shown))
            {
                continue;
            }
            if entries.len() >= max_entries {
                return Err(unsupported(
                    "Each folder can hold at most 100,000 items to compare.",
                ));
            }
            tracker.advance(1)?;
            let normal: String = name.nfc().collect();
            let unique = composed.get(&normal) == Some(&1);
            let key = format!("{key_prefix}{}", if unique { normal } else { name });
            let entry = Entry::read(file, shown)?;
            if entry.kind == Kind::Directory {
                pending.push((
                    entry.file.clone(),
                    format!("{key}/"),
                    format!("{}/", entry.shown),
                    depth + 1,
                ));
            }
            drop(entries.insert(key, entry));
        }
        before.validate()?;
    }
    root.validate()?;
    Ok(Folder { root, entries })
}

fn same_bytes(left: &Entry, right: &Entry, tracker: &Tracker) -> Result<bool> {
    let size = left.stamp.size;
    if size != right.stamp.size {
        return Ok(false);
    }
    let (left_file, right_file) = (left.open()?, right.open()?);
    if left.stamp.identity.is_some() && left.stamp.identity == right.stamp.identity {
        tracker.advance(size)?;
        return Ok(true);
    }
    let (mut left_chunk, mut right_chunk) = (Vec::new(), Vec::new());
    let mut done = 0;
    loop {
        check(tracker)?;
        for (entry, file, chunk) in [
            (left, &left_file, &mut left_chunk),
            (right, &right_file, &mut right_chunk),
        ] {
            chunk.clear();
            let _ = file
                .take(CHUNK_BYTES)
                .read_to_end(chunk)
                .with_context(|| unreadable(&entry.file))?;
        }
        if left_chunk != right_chunk || left_chunk.is_empty() {
            tracker.advance(size.saturating_sub(done))?;
            return Ok(left_chunk == right_chunk);
        }
        done += left_chunk.len() as u64;
        tracker.advance(left_chunk.len() as u64)?;
    }
}

fn status(left: &Entry, right: &Entry, tracker: &Tracker) -> Result<Status> {
    check(tracker)?;
    if left.kind != right.kind {
        return Ok(Status::Changed);
    }
    let same = match left.kind {
        Kind::Directory => true,
        Kind::File => same_bytes(left, right, tracker)?,
        Kind::Symlink => left.target()? == right.target()?,
        Kind::Other => {
            return Err(unsupported(format!(
                "{} is a special file that cannot be compared.",
                left.shown
            )));
        }
    };
    left.validate()?;
    right.validate()?;
    Ok(if same {
        Status::Identical
    } else {
        Status::Changed
    })
}

fn compare<'a>(left: &'a Folder, right: &'a Folder) -> Result<BTreeMap<&'a str, Status>> {
    let mut statuses = BTreeMap::new();
    let mut shared = Vec::new();
    let mut bytes = 0;
    for (key, entry) in &left.entries {
        if let Some(other) = right.entries.get(key) {
            if (entry.kind, other.kind) == (Kind::File, Kind::File)
                && entry.stamp.size == other.stamp.size
            {
                bytes += entry.stamp.size;
            }
            shared.push((key.as_str(), entry, other));
        } else {
            statuses.insert(key.as_str(), Status::OnlyInLeft);
        }
    }
    for key in right.entries.keys() {
        if !left.entries.contains_key(key) {
            statuses.insert(key.as_str(), Status::OnlyInRight);
        }
    }
    let tracker = Tracker::new(bytes, "bytes compared");
    let next = AtomicUsize::new(0);
    let outcomes = Mutex::new(BTreeMap::new());
    std::thread::scope(|scope| {
        for _ in 0..crate::cpu::workers(shared.len().min(MAX_WORKERS)) {
            scope.spawn(|| {
                while let Some((key, left, right)) =
                    shared.get(next.fetch_add(1, Ordering::Relaxed))
                {
                    let outcome = status(left, right, &tracker);
                    if outcome.is_err() {
                        next.store(shared.len(), Ordering::Relaxed);
                    }
                    let mut outcomes = outcomes.lock().unwrap_or_else(PoisonError::into_inner);
                    drop(outcomes.insert(*key, outcome));
                }
            });
        }
    });
    for (key, outcome) in outcomes
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner)
    {
        statuses.insert(key, outcome?);
    }
    let keys: Vec<&str> = statuses.keys().rev().copied().collect();
    for key in keys {
        if statuses.get(key) == Some(&Status::Identical) {
            continue;
        }
        if let Some(parent) = key
            .rsplit_once('/')
            .and_then(|(parent, _)| statuses.get_mut(parent))
            .filter(|parent| **parent == Status::Identical)
        {
            *parent = Status::Changed;
        }
    }
    left.validate(&tracker)?;
    right.validate(&tracker)?;
    Ok(statuses)
}

fn standardized(path: &Path) -> Result<PathBuf> {
    let absolute = std::path::absolute(path)
        .with_context(|| format!("failed to resolve {}", path.display()))?;
    Ok(lexical(&absolute))
}

fn folder_compare(args: &Args) -> Result<Output> {
    let patterns = args.strings("exclude");
    let exclusions = patterns
        .iter()
        .map(|pattern| Exclusion::new(pattern))
        .collect::<Result<Vec<_>>>()?;
    let left_root = standardized(&args.path("left")?)?;
    let right_root = standardized(&args.path("right")?)?;
    let tracker = Tracker::new(0, "items scanned");
    let left = scan(&left_root, &exclusions, MAX_ENTRIES, &tracker)?;
    let right = scan(&right_root, &exclusions, MAX_ENTRIES, &tracker)?;
    let statuses = compare(&left, &right)?;
    let count = |wanted: Status| statuses.values().filter(|found| **found == wanted).count();
    let (only_left, only_right) = (count(Status::OnlyInLeft), count(Status::OnlyInRight));
    let (changed, identical) = (count(Status::Changed), count(Status::Identical));
    let mut lines = vec![format!(
        "{only_left} only in left, {only_right} only in right, {changed} changed, {identical} identical"
    )];
    let mut items = Vec::with_capacity(statuses.len());
    for (key, status) in &statuses {
        let (left, right) = (left.entries.get(*key), right.entries.get(*key));
        let path = left.or(right).map_or(*key, |entry| entry.shown.as_str());
        let label = match status {
            Status::OnlyInLeft => "only in left",
            Status::OnlyInRight => "only in right",
            Status::Changed => "changed",
            Status::Identical => "",
        };
        if !label.is_empty() {
            lines.push(format!("  {label:<13}  {path}"));
        }
        items.push(json!({
            "path": path,
            "status": status,
            "left": left.map(|entry| entry.kind),
            "right": right.map(|entry| entry.kind),
        }));
    }
    Ok(Output::with(
        lines.join("\n"),
        json!({
            "left": left_root.display().to_string(),
            "right": right_root.display().to_string(),
            "exclusions": patterns,
            "items": items,
            "counts": {
                "onlyInLeft": only_left,
                "onlyInRight": only_right,
                "changed": changed,
                "identical": identical,
            },
        }),
    ))
}

#[cfg(test)]
#[path = "compare_tests.rs"]
mod tests;
