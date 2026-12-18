use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use heck::{ToKebabCase as _, ToSnakeCase as _, ToTitleCase as _};
use regex::{NoExpand, Regex, RegexBuilder};
use serde_json::json;

use super::{display_name, invalid, local_parts};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, files, flag, int, short};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "batch-rename",
            Category::Files,
            "Rename many files with a pattern, find and replace, numbering and case changes; previews unless apply is set",
            params![
                files("input", "Files to rename").pos().streamed(),
                short("pattern", "New name. Tokens: {name} name without extension, {ext} extension with its dot, {n} counter, {n:03} zero-padded counter, {date} modified date, {parent} folder name")
                    .len(1, 255)
                    .default("{name}{ext}"),
                short("find", "Text to replace inside {name}").len(1, 255).optional(),
                short("replace", "Replacement for `find`; with regex, $1 refers to a group").len(0, 255).default(""),
                flag("regex", "Treat `find` as a regular expression"),
                flag("ignore_case", "Match `find` regardless of case"),
                choice("case", "Change the case of {name}", &["keep", "lower", "upper", "title", "kebab", "snake"]).default("keep"),
                choice("ext_case", "Change the case of {ext}", &["keep", "lower", "upper"]).default("keep"),
                int("start", "First counter value", 0, 1_000_000_000).default("1"),
                int("step", "Counter increment", 1, 1_000_000).default("1"),
                choice("sort", "Order in which the counter is assigned", &["name", "given", "modified", "size"]).default("name"),
                flag("apply", "Actually rename the files; without it only a preview is shown"),
            ],
            batch_rename,
        )
        .writes()
        .examples(examples![
            example("Lowercase every extension", r##"{"input":["{photo}","{image}"],"ext_case":"lower"}"##)
                .expect("Preview only: pass apply to rename 0 files"),
            example("Number files in name order", r##"{"input":["{photo}","{image}","{gif}"],"pattern":"holiday-{n:03}{ext}"}"##)
                .expect("photo.jpg -> holiday-002.jpg"),
            example(
                "Regex replace and change case",
                r##"{"input":["{csv}","{json}"],"find":"^data$","regex":true,"replace":"export","case":"upper"}"##
            )
            .expect("data.csv -> EXPORT.csv"),
        ])
        .aliases(aliases![
            alias("bulk-rename", "Rename many files at once"),
            alias("file-renamer", "Rename files with patterns"),
        ]),
    ]
}

struct Plan {
    from: PathBuf,
    to: PathBuf,
}

fn split_name(path: &Path) -> (String, String) {
    let name = display_name(path);
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem.to_owned(), format!(".{ext}")),
        _ => (name, String::new()),
    }
}

fn token_regex() -> Result<Regex> {
    Regex::new(r"\{([a-z]+)(?::(\d{1,2}))?\}").context("bad token pattern")
}

fn render(
    pattern: &str,
    tokens: &Regex,
    name: &str,
    ext: &str,
    counter: u64,
    date: &str,
    parent: &str,
) -> Result<String> {
    let mut failure = None;
    let rendered = tokens.replace_all(pattern, |captures: &regex::Captures<'_>| {
        let key = captures.get(1).map_or("", |m| m.as_str());
        let width: usize = captures
            .get(2)
            .and_then(|m| m.as_str().parse().ok())
            .unwrap_or(0);
        match key {
            "name" => name.to_owned(),
            "ext" => ext.to_owned(),
            "n" => format!("{counter:0width$}"),
            "date" => date.to_owned(),
            "parent" => parent.to_owned(),
            other => {
                failure = Some(other.to_owned());
                String::new()
            }
        }
    });
    if let Some(other) = failure {
        return Err(invalid(format!(
            "unknown token {{{other}}} in `pattern`; use {{name}}, {{ext}}, {{n}}, {{n:03}}, {{date}} or {{parent}}"
        )));
    }
    Ok(rendered.into_owned())
}

fn change_case(text: &str, case: &str) -> String {
    match case {
        "lower" => text.to_lowercase(),
        "upper" => text.to_uppercase(),
        "title" => text.to_title_case(),
        "kebab" => text.to_kebab_case(),
        "snake" => text.to_snake_case(),
        _ => text.to_owned(),
    }
}

fn check_name(name: &str) -> Result<()> {
    if name.is_empty() || name == "." || name == ".." {
        return Err(invalid(format!(
            "the pattern produces an invalid file name `{name}`"
        )));
    }
    if name.contains(['/', '\\', '\0']) {
        return Err(invalid(format!(
            "the new name `{name}` contains a path separator; batch-rename only renames within each folder"
        )));
    }
    if name.len() > 255 {
        return Err(invalid(format!(
            "the new name `{name}` is longer than 255 bytes"
        )));
    }
    Ok(())
}

#[cfg(unix)]
fn identity(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt as _;
    fs::symlink_metadata(path)
        .ok()
        .map(|meta| (meta.dev(), meta.ino()))
}

#[cfg(not(unix))]
fn identity(path: &Path) -> Option<PathBuf> {
    fs::canonicalize(path).ok()
}

fn order(args: &Args, mut paths: Vec<PathBuf>) -> Vec<PathBuf> {
    match args.str("sort").unwrap_or("name") {
        "name" => paths.sort_by_key(|path| display_name(path).to_lowercase()),
        "modified" => {
            paths.sort_by_key(|path| fs::metadata(path).and_then(|meta| meta.modified()).ok());
        }
        "size" => paths.sort_by_key(|path| fs::metadata(path).map_or(0, |meta| meta.len())),
        _ => {}
    }
    paths
}

fn batch_rename(args: &Args) -> Result<Output> {
    let pattern = args.str("pattern")?;
    let case = args.str("case")?;
    let ext_case = args.str("ext_case")?;
    let start = args.int("start")? as u64;
    let step = args.int("step")? as u64;
    let tokens = token_regex()?;
    let finder = match args.opt_str("find") {
        Some(find) => {
            let source = if args.bool("regex") {
                find.to_owned()
            } else {
                regex::escape(find)
            };
            Some(
                RegexBuilder::new(&source)
                    .case_insensitive(args.bool("ignore_case"))
                    .build()
                    .map_err(|error| {
                        invalid(format!("`find` is not a valid regular expression: {error}"))
                    })?,
            )
        }
        None => None,
    };
    let replace = args.str("replace")?;
    let inputs = order(args, args.paths("input"));
    let mut seen_sources = HashMap::new();
    for path in &inputs {
        if let Some(previous) = seen_sources.insert(identity(path), path.clone()) {
            return Err(invalid(format!(
                "{} and {} are the same file",
                previous.display(),
                path.display()
            )));
        }
    }
    let mut plans = Vec::with_capacity(inputs.len());
    for (index, path) in inputs.iter().enumerate() {
        let (stem, ext) = split_name(path);
        let stem = match &finder {
            Some(re) if args.bool("regex") => re.replace_all(&stem, replace).into_owned(),
            Some(re) => re.replace_all(&stem, NoExpand(replace)).into_owned(),
            None => stem,
        };
        let stem = change_case(&stem, case);
        let ext = change_case(&ext, ext_case);
        let meta =
            fs::metadata(path).with_context(|| format!("failed to read {}", path.display()))?;
        let date = meta
            .modified()
            .ok()
            .and_then(local_parts)
            .map(|[year, month, day, ..]| format!("{year:04}-{month:02}-{day:02}"))
            .unwrap_or_default();
        let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let parent = fs::canonicalize(&folder)
            .ok()
            .as_deref()
            .map(display_name)
            .unwrap_or_default();
        let counter = start + index as u64 * step;
        let name = render(pattern, &tokens, &stem, &ext, counter, &date, &parent)?;
        check_name(&name)?;
        plans.push(Plan {
            from: path.clone(),
            to: folder.join(name),
        });
    }
    let mut conflicts = Vec::new();
    let mut targets: HashMap<(PathBuf, String), &Plan> = HashMap::new();
    let mut chained = false;
    for plan in &plans {
        let folder = plan.to.parent().map(Path::to_path_buf).unwrap_or_default();
        let key = (
            fs::canonicalize(&folder).unwrap_or(folder),
            display_name(&plan.to).to_lowercase(),
        );
        if let Some(other) = targets.insert(key, plan) {
            conflicts.push(format!(
                "{} and {} would both become {}",
                other.from.display(),
                plan.from.display(),
                display_name(&plan.to)
            ));
        }
        if plan.from == plan.to {
            continue;
        }
        if fs::symlink_metadata(&plan.to).is_ok() {
            let existing = identity(&plan.to);
            if seen_sources.contains_key(&existing) {
                chained = true;
            } else {
                conflicts.push(format!(
                    "{} already exists (target of {})",
                    plan.to.display(),
                    plan.from.display()
                ));
            }
        }
    }
    let changed: Vec<&Plan> = plans.iter().filter(|plan| plan.from != plan.to).collect();
    let apply = args.bool("apply");
    if apply && !conflicts.is_empty() {
        return Err(invalid(format!(
            "refusing to rename because of collisions:\n{}",
            conflicts.join("\n")
        )));
    }
    if apply {
        if chained {
            let mut staged = Vec::with_capacity(changed.len());
            for (index, plan) in changed.iter().enumerate() {
                let folder = plan
                    .from
                    .parent()
                    .map(Path::to_path_buf)
                    .unwrap_or_default();
                let temporary =
                    folder.join(format!(".kimoyo-rename-{}-{index}", std::process::id()));
                fs::rename(&plan.from, &temporary)
                    .with_context(|| format!("failed to rename {}", plan.from.display()))?;
                staged.push((temporary, &plan.to));
            }
            for (temporary, target) in staged {
                fs::rename(&temporary, target)
                    .with_context(|| format!("failed to rename to {}", target.display()))?;
            }
        } else {
            for plan in &changed {
                fs::rename(&plan.from, &plan.to).with_context(|| {
                    format!(
                        "failed to rename {} to {}",
                        plan.from.display(),
                        plan.to.display()
                    )
                })?;
            }
        }
    }
    let mut lines: Vec<String> = plans
        .iter()
        .map(|plan| {
            if plan.from == plan.to {
                format!("{} (unchanged)", plan.from.display())
            } else {
                format!("{} -> {}", plan.from.display(), display_name(&plan.to))
            }
        })
        .collect();
    for conflict in &conflicts {
        lines.push(format!("conflict: {conflict}"));
    }
    lines.push(if apply {
        format!("Renamed {} files", changed.len())
    } else {
        format!("Preview only: pass apply to rename {} files", changed.len())
    });
    Ok(Output::with(
        lines.join("\n"),
        json!({
            "applied": apply,
            "changed": changed.len(),
            "conflicts": conflicts,
            "renames": plans.iter().map(|plan| json!({
                "from": plan.from.display().to_string(),
                "to": plan.to.display().to_string(),
                "changed": plan.from != plan.to,
            })).collect::<Vec<_>>(),
        }),
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::spec::validate;

    fn run(value: Value) -> Result<Output> {
        let tool = tools().into_iter().next().unwrap();
        let map = value.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    fn setup(names: &[&str]) -> (tempfile::TempDir, Vec<String>) {
        let dir = tempfile::tempdir().unwrap();
        let paths = names
            .iter()
            .map(|name| {
                let path = dir.path().join(name);
                fs::write(&path, name).unwrap();
                path.display().to_string()
            })
            .collect();
        (dir, paths)
    }

    #[test]
    fn previews_then_applies() {
        let (dir, paths) = setup(&["IMG 1.JPG", "IMG 2.JPG", "notes.txt"]);
        let args = json!({
            "input": paths,
            "pattern": "photo-{n:03}-{name}{ext}",
            "find": "IMG ",
            "case": "lower",
            "ext_case": "lower",
        });
        let preview = run(args.clone()).unwrap();
        assert_eq!(preview.data["applied"], false);
        assert_eq!(preview.data["changed"], 3);
        assert!(dir.path().join("IMG 1.JPG").exists());
        assert!(preview.text.contains("photo-001-1.jpg"));
        let mut apply = args;
        apply["apply"] = json!(true);
        let done = run(apply).unwrap();
        assert_eq!(done.data["applied"], true);
        assert!(dir.path().join("photo-001-1.jpg").exists());
        assert!(dir.path().join("photo-002-2.jpg").exists());
        assert!(dir.path().join("photo-003-notes.txt").exists());
        assert!(!dir.path().join("IMG 1.JPG").exists());
    }

    #[test]
    fn refuses_collisions_and_handles_chains() {
        let (dir, paths) = setup(&["a.txt", "b.txt", "keep.md"]);
        let collide = json!({ "input": paths[..2], "pattern": "same{ext}", "apply": true });
        let error = run(collide).unwrap_err();
        assert!(error.to_string().contains("would both become"));
        let exists = json!({ "input": [paths[0]], "pattern": "keep.md", "apply": true });
        assert!(
            run(exists)
                .unwrap_err()
                .to_string()
                .contains("already exists")
        );
        let swap =
            json!({ "input": paths[..2], "pattern": "{n}{ext}", "sort": "given", "start": 1 });
        run(swap.clone()).unwrap();
        let first = json!({ "input": [paths[0], paths[1]], "pattern": "{n}.txt", "apply": true });
        run(first).unwrap();
        let shifted = json!({
            "input": [dir.path().join("1.txt").display().to_string(), dir.path().join("2.txt").display().to_string()],
            "pattern": "{n}.txt",
            "start": 2,
            "sort": "given",
            "apply": true,
        });
        run(shifted).unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join("2.txt")).unwrap(),
            "a.txt"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("3.txt")).unwrap(),
            "b.txt"
        );
        assert!(!dir.path().join("1.txt").exists());
        let bad = json!({ "input": [paths[2]], "pattern": "{bogus}" });
        assert!(run(bad).is_err());
        let slash = json!({ "input": [paths[2]], "pattern": "x/{name}" });
        assert!(run(slash).is_err());
    }
}
