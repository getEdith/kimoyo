use std::path::{Path, PathBuf};

use anyhow::Result;
use serde_json::{Map, Value, json};

use crate::cli::run_tool;
use crate::output::Output;
use crate::registry::Found;
use crate::spec::{Kind, invalid};

pub const PREVIOUS: &str = "$previous";
pub const MAX_STEPS: usize = 20;

fn substitute(
    found: &Found,
    arguments: &mut Map<String, Value>,
    previous: &[PathBuf],
) -> Result<()> {
    let wanted: Vec<String> = arguments
        .iter()
        .filter(|(_, value)| value.as_str() == Some(PREVIOUS))
        .map(|(key, _)| key.clone())
        .collect();
    for key in wanted {
        if previous.is_empty() {
            return Err(invalid(format!(
                "`{key}` is {PREVIOUS}, but the previous step wrote no files"
            )));
        }
        let texts: Vec<Value> = previous
            .iter()
            .map(|path| Value::String(path.display().to_string()))
            .collect();
        let value = match found.tool.param(&key).map(|param| param.kind) {
            Some(Kind::Files { .. }) => Value::Array(texts),
            _ => texts.into_iter().next().unwrap_or(Value::Null),
        };
        drop(arguments.insert(key, value));
    }
    Ok(())
}

fn first_input(arguments: &Map<String, Value>) -> Option<PathBuf> {
    let value = arguments.get("input")?;
    let text = match value {
        Value::String(text) => text.as_str(),
        Value::Array(items) => items.first()?.as_str()?,
        _ => return None,
    };
    Some(PathBuf::from(crate::spec::normalize_path(text)))
}

fn folder_arg(path: &Path) -> Value {
    let mut text = path.display().to_string();
    if !text.ends_with('/') {
        text.push('/');
    }
    Value::String(text)
}

pub fn run(
    steps: &[Value],
    lookup: &dyn Fn(&Map<String, Value>) -> Result<Found>,
) -> Result<Output> {
    if steps.is_empty() || steps.len() > MAX_STEPS {
        return Err(invalid(format!(
            "`steps` must hold 1 to {MAX_STEPS} steps, got {}",
            steps.len()
        )));
    }
    let scratch = tempfile::Builder::new()
        .prefix("kimoyo-pipeline-")
        .tempdir_in(super::spill_dir()?)?
        .keep();
    let tracker = crate::progress::Tracker::new(steps.len() as u64, "steps");
    let mut previous: Vec<PathBuf> = Vec::new();
    let mut destination: Option<PathBuf> = None;
    let mut reports = Vec::new();
    let mut text = String::new();
    let mut last = Output::with(String::new(), json!({}));
    for (index, step) in steps.iter().enumerate() {
        let step = step.as_object().ok_or_else(|| {
            invalid(format!(
                "step {} must be an object with `name` and `arguments`",
                index + 1
            ))
        })?;
        let found = lookup(step)?;
        let mut arguments = step
            .get("arguments")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        substitute(&found, &mut arguments, &previous)?;
        if index == 0 {
            destination = first_input(&arguments)
                .and_then(|input| input.parent().map(Path::to_path_buf))
                .map(|folder| {
                    if folder.as_os_str().is_empty() {
                        PathBuf::from(".")
                    } else {
                        folder
                    }
                });
        }
        let last_step = index + 1 == steps.len();
        if found.tool.writes && !found.tool.saves && !arguments.contains_key("output") {
            let folder = if last_step {
                destination.clone()
            } else {
                Some(scratch.clone())
            };
            if let Some(folder) = folder {
                drop(arguments.insert("output".to_owned(), folder_arg(&folder)));
            }
        }
        let output = run_tool(&found, arguments)
            .map_err(|error| error.context(format!("step {} ({})", index + 1, found.tool.name)))?;
        text.push_str(&format!(
            "{}. {}: {}\n",
            index + 1,
            found.tool.name,
            output.text
        ));
        reports.push(json!({ "name": found.tool.name, "result": output.data }));
        if !output.files.is_empty() {
            previous.clone_from(&output.files);
        }
        tracker.advance(1)?;
        last = output;
    }
    let files: Vec<Value> = last
        .files
        .iter()
        .map(|path| json!({ "path": path.display().to_string(), "bytes": std::fs::metadata(path).map_or(0, |meta| meta.len()) }))
        .collect();
    if std::fs::read_dir(&scratch).is_ok_and(|mut entries| entries.next().is_some()) {
        text.push_str(&format!(
            "Intermediate files are in {}\n",
            scratch.display()
        ));
    } else {
        drop(std::fs::remove_dir(&scratch));
    }
    let mut output = Output::with(
        text.trim_end().to_owned(),
        json!({ "steps": reports, "files": files, "intermediate": scratch.display().to_string() }),
    );
    output.files = last.files;
    Ok(output)
}
