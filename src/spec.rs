use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use serde_json::{Map, Value, json};

pub const TEXT_MAX: usize = 16 * 1024 * 1024;
pub const SHORT_MAX: usize = 2_000;
pub const PATH_MAX: usize = 4_096;
pub const FILES_MAX: usize = 1_000;
pub const LIST_MAX: usize = 10_000;
pub const FILE_SUFFIX: &str = "_file";

#[macro_export]
macro_rules! params {
    ($($param:expr),* $(,)?) => {{
        const PARAMS: &[$crate::spec::Param] = &[$($param),*];
        PARAMS
    }};
}

#[macro_export]
macro_rules! aliases {
    ($($alias:expr),* $(,)?) => {{
        const ALIASES: &[$crate::registry::Alias] = &[$($alias),*];
        ALIASES
    }};
}

#[macro_export]
macro_rules! examples {
    ($($example:expr),* $(,)?) => {{
        const EXAMPLES: &[$crate::registry::Example] = &[$($example),*];
        EXAMPLES
    }};
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Text {
        min: usize,
        max: usize,
        file_alt: bool,
    },
    Int {
        min: i64,
        max: i64,
    },
    Float {
        min: f64,
        max: f64,
    },
    Bool,
    Choice(&'static [&'static str]),
    File,
    Files {
        min: usize,
        max: usize,
    },
    Dir,
    Out,
    List {
        min: usize,
        max: usize,
        item_max: usize,
    },
    Json,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Param {
    pub name: &'static str,
    pub help: &'static str,
    pub kind: Kind,
    pub required: bool,
    pub default: Option<&'static str>,
    pub positional: bool,
    pub streamed: bool,
}

const fn param(name: &'static str, help: &'static str, kind: Kind) -> Param {
    Param {
        name,
        help,
        kind,
        required: true,
        default: None,
        positional: false,
        streamed: false,
    }
}

pub const fn text(name: &'static str, help: &'static str) -> Param {
    param(
        name,
        help,
        Kind::Text {
            min: 1,
            max: TEXT_MAX,
            file_alt: true,
        },
    )
}

pub const fn short(name: &'static str, help: &'static str) -> Param {
    param(
        name,
        help,
        Kind::Text {
            min: 1,
            max: SHORT_MAX,
            file_alt: false,
        },
    )
}

pub const fn int(name: &'static str, help: &'static str, min: i64, max: i64) -> Param {
    param(name, help, Kind::Int { min, max })
}

pub const fn float(name: &'static str, help: &'static str, min: f64, max: f64) -> Param {
    param(name, help, Kind::Float { min, max })
}

pub const fn flag(name: &'static str, help: &'static str) -> Param {
    Param {
        required: false,
        default: Some("false"),
        ..param(name, help, Kind::Bool)
    }
}

pub const fn choice(
    name: &'static str,
    help: &'static str,
    options: &'static [&'static str],
) -> Param {
    param(name, help, Kind::Choice(options))
}

pub const fn file(name: &'static str, help: &'static str) -> Param {
    param(name, help, Kind::File)
}

pub const fn files(name: &'static str, help: &'static str) -> Param {
    param(
        name,
        help,
        Kind::Files {
            min: 1,
            max: FILES_MAX,
        },
    )
}

pub const fn dir(name: &'static str, help: &'static str) -> Param {
    param(name, help, Kind::Dir)
}

pub const fn out(help: &'static str) -> Param {
    Param {
        required: false,
        ..param("output", help, Kind::Out)
    }
}

pub const fn list(name: &'static str, help: &'static str) -> Param {
    param(
        name,
        help,
        Kind::List {
            min: 1,
            max: LIST_MAX,
            item_max: SHORT_MAX,
        },
    )
}

pub const fn json_value(name: &'static str, help: &'static str) -> Param {
    param(name, help, Kind::Json)
}

impl Param {
    pub const fn optional(self) -> Self {
        Self {
            required: false,
            ..self
        }
    }

    pub const fn default(self, value: &'static str) -> Self {
        Self {
            required: false,
            default: Some(value),
            ..self
        }
    }

    pub const fn pos(self) -> Self {
        Self {
            positional: true,
            ..self
        }
    }

    pub const fn len(self, min: usize, max: usize) -> Self {
        let kind = match self.kind {
            Kind::Text { file_alt, .. } => Kind::Text { min, max, file_alt },
            Kind::List { item_max, .. } => Kind::List { min, max, item_max },
            Kind::Files { .. } => Kind::Files { min, max },
            other => other,
        };
        Self { kind, ..self }
    }

    pub const fn item_len(self, item_max: usize) -> Self {
        let kind = match self.kind {
            Kind::List { min, max, .. } => Kind::List { min, max, item_max },
            other => other,
        };
        Self { kind, ..self }
    }

    pub const fn streamed(self) -> Self {
        Self {
            streamed: true,
            ..self
        }
    }

    pub const fn no_file(self) -> Self {
        let kind = match self.kind {
            Kind::Text { min, max, .. } => Kind::Text {
                min,
                max,
                file_alt: false,
            },
            other => other,
        };
        Self { kind, ..self }
    }

    pub const fn accepts_file(&self) -> bool {
        matches!(self.kind, Kind::Text { file_alt: true, .. })
    }

    pub fn file_key(&self) -> String {
        format!("{}{FILE_SUFFIX}", self.name)
    }

    pub fn flag_name(&self) -> String {
        self.name.replace('_', "-")
    }

    pub fn type_label(&self) -> String {
        match self.kind {
            Kind::Text { min, max, .. } => format!("text, {min} to {max} characters"),
            Kind::Int { min, max } => format!("integer, {min} to {max}"),
            Kind::Float { min, max } => format!("number, {min} to {max}"),
            Kind::Bool => "boolean".to_owned(),
            Kind::Choice(options) => format!("one of: {}", options.join(", ")),
            Kind::File => "path to an existing file".to_owned(),
            Kind::Files { min, max } => format!("{min} to {max} paths to existing files"),
            Kind::Dir => "path to an existing folder".to_owned(),
            Kind::Out => "output path".to_owned(),
            Kind::List { min, max, .. } => format!("list of {min} to {max} strings"),
            Kind::Json => "JSON value".to_owned(),
        }
    }

    pub fn schema(&self) -> Value {
        let mut schema = match self.kind {
            Kind::Text { min, max, .. } => {
                json!({ "type": "string", "minLength": min, "maxLength": max })
            }
            Kind::Int { min, max } => json!({ "type": "integer", "minimum": min, "maximum": max }),
            Kind::Float { min, max } => json!({ "type": "number", "minimum": min, "maximum": max }),
            Kind::Bool => json!({ "type": "boolean" }),
            Kind::Choice(options) => json!({ "type": "string", "enum": options }),
            Kind::File | Kind::Dir | Kind::Out => {
                json!({ "type": "string", "minLength": 1, "maxLength": PATH_MAX })
            }
            Kind::Files { min, max } => json!({
                "anyOf": [
                    { "type": "string", "minLength": 1, "maxLength": PATH_MAX },
                    {
                        "type": "array",
                        "minItems": min,
                        "maxItems": max,
                        "items": { "type": "string", "minLength": 1, "maxLength": PATH_MAX },
                    },
                ],
            }),
            Kind::List { min, max, item_max } => json!({
                "type": "array",
                "minItems": min,
                "maxItems": max,
                "items": { "type": "string", "maxLength": item_max },
            }),
            Kind::Json => json!({ "type": ["object", "array"] }),
        };
        let mut help = self.help.trim_end().to_owned();
        match self.kind {
            Kind::File => help.push_str(" (path to an existing file)"),
            Kind::Files { .. } => help.push_str(
                " (one path or a list of paths; a folder or a glob such as photos/*.jpg expands to its files)",
            ),
            Kind::Dir => help.push_str(" (path to an existing folder)"),
            _ => {}
        }
        if self.accepts_file() && self.required {
            if !help.ends_with(['.', '!', '?']) {
                help.push('.');
            }
            help.push_str(&format!(" Required unless `{}` is given.", self.file_key()));
        }
        if let Some(object) = schema.as_object_mut() {
            drop(object.insert("description".to_owned(), Value::String(help)));
            if let Some(default) = self.default.and_then(|raw| parse_default(self, raw).ok()) {
                drop(object.insert("default".to_owned(), default));
            }
        }
        schema
    }
}

pub fn input_schema(params: &[Param]) -> Value {
    let mut properties = Map::new();
    let mut required = Vec::new();
    for param in params {
        drop(properties.insert(param.name.to_owned(), param.schema()));
        if param.accepts_file() {
            drop(properties.insert(
                param.file_key(),
                json!({
                    "type": "string",
                    "minLength": 1,
                    "maxLength": PATH_MAX,
                    "description": format!("Read `{}` from this file instead of passing it inline.", param.name),
                }),
            ));
        }
        if param.required && !param.accepts_file() {
            required.push(Value::String(param.name.to_owned()));
        }
    }
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    })
}

#[derive(Debug)]
pub struct Invalid(pub String);

impl fmt::Display for Invalid {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for Invalid {}

#[derive(Debug)]
pub struct Unsupported(pub String);

impl fmt::Display for Unsupported {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for Unsupported {}

#[derive(Debug)]
pub struct Partial {
    pub message: String,
    pub results: Vec<Value>,
}

impl fmt::Display for Partial {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for Partial {}

pub fn describe_failure(error: &anyhow::Error, mut report: Value) -> Value {
    if let Some(partial) = error.downcast_ref::<Partial>() {
        report["results"] = Value::Array(partial.results.clone());
    }
    report
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    Invalid,
    Unsupported,
    Cancelled,
    Failed,
}

impl ErrorKind {
    pub fn of(error: &anyhow::Error) -> Self {
        if error.downcast_ref::<crate::progress::Cancelled>().is_some() {
            Self::Cancelled
        } else if error.downcast_ref::<Unsupported>().is_some() {
            Self::Unsupported
        } else if error.downcast_ref::<Invalid>().is_some() {
            Self::Invalid
        } else {
            Self::Failed
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Invalid => "Invalid arguments",
            Self::Unsupported => "Unsupported input",
            Self::Cancelled => "Cancelled",
            Self::Failed => "Failed",
        }
    }

    #[cfg(test)]
    pub const fn is_clean(self) -> bool {
        !matches!(self, Self::Failed)
    }

    pub const fn exit_code(self) -> u8 {
        match self {
            Self::Invalid => 2,
            Self::Unsupported => 3,
            Self::Cancelled => 130,
            Self::Failed => 1,
        }
    }
}

pub fn invalid(message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Invalid(message.into()))
}

pub fn unsupported(message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Unsupported(message.into()))
}

fn parse_default(param: &Param, raw: &str) -> Result<Value> {
    Ok(match param.kind {
        Kind::Int { .. } => Value::from(raw.parse::<i64>()?),
        Kind::Float { .. } => Value::from(raw.parse::<f64>()?),
        Kind::Bool => Value::Bool(raw == "true"),
        Kind::Files { .. } => Value::Array(Vec::new()),
        Kind::List { .. } | Kind::Json => serde_json::from_str(raw)?,
        _ => Value::String(raw.to_owned()),
    })
}

fn describe(value: &Value) -> String {
    let text = value.to_string();
    if text.chars().count() > 60 {
        let cut: String = text.chars().take(57).collect();
        format!("{cut}...")
    } else {
        text
    }
}

fn located(path: &str) -> String {
    let candidate = Path::new(path);
    if candidate.is_absolute() {
        return String::new();
    }
    let base = std::env::current_dir().unwrap_or_default();
    format!(
        " (resolved to {}; relative paths start at {})",
        base.join(candidate).display(),
        base.display()
    )
}

pub fn size_text(bytes: u64) -> String {
    const GIB: u64 = 1 << 30;
    const MIB: u64 = 1 << 20;
    if bytes >= GIB {
        format!("{:.1} GiB", bytes as f64 / GIB as f64)
    } else {
        format!("{:.1} MiB", bytes as f64 / MIB as f64)
    }
}

fn installed_memory() -> u64 {
    static TOTAL: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *TOTAL.get_or_init(|| {
        use sysinfo::{MemoryRefreshKind, RefreshKind, System};
        System::new_with_specifics(
            RefreshKind::nothing().with_memory(MemoryRefreshKind::nothing().with_ram()),
        )
        .map_or(0, |system| system.total_memory())
    })
}

pub fn memory_guard() -> u64 {
    match installed_memory() {
        0 => u64::MAX,
        total => total / 2,
    }
}

fn too_large(name: &str, path: &str, size: u64, tool: Option<&str>) -> anyhow::Error {
    let who = tool.map_or_else(|| "this tool".to_owned(), |tool| format!("`{tool}`"));
    let (mut shown, mut limit) = (size_text(size), size_text(memory_guard()));
    if shown == limit {
        shown = format!("{size} bytes");
        limit = format!("{} bytes", memory_guard());
    }
    invalid(format!(
        "`{name}`: {path} is {shown}, but {who} reads the whole file into memory and this computer allows it at most {limit}, half of its {} of RAM",
        size_text(installed_memory())
    ))
}

pub fn check_file(name: &str, path: &str, whole: bool, tool: Option<&str>) -> Result<u64> {
    let metadata = fs::metadata(path).map_err(|error| {
        invalid(format!(
            "`{name}`: cannot read {path}{}: {error}",
            located(path)
        ))
    })?;
    if !metadata.is_file() {
        return Err(invalid(format!("`{name}`: {path} is not a file")));
    }
    if whole && metadata.len() > memory_guard() {
        return Err(too_large(name, path, metadata.len(), tool));
    }
    Ok(metadata.len())
}

fn check_path_text(name: &str, value: &Value) -> Result<String> {
    let text = value.as_str().ok_or_else(|| {
        invalid(format!(
            "`{name}` must be a path string, got {}",
            describe(value)
        ))
    })?;
    if text.is_empty() || text.len() > PATH_MAX {
        return Err(invalid(format!(
            "`{name}` must be a path of 1 to {PATH_MAX} bytes"
        )));
    }
    if text.contains('\0') {
        return Err(invalid(format!("`{name}` must not contain NUL bytes")));
    }
    check_confined(name, text)?;
    Ok(text.to_owned())
}

fn check(param: &Param, value: &Value, tool: Option<&str>) -> Result<()> {
    let name = param.name;
    let whole = !param.streamed;
    match param.kind {
        Kind::Text { min, max, .. } => {
            let text = value.as_str().ok_or_else(|| {
                invalid(format!(
                    "`{name}` must be a string, got {}",
                    describe(value)
                ))
            })?;
            let count = text.chars().count();
            if count < min || count > max {
                return Err(invalid(format!(
                    "`{name}` must be {min} to {max} characters long, got {count}"
                )));
            }
        }
        Kind::Int { min, max } => {
            let number = value.as_i64().ok_or_else(|| {
                invalid(format!(
                    "`{name}` must be an integer, got {}",
                    describe(value)
                ))
            })?;
            if number < min || number > max {
                return Err(invalid(format!(
                    "`{name}` must be between {min} and {max}, got {number}"
                )));
            }
        }
        Kind::Float { min, max } => {
            let number = value.as_f64().ok_or_else(|| {
                invalid(format!(
                    "`{name}` must be a number, got {}",
                    describe(value)
                ))
            })?;
            if !number.is_finite() || number < min || number > max {
                return Err(invalid(format!(
                    "`{name}` must be between {min} and {max}, got {number}"
                )));
            }
        }
        Kind::Bool => {
            if !value.is_boolean() {
                return Err(invalid(format!(
                    "`{name}` must be true or false, got {}",
                    describe(value)
                )));
            }
        }
        Kind::Choice(options) => {
            let text = value.as_str().unwrap_or_default();
            if !options.contains(&text) {
                return Err(invalid(format!(
                    "`{name}` must be one of {}, got {}",
                    options.join(", "),
                    describe(value)
                )));
            }
        }
        Kind::File => drop(check_file(
            name,
            &check_path_text(name, value)?,
            whole,
            tool,
        )?),
        Kind::Files { min, max } => {
            let items = value.as_array().ok_or_else(|| {
                invalid(format!(
                    "`{name}` must be an array of paths, got {}",
                    describe(value)
                ))
            })?;
            if items.len() < min || items.len() > max {
                return Err(invalid(format!(
                    "`{name}` must hold {min} to {max} paths, got {}",
                    items.len()
                )));
            }
            for item in items {
                check_file(name, &check_path_text(name, item)?, whole, tool)?;
            }
        }
        Kind::Dir => {
            let path = check_path_text(name, value)?;
            if !Path::new(&path).is_dir() {
                return Err(invalid(format!(
                    "`{name}`: {path} is not a folder{}",
                    located(&path)
                )));
            }
        }
        Kind::Out => drop(check_path_text(name, value)?),
        Kind::List { min, max, item_max } => {
            let items = value.as_array().ok_or_else(|| {
                invalid(format!(
                    "`{name}` must be an array of strings, got {}",
                    describe(value)
                ))
            })?;
            if items.len() < min || items.len() > max {
                return Err(invalid(format!(
                    "`{name}` must hold {min} to {max} items, got {}",
                    items.len()
                )));
            }
            for item in items {
                let text = item.as_str().ok_or_else(|| {
                    invalid(format!(
                        "`{name}` items must be strings, got {}",
                        describe(item)
                    ))
                })?;
                if text.chars().count() > item_max {
                    return Err(invalid(format!(
                        "`{name}` items must be at most {item_max} characters"
                    )));
                }
            }
        }
        Kind::Json => {
            if !value.is_object() && !value.is_array() {
                return Err(invalid(format!(
                    "`{name}` must be a JSON object or array, got {}",
                    describe(value)
                )));
            }
        }
    }
    Ok(())
}

static CONFINED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn confine(enabled: bool) {
    CONFINED.store(enabled, std::sync::atomic::Ordering::Relaxed);
}

pub fn lexical(path: &Path) -> PathBuf {
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::ParentDir => {
                clean.pop();
            }
            std::path::Component::CurDir => {}
            other => clean.push(other),
        }
    }
    clean
}

fn check_confined(name: &str, path: &str) -> Result<()> {
    if !CONFINED.load(std::sync::atomic::Ordering::Relaxed) {
        return Ok(());
    }
    let base = std::env::current_dir().context("cannot read the current folder")?;
    within(&base, name, path)
}

fn within(base: &Path, name: &str, path: &str) -> Result<()> {
    let base = fs::canonicalize(base).unwrap_or_else(|_| base.to_path_buf());
    let joined = lexical(&base.join(path));
    let mut probe = joined.clone();
    let mut rest = Vec::new();
    while !probe.exists() {
        let Some(file) = probe.file_name().map(std::ffi::OsStr::to_owned) else {
            break;
        };
        rest.push(file);
        probe.pop();
    }
    let mut resolved = fs::canonicalize(&probe).unwrap_or(probe);
    for part in rest.into_iter().rev() {
        resolved.push(part);
    }
    if resolved.starts_with(&base) {
        Ok(())
    } else {
        Err(invalid(format!(
            "`{name}`: {path} is outside {}, and this server only reads and writes inside it",
            base.display()
        )))
    }
}

pub fn normalize_path(raw: &str) -> String {
    if raw.starts_with("file:") {
        if let Some(path) = url::Url::parse(raw)
            .ok()
            .and_then(|url| url.to_file_path().ok())
        {
            return path.display().to_string();
        }
    }
    if raw == "~" || raw.starts_with("~/") || raw.starts_with("~\\") {
        if let Some(home) = ["HOME", "USERPROFILE"]
            .iter()
            .find_map(std::env::var_os)
            .filter(|home| !home.is_empty())
        {
            let rest = raw[1..].trim_start_matches(['/', '\\']);
            return Path::new(&home).join(rest).display().to_string();
        }
    }
    raw.to_owned()
}

fn normalize_value(value: Value) -> Value {
    match value {
        Value::String(text) => Value::String(normalize_path(&text)),
        Value::Array(items) => Value::Array(items.into_iter().map(normalize_value).collect()),
        other => other,
    }
}

fn is_pattern(text: &str) -> bool {
    text.contains(['*', '?', '['])
}

fn folder_files(name: &str, folder: &Path) -> Result<Vec<PathBuf>> {
    let mut found: Vec<PathBuf> = fs::read_dir(folder)
        .with_context(|| format!("`{name}`: cannot list {}", folder.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.is_file()
                && !path
                    .file_name()
                    .is_some_and(|file| file.to_string_lossy().starts_with('.'))
        })
        .collect();
    found.sort();
    Ok(found)
}

fn expand_files(name: &str, value: Value) -> Result<Value> {
    let items = match value {
        Value::String(text) => vec![Value::String(text)],
        Value::Array(items) => items,
        other => return Ok(other),
    };
    let mut expanded = Vec::new();
    for item in items {
        let Some(text) = item.as_str() else {
            expanded.push(item);
            continue;
        };
        let path = Path::new(text);
        let matched: Vec<PathBuf> = if path.is_dir() {
            folder_files(name, path)?
        } else if !path.exists() && is_pattern(text) {
            let mut paths: Vec<PathBuf> = glob::glob(text)
                .map_err(|error| invalid(format!("`{name}`: bad pattern {text}: {error}")))?
                .filter_map(Result::ok)
                .filter(|path| path.is_file())
                .collect();
            paths.sort();
            paths
        } else {
            expanded.push(item);
            continue;
        };
        if matched.is_empty() {
            return Err(invalid(format!(
                "`{name}`: no files match {text}{}",
                located(text)
            )));
        }
        expanded.extend(
            matched
                .into_iter()
                .map(|path| Value::String(path.display().to_string())),
        );
    }
    Ok(Value::Array(expanded))
}

const SYNONYMS: &[&[&str]] = &[
    &["jpg", "jpeg"],
    &["tif", "tiff"],
    &["yml", "yaml"],
    &["htm", "html"],
    &["md", "markdown"],
    &["txt", "text"],
    &["mpg", "mpeg"],
    &["ogg", "oga"],
];

pub fn parse_seconds(text: &str) -> Option<f64> {
    let text = text.trim();
    let text = text
        .strip_suffix("sec")
        .or_else(|| text.strip_suffix('s'))
        .unwrap_or(text)
        .trim();
    if text.is_empty() {
        return None;
    }
    let mut total = 0.0;
    let parts: Vec<&str> = text.split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    for (index, part) in parts.iter().enumerate() {
        let value: f64 = part.trim().parse().ok()?;
        if !value.is_finite() || value < 0.0 && index > 0 {
            return None;
        }
        total = total * 60.0 + value;
    }
    Some(total)
}

fn mentions_seconds(param: &Param) -> bool {
    let help = param.help.to_ascii_lowercase();
    help.contains("second") || help.contains("timestamp") || help.contains("time in")
}

fn choose(options: &[&'static str], wanted: &str) -> Option<&'static str> {
    if let Some(found) = options.iter().find(|option| **option == wanted) {
        return Some(found);
    }
    let lower = wanted.trim().to_ascii_lowercase();
    if let Some(found) = options
        .iter()
        .find(|option| option.eq_ignore_ascii_case(&lower))
    {
        return Some(found);
    }
    SYNONYMS
        .iter()
        .filter(|group| group.contains(&lower.as_str()))
        .flat_map(|group| group.iter())
        .find_map(|synonym| options.iter().find(|option| **option == *synonym).copied())
}

fn coerce(param: &Param, value: Value) -> Value {
    match (param.kind, &value) {
        (Kind::Int { .. }, Value::String(text)) => {
            text.trim().parse::<i64>().map_or(value, Value::from)
        }
        (Kind::Int { .. }, Value::Number(number)) => match number.as_f64() {
            Some(float) if number.as_i64().is_none() && float.fract() == 0.0 => {
                Value::from(float as i64)
            }
            _ => value,
        },
        (Kind::Float { .. }, Value::String(text)) => text
            .trim()
            .parse::<f64>()
            .ok()
            .or_else(|| {
                mentions_seconds(param)
                    .then(|| parse_seconds(text))
                    .flatten()
            })
            .map_or(value, Value::from),
        (Kind::Bool, Value::String(text)) => match text.trim().to_ascii_lowercase().as_str() {
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            _ => value,
        },
        (Kind::Choice(options), Value::String(text)) => {
            choose(options, text).map_or(value, |found| Value::String(found.to_owned()))
        }
        (Kind::Choice(options), Value::Number(number)) => choose(options, &number.to_string())
            .map_or(value, |found| Value::String(found.to_owned())),
        _ => value,
    }
}

fn prepare(param: &Param, value: Value) -> Result<Value> {
    match param.kind {
        Kind::File | Kind::Dir | Kind::Out => Ok(normalize_value(value)),
        Kind::Files { .. } => expand_files(param.name, normalize_value(value)),
        _ => Ok(coerce(param, value)),
    }
}

fn path_note(param: &Param, value: &Value) -> Option<String> {
    if !param.accepts_file() {
        return None;
    }
    let text = value.as_str()?;
    if text.len() > PATH_MAX || text.contains('\n') || !Path::new(text).is_file() {
        return None;
    }
    Some(format!(
        "`{}` was used as literal text, but it is also the name of a file; pass `{}` to read the file instead",
        param.name,
        param.file_key()
    ))
}

pub fn validate(params: &[Param], raw: Map<String, Value>) -> Result<Args> {
    validate_with(None, params, raw)
}

pub fn validate_tool(tool: &str, params: &[Param], raw: Map<String, Value>) -> Result<Args> {
    validate_with(Some(tool), params, raw)
}

fn validate_with(
    tool: Option<&str>,
    params: &[Param],
    mut raw: Map<String, Value>,
) -> Result<Args> {
    let mut known: Vec<String> = Vec::new();
    for param in params {
        known.push(param.name.to_owned());
        if param.accepts_file() {
            known.push(param.file_key());
        }
    }
    if let Some(unknown) = raw.keys().find(|key| !known.contains(key)) {
        return Err(invalid(format!(
            "unknown argument `{unknown}`; this tool takes: {}",
            if known.is_empty() {
                "nothing".to_owned()
            } else {
                known.join(", ")
            }
        )));
    }
    let mut map = Map::new();
    let mut notes = Vec::new();
    for param in params {
        let mut value = raw.remove(param.name).filter(|value| !value.is_null());
        if param.accepts_file() {
            if let Some(path) = raw
                .remove(&param.file_key())
                .filter(|value| !value.is_null())
            {
                if value.is_some() {
                    return Err(invalid(format!(
                        "pass either `{}` or `{}`, not both",
                        param.name,
                        param.file_key()
                    )));
                }
                let key = param.file_key();
                let path = check_path_text(&key, &normalize_value(path))?;
                let size = check_file(&key, &path, true, tool)?;
                if let Kind::Text { max, .. } = param.kind
                    && size > max as u64 * 4
                {
                    return Err(invalid(format!(
                        "`{key}`: {path} is {}, more than the {max} characters `{}` accepts",
                        size_text(size),
                        param.name
                    )));
                }
                let bytes = fs::read(&path).with_context(|| format!("failed to read {path}"))?;
                let text = String::from_utf8(bytes)
                    .map_err(|_| invalid(format!("`{key}`: {path} is not UTF-8 text")))?;
                value = Some(Value::String(text));
            }
        }
        if let Some(note) = value.as_ref().and_then(|value| path_note(param, value)) {
            notes.push(note);
        }
        let value = match (value, param.default) {
            (Some(value), _) => prepare(param, value)?,
            (None, Some(raw_default)) => parse_default(param, raw_default)
                .with_context(|| format!("bad default for `{}`", param.name))?,
            (None, None) if param.required => {
                let extra = if param.accepts_file() {
                    format!(" (or `{}`)", param.file_key())
                } else {
                    String::new()
                };
                return Err(invalid(format!(
                    "missing required argument `{}`{extra}: {}",
                    param.name, param.help
                )));
            }
            (None, None) => continue,
        };
        let skip = param.default.is_some()
            && matches!(param.kind, Kind::Files { .. } | Kind::List { .. })
            && value.as_array().is_some_and(Vec::is_empty);
        if !skip {
            check(param, &value, tool)?;
        }
        drop(map.insert(param.name.to_owned(), value));
    }
    Ok(Args { map, notes })
}

#[derive(Debug, Clone, Default)]
pub struct Args {
    map: Map<String, Value>,
    notes: Vec<String>,
}

fn missing(key: &str) -> anyhow::Error {
    anyhow!("argument `{key}` is missing")
}

impl Args {
    pub fn from_map(map: Map<String, Value>) -> Self {
        Self {
            map,
            notes: Vec::new(),
        }
    }

    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    #[must_use]
    pub fn with(&self, key: &str, value: Value) -> Self {
        let mut args = self.clone();
        drop(args.map.insert(key.to_owned(), value));
        args
    }

    pub fn has(&self, key: &str) -> bool {
        self.map.contains_key(key)
    }

    pub fn value(&self, key: &str) -> Option<&Value> {
        self.map.get(key)
    }

    pub fn str(&self, key: &str) -> Result<&str> {
        self.opt_str(key).ok_or_else(|| missing(key))
    }

    pub fn opt_str(&self, key: &str) -> Option<&str> {
        self.map.get(key).and_then(Value::as_str)
    }

    pub fn int(&self, key: &str) -> Result<i64> {
        self.opt_int(key).ok_or_else(|| missing(key))
    }

    pub fn opt_int(&self, key: &str) -> Option<i64> {
        self.map.get(key).and_then(Value::as_i64)
    }

    pub fn uint(&self, key: &str) -> Result<u32> {
        u32::try_from(self.int(key)?).with_context(|| format!("`{key}` is out of range"))
    }

    pub fn usize(&self, key: &str) -> Result<usize> {
        usize::try_from(self.int(key)?).with_context(|| format!("`{key}` is out of range"))
    }

    pub fn f64(&self, key: &str) -> Result<f64> {
        self.opt_f64(key).ok_or_else(|| missing(key))
    }

    pub fn opt_f64(&self, key: &str) -> Option<f64> {
        self.map.get(key).and_then(Value::as_f64)
    }

    pub fn bool(&self, key: &str) -> bool {
        self.map
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or_default()
    }

    pub fn path(&self, key: &str) -> Result<PathBuf> {
        self.str(key).map(PathBuf::from)
    }

    pub fn opt_path(&self, key: &str) -> Option<PathBuf> {
        self.opt_str(key).map(PathBuf::from)
    }

    pub fn paths(&self, key: &str) -> Vec<PathBuf> {
        self.strings(key).into_iter().map(PathBuf::from).collect()
    }

    pub fn strings(&self, key: &str) -> Vec<String> {
        self.map
            .get(key)
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn json(&self, key: &str) -> Result<&Value> {
        self.map.get(key).ok_or_else(|| missing(key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PARAMS: &[Param] = &[
        text("text", "Some text").pos(),
        int("width", "Width", 1, 100).default("10"),
        choice("mode", "Mode", &["a", "b"]).default("a"),
        flag("loud", "Loud"),
    ];

    fn map(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn fills_defaults() {
        let args = validate(PARAMS, map(json!({ "text": "hi" }))).unwrap();
        assert_eq!(args.int("width").unwrap(), 10);
        assert_eq!(args.str("mode").unwrap(), "a");
        assert!(!args.bool("loud"));
    }

    #[test]
    fn rejects_unknown_and_out_of_range() {
        assert!(validate(PARAMS, map(json!({ "text": "hi", "nope": 1 }))).is_err());
        assert!(validate(PARAMS, map(json!({ "text": "hi", "width": 0 }))).is_err());
        assert!(validate(PARAMS, map(json!({ "text": "hi", "width": "five" }))).is_err());
        assert!(validate(PARAMS, map(json!({ "text": "hi", "mode": "c" }))).is_err());
        assert!(validate(PARAMS, map(json!({ "text": "" }))).is_err());
        assert!(validate(PARAMS, map(json!({}))).is_err());
    }

    #[test]
    fn reads_text_from_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("in.txt");
        fs::write(&path, "from file").unwrap();
        let args = validate(PARAMS, map(json!({ "text_file": path.to_string_lossy() }))).unwrap();
        assert_eq!(args.str("text").unwrap(), "from file");
    }

    #[cfg(unix)]
    #[test]
    fn whole_file_inputs_are_guarded_by_memory_and_streamed_ones_are_not() {
        const SIZED: &[Param] = &[
            file("video", "Video").streamed(),
            file("image", "Image").optional(),
        ];
        let dir = tempfile::tempdir().unwrap();
        let big = dir.path().join("big.bin");
        fs::File::create(&big)
            .unwrap()
            .set_len(memory_guard() + 1)
            .unwrap();
        let path = big.to_string_lossy();
        assert!(validate_tool("demo", SIZED, map(json!({ "video": path }))).is_ok());
        let error = validate_tool("demo", SIZED, map(json!({ "video": path, "image": path })))
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("`image`")
                && error.contains("`demo` reads the whole file into memory")
                && error.contains(&format!("{} bytes", memory_guard() + 1))
                && error.contains("half of its"),
            "{error}"
        );
    }

    #[test]
    fn text_files_longer_than_the_argument_allows_are_refused_before_reading() {
        const SHORT: &[Param] = &[text("text", "Some text").len(1, 10)];
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("long.txt");
        fs::write(&path, "x".repeat(41)).unwrap();
        let error = validate(SHORT, map(json!({ "text_file": path.to_string_lossy() })))
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("more than the 10 characters `text` accepts"),
            "{error}"
        );
    }

    #[test]
    fn coerces_obvious_forms() {
        const MORE: &[Param] = &[
            int("count", "Count", 0, 100).default("1"),
            float("start", "Start time in seconds", 0.0, 100_000.0).default("0"),
            float("ratio", "Ratio", 0.0, 10.0).default("1"),
            choice("format", "Format", &["png", "jpeg", "tiff"]).default("png"),
            choice("rotate", "Rotation", &["0", "90", "180", "270"]).default("0"),
            flag("loud", "Loud"),
        ];
        let args = validate(
            MORE,
            map(json!({ "count": "7", "start": "1:02.5", "format": "JPG", "rotate": 90, "loud": "true" })),
        )
        .unwrap();
        assert_eq!(args.int("count").unwrap(), 7);
        assert!((args.f64("start").unwrap() - 62.5).abs() < 1e-9);
        assert_eq!(args.str("format").unwrap(), "jpeg");
        assert_eq!(args.str("rotate").unwrap(), "90");
        assert!(args.bool("loud"));
        let tif = validate(
            MORE,
            map(json!({ "format": "tif", "start": "1.5s", "count": 3.0 })),
        )
        .unwrap();
        assert_eq!(tif.str("format").unwrap(), "tiff");
        assert!((tif.f64("start").unwrap() - 1.5).abs() < 1e-9);
        assert_eq!(tif.int("count").unwrap(), 3);
        assert!(validate(MORE, map(json!({ "ratio": "1:30" }))).is_err());
        assert!(validate(MORE, map(json!({ "count": "seven" }))).is_err());
        assert_eq!(parse_seconds("00:00:01.5"), Some(1.5));
        assert_eq!(parse_seconds("1"), Some(1.0));
        assert_eq!(parse_seconds("abc"), None);
    }

    #[test]
    fn confinement_blocks_paths_outside_the_base() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        assert!(check_confined("input", "/etc/hosts").is_ok());
        assert!(within(base, "input", "/etc/hosts").is_err());
        assert!(within(base, "output", "../../escape.txt").is_err());
        assert!(within(base, "output", "sub/../new-file.txt").is_ok());
        let inside = base.join("deep/file.txt");
        assert!(within(base, "output", &inside.to_string_lossy()).is_ok());
    }

    #[test]
    fn notes_paths_passed_as_text() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("in.txt");
        fs::write(&path, "x").unwrap();
        let args = validate(PARAMS, map(json!({ "text": path.to_string_lossy() }))).unwrap();
        assert!(args.notes()[0].contains("text_file"));
    }

    #[test]
    fn schema_is_strict() {
        let schema = input_schema(PARAMS);
        assert_eq!(schema["additionalProperties"], json!(false));
        assert_eq!(schema["properties"]["width"]["maximum"], json!(100));
        assert_eq!(schema["properties"]["mode"]["enum"], json!(["a", "b"]));
        assert!(schema["properties"]["text_file"].is_object());
    }
}
