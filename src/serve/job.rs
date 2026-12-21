use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, BufReader, Read as _};
use std::net::TcpStream;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use anyhow::{Context, Result, anyhow};
use serde_json::{Map, Value, json};

use super::http::{self, Body, Request, Response};
use super::page;
use super::store::{self, Cleaned, Preview, Record, State, Store, Stored};
use crate::cli::run_tool;
use crate::progress::{self, Notify, Reporter};
use crate::registry::{self, Found};
use crate::spec::{self, Kind};

const MANIFEST_MAX: u32 = 64 * 1024 * 1024;
const NAME_MAX: usize = 200;
const PREVIEWS_MAX: usize = 24;
const PAGES_MAX: usize = 100;
const PAGE_SIDE: u32 = 1400;
const WORKER_STACK: usize = 16 * 1024 * 1024;
const STEPS_MAX: usize = 8;
const INTERRUPTED: &str = "Kimoyo stopped before this job finished";

struct Upload {
    field: String,
    name: String,
    size: u64,
    from: Option<(String, usize)>,
}

fn source(item: &Value) -> Result<Option<(String, usize)>> {
    let Some(from) = item.get("from").filter(|from| !from.is_null()) else {
        return Ok(None);
    };
    let job = from.get("job").and_then(Value::as_str);
    let input = from
        .get("input")
        .and_then(Value::as_u64)
        .and_then(|index| usize::try_from(index).ok());
    match (job, input) {
        (Some(job), Some(input)) if store::valid_id(job) => Ok(Some((job.to_owned(), input))),
        _ => Err(spec::invalid(
            "`from` names a job and the index of one of its inputs",
        )),
    }
}

fn uploads(manifest: &Value) -> Result<Vec<Upload>> {
    let Some(items) = manifest.get("files") else {
        return Ok(Vec::new());
    };
    let items = items
        .as_array()
        .ok_or_else(|| spec::invalid("`files` must be a list"))?;
    items
        .iter()
        .map(|item| {
            let text = |key: &str| item.get(key).and_then(Value::as_str).map(str::to_owned);
            Ok(Upload {
                field: text("field").ok_or_else(|| spec::invalid("every file needs a `field`"))?,
                name: text("name").unwrap_or_else(|| "file".to_owned()),
                size: item
                    .get("size")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| spec::invalid("every file needs a `size`"))?,
                from: source(item)?,
            })
        })
        .collect()
}

pub fn clean_name(raw: &str) -> String {
    let base = Path::new(raw)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .take(NAME_MAX)
        .collect();
    let cleaned = cleaned.trim().to_owned();
    if cleaned.is_empty() || cleaned.chars().all(|c| c == '.') {
        "file".to_owned()
    } else {
        cleaned
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_owned())
}

fn mime_of(path: &Path) -> String {
    mime_guess::from_path(path)
        .first_or_octet_stream()
        .essence_str()
        .to_owned()
}

fn json_text(text: &str) -> String {
    let quoted = serde_json::to_string(text).unwrap_or_default();
    quoted
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or_default()
        .to_owned()
}

fn tidy(text: &str, renames: &[(String, String)]) -> String {
    renames
        .iter()
        .fold(text.to_owned(), |text, (from, to)| text.replace(from, to))
}

fn relative(path: &Path, folder: &Path) -> String {
    path.strip_prefix(folder).map_or_else(
        |_| path.display().to_string(),
        |inner| inner.to_string_lossy().into_owned(),
    )
}

struct Input {
    field: String,
    name: String,
    size: u64,
    path: PathBuf,
}

impl Input {
    fn stored(&self, folder: &Path) -> Stored {
        Stored {
            field: Some(self.field.clone()),
            name: self.name.clone(),
            size: self.size,
            mime: mime_of(&self.path),
            view: page::view_kind(&self.path).map(str::to_owned),
            path: relative(&self.path, folder),
            preview: None,
        }
    }
}

struct Received {
    args: Map<String, Value>,
    steps: Value,
    form: Value,
    inputs: Vec<Input>,
    renames: Vec<(String, String)>,
}

fn link_or_copy(from: &Path, to: &Path) -> Result<u64> {
    if fs::hard_link(from, to).is_err() {
        fs::copy(from, to)
            .with_context(|| format!("failed to copy {} into the job", from.display()))?;
    }
    Ok(fs::metadata(to)
        .with_context(|| format!("failed to read {}", to.display()))?
        .len())
}

fn stored_input(store: &Store, job: &str, index: usize) -> Result<PathBuf> {
    let record = store
        .load(job)
        .ok_or_else(|| spec::invalid(format!("job {job} no longer exists")))?;
    let input = record
        .inputs
        .get(index)
        .ok_or_else(|| spec::invalid(format!("job {job} has no input {index}")))?;
    let path = store.resolve(job, input);
    if path.is_file() {
        Ok(path)
    } else {
        Err(spec::invalid(format!(
            "{} is no longer stored in job {job}",
            input.name
        )))
    }
}

fn receive(
    found: &Found,
    folder: &Path,
    store: &Store,
    request: &Request,
    reader: &mut BufReader<TcpStream>,
) -> Result<Received> {
    let mut prefix = [0_u8; 4];
    reader
        .read_exact(&mut prefix)
        .context("the request ended early")?;
    let manifest_length = u32::from_be_bytes(prefix);
    if manifest_length > MANIFEST_MAX {
        return Err(spec::invalid("the request manifest is too large"));
    }
    let mut bytes = vec![0_u8; manifest_length as usize];
    reader
        .read_exact(&mut bytes)
        .context("the request ended early")?;
    let manifest: Value = serde_json::from_slice(&bytes).map_err(|error| {
        spec::invalid(format!("the request manifest is not valid JSON: {error}"))
    })?;
    let mut args = manifest
        .get("args")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let form = Value::Object(args.clone());
    let uploads = uploads(&manifest)?;
    let expected = uploads
        .iter()
        .filter(|upload| upload.from.is_none())
        .fold(4 + u64::from(manifest_length), |sum, upload| {
            sum.saturating_add(upload.size)
        });
    if expected != request.length {
        return Err(spec::invalid(
            "the request size does not match its manifest",
        ));
    }
    let mut fields: Vec<(String, Vec<String>)> = Vec::new();
    let mut nested: Vec<(String, String)> = Vec::new();
    let mut renames: Vec<(String, String)> = Vec::new();
    let mut inputs = Vec::new();
    for (index, upload) in uploads.iter().enumerate() {
        let place = folder.join("in").join(index.to_string());
        fs::create_dir_all(&place)
            .with_context(|| format!("failed to create {}", place.display()))?;
        let name = clean_name(&upload.name);
        let path = place.join(&name);
        let size = if let Some((job, input)) = &upload.from {
            link_or_copy(&stored_input(store, job, *input)?, &path)?
        } else {
            let mut file = File::create(&path)
                .with_context(|| format!("failed to create {}", path.display()))?;
            let copied = io::copy(&mut reader.take(upload.size), &mut file)
                .context("failed to receive the files")?;
            if copied != upload.size {
                return Err(anyhow!("the upload ended early"));
            }
            copied
        };
        let shown = path.display().to_string();
        renames.push((shown.clone(), name.clone()));
        inputs.push(Input {
            field: upload.field.clone(),
            name,
            size,
            path,
        });
        if upload.field.starts_with('/') {
            nested.push((upload.field.clone(), shown));
            continue;
        }
        match fields.iter_mut().find(|(field, _)| *field == upload.field) {
            Some((_, paths)) => paths.push(shown),
            None => fields.push((upload.field.clone(), vec![shown])),
        }
    }
    for (field, paths) in fields {
        let many = matches!(
            found.tool.param(&field).map(|param| param.kind),
            Some(Kind::Files { .. } | Kind::List { .. })
        );
        let value = if many {
            Value::Array(paths.into_iter().map(Value::String).collect())
        } else {
            paths.into_iter().next().map_or(Value::Null, Value::String)
        };
        drop(args.insert(field, value));
    }
    let mut steps = manifest.get("steps").cloned().unwrap_or(Value::Null);
    if !nested.is_empty() {
        let mut whole = Value::Object(args);
        for (pointer, path) in nested {
            if let Some(inner) = pointer.strip_prefix("/steps") {
                let slot = steps
                    .pointer_mut(inner)
                    .ok_or_else(|| spec::invalid(format!("no place for the file at {pointer}")))?;
                *slot = Value::String(path);
                continue;
            }
            let slot = whole
                .pointer_mut(&pointer)
                .ok_or_else(|| spec::invalid(format!("no place for the file at {pointer}")))?;
            *slot = Value::String(path);
        }
        args = match whole {
            Value::Object(map) => map,
            _ => Map::new(),
        };
    }
    Ok(Received {
        args,
        steps,
        form,
        inputs,
        renames,
    })
}

struct Product {
    text: String,
    data: Value,
    files: Vec<PathBuf>,
}

fn produce(found: &Found, received: &Received, folder: &Path) -> Result<Product> {
    let mut args = received.args.clone();
    let output = if let Value::Array(steps) = &received.steps {
        chain(folder, steps)?
    } else {
        prepare_output(found, &mut args, &folder.join("out"))?;
        run_tool(found, args)?
    };
    let files: Vec<PathBuf> = output
        .files
        .iter()
        .filter(|path| path.is_file())
        .cloned()
        .collect();
    let mut renames = received.renames.clone();
    for path in &files {
        renames.push((path.display().to_string(), file_name(path)));
    }
    renames.push((
        format!("{}{}", folder.display(), std::path::MAIN_SEPARATOR),
        String::new(),
    ));
    renames.sort_by_key(|(from, _)| std::cmp::Reverse(from.len()));
    let json_renames: Vec<(String, String)> = renames
        .iter()
        .map(|(from, to)| (json_text(from), json_text(to)))
        .collect();
    let text = tidy(&output.text, &renames);
    let data = serde_json::from_str(&tidy(
        &serde_json::to_string(&output.data).unwrap_or_default(),
        &json_renames,
    ))
    .unwrap_or(Value::Null);
    Ok(Product { text, data, files })
}

fn wants_preview(view: Option<&str>, index: usize) -> bool {
    matches!(view, Some("pdf" | "rendered")) && index < PREVIEWS_MAX
}

fn framed_result(product: &Product) -> Result<Response> {
    let mut parts = Vec::new();
    let mut offset = 0_u64;
    let mut files = Vec::new();
    for (index, path) in product.files.iter().enumerate() {
        let size = fs::metadata(path)
            .with_context(|| format!("failed to read {}", path.display()))?
            .len();
        let view = page::view_kind(path);
        let mut entry = json!({
            "index": index,
            "name": file_name(path),
            "size": size,
            "type": mime_of(path),
            "view": view,
            "offset": offset,
        });
        parts.push(Body::File(
            File::open(path).with_context(|| format!("failed to read {}", path.display()))?,
            size,
        ));
        offset += size;
        if let Some((bytes, mime)) = wants_preview(view, index)
            .then(|| crate::tools::preview::encode(path).ok())
            .flatten()
        {
            let length = bytes.len() as u64;
            if let Some(object) = entry.as_object_mut() {
                drop(object.insert(
                    "preview".to_owned(),
                    json!({ "offset": offset, "size": length, "type": mime }),
                ));
            }
            parts.push(Body::Bytes(bytes));
            offset += length;
        }
        files.push(entry);
    }
    let html = page::result(&product.text, &product.data, &files, None);
    let body = framed(
        &json!({ "html": html, "files": files, "data": product.data }),
        parts,
    )?;
    Ok(Response::new(200, "application/octet-stream", body)
        .header("Cache-Control", "no-store".to_owned()))
}

fn keep_outputs(files: &[PathBuf], folder: &Path) -> Vec<Stored> {
    files
        .iter()
        .enumerate()
        .map(|(index, path)| {
            let view = page::view_kind(path);
            let preview = wants_preview(view, index)
                .then(|| crate::tools::preview::encode(path).ok())
                .flatten()
                .and_then(|(bytes, mime)| {
                    let extension = mime.rsplit('/').next().unwrap_or("img");
                    let place = folder.join("previews");
                    fs::create_dir_all(&place).ok()?;
                    let name = format!("{index}.{extension}");
                    fs::write(place.join(&name), bytes).ok()?;
                    Some(Preview {
                        path: format!("previews/{name}"),
                        mime: mime.to_owned(),
                    })
                });
            Stored {
                field: None,
                name: file_name(path),
                size: fs::metadata(path).map_or(0, |metadata| metadata.len()),
                mime: mime_of(path),
                view: view.map(str::to_owned),
                path: relative(path, folder),
                preview,
            }
        })
        .collect()
}

fn drop_outputs(folder: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name == "out" || name.starts_with("out-") || name == "previews" {
            drop(fs::remove_dir_all(entry.path()));
        }
    }
}

#[derive(Clone)]
pub struct Progress {
    pub done: f64,
    pub total: Option<f64>,
    pub message: Option<String>,
}

#[derive(Default)]
struct Active {
    cancel: Arc<AtomicBool>,
    deleted: AtomicBool,
    progress: Mutex<Option<Progress>>,
}

impl Active {
    fn progress(&self) -> MutexGuard<'_, Option<Progress>> {
        self.progress.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct Inner {
    store: Store,
    active: Mutex<HashMap<String, Arc<Active>>>,
}

#[derive(Clone)]
pub struct Jobs(Arc<Inner>);

pub enum Target {
    Folder,
    Input(usize),
    Output(usize),
}

#[cfg(unix)]
fn process_alive(pid: u32) -> bool {
    i32::try_from(pid)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
        .is_some_and(|pid| rustix::process::test_kill_process(pid).is_ok())
}

#[cfg(not(unix))]
const fn process_alive(_pid: u32) -> bool {
    false
}

impl Jobs {
    pub fn open(store: Store) -> Self {
        Self(Arc::new(Inner {
            store,
            active: Mutex::new(HashMap::new()),
        }))
    }

    fn active(&self) -> MutexGuard<'_, HashMap<String, Arc<Active>>> {
        self.0.active.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn store(&self) -> &Store {
        &self.0.store
    }

    pub fn running(&self) -> usize {
        self.active().len()
    }

    fn settle(&self, record: Record) -> Record {
        if record.state != State::Running || self.active().contains_key(&record.id) {
            return record;
        }
        let mut record = self.0.store.load(&record.id).unwrap_or(record);
        let orphaned = record.state == State::Running
            && !self.active().contains_key(&record.id)
            && (record.pid == std::process::id() || !process_alive(record.pid));
        if orphaned {
            record.state = State::Interrupted;
            record.error = Some(INTERRUPTED.to_owned());
            record.finished = Some(store::now_ms());
            record.bytes = store::folder_size(&self.0.store.folder(&record.id));
            drop(self.0.store.write(&record));
        }
        record
    }

    pub fn load(&self, id: &str) -> Option<Record> {
        self.0.store.load(id).map(|record| self.settle(record))
    }

    pub fn list(&self) -> Vec<Record> {
        self.0
            .store
            .list()
            .into_iter()
            .map(|record| self.settle(record))
            .collect()
    }

    pub fn progress(&self, id: &str) -> Option<Progress> {
        self.active()
            .get(id)
            .and_then(|active| active.progress().clone())
    }

    fn start(
        &self,
        found: Found,
        record: Record,
        received: Received,
        folder: PathBuf,
    ) -> Result<()> {
        let id = record.id.clone();
        let active = Arc::new(Active::default());
        drop(self.active().insert(id.clone(), Arc::clone(&active)));
        if let Err(error) = self.0.store.write(&record) {
            drop(self.active().remove(&id));
            drop(fs::remove_dir_all(&folder));
            return Err(error);
        }
        let jobs = self.clone();
        let worker = Arc::clone(&active);
        let spawned = thread::Builder::new()
            .name("kimoyo-job".to_owned())
            .stack_size(WORKER_STACK)
            .spawn(move || {
                let sink = Arc::clone(&worker);
                let notify: Notify = Arc::new(move |done, total, message| {
                    *sink.progress() = Some(Progress {
                        done,
                        total,
                        message: message.map(str::to_owned),
                    });
                });
                let reporter = Reporter::new(Arc::clone(&worker.cancel), Some(notify));
                let outcome = panic::catch_unwind(AssertUnwindSafe(|| {
                    progress::scope(reporter, || produce(&found, &received, &folder))
                }))
                .unwrap_or_else(|_| Err(anyhow!("the tool stopped unexpectedly")));
                let outcome = match outcome {
                    Ok(_) if worker.cancel.load(Ordering::Relaxed) => {
                        Err(anyhow::Error::new(progress::Cancelled))
                    }
                    other => other,
                };
                let mut renames = received.renames.clone();
                renames.push((
                    format!("{}{}", folder.display(), std::path::MAIN_SEPARATOR),
                    String::new(),
                ));
                renames.sort_by_key(|(from, _)| std::cmp::Reverse(from.len()));
                jobs.finish(record, outcome, &folder, &worker, &renames);
            });
        if let Err(error) = spawned {
            drop(self.active().remove(&id));
            drop(fs::remove_dir_all(self.0.store.folder(&id)));
            return Err(error).context("failed to start the tool");
        }
        Ok(())
    }

    fn finish(
        &self,
        mut record: Record,
        outcome: Result<Product>,
        folder: &Path,
        active: &Active,
        renames: &[(String, String)],
    ) {
        match outcome {
            Ok(product) => {
                record.outputs = keep_outputs(&product.files, folder);
                record.text = product.text;
                record.data = product.data;
                record.state = State::Done;
            }
            Err(error) => {
                let (_, body) = super::failure_body(&error);
                record.state = if body.get("kind").and_then(Value::as_str) == Some("Cancelled") {
                    State::Cancelled
                } else {
                    State::Failed
                };
                record.error = body
                    .get("error")
                    .and_then(Value::as_str)
                    .map(|error| tidy(error, renames));
                drop_outputs(folder);
            }
        }
        record.finished = Some(store::now_ms());
        record.bytes = store::folder_size(folder);
        if let Some(current) = self.0.store.load(&record.id) {
            record.pinned = current.pinned;
        }
        if active.deleted.load(Ordering::Relaxed) {
            drop(fs::remove_dir_all(folder));
        } else {
            drop(self.0.store.write(&record));
        }
        drop(self.active().remove(&record.id));
        self.clean();
    }

    pub fn cancel(&self, id: &str) -> bool {
        self.active().get(id).is_some_and(|active| {
            active.cancel.store(true, Ordering::Relaxed);
            true
        })
    }

    pub fn delete(&self, id: &str) -> Result<bool> {
        if let Some(active) = self.active().get(id) {
            active.deleted.store(true, Ordering::Relaxed);
            active.cancel.store(true, Ordering::Relaxed);
        }
        self.0.store.remove(id)
    }

    pub fn pin(&self, id: &str, pinned: bool) -> Result<Option<Record>> {
        let Some(mut record) = self.load(id) else {
            return Ok(None);
        };
        record.pinned = pinned;
        self.0.store.write(&record)?;
        Ok(Some(record))
    }

    pub fn clean(&self) -> Cleaned {
        let records = self.list();
        self.0
            .store
            .clean(&records, self.0.store.settings(), store::now_ms())
    }

    pub fn clear(&self, failed_only: bool) -> Result<Cleaned> {
        let mut cleaned = Cleaned::default();
        for record in self.list() {
            let wanted = !failed_only
                || matches!(
                    record.state,
                    State::Failed | State::Cancelled | State::Interrupted
                );
            if wanted && record.removable() && self.0.store.remove(&record.id)? {
                cleaned.removed += 1;
                cleaned.freed += record.bytes;
            }
        }
        Ok(cleaned)
    }

    pub fn describe(&self, record: &Record, full: bool) -> Value {
        let base = format!("/api/jobs/{}", record.id);
        let inputs: Vec<Value> = record
            .inputs
            .iter()
            .enumerate()
            .map(|(index, input)| {
                json!({
                    "index": index,
                    "field": input.field,
                    "name": input.name,
                    "size": input.size,
                    "type": input.mime,
                    "view": input.view,
                    "url": format!("{base}/inputs/{index}"),
                })
            })
            .collect();
        let outputs: Vec<Value> = record
            .outputs
            .iter()
            .enumerate()
            .map(|(index, output)| {
                json!({
                    "index": index,
                    "name": output.name,
                    "size": output.size,
                    "type": output.mime,
                    "view": output.view,
                    "url": format!("{base}/outputs/{index}"),
                    "preview": output.preview.as_ref().map(|_| format!("{base}/outputs/{index}/preview")),
                })
            })
            .collect();
        let progress = self.progress(&record.id).map(|progress| {
            json!({ "done": progress.done, "total": progress.total, "message": progress.message })
        });
        let category = registry::find(&record.tool).map(|found| found.tool.category.slug());
        let mut value = json!({
            "id": record.id,
            "tool": record.tool,
            "title": page::title(&record.tool),
            "category": category,
            "state": record.state.label(),
            "error": record.error,
            "created": record.created,
            "finished": record.finished,
            "elapsed_ms": record.elapsed_ms(store::now_ms()),
            "pinned": record.pinned,
            "bytes": record.bytes,
            "folder": self.0.store.folder(&record.id).display().to_string(),
            "inputs": inputs,
            "outputs": outputs,
            "progress": progress,
        });
        if full && let Some(object) = value.as_object_mut() {
            drop(object.insert("form".to_owned(), record.form.clone()));
            drop(object.insert("text".to_owned(), Value::String(record.text.clone())));
            drop(object.insert("data".to_owned(), record.data.clone()));
            let html = (record.state == State::Done)
                .then(|| page::result(&record.text, &record.data, &outputs, Some(&record.id)));
            drop(object.insert("html".to_owned(), html.map_or(Value::Null, Value::String)));
        }
        value
    }

    pub fn path(&self, id: &str, target: &Target) -> Option<PathBuf> {
        let record = self.0.store.load(id)?;
        match target {
            Target::Folder => Some(self.0.store.folder(id)),
            Target::Input(index) => record
                .inputs
                .get(*index)
                .map(|input| self.0.store.resolve(id, input)),
            Target::Output(index) => record
                .outputs
                .get(*index)
                .map(|output| self.0.store.resolve(id, output)),
        }
    }

    pub fn file(&self, id: &str, target: &Target, preview: bool, request: &Request) -> Response {
        let Some(record) = self.0.store.load(id) else {
            return Response::error(404, "no such job");
        };
        let stored = match target {
            Target::Input(index) => record.inputs.get(*index),
            Target::Output(index) => record.outputs.get(*index),
            Target::Folder => None,
        };
        let Some(stored) = stored else {
            return Response::error(404, "no such file");
        };
        let found = if preview {
            self.0
                .store
                .preview_path(id, stored)
                .zip(stored.preview.as_ref().map(|preview| preview.mime.clone()))
        } else {
            Some((self.0.store.resolve(id, stored), stored.mime.clone()))
        };
        let Some((path, mime)) = found else {
            return Response::error(404, "this file has no preview");
        };
        http::file(&path, &mime, request.header("range"))
            .unwrap_or_else(|error| Response::error(404, &format!("{error:#}")))
    }
}

pub fn run(
    found: &Found,
    workspace: &Path,
    jobs: &Jobs,
    request: &Request,
    reader: &mut BufReader<TcpStream>,
) -> Result<Response> {
    if request.param("ephemeral").is_some() {
        let folder = tempfile::Builder::new()
            .prefix("run-")
            .tempdir_in(workspace)
            .context("failed to create a work folder")?;
        let received = receive(found, folder.path(), jobs.store(), request, reader)?;
        let product = produce(found, &received, folder.path())?;
        let mut response = framed_result(&product)?;
        response.keep = Some(folder);
        return Ok(response);
    }
    let tool = found.alias.map_or(found.tool.name, |alias| alias.name);
    let (id, folder) = jobs.store().create(tool)?;
    let received = match receive(found, &folder, jobs.store(), request, reader) {
        Ok(received) => received,
        Err(error) => {
            drop(fs::remove_dir_all(&folder));
            return Err(error);
        }
    };
    let record = Record {
        id: id.clone(),
        tool: tool.to_owned(),
        state: State::Running,
        error: None,
        created: store::now_ms(),
        finished: None,
        pid: std::process::id(),
        pinned: false,
        form: received.form.clone(),
        inputs: received
            .inputs
            .iter()
            .map(|input| input.stored(&folder))
            .collect(),
        outputs: Vec::new(),
        text: String::new(),
        data: Value::Null,
        bytes: received.inputs.iter().map(|input| input.size).sum(),
    };
    jobs.start(*found, record, received, folder)?;
    Ok(Response::json(200, &json!({ "id": id })))
}

fn prepare_output(found: &Found, args: &mut Map<String, Value>, folder: &Path) -> Result<()> {
    if found.tool.writes && found.tool.param("output").is_some() && !args.contains_key("output") {
        fs::create_dir_all(folder)
            .with_context(|| format!("failed to create {}", folder.display()))?;
        drop(args.insert(
            "output".to_owned(),
            Value::String(format!("{}{}", folder.display(), std::path::MAIN_SEPARATOR)),
        ));
    }
    Ok(())
}

fn chain(folder: &Path, steps: &[Value]) -> Result<crate::output::Output> {
    if steps.is_empty() || steps.len() > STEPS_MAX {
        return Err(spec::invalid(format!(
            "a chain holds 1 to {STEPS_MAX} steps"
        )));
    }
    let mut previous: Vec<PathBuf> = Vec::new();
    let mut last = None;
    for (index, step) in steps.iter().enumerate() {
        let name = step.get("tool").and_then(Value::as_str).unwrap_or_default();
        let found = crate::registry::find(name)
            .filter(|found| found.tool.for_agents())
            .ok_or_else(|| spec::invalid(format!("step {}: no tool named `{name}`", index + 1)))?;
        let mut args = step
            .get("args")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        if index > 0 {
            let paths: Vec<Value> = previous
                .iter()
                .map(|path| Value::String(path.display().to_string()))
                .collect();
            let value = match found.tool.param("input").map(|param| param.kind) {
                Some(Kind::Files { .. } | Kind::List { .. }) => Value::Array(paths),
                _ => paths.into_iter().next().unwrap_or(Value::Null),
            };
            drop(args.insert("input".to_owned(), value));
        }
        prepare_output(&found, &mut args, &folder.join(format!("out-{index}")))?;
        let output = run_tool(&found, args).map_err(|error| {
            error.context(format!("step {} ({})", index + 1, page::title(name)))
        })?;
        if !output.files.is_empty() {
            previous.clone_from(&output.files);
        }
        last = Some(output);
    }
    last.ok_or_else(|| spec::invalid("the chain ran no steps"))
}

fn framed(head: &Value, mut parts: Vec<Body>) -> Result<Body> {
    let head = serde_json::to_vec(head)?;
    let mut bytes = u32::try_from(head.len())
        .context("the result manifest is too large")?
        .to_be_bytes()
        .to_vec();
    bytes.extend_from_slice(&head);
    parts.insert(0, Body::Bytes(bytes));
    Ok(Body::Parts(parts))
}

fn receive_one(
    workspace: &Path,
    prefix: &str,
    name: &str,
    request: &Request,
    reader: &mut BufReader<TcpStream>,
) -> Result<(tempfile::TempDir, PathBuf)> {
    let folder = tempfile::Builder::new()
        .prefix(prefix)
        .tempdir_in(workspace)
        .context("failed to create a work folder")?;
    let path = folder.path().join(clean_name(name));
    let mut file =
        File::create(&path).with_context(|| format!("failed to create {}", path.display()))?;
    let copied = io::copy(&mut reader.take(request.length), &mut file)
        .context("failed to receive the file")?;
    if copied != request.length {
        return Err(anyhow!("the upload ended early"));
    }
    Ok((folder, path))
}

fn stored_output(jobs: &Jobs, request: &Request) -> Option<PathBuf> {
    let id = request.param("job")?;
    let index = |name: &str| request.param(name).and_then(|raw| raw.parse().ok());
    let target = match (index("input"), index("output")) {
        (Some(input), _) => Target::Input(input),
        (None, Some(output)) => Target::Output(output),
        (None, None) => return None,
    };
    jobs.path(id, &target)
}

fn fits_in_memory(path: &Path) -> Result<()> {
    let size = fs::metadata(path)
        .with_context(|| format!("failed to read {}", path.display()))?
        .len();
    if size > spec::memory_guard() {
        return Err(spec::invalid(format!(
            "this file is {}, more than the {} a preview can load into memory on this computer",
            spec::size_text(size),
            spec::size_text(spec::memory_guard())
        )));
    }
    Ok(())
}

pub fn pages(
    workspace: &Path,
    jobs: &Jobs,
    request: &Request,
    reader: &mut BufReader<TcpStream>,
) -> Result<Response> {
    let (_folder, path) = if let Some(path) = stored_output(jobs, request) {
        (None, path)
    } else {
        let (folder, path) = receive_one(workspace, "pages-", "document.pdf", request, reader)?;
        (Some(folder), path)
    };
    fits_in_memory(&path)?;
    let limit = request
        .param("limit")
        .and_then(|raw| raw.parse::<usize>().ok())
        .map_or(PAGES_MAX, |limit| limit.clamp(1, PAGES_MAX));
    let (count, rendered) = crate::tools::preview::pdf_pages(&path, PAGE_SIDE, limit)?;
    let mut offset = 0_u64;
    let mut listed = Vec::new();
    let mut parts = Vec::new();
    for page in rendered {
        let size = page.jpeg.len() as u64;
        listed.push(
            json!({ "width": page.width, "height": page.height, "offset": offset, "size": size }),
        );
        offset += size;
        parts.push(Body::Bytes(page.jpeg));
    }
    let body = framed(&json!({ "count": count, "pages": listed }), parts)?;
    Ok(Response::new(200, "application/octet-stream", body)
        .header("Cache-Control", "no-store".to_owned()))
}

pub fn preview(
    workspace: &Path,
    request: &Request,
    reader: &mut BufReader<TcpStream>,
) -> Result<Response> {
    let (_folder, path) = receive_one(
        workspace,
        "preview-",
        request.param("name").unwrap_or("file"),
        request,
        reader,
    )?;
    fits_in_memory(&path)?;
    let (bytes, mime) = crate::tools::preview::encode(&path)?;
    Ok(Response::new(200, mime, Body::Bytes(bytes)).header("Cache-Control", "no-store".to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upload_names_stay_inside_their_folder() {
        assert_eq!(clean_name("../../etc/passwd"), "passwd");
        assert!(!clean_name("..\\..\\boot.ini").contains(['/', '\\']));
        assert_eq!(clean_name(".."), "file");
        assert_eq!(clean_name(""), "file");
        assert_eq!(clean_name("photo 1.jpg"), "photo 1.jpg");
    }

    #[test]
    fn work_folder_paths_are_hidden_from_results() {
        let renames = vec![
            ("/tmp/job-1/out/a.png".to_owned(), "a.png".to_owned()),
            ("/tmp/job-1/".to_owned(), String::new()),
        ];
        assert_eq!(tidy("Wrote /tmp/job-1/out/a.png", &renames), "Wrote a.png");
    }

    #[test]
    fn a_job_that_finishes_while_it_is_being_read_stays_done() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path().to_path_buf()).unwrap();
        let (id, _) = store.create("file-hash").unwrap();
        let running = Record {
            id: id.clone(),
            tool: "file-hash".to_owned(),
            state: State::Running,
            error: None,
            created: store::now_ms(),
            finished: None,
            pid: std::process::id(),
            pinned: false,
            form: Value::Null,
            inputs: Vec::new(),
            outputs: Vec::new(),
            text: String::new(),
            data: Value::Null,
            bytes: 0,
        };
        let mut done = running.clone();
        done.state = State::Done;
        done.finished = Some(store::now_ms());
        store.write(&done).unwrap();
        let jobs = Jobs::open(store);
        let settled = jobs.settle(running);
        assert_eq!(settled.state, State::Done);
        assert_eq!(jobs.store().load(&id).unwrap().state, State::Done);
    }

    #[test]
    fn a_source_must_name_a_job_and_an_input() {
        assert!(source(&json!({})).unwrap().is_none());
        assert_eq!(
            source(&json!({ "from": { "job": "20260101-000000-a-1", "input": 2 } })).unwrap(),
            Some(("20260101-000000-a-1".to_owned(), 2))
        );
        assert!(source(&json!({ "from": { "job": "../x", "input": 0 } })).is_err());
        assert!(source(&json!({ "from": { "job": "abc" } })).is_err());
    }
}
