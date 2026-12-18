use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const RECORD: &str = "job.json";
const SETTINGS: &str = "settings.json";
const DAY_MS: u64 = 86_400_000;
const ORPHAN_MS: u64 = DAY_MS;
const ID_MAX: usize = 64;
const TOOL_IN_ID: usize = 36;
const GB: u64 = 1024 * 1024 * 1024;

pub const KEEP_DAYS: &[u32] = &[1, 7, 30, 90, 365, 0];
pub const SIZE_CAPS: &[u32] = &[0, 5, 10, 25, 50, 100, 250];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Running,
    Done,
    Failed,
    Cancelled,
    Interrupted,
}

impl State {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Interrupted => "interrupted",
        }
    }

    pub const fn shown(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Done => "Done",
            Self::Failed => "Failed",
            Self::Cancelled => "Cancelled",
            Self::Interrupted => "Interrupted",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Preview {
    pub path: String,
    #[serde(rename = "type")]
    pub mime: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Stored {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    pub name: String,
    pub size: u64,
    #[serde(rename = "type")]
    pub mime: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<Preview>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    pub tool: String,
    pub state: State,
    #[serde(default)]
    pub error: Option<String>,
    pub created: u64,
    #[serde(default)]
    pub finished: Option<u64>,
    #[serde(default)]
    pub pid: u32,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub form: Value,
    #[serde(default)]
    pub inputs: Vec<Stored>,
    #[serde(default)]
    pub outputs: Vec<Stored>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub data: Value,
    #[serde(default)]
    pub bytes: u64,
}

impl Record {
    pub fn elapsed_ms(&self, now: u64) -> u64 {
        self.finished.unwrap_or(now).saturating_sub(self.created)
    }

    fn last_touched(&self) -> u64 {
        self.finished.unwrap_or(self.created)
    }

    pub fn removable(&self) -> bool {
        !self.pinned && self.state != State::Running
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub keep_days: u32,
    pub max_gb: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            keep_days: 30,
            max_gb: 0,
        }
    }
}

impl Settings {
    pub fn checked(self) -> Result<Self> {
        if !KEEP_DAYS.contains(&self.keep_days) {
            return Err(crate::spec::invalid(format!(
                "`keep_days` must be one of {KEEP_DAYS:?}"
            )));
        }
        if !SIZE_CAPS.contains(&self.max_gb) {
            return Err(crate::spec::invalid(format!(
                "`max_gb` must be one of {SIZE_CAPS:?}"
            )));
        }
        Ok(self)
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Cleaned {
    pub removed: usize,
    pub freed: u64,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

pub fn valid_id(raw: &str) -> bool {
    !raw.is_empty()
        && raw.len() <= ID_MAX
        && raw
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

pub fn folder_size(path: &Path) -> u64 {
    walkdir::WalkDir::new(path)
        .into_iter()
        .flatten()
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| entry.metadata().ok())
        .map(|metadata| metadata.len())
        .sum()
}

fn stamp() -> String {
    jiff::ZonedDateTime::now()
        .strftime("%Y%m%d-%H%M%S")
        .to_string()
}

pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn locate() -> Result<PathBuf> {
        if let Some(dir) = std::env::var_os("KIMOYO_DATA_DIR").filter(|dir| !dir.is_empty()) {
            return Ok(PathBuf::from(dir));
        }
        dirs::data_local_dir()
            .map(|dir| dir.join("kimoyo"))
            .ok_or_else(|| anyhow!("could not find a folder for application data"))
    }

    pub fn open(root: PathBuf) -> Result<Self> {
        let store = Self { root };
        fs::create_dir_all(store.jobs())
            .with_context(|| format!("failed to create {}", store.jobs().display()))?;
        Ok(store)
    }

    pub fn jobs(&self) -> PathBuf {
        self.root.join("jobs")
    }

    pub fn folder(&self, id: &str) -> PathBuf {
        self.jobs().join(id)
    }

    pub fn create(&self, tool: &str) -> Result<(String, PathBuf)> {
        let short: String = tool.chars().take(TOOL_IN_ID).collect();
        let short = short.trim_end_matches('-');
        for _ in 0..16 {
            let random = uuid::Uuid::new_v4().simple().to_string();
            let id = format!("{}-{short}-{}", stamp(), &random[..6]);
            let folder = self.folder(&id);
            match fs::create_dir(&folder) {
                Ok(()) => return Ok((id, folder)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => {
                    return Err(error)
                        .with_context(|| format!("failed to create {}", folder.display()));
                }
            }
        }
        Err(anyhow!("could not pick a free job folder"))
    }

    pub fn load(&self, id: &str) -> Option<Record> {
        if !valid_id(id) {
            return None;
        }
        let bytes = fs::read(self.folder(id).join(RECORD)).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    pub fn write(&self, record: &Record) -> Result<()> {
        let folder = self.folder(&record.id);
        let temporary = folder.join(format!(".{RECORD}.tmp"));
        fs::write(&temporary, serde_json::to_vec_pretty(record)?)
            .with_context(|| format!("failed to write {}", temporary.display()))?;
        fs::rename(&temporary, folder.join(RECORD))
            .with_context(|| format!("failed to save the job in {}", folder.display()))
    }

    pub fn list(&self) -> Vec<Record> {
        let Ok(entries) = fs::read_dir(self.jobs()) else {
            return Vec::new();
        };
        let mut records: Vec<Record> = entries
            .flatten()
            .filter_map(|entry| self.load(entry.file_name().to_str()?))
            .collect();
        records.sort_by(|a, b| b.created.cmp(&a.created).then_with(|| b.id.cmp(&a.id)));
        records
    }

    pub fn remove(&self, id: &str) -> Result<bool> {
        if !valid_id(id) {
            return Ok(false);
        }
        let folder = self.folder(id);
        match fs::remove_dir_all(&folder) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => {
                Err(error).with_context(|| format!("failed to delete {}", folder.display()))
            }
        }
    }

    pub fn resolve(&self, id: &str, stored: &Stored) -> PathBuf {
        let path = Path::new(&stored.path);
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.folder(id).join(path)
        }
    }

    pub fn preview_path(&self, id: &str, stored: &Stored) -> Option<PathBuf> {
        stored
            .preview
            .as_ref()
            .map(|preview| self.folder(id).join(&preview.path))
    }

    pub fn settings(&self) -> Settings {
        fs::read(self.root.join(SETTINGS))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Settings>(&bytes).ok())
            .and_then(|settings| settings.checked().ok())
            .unwrap_or_default()
    }

    pub fn set_settings(&self, settings: Settings) -> Result<Settings> {
        let settings = settings.checked()?;
        let path = self.root.join(SETTINGS);
        fs::write(&path, serde_json::to_vec_pretty(&settings)?)
            .with_context(|| format!("failed to write {}", path.display()))?;
        Ok(settings)
    }

    pub fn clean(&self, records: &[Record], settings: Settings, now: u64) -> Cleaned {
        let mut cleaned = Cleaned::default();
        let mut kept: Vec<&Record> = Vec::new();
        for record in records {
            let expired = settings.keep_days > 0
                && now.saturating_sub(record.last_touched())
                    > u64::from(settings.keep_days) * DAY_MS;
            if expired && record.removable() && self.remove(&record.id).unwrap_or(false) {
                cleaned.removed += 1;
                cleaned.freed += record.bytes;
            } else {
                kept.push(record);
            }
        }
        if settings.max_gb > 0 {
            let cap = u64::from(settings.max_gb) * GB;
            let mut total: u64 = kept.iter().map(|record| record.bytes).sum();
            kept.sort_by_key(|record| record.created);
            for record in kept {
                if total <= cap {
                    break;
                }
                if record.removable() && self.remove(&record.id).unwrap_or(false) {
                    total = total.saturating_sub(record.bytes);
                    cleaned.removed += 1;
                    cleaned.freed += record.bytes;
                }
            }
        }
        self.remove_orphans(now);
        cleaned
    }

    fn remove_orphans(&self, now: u64) {
        let Ok(entries) = fs::read_dir(self.jobs()) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() || path.join(RECORD).exists() {
                continue;
            }
            let modified = entry
                .metadata()
                .and_then(|metadata| metadata.modified())
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |since| {
                    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
                });
            if now.saturating_sub(modified) > ORPHAN_MS {
                drop(fs::remove_dir_all(&path));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(store: &Store, tool: &str, created: u64, bytes: u64) -> Result<Record> {
        let (id, _) = store.create(tool)?;
        let record = Record {
            id,
            tool: tool.to_owned(),
            state: State::Done,
            error: None,
            created,
            finished: Some(created),
            pid: 1,
            pinned: false,
            form: Value::Null,
            inputs: Vec::new(),
            outputs: Vec::new(),
            text: String::new(),
            data: Value::Null,
            bytes,
        };
        store.write(&record)?;
        Ok(record)
    }

    #[test]
    fn ids_are_readable_and_unique() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::open(dir.path().to_path_buf())?;
        let (first, _) = store.create("image-resize")?;
        let (second, _) = store.create("image-resize")?;
        assert_ne!(first, second);
        assert!(first.contains("-image-resize-"), "{first}");
        assert!(valid_id(&first), "{first}");
        assert!(!valid_id("../etc"));
        assert!(!valid_id(""));
        Ok(())
    }

    #[test]
    fn old_jobs_expire_but_pinned_ones_stay() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::open(dir.path().to_path_buf())?;
        let now = 100 * DAY_MS;
        let old = record(&store, "file-hash", now - 40 * DAY_MS, 10)?;
        let mut pinned = record(&store, "file-hash", now - 40 * DAY_MS, 10)?;
        pinned.pinned = true;
        store.write(&pinned)?;
        let fresh = record(&store, "file-hash", now - DAY_MS, 10)?;
        let cleaned = store.clean(&store.list(), Settings::default(), now);
        assert_eq!(
            cleaned,
            Cleaned {
                removed: 1,
                freed: 10
            }
        );
        assert!(store.load(&old.id).is_none());
        assert!(store.load(&pinned.id).is_some());
        assert!(store.load(&fresh.id).is_some());
        let forever = Settings {
            keep_days: 0,
            max_gb: 0,
        };
        assert_eq!(store.clean(&store.list(), forever, now * 10).removed, 0);
        Ok(())
    }

    #[test]
    fn the_size_cap_removes_the_oldest_first() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::open(dir.path().to_path_buf())?;
        let now = DAY_MS;
        let oldest = record(&store, "a", now - 3000, 3 * GB)?;
        let middle = record(&store, "b", now - 2000, 3 * GB)?;
        let newest = record(&store, "c", now - 1000, 3 * GB)?;
        let settings = Settings {
            keep_days: 0,
            max_gb: 5,
        };
        let cleaned = store.clean(&store.list(), settings, now);
        assert_eq!(cleaned.removed, 2);
        assert!(store.load(&oldest.id).is_none());
        assert!(store.load(&middle.id).is_none());
        assert!(store.load(&newest.id).is_some());
        Ok(())
    }

    #[test]
    fn settings_round_trip_and_reject_odd_values() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::open(dir.path().to_path_buf())?;
        assert_eq!(store.settings(), Settings::default());
        let wanted = Settings {
            keep_days: 7,
            max_gb: 10,
        };
        store.set_settings(wanted)?;
        assert_eq!(store.settings(), wanted);
        assert!(
            store
                .set_settings(Settings {
                    keep_days: 3,
                    max_gb: 0
                })
                .is_err()
        );
        Ok(())
    }
}
