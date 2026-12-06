use anyhow::{Context, Result};
use jaq_core::load::{Arena, File, Loader};
use jaq_core::{Compiler, Ctx, Vars, data, unwrap_valr};
use jaq_json::Val;
use serde::Deserialize as _;
use serde_json::{Value, json};

use super::convert::{parse_yaml, yaml_to_value};
use super::json::parse_json;
use super::{DATA_MAX, OUT, emit, invalid};
use crate::output::Output;
use crate::progress::Tracker;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, int, short, text};
use crate::{aliases, examples, params};

const STACK: usize = 256 * 1024 * 1024;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "jq",
            Category::Data,
            "Filter, sort, group and reshape JSON, JSON Lines, YAML or TOML with a jq program (select, map, sort_by, group_by, keys, length, string interpolation and the rest of the jq language)",
            params![
                text("text", "The JSON, JSON Lines, YAML or TOML document").pos().len(1, DATA_MAX),
                short("query", "jq program, like .users[] | select(.active) | {name, email}").len(1, 20_000),
                choice("format", "Input format; auto reads JSON, then JSON Lines, then YAML, then TOML", &["auto", "json", "jsonl", "yaml", "toml"]).default("auto"),
                flag("raw", "Print string results without quotes, one per line, like jq -r"),
                flag("compact", "Print each result on one line instead of indenting it"),
                int("limit", "Stop after this many results", 1, 1_000_000).default("100000"),
                OUT,
            ],
            jq,
        )
        .examples(examples![
            example("Active users' names and emails", r##"{"text_file":"{json}","query":"[.users[] | select(.active) | {name, id}]","compact":true}"##).expect(r#"[{"name":"Ada","id":1}]"#),
            example("Sort rows and keep two fields", r##"{"text":"[{\"n\":\"b\",\"v\":2},{\"n\":\"a\",\"v\":9}]","query":"sort_by(.n) | map({n, v})","compact":true}"##).expect(r#"[{"n":"a","v":9},{"n":"b","v":2}]"#),
            example("Count rows per city in JSON Lines", r##"{"text":"{\"city\":\"Rome\"}\n{\"city\":\"Oslo\"}\n{\"city\":\"Rome\"}","query":"group_by(.city) | map({city: .[0].city, count: length})","compact":true}"##).expect(r#"[{"city":"Oslo","count":1},{"city":"Rome","count":2}]"#),
            example("Strings from YAML, unquoted", r##"{"text":"tags:\n- red\n- blue","query":".tags[]","raw":true}"##).expect("red\nblue"),
        ])
        .writes()
        .isolated()
        .aliases(aliases![
            alias("jaq", "Run a jq program over JSON, YAML or TOML"),
            alias("json-filter", "Filter, sort and project JSON rows with jq"),
            alias("yaml-query", "Query YAML with a jq program").preset(&[("format", "yaml")]),
            alias("toml-query", "Query TOML with a jq program").preset(&[("format", "toml")]),
            alias("jsonl-query", "Query JSON Lines with a jq program; the lines arrive as one array").preset(&[("format", "jsonl")]),
        ]),
    ]
}

fn json_lines(text: &str) -> Result<Value> {
    let mut rows = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let row = serde_json::from_str(line)
            .map_err(|error| invalid(format!("line {} is not JSON: {error}", index + 1)))?;
        rows.push(row);
    }
    Ok(Value::Array(rows))
}

fn yaml_document(text: &str) -> Result<Value> {
    let mut documents: Vec<Value> = parse_yaml(text)?.into_iter().map(yaml_to_value).collect();
    Ok(if documents.len() == 1 {
        documents.remove(0)
    } else {
        Value::Array(documents)
    })
}

fn toml_document(text: &str) -> Result<Value> {
    let table: toml::Table = text
        .parse()
        .map_err(|error: toml::de::Error| invalid(format!("invalid TOML: {}", error.message())))?;
    serde_json::to_value(table).context("failed to read the TOML document")
}

fn document(text: &str, format: &str) -> Result<Value> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    match format {
        "json" => parse_json(text),
        "jsonl" => json_lines(text),
        "yaml" => yaml_document(text),
        "toml" => toml_document(text),
        _ => {
            if let Ok(value) = serde_json::from_str(text) {
                return Ok(value);
            }
            if text.trim_start().starts_with('{') {
                if let Ok(rows) = json_lines(text) {
                    return Ok(rows);
                }
            }
            if let Ok(value) = yaml_document(text) {
                return Ok(value);
            }
            toml_document(text).map_err(|_| {
                invalid("`text` is not JSON, JSON Lines, YAML or TOML; set `format` to see the exact parse error")
            })
        }
    }
}

fn offset(code: &str, rest: &str) -> usize {
    (rest.as_ptr() as usize)
        .saturating_sub(code.as_ptr() as usize)
        .min(code.len())
}

fn near(code: &str, rest: &str) -> String {
    let at = offset(code, rest);
    let column = code[..at].chars().count() + 1;
    let found: String = rest.chars().take(20).collect();
    if found.is_empty() {
        format!("at the end (column {column})")
    } else {
        format!("at column {column}, near `{found}`")
    }
}

fn load_error(code: &str, error: &jaq_core::load::Error<&str>) -> String {
    match error {
        jaq_core::load::Error::Io(items) => items
            .iter()
            .map(|(path, message)| format!("cannot load module {path}: {message}"))
            .collect::<Vec<_>>()
            .join("; "),
        jaq_core::load::Error::Lex(items) => items
            .iter()
            .map(|(expect, rest)| format!("expected {} {}", expect.as_str(), near(code, rest)))
            .collect::<Vec<_>>()
            .join("; "),
        jaq_core::load::Error::Parse(items) => items
            .iter()
            .map(|(expect, rest)| format!("expected {} {}", expect.as_str(), near(code, rest)))
            .collect::<Vec<_>>()
            .join("; "),
    }
}

fn to_json(value: &Val) -> Value {
    let text = value.to_string();
    serde_json::from_str(&text).unwrap_or(Value::String(text))
}

struct Run {
    results: Vec<Value>,
    truncated: bool,
}

fn evaluate(code: &str, input: Value, limit: usize, tracker: &Tracker) -> Result<Run> {
    let input = Val::deserialize(input).context("failed to load the document")?;
    let defs = jaq_core::defs()
        .chain(jaq_std::defs())
        .chain(jaq_json::defs());
    let funs = jaq_core::funs()
        .chain(jaq_std::funs())
        .chain(jaq_json::funs());
    let loader = Loader::new(defs);
    let arena = Arena::default();
    let modules = loader
        .load(&arena, File { code, path: () })
        .map_err(|errors| {
            let messages: Vec<String> = errors
                .iter()
                .map(|(_, error)| load_error(code, error))
                .collect();
            invalid(format!(
                "`query` is not a valid jq program: {}",
                messages.join("; ")
            ))
        })?;
    let filter = Compiler::default()
        .with_funs(funs)
        .compile(modules)
        .map_err(|errors| {
            let names: Vec<String> = errors
                .iter()
                .flat_map(|(_, undefined)| {
                    undefined
                        .iter()
                        .map(|(name, kind)| format!("{} `{name}`", kind.as_str()))
                })
                .collect();
            invalid(format!("`query` uses an undefined {}", names.join(", ")))
        })?;
    let ctx = Ctx::<data::JustLut<Val>>::new(&filter.lut, Vars::new([]));
    let mut results = Vec::new();
    let mut truncated = false;
    for item in filter.id.run((ctx, input)).map(unwrap_valr) {
        if results.len() >= limit {
            truncated = true;
            break;
        }
        let value = item.map_err(|error| invalid(format!("the jq program failed: {error}")))?;
        results.push(to_json(&value));
        tracker.advance(1)?;
    }
    Ok(Run { results, truncated })
}

fn render(value: &Value, raw: bool, compact: bool) -> String {
    match value {
        Value::String(text) if raw => text.clone(),
        other if compact => other.to_string(),
        other => serde_json::to_string_pretty(other).unwrap_or_else(|_| other.to_string()),
    }
}

fn jq(args: &Args) -> Result<Output> {
    let input = document(args.str("text")?, args.str("format")?)?;
    let code = args.str("query")?.to_owned();
    let limit = args.usize("limit")?;
    let tracker = Tracker::new(limit as u64, "results");
    let run = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(STACK)
            .spawn_scoped(scope, || evaluate(&code, input, limit, &tracker))
            .context("failed to start the jq evaluator")?
            .join()
            .map_err(|_| anyhow::anyhow!("the jq program crashed the evaluator"))?
    })?;
    let raw = args.bool("raw");
    let compact = args.bool("compact");
    let text = run
        .results
        .iter()
        .map(|value| render(value, raw, compact))
        .collect::<Vec<_>>()
        .join("\n");
    let mut facts = json!({ "count": run.results.len() });
    if let Some(object) = facts.as_object_mut() {
        if run.truncated {
            drop(object.insert("truncated".to_owned(), json!(true)));
            drop(object.insert(
                "note".to_owned(),
                json!(format!(
                    "stopped after {limit} results; raise `limit` to get more"
                )),
            ));
        }
        if !args.has("output") {
            drop(object.insert("results".to_owned(), Value::Array(run.results)));
        }
    }
    emit(args, text, "query", "json", facts)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn run(args: Value) -> Result<Output> {
        crate::tools::data::run_tool("jq", args)
    }

    #[test]
    fn filters_sorts_and_projects_rows() {
        let rows = json!([
            { "name": "Ada", "age": 36, "city": "London" },
            { "name": "Alan", "age": 41, "city": "Wilmslow" },
            { "name": "Grace", "age": 85, "city": "New York" }
        ]);
        let output = run(json!({
            "text": rows.to_string(),
            "query": "map(select(.age > 40)) | sort_by(-.age) | map({name, city})",
            "compact": true,
        }))
        .unwrap();
        assert_eq!(
            output.data["results"],
            json!([[{ "name": "Grace", "city": "New York" }, { "name": "Alan", "city": "Wilmslow" }]])
        );
        assert_eq!(output.data["count"], 1);
        let names =
            run(json!({ "text": rows.to_string(), "query": ".[].name", "raw": true })).unwrap();
        assert_eq!(names.text, "Ada\nAlan\nGrace");
    }

    #[test]
    fn reads_yaml_toml_and_json_lines() {
        let yaml =
            run(json!({ "text": "joined: 2024-01-03\nport: 80", "query": ".port + 1" })).unwrap();
        assert_eq!(yaml.data["results"], json!([81]));
        let toml = run(
            json!({ "text": "[server]\nport = 8080\n", "query": ".server.port", "format": "toml" }),
        )
        .unwrap();
        assert_eq!(toml.data["results"], json!([8080]));
        let lines =
            run(json!({ "text": "{\"a\":1}\n{\"a\":2}\n", "query": "map(.a) | add" })).unwrap();
        assert_eq!(lines.data["results"], json!([3]));
    }

    #[test]
    fn writes_results_to_a_file_and_limits_them() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("out.json");
        let written = run(
            json!({ "text": "[1,2,3]", "query": ".[]", "output": target.display().to_string() }),
        )
        .unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "1\n2\n3\n");
        assert!(written.data.get("results").is_none());
        let limited = run(json!({ "text": "null", "query": "range(10)", "limit": 3 })).unwrap();
        assert_eq!(limited.data["results"], json!([0, 1, 2]));
        assert_eq!(limited.data["truncated"], true);
    }

    #[test]
    fn explains_bad_programs() {
        let syntax = run(json!({ "text": "{}", "query": ".a | (" })).unwrap_err();
        assert!(syntax.downcast_ref::<crate::spec::Invalid>().is_some());
        assert!(
            syntax.to_string().contains("not a valid jq program"),
            "{syntax}"
        );
        let unknown = run(json!({ "text": "{}", "query": "nosuchfilter" })).unwrap_err();
        assert!(unknown.to_string().contains("`nosuchfilter`"), "{unknown}");
        let failed = run(json!({ "text": "{\"a\":1}", "query": ".a[0]" })).unwrap_err();
        assert!(failed.to_string().contains("jq program failed"), "{failed}");
    }
}
