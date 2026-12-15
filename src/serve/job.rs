use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, BufReader, Read as _};
use std::net::TcpStream;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use serde_json::{Map, Value, json};
use tempfile::TempDir;

use super::http::{Body, Request, Response};
use super::page;
use crate::cli::run_tool;
use crate::progress::{self, Notify, Reporter};
use crate::registry::Found;
use crate::spec::{self, Kind};

const MANIFEST_MAX: u32 = 64 * 1024 * 1024;
const NAME_MAX: usize = 200;
const PREVIEWS_MAX: usize = 24;
const PAGES_MAX: usize = 100;
const PAGE_SIDE: u32 = 1400;

struct Upload {
    field: String,
    name: String,
    size: u64,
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

struct Input {
    field: String,
    name: String,
    size: u64,
    path: PathBuf,
}

struct Received {
    args: Map<String, Value>,
    steps: Value,
    form: Value,
    inputs: Vec<Input>,
    renames: Vec<(String, String)>,
}

fn receive(
    found: &Found,
    folder: &Path,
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
        if upload.size > spec::FILE_MAX {
            return Err(spec::invalid("files larger than 2 GB are not supported"));
        }
        let place = folder.join("in").join(index.to_string());
        fs::create_dir_all(&place)
            .with_context(|| format!("failed to create {}", place.display()))?;
        let name = clean_name(&upload.name);
        let path = place.join(&name);
        let mut file =
            File::create(&path).with_context(|| format!("failed to create {}", path.display()))?;
        let copied = io::copy(&mut reader.take(upload.size), &mut file)
            .context("failed to receive the files")?;
        if copied != upload.size {
            return Err(anyhow::anyhow!("the upload ended early"));
        }
        let shown = path.display().to_string();
        renames.push((shown.clone(), name.clone()));
        inputs.push(Input {
            field: upload.field.clone(),
            name,
            size: upload.size,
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

enum Piece {
    File(PathBuf, u64),
    Bytes(Vec<u8>),
}

struct Finished {
    head: Vec<u8>,
    pieces: Vec<Piece>,
}

impl Finished {
    fn response(&self) -> Result<Response> {
        let mut parts = vec![Body::Bytes(self.head.clone())];
        for piece in &self.pieces {
            parts.push(match piece {
                Piece::File(path, size) => Body::File(
                    File::open(path)
                        .with_context(|| format!("failed to read {}", path.display()))?,
                    *size,
                ),
                Piece::Bytes(bytes) => Body::Bytes(bytes.clone()),
            });
        }
        Ok(
            Response::new(200, "application/octet-stream", Body::Parts(parts))
                .header("Cache-Control", "no-store".to_owned()),
        )
    }
}

fn produce(found: &Found, received: &Received, folder: &Path) -> Result<Finished> {
    let mut args = received.args.clone();
    let output = if let Value::Array(steps) = &received.steps {
        chain(folder, steps)?
    } else {
        prepare_output(found, &mut args, &folder.join("out"))?;
        run_tool(found, args)?
    };
    let written: Vec<PathBuf> = output
        .files
        .iter()
        .filter(|path| path.is_file())
        .cloned()
        .collect();
    let mut renames = received.renames.clone();
    for path in &written {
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
    let mut pieces = Vec::new();
    let mut offset = 0_u64;
    let mut files = Vec::new();
    for (index, path) in written.iter().enumerate() {
        let size = fs::metadata(path)
            .with_context(|| format!("failed to read {}", path.display()))?
            .len();
        let view = page::view_kind(path);
        let mut entry = json!({
            "index": index,
            "name": file_name(path),
            "size": size,
            "type": mime_guess::from_path(path).first_or_octet_stream().essence_str(),
            "view": view,
            "offset": offset,
        });
        pieces.push(Piece::File(path.clone(), size));
        offset += size;
        let wants_preview = matches!(view, Some("pdf" | "rendered")) && index < PREVIEWS_MAX;
        if let Some((bytes, mime)) = wants_preview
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
            pieces.push(Piece::Bytes(bytes));
            offset += length;
        }
        files.push(entry);
    }
    let mut head = Map::new();
    drop(head.insert(
        "html".to_owned(),
        Value::String(page::result(&text, &data, &files)),
    ));
    drop(head.insert("files".to_owned(), Value::Array(files)));
    drop(head.insert("data".to_owned(), data));
    let head = serde_json::to_vec(&Value::Object(head))?;
    let mut framed = u32::try_from(head.len())
        .context("the result manifest is too large")?
        .to_be_bytes()
        .to_vec();
    framed.extend_from_slice(&head);
    Ok(Finished {
        head: framed,
        pieces,
    })
}

pub fn run(
    found: &Found,
    workspace: &Path,
    jobs: &Jobs,
    request: &Request,
    reader: &mut BufReader<TcpStream>,
) -> Result<Response> {
    let id = request.param("job").map(job_id).transpose()?;
    let folder = tempfile::Builder::new()
        .prefix("job-")
        .tempdir_in(workspace)
        .context("failed to create a work folder")?;
    let received = receive(found, folder.path(), request, reader)?;
    let Some(id) = id else {
        let mut response = produce(found, &received, folder.path())?.response()?;
        response.keep = Some(folder);
        return Ok(response);
    };
    let job = jobs.start(id, *found, received, folder)?;
    job.wait();
    Ok(job.response())
}

const JOB_ID_MAX: usize = 64;
const JOBS_KEPT: usize = 32;
const JOB_KEEP: Duration = Duration::from_hours(1);
const WORKER_STACK: usize = 16 * 1024 * 1024;

pub fn job_id(raw: &str) -> Result<String> {
    let valid = !raw.is_empty()
        && raw.len() <= JOB_ID_MAX
        && raw
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    if valid {
        Ok(raw.to_owned())
    } else {
        Err(spec::invalid(
            "a job id is 1 to 64 letters, digits or dashes",
        ))
    }
}

struct Progress {
    done: f64,
    total: Option<f64>,
    message: Option<String>,
}

enum Outcome {
    Done(Finished),
    Failed(u16, Value),
}

#[derive(Default)]
struct State {
    progress: Option<Progress>,
    outcome: Option<Outcome>,
    finished: Option<Instant>,
}

pub struct Job {
    tool: &'static str,
    form: Value,
    inputs: Vec<Input>,
    started: Instant,
    cancel: Arc<AtomicBool>,
    state: Mutex<State>,
    ready: Condvar,
    folder: TempDir,
}

impl Job {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn report(&self, done: f64, total: Option<f64>, message: Option<&str>) {
        self.state().progress = Some(Progress {
            done,
            total,
            message: message.map(str::to_owned),
        });
    }

    fn finish(&self, result: Result<Finished>) {
        let outcome = match result {
            Ok(finished) => Outcome::Done(finished),
            Err(error) => {
                let (status, body) = super::failure_body(&error);
                Outcome::Failed(status, body)
            }
        };
        let mut state = self.state();
        state.outcome = Some(outcome);
        state.finished = Some(Instant::now());
        drop(state);
        self.ready.notify_all();
    }

    pub fn wait(&self) {
        let mut state = self.state();
        while state.outcome.is_none() {
            state = self
                .ready
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    pub fn response(&self) -> Response {
        match &self.state().outcome {
            Some(Outcome::Done(finished)) => finished
                .response()
                .unwrap_or_else(|error| super::failure(&error)),
            Some(Outcome::Failed(status, body)) => Response::json(*status, body),
            None => Response::error(409, "the job is still running"),
        }
    }

    pub fn status(&self) -> Value {
        let state = self.state();
        let (label, error) = match &state.outcome {
            None => ("running", Value::Null),
            Some(Outcome::Done(_)) => ("done", Value::Null),
            Some(Outcome::Failed(_, body)) => (
                if body.get("kind").and_then(Value::as_str) == Some("Cancelled") {
                    "cancelled"
                } else {
                    "failed"
                },
                body.get("error").cloned().unwrap_or(Value::Null),
            ),
        };
        let elapsed = state
            .finished
            .unwrap_or_else(Instant::now)
            .duration_since(self.started);
        let inputs: Vec<Value> = self
            .inputs
            .iter()
            .map(|input| {
                json!({
                    "field": input.field,
                    "name": input.name,
                    "size": input.size,
                    "type": mime_guess::from_path(&input.path).first_or_octet_stream().essence_str(),
                })
            })
            .collect();
        let progress = state.progress.as_ref();
        json!({
            "tool": self.tool,
            "state": label,
            "error": error,
            "done": progress.map(|progress| progress.done),
            "total": progress.and_then(|progress| progress.total),
            "message": progress.and_then(|progress| progress.message.clone()),
            "elapsed_ms": u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
            "form": self.form,
            "inputs": inputs,
        })
    }

    pub fn input(&self, index: usize) -> Option<Response> {
        let input = self.inputs.get(index)?;
        let file = File::open(&input.path).ok()?;
        let content_type = mime_guess::from_path(&input.path)
            .first_or_octet_stream()
            .essence_str()
            .to_owned();
        Some(
            Response::new(200, &content_type, Body::File(file, input.size))
                .header("Cache-Control", "no-store".to_owned()),
        )
    }

    fn expired(&self, now: Instant) -> bool {
        self.state()
            .finished
            .is_some_and(|finished| now.duration_since(finished) > JOB_KEEP)
    }
}

#[derive(Default)]
pub struct Jobs(Mutex<HashMap<String, Arc<Job>>>);

impl Jobs {
    fn map(&self) -> MutexGuard<'_, HashMap<String, Arc<Job>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn start(
        &self,
        id: String,
        found: Found,
        mut received: Received,
        folder: TempDir,
    ) -> Result<Arc<Job>> {
        let job = Arc::new(Job {
            tool: found.alias.map_or(found.tool.name, |alias| alias.name),
            form: std::mem::take(&mut received.form),
            inputs: std::mem::take(&mut received.inputs),
            started: Instant::now(),
            cancel: Arc::new(AtomicBool::new(false)),
            state: Mutex::new(State::default()),
            ready: Condvar::new(),
            folder,
        });
        {
            let mut map = self.map();
            sweep(&mut map);
            if map.contains_key(&id) {
                return Err(spec::invalid("a job with this id already exists"));
            }
            drop(map.insert(id.clone(), Arc::clone(&job)));
        }
        let worker = Arc::clone(&job);
        let spawned = thread::Builder::new()
            .name("kimoyo-job".to_owned())
            .stack_size(WORKER_STACK)
            .spawn(move || {
                let sink = Arc::clone(&worker);
                let notify: Notify = Arc::new(move |done, total, message| {
                    sink.report(done, total, message);
                });
                let reporter = Reporter::new(Arc::clone(&worker.cancel), Some(notify));
                let outcome = panic::catch_unwind(AssertUnwindSafe(|| {
                    progress::scope(reporter, || {
                        produce(&found, &received, worker.folder.path())
                    })
                }))
                .unwrap_or_else(|_| Err(anyhow::anyhow!("the tool stopped unexpectedly")));
                let outcome = match outcome {
                    Ok(_) if worker.cancel.load(Ordering::Relaxed) => {
                        Err(anyhow::Error::new(progress::Cancelled))
                    }
                    other => other,
                };
                worker.finish(outcome);
            });
        if let Err(error) = spawned {
            drop(self.map().remove(&id));
            return Err(error).context("failed to start the tool");
        }
        Ok(job)
    }

    pub fn get(&self, id: &str) -> Option<Arc<Job>> {
        let mut map = self.map();
        sweep(&mut map);
        map.get(id).cloned()
    }

    pub fn cancel(&self, id: &str) -> bool {
        let Some(job) = self.map().remove(id) else {
            return false;
        };
        job.cancel.store(true, Ordering::Relaxed);
        true
    }
}

fn sweep(map: &mut HashMap<String, Arc<Job>>) {
    let now = Instant::now();
    map.retain(|_, job| !job.expired(now));
    let mut finished: Vec<(Instant, String)> = map
        .iter()
        .filter_map(|(id, job)| job.state().finished.map(|at| (at, id.clone())))
        .collect();
    if finished.len() <= JOBS_KEPT {
        return;
    }
    finished.sort();
    let extra = finished.len() - JOBS_KEPT;
    for (_, id) in finished.into_iter().take(extra) {
        drop(map.remove(&id));
    }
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

const STEPS_MAX: usize = 8;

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
        let output = run_tool(&found, args)
            .map_err(|error| error.context(format!("step {} ({})", index + 1, title_of(name))))?;
        if !output.files.is_empty() {
            previous.clone_from(&output.files);
        }
        last = Some(output);
    }
    last.ok_or_else(|| spec::invalid("the chain ran no steps"))
}

fn title_of(name: &str) -> String {
    page::title(name)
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

pub fn pages(
    workspace: &Path,
    request: &Request,
    reader: &mut BufReader<TcpStream>,
) -> Result<Response> {
    if request.length > spec::FILE_MAX {
        return Err(spec::invalid("files larger than 2 GB are not supported"));
    }
    let job = tempfile::Builder::new()
        .prefix("pages-")
        .tempdir_in(workspace)
        .context("failed to create a work folder")?;
    let path = job.path().join("document.pdf");
    let mut file =
        File::create(&path).with_context(|| format!("failed to create {}", path.display()))?;
    let copied = io::copy(&mut reader.take(request.length), &mut file)
        .context("failed to receive the PDF")?;
    if copied != request.length {
        return Err(anyhow::anyhow!("the upload ended early"));
    }
    drop(file);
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
    if request.length > spec::FILE_MAX {
        return Err(spec::invalid("files larger than 2 GB are not supported"));
    }
    let job = tempfile::Builder::new()
        .prefix("preview-")
        .tempdir_in(workspace)
        .context("failed to create a work folder")?;
    let path = job
        .path()
        .join(clean_name(request.param("name").unwrap_or("file")));
    let mut file =
        File::create(&path).with_context(|| format!("failed to create {}", path.display()))?;
    let copied = io::copy(&mut reader.take(request.length), &mut file)
        .context("failed to receive the file")?;
    if copied != request.length {
        return Err(anyhow::anyhow!("the upload ended early"));
    }
    drop(file);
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
}
