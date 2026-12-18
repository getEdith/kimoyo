use std::io::BufReader;
use std::net::TcpStream;

use anyhow::Result;
use serde_json::{Value, json};

use super::http::{Request, Response};
use super::job::{Jobs, Target};
use super::page::{concat, esc, icon, label, title};
use super::save::{self, REVEAL_LABEL, Saved};
use super::store::{self, KEEP_DAYS, Record, SIZE_CAPS, Settings, State, Stored};
use crate::output::human_bytes;
use crate::registry;
use crate::spec;

const ICON_PIN: &str = "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"m12 3 2.7 5.6 6.1.8-4.5 4.2 1.1 6.1L12 16.8l-5.4 2.9 1.1-6.1-4.5-4.2 6.1-.8z\"/></svg>";
const ICON_AGAIN: &str = "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"M20 12a8 8 0 1 1-2.3-5.6L20 9\"/><path d=\"M20 4v5h-5\"/></svg>";
const ICON_FOLDER: &str = "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z\"/></svg>";
const ICON_TRASH: &str = "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3\"/></svg>";
const ICON_STOP: &str = "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><rect x=\"6\" y=\"6\" width=\"12\" height=\"12\" rx=\"2\"/></svg>";
const NAMES_SHOWN: usize = 2;
const SNIPPET_MAX: usize = 90;

pub struct Filter {
    pub state: String,
    pub query: String,
    pub tool: String,
}

impl Filter {
    pub fn from_request(request: &Request) -> Self {
        let get = |name: &str| request.param(name).unwrap_or_default().trim().to_owned();
        Self {
            state: get("state"),
            query: get("q"),
            tool: get("tool"),
        }
    }

    fn matches(&self, record: &Record) -> bool {
        let state = match self.state.as_str() {
            "running" => record.state == State::Running,
            "done" => record.state == State::Done,
            "failed" => matches!(
                record.state,
                State::Failed | State::Cancelled | State::Interrupted
            ),
            "pinned" => record.pinned,
            _ => true,
        };
        let tool = self.tool.is_empty() || record.tool == self.tool;
        let query = self.query.to_lowercase();
        let text = query.is_empty()
            || record.tool.contains(&query)
            || title(&record.tool).to_lowercase().contains(&query)
            || record
                .inputs
                .iter()
                .chain(&record.outputs)
                .any(|file| file.name.to_lowercase().contains(&query));
        state && tool && text
    }

    fn href(&self, state: &str) -> String {
        let mut pairs = Vec::new();
        if !state.is_empty() {
            pairs.push(format!("state={state}"));
        }
        if !self.tool.is_empty() {
            pairs.push(format!("tool={}", esc(&self.tool)));
        }
        if !self.query.is_empty() {
            pairs.push(format!(
                "q={}",
                url::form_urlencoded::byte_serialize(self.query.as_bytes()).collect::<String>()
            ));
        }
        if pairs.is_empty() {
            "/jobs".to_owned()
        } else {
            format!("/jobs?{}", pairs.join("&amp;"))
        }
    }
}

fn shown_path(path: &std::path::Path) -> String {
    dirs::home_dir()
        .and_then(|home| {
            path.strip_prefix(home)
                .ok()
                .map(std::path::Path::to_path_buf)
        })
        .map_or_else(
            || path.display().to_string(),
            |inner| format!("~{}{}", std::path::MAIN_SEPARATOR, inner.display()),
        )
}

fn zoned(ms: u64) -> Option<jiff::ZonedDateTime> {
    let stamp = jiff::Timestamp::from_millisecond(i64::try_from(ms).ok()?).ok()?;
    Some(stamp.to_zoned_datetime(jiff::tz::TimeZone::system()))
}

fn day_label(ms: u64) -> String {
    let (Some(when), today) = (zoned(ms), jiff::ZonedDateTime::now().date()) else {
        return "Earlier".to_owned();
    };
    let date = when.date();
    if date == today {
        "Today".to_owned()
    } else if today.yesterday().is_ok_and(|yesterday| yesterday == date) {
        "Yesterday".to_owned()
    } else if date.year() == today.year() {
        when.strftime("%A, %-d %B").to_string()
    } else {
        when.strftime("%-d %B %Y").to_string()
    }
}

fn clock(ms: u64) -> String {
    zoned(ms).map_or_else(String::new, |when| when.strftime("%H:%M").to_string())
}

fn full_time(ms: u64) -> String {
    zoned(ms).map_or_else(String::new, |when| {
        when.strftime("%-d %B %Y at %H:%M:%S").to_string()
    })
}

fn took(ms: u64) -> String {
    if ms < 1000 {
        return format!("{ms} ms");
    }
    let seconds = ms / 1000;
    if seconds < 60 {
        return format!("{:.1}s", ms as f64 / 1000.0);
    }
    let (hours, minutes, rest) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m {rest}s")
    }
}

fn names(files: &[Stored]) -> String {
    let shown: Vec<&str> = files
        .iter()
        .take(NAMES_SHOWN)
        .map(|file| file.name.as_str())
        .collect();
    let mut text = shown.join(", ");
    if files.len() > NAMES_SHOWN {
        text.push_str(&format!(" and {} more", files.len() - NAMES_SHOWN));
    }
    text
}

fn snippet(text: &str) -> String {
    let line = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("");
    let mut cut: String = line.chars().take(SNIPPET_MAX).collect();
    if line.chars().count() > SNIPPET_MAX {
        cut.push('\u{2026}');
    }
    cut
}

fn summary(record: &Record) -> String {
    let inputs = names(&record.inputs);
    let outputs = names(&record.outputs);
    match (inputs.is_empty(), outputs.is_empty()) {
        (false, false) => format!(
            "{} <span class=\"arrow\">\u{2192}</span> {}",
            esc(&inputs),
            esc(&outputs)
        ),
        (false, true) if record.text.trim().is_empty() => esc(&inputs),
        (false, true) => format!(
            "{} <span class=\"arrow\">\u{2192}</span> {}",
            esc(&inputs),
            esc(&snippet(&record.text))
        ),
        (true, false) => esc(&outputs),
        (true, true) => esc(&snippet(&record.text)),
    }
}

fn category(record: &Record) -> &'static str {
    registry::find(&record.tool).map_or("utilities", |found| found.tool.category.slug())
}

fn thumb(record: &Record) -> String {
    let base = format!("/api/jobs/{}", esc(&record.id));
    let picture = record
        .outputs
        .iter()
        .enumerate()
        .find_map(
            |(index, file)| match (file.view.as_deref(), &file.preview) {
                (Some("image"), _) => Some(format!("{base}/outputs/{index}")),
                (_, Some(_)) => Some(format!("{base}/outputs/{index}/preview")),
                _ => None,
            },
        )
        .or_else(|| {
            record
                .inputs
                .iter()
                .position(|file| file.view.as_deref() == Some("image"))
                .filter(|_| record.state == State::Done)
                .map(|index| format!("{base}/inputs/{index}"))
        });
    picture.map_or_else(
        || icon(category(record), false),
        |source| format!("<img src=\"{source}\" alt=\"\" loading=\"lazy\" decoding=\"async\">"),
    )
}

fn share(jobs: &Jobs, record: &Record) -> Option<(Option<f64>, String)> {
    if record.state != State::Running {
        return None;
    }
    let progress = jobs.progress(&record.id);
    let fraction = progress.as_ref().and_then(|progress| {
        progress
            .total
            .filter(|total| *total > 0.0)
            .map(|total| (progress.done / total).clamp(0.0, 1.0))
    });
    let message = progress
        .and_then(|progress| progress.message)
        .unwrap_or_else(|| "Working on it".to_owned());
    Some((fraction, message))
}

fn pill(jobs: &Jobs, record: &Record) -> String {
    match share(jobs, record) {
        Some((fraction, message)) => {
            let percent = fraction.map(|share| (share * 100.0).floor());
            format!(
                "<span class=\"pill running\" title=\"{}\"><i></i>{}</span>",
                esc(&message),
                percent.map_or_else(|| "Running".to_owned(), |percent| format!("{percent:.0}%"))
            )
        }
        None => format!(
            "<span class=\"pill {}\">{}</span>",
            record.state.label(),
            record.state.shown()
        ),
    }
}

fn row(jobs: &Jobs, record: &Record) -> String {
    let id = esc(&record.id);
    let running = record.state == State::Running;
    let again = if running {
        format!(
            "<button type=\"button\" class=\"icon-button\" data-job-cancel=\"{id}\" title=\"Stop\" aria-label=\"Stop\">{ICON_STOP}</button>"
        )
    } else {
        format!(
            "<a class=\"icon-button\" href=\"/{}?job={id}\" title=\"Open in the tool to run again\" aria-label=\"Run again\">{ICON_AGAIN}</a>",
            esc(&record.tool)
        )
    };
    format!(
        "<li class=\"job-row{pinned_class}\" data-job=\"{id}\" data-state=\"{state}\">\
         <a class=\"job-main\" href=\"/jobs/{id}\"><span class=\"job-thumb c-{category}\">{thumb}</span>\
         <span class=\"job-text\"><strong>{tool}</strong><span class=\"job-files\">{summary}</span></span></a>\
         {pill}<span class=\"job-when\" title=\"{full}\">{clock}</span><span class=\"job-size\">{size}</span>\
         <span class=\"job-actions\">\
         <button type=\"button\" class=\"icon-button pin\" data-job-pin=\"{id}\" aria-pressed=\"{pinned}\" title=\"{pin_title}\" aria-label=\"{pin_title}\">{ICON_PIN}</button>\
         {again}\
         <button type=\"button\" class=\"icon-button\" data-job-reveal=\"{id}\" title=\"{REVEAL_LABEL}\" aria-label=\"{REVEAL_LABEL}\">{ICON_FOLDER}</button>\
         <button type=\"button\" class=\"icon-button danger\" data-job-delete=\"{id}\" title=\"Delete\" aria-label=\"Delete\">{ICON_TRASH}</button>\
         </span></li>",
        pinned_class = if record.pinned { " pinned" } else { "" },
        state = record.state.label(),
        category = category(record),
        thumb = thumb(record),
        tool = esc(&title(&record.tool)),
        summary = summary(record),
        pill = pill(jobs, record),
        full = esc(&full_time(record.created)),
        clock = esc(&clock(record.created)),
        size = human_bytes(record.bytes),
        pinned = record.pinned,
        pin_title = if record.pinned {
            "Unpin: let cleanup delete it"
        } else {
            "Pin: keep it forever"
        },
    )
}

fn options(values: &[u32], current: u32, show: impl Fn(u32) -> String) -> String {
    concat(values, |value| {
        format!(
            "<option value=\"{value}\"{}>{}</option>",
            if *value == current { " selected" } else { "" },
            esc(&show(*value))
        )
    })
}

fn keep_label(days: u32) -> String {
    match days {
        0 => "Never".to_owned(),
        1 => "1 day".to_owned(),
        7 => "1 week".to_owned(),
        30 => "30 days".to_owned(),
        90 => "90 days".to_owned(),
        365 => "1 year".to_owned(),
        other => format!("{other} days"),
    }
}

fn cap_label(gb: u32) -> String {
    if gb == 0 {
        "No limit".to_owned()
    } else {
        format!("{gb} GB")
    }
}

fn retention(settings: Settings) -> String {
    format!(
        "<form class=\"retention\" data-retention>\
         <label><span>Delete jobs after</span><select name=\"keep_days\">{keep}</select></label>\
         <label><span>Keep storage under</span><select name=\"max_gb\">{cap}</select></label>\
         <button type=\"button\" class=\"btn small\" data-clean>Clean up now</button></form>",
        keep = options(KEEP_DAYS, settings.keep_days, keep_label),
        cap = options(SIZE_CAPS, settings.max_gb, cap_label),
    )
}

pub fn list(jobs: &Jobs, filter: &Filter) -> String {
    let records = jobs.list();
    let settings = jobs.store().settings();
    let total: u64 = records.iter().map(|record| record.bytes).sum();
    let count = |wanted: &str| {
        records
            .iter()
            .filter(|record| {
                Filter {
                    state: wanted.to_owned(),
                    query: filter.query.clone(),
                    tool: filter.tool.clone(),
                }
                .matches(record)
            })
            .count()
    };
    let chips = concat(
        [
            ("", "All"),
            ("running", "Running"),
            ("done", "Done"),
            ("failed", "Failed"),
            ("pinned", "Pinned"),
        ],
        |(state, name)| {
            format!(
                "<a class=\"chip\" href=\"{}\"{}>{name} <span>{}</span></a>",
                filter.href(state),
                if filter.state == state {
                    " aria-current=\"page\""
                } else {
                    ""
                },
                count(state)
            )
        },
    );
    let shown: Vec<&Record> = records
        .iter()
        .filter(|record| filter.matches(record))
        .collect();
    let mut body = String::new();
    let mut current_day = String::new();
    for record in &shown {
        let day = day_label(record.created);
        if day != current_day {
            if !current_day.is_empty() {
                body.push_str("</ol>");
            }
            body.push_str(&format!(
                "<h2 class=\"day\">{}</h2><ol class=\"job-list\">",
                esc(&day)
            ));
            current_day = day;
        }
        body.push_str(&row(jobs, record));
    }
    if !current_day.is_empty() {
        body.push_str("</ol>");
    }
    if shown.is_empty() {
        body = if records.is_empty() {
            "<div class=\"jobs-empty\"><strong>No jobs yet</strong><p>Open any tool and run it. The files you add and the files it makes are kept here, so you can find them, open them again or run the job again later.</p><a class=\"btn cta\" href=\"/\">Browse tools</a></div>".to_owned()
        } else {
            "<p class=\"empty\">No jobs match.</p>".to_owned()
        };
    }
    let tool_note = if filter.tool.is_empty() {
        String::new()
    } else {
        format!(
            "<p class=\"filter-note\">Showing jobs of <a href=\"/{tool}\">{}</a> \u{b7} <a href=\"/jobs\">Show all</a></p>",
            esc(&title(&filter.tool)),
            tool = esc(&filter.tool)
        )
    };
    let running = records.iter().any(|record| record.state == State::Running);
    let finished = records.iter().filter(|record| record.removable()).count();
    format!(
        "<section class=\"jobs-page\" data-jobs-page{poll}>\
         <header class=\"page-head\"><div><h1>Jobs</h1>\
         <p>Every run keeps the files you added and the files it made, on this computer.</p></div>\
         <div class=\"page-actions\"><button type=\"button\" class=\"btn\" data-store-reveal>{ICON_FOLDER}{REVEAL_LABEL}</button>\
         <button type=\"button\" class=\"btn ghost\" data-clear=\"all\"{clear_hidden}>Delete all</button></div></header>\
         <div class=\"storage\"><div class=\"stats\">\
         <div class=\"stat\"><strong>{jobs_count}</strong><span>{jobs_word}</span></div>\
         <div class=\"stat\"><strong>{size}</strong><span>on disk</span></div>\
         <div class=\"stat\"><strong>{pinned}</strong><span>pinned</span></div></div>\
         {retention}<p class=\"storage-note\">Pinned and running jobs are never deleted automatically. Stored in <code>{root}</code></p></div>\
         <div class=\"jobs-toolbar\"><nav class=\"chips\" aria-label=\"Filter jobs\">{chips}</nav>\
         <form class=\"search jobs-search\" action=\"/jobs\" role=\"search\">\
         <input type=\"hidden\" name=\"state\" value=\"{state}\"><input type=\"hidden\" name=\"tool\" value=\"{tool}\">\
         <input name=\"q\" type=\"search\" value=\"{query}\" placeholder=\"Find by tool or file name\" autocomplete=\"off\" spellcheck=\"false\" aria-label=\"Find jobs\"></form></div>\
         {tool_note}<div class=\"job-groups\" data-job-groups>{body}</div></section>",
        poll = if running { " data-poll" } else { "" },
        clear_hidden = if finished == 0 { " hidden" } else { "" },
        jobs_count = records.len(),
        jobs_word = if records.len() == 1 { "job" } else { "jobs" },
        size = human_bytes(total),
        pinned = records.iter().filter(|record| record.pinned).count(),
        retention = retention(settings),
        root = esc(&shown_path(&jobs.store().jobs())),
        state = esc(&filter.state),
        tool = esc(&filter.tool),
        query = esc(&filter.query),
    )
}

fn file_list(record: &Record, files: &[Stored], kind: &str) -> String {
    let base = format!("/api/jobs/{}/{kind}", esc(&record.id));
    concat(files.iter().enumerate(), |(index, file)| {
        let picture = match (file.view.as_deref(), &file.preview) {
            (Some("image"), _) => Some(format!("{base}/{index}")),
            (_, Some(_)) => Some(format!("{base}/{index}/preview")),
            _ => None,
        };
        let inner = picture.map_or_else(
            || {
                esc(&std::path::Path::new(&file.name)
                    .extension()
                    .map(|ext| ext.to_string_lossy().chars().take(5).collect())
                    .unwrap_or_else(|| "file".to_owned()))
            },
            |source| format!("<img src=\"{source}\" alt=\"\" loading=\"lazy\">"),
        );
        let target = if kind == "inputs" { "input" } else { "output" };
        format!(
            "<div class=\"out\"><a class=\"thumb\" href=\"{base}/{index}\" target=\"_blank\" rel=\"noopener\">{inner}</a>\
             <div class=\"meta\"><strong>{name}</strong><small>{size}{field}</small></div>\
             <button type=\"button\" class=\"btn ghost\" data-job-reveal=\"{id}\" data-{target}=\"{index}\">{REVEAL_LABEL}</button>\
             <a class=\"btn\" href=\"{base}/{index}\" download=\"{name}\">Download</a></div>",
            name = esc(&file.name),
            size = human_bytes(file.size),
            field = file
                .field
                .as_deref()
                .filter(|field| !field.starts_with('/') && *field != "input")
                .map(|field| format!(" \u{b7} {}", esc(&label(field))))
                .unwrap_or_default(),
            id = esc(&record.id),
        )
    })
}

fn settings_used(record: &Record) -> String {
    let Some(form) = record.form.as_object() else {
        return String::new();
    };
    let rows = concat(
        form.iter().filter(|(_, value)| !value.is_null()),
        |(key, value)| {
            let shown = match value {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            format!(
                "<div class=\"kv-row\"><dt>{}</dt><dd>{}</dd></div>",
                esc(&label(key)),
                esc(&shown)
            )
        },
    );
    if rows.is_empty() {
        "<p class=\"faint\">Default settings.</p>".to_owned()
    } else {
        format!("<dl class=\"kv\">{rows}</dl>")
    }
}

pub fn detail(jobs: &Jobs, record: &Record) -> String {
    let id = esc(&record.id);
    let now = store::now_ms();
    let state = match share(jobs, record) {
        Some((fraction, message)) => format!(
            "<div class=\"job-progress\"><div class=\"bar\"{width}><i></i></div><p><span>{message}</span><span>{elapsed}</span></p></div>",
            width = fraction.map_or_else(
                || " data-indeterminate".to_owned(),
                |share| format!(" style=\"--done: {:.1}%\"", share * 100.0)
            ),
            message = esc(&message),
            elapsed = took(record.elapsed_ms(now)),
        ),
        None => record
            .error
            .as_deref()
            .map(|error| format!("<p class=\"callout bad\">{}</p>", esc(error)))
            .unwrap_or_default(),
    };
    let result = if record.state == State::Done {
        let value = jobs.describe(record, true);
        let html = value
            .get("html")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        format!(
            "<section class=\"job-section\"><h2>Result</h2><div class=\"job-result\" data-job-result=\"{id}\">{html}</div></section>"
        )
    } else {
        String::new()
    };
    let inputs = if record.inputs.is_empty() {
        String::new()
    } else {
        format!(
            "<section class=\"job-section\"><h2>Files you added</h2><div class=\"outs\">{}</div></section>",
            file_list(record, &record.inputs, "inputs")
        )
    };
    let running = record.state == State::Running;
    let primary = if running {
        format!(
            "<button type=\"button\" class=\"btn\" data-job-cancel=\"{id}\">{ICON_STOP}Stop</button>"
        )
    } else {
        format!(
            "<a class=\"btn cta\" href=\"/{tool}?job={id}\">{ICON_AGAIN}Open in tool</a>",
            tool = esc(&record.tool)
        )
    };
    format!(
        "<section class=\"job-page\" data-job-page=\"{id}\"{poll}>\
         <a class=\"back\" href=\"/jobs\">\u{2190} All jobs</a>\
         <header class=\"job-head\"><span class=\"c-{category}\">{icon}</span>\
         <div class=\"job-title\"><h1>{tool_title}</h1><p>{pill}<span title=\"{full}\">{day}, {clock}</span>\
         <span>{took}</span><span>{size}</span></p></div>\
         <div class=\"page-actions\">\
         <button type=\"button\" class=\"btn ghost pin\" data-job-pin=\"{id}\" aria-pressed=\"{pinned}\">{ICON_PIN}{pin_label}</button>\
         <button type=\"button\" class=\"btn ghost\" data-job-reveal=\"{id}\">{ICON_FOLDER}{REVEAL_LABEL}</button>\
         <button type=\"button\" class=\"btn ghost danger\" data-job-delete=\"{id}\" data-then=\"/jobs\">{ICON_TRASH}Delete</button>\
         {primary}</div></header>\
         {state}{result}{inputs}\
         <section class=\"job-section\"><h2>Settings</h2>{settings}</section>{viewer}</section>",
        poll = if running { " data-poll" } else { "" },
        category = category(record),
        icon = icon(category(record), false),
        tool_title = esc(&title(&record.tool)),
        pill = pill(jobs, record),
        full = esc(&full_time(record.created)),
        day = esc(&day_label(record.created)),
        clock = esc(&clock(record.created)),
        took = if running {
            String::new()
        } else {
            format!("took {}", took(record.elapsed_ms(now)))
        },
        size = human_bytes(record.bytes),
        pinned = record.pinned,
        pin_label = if record.pinned { "Pinned" } else { "Pin" },
        settings = settings_used(record),
        viewer = super::page::VIEWER,
    )
}

pub fn missing() -> String {
    "<section class=\"hero\"><h1>No such job</h1><p>It may have been deleted or cleaned up. <a href=\"/jobs\">See every job</a></p></section>"
        .to_owned()
}

pub fn listing(jobs: &Jobs, request: &Request) -> Value {
    let filter = Filter::from_request(request);
    let records = jobs.list();
    let listed: Vec<Value> = records
        .iter()
        .filter(|record| filter.matches(record))
        .map(|record| jobs.describe(record, false))
        .collect();
    json!({
        "jobs": listed,
        "running": records.iter().filter(|record| record.state == State::Running).count(),
        "bytes": records.iter().map(|record| record.bytes).sum::<u64>(),
        "folder": jobs.store().jobs().display().to_string(),
        "settings": jobs.store().settings(),
    })
}

pub fn clear(
    jobs: &Jobs,
    request: &Request,
    reader: &mut BufReader<TcpStream>,
) -> Result<Response> {
    let body = super::read_json(request, reader)?;
    let failed_only = match body.get("scope").and_then(Value::as_str) {
        Some("failed") => true,
        Some("all") => false,
        _ => return Err(spec::invalid("`scope` must be `failed` or `all`")),
    };
    let cleaned = jobs.clear(failed_only)?;
    Ok(Response::json(
        200,
        &json!({ "removed": cleaned.removed, "freed": cleaned.freed }),
    ))
}

pub fn update_settings(
    jobs: &Jobs,
    request: &Request,
    reader: &mut BufReader<TcpStream>,
) -> Result<Response> {
    let body = super::read_json(request, reader)?;
    let current = jobs.store().settings();
    let number = |key: &str, fallback: u32| -> Result<u32> {
        body.get(key).map_or(Ok(fallback), |value| {
            value
                .as_u64()
                .and_then(|value| u32::try_from(value).ok())
                .ok_or_else(|| spec::invalid(format!("`{key}` must be a whole number")))
        })
    };
    let settings = jobs.store().set_settings(Settings {
        keep_days: number("keep_days", current.keep_days)?,
        max_gb: number("max_gb", current.max_gb)?,
    })?;
    let cleaned = jobs.clean();
    Ok(Response::json(
        200,
        &json!({ "settings": settings, "removed": cleaned.removed, "freed": cleaned.freed }),
    ))
}

fn indexes(body: &serde_json::Map<String, Value>) -> Result<Vec<usize>> {
    body.get("outputs")
        .and_then(Value::as_array)
        .ok_or_else(|| spec::invalid("`outputs` must list output numbers"))?
        .iter()
        .map(|value| {
            value
                .as_u64()
                .and_then(|value| usize::try_from(value).ok())
                .ok_or_else(|| spec::invalid("`outputs` must list output numbers"))
        })
        .collect()
}

fn target(body: &serde_json::Map<String, Value>) -> Target {
    let index = |key: &str| {
        body.get(key)
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
    };
    if let Some(index) = index("output") {
        Target::Output(index)
    } else if let Some(index) = index("input") {
        Target::Input(index)
    } else {
        Target::Folder
    }
}

fn outputs(jobs: &Jobs, id: &str, wanted: &[usize]) -> Result<Vec<(std::path::PathBuf, String)>> {
    let record = jobs.load(id).ok_or_else(|| spec::invalid("no such job"))?;
    wanted
        .iter()
        .map(|index| {
            record
                .outputs
                .get(*index)
                .map(|output| (jobs.store().resolve(id, output), output.name.clone()))
                .ok_or_else(|| spec::invalid(format!("the job has no output {index}")))
        })
        .collect()
}

fn post(
    jobs: &Jobs,
    saved: &Saved,
    id: &str,
    action: &str,
    request: &Request,
    reader: &mut BufReader<TcpStream>,
) -> Result<Response> {
    let body = super::read_json(request, reader)?;
    match action {
        "cancel" => Ok(Response::json(
            200,
            &json!({ "cancelled": jobs.cancel(id) }),
        )),
        "pin" => {
            let pinned = body
                .get("pinned")
                .and_then(Value::as_bool)
                .ok_or_else(|| spec::invalid("`pinned` must be true or false"))?;
            let record = jobs
                .pin(id, pinned)?
                .ok_or_else(|| spec::invalid("no such job"))?;
            Ok(Response::json(200, &json!({ "pinned": record.pinned })))
        }
        "reveal" => {
            let path = jobs
                .path(id, &target(&body))
                .ok_or_else(|| spec::invalid("no such file in this job"))?;
            save::show(&path)?;
            Ok(Response::json(200, &json!({ "revealed": true })))
        }
        "save" => {
            let mut written = Vec::new();
            for (path, name) in outputs(jobs, id, &indexes(&body)?)? {
                let target = save::save_file(saved, &path, &name)?;
                written.push(json!({
                    "path": target.display().to_string(),
                    "name": target.file_name().map(|name| name.to_string_lossy().into_owned()),
                }));
            }
            Ok(Response::json(200, &json!({ "saved": written })))
        }
        "copy" => {
            let picked = outputs(jobs, id, &indexes(&body)?)?;
            let paths: Vec<std::path::PathBuf> =
                picked.iter().map(|(path, _)| path.clone()).collect();
            super::copy::put_on_clipboard(&paths)?;
            let names: Vec<&str> = picked.iter().map(|(_, name)| name.as_str()).collect();
            Ok(Response::json(200, &json!({ "copied": names })))
        }
        _ => Err(spec::invalid("no such action")),
    }
}

pub fn api(
    jobs: &Jobs,
    saved: &Saved,
    method: &str,
    rest: &str,
    request: &Request,
    reader: &mut BufReader<TcpStream>,
) -> Response {
    let parts: Vec<&str> = rest.split('/').collect();
    let Some(&id) = parts.first().filter(|id| store::valid_id(id)) else {
        return Response::error(404, "no such job");
    };
    let index = |raw: &str| raw.parse::<usize>().ok();
    match (method, &parts[1..]) {
        ("GET", []) => jobs.load(id).map_or_else(
            || Response::error(404, "no such job; it may have been deleted or cleaned up"),
            |record| Response::json(200, &jobs.describe(&record, true)),
        ),
        ("DELETE", []) => match jobs.delete(id) {
            Ok(removed) => Response::json(200, &json!({ "removed": removed })),
            Err(error) => super::failure(&error),
        },
        ("GET", ["inputs", raw]) => index(raw).map_or_else(
            || Response::error(404, "no such file"),
            |index| jobs.file(id, &Target::Input(index), false, request),
        ),
        ("GET", ["outputs", raw]) => index(raw).map_or_else(
            || Response::error(404, "no such file"),
            |index| jobs.file(id, &Target::Output(index), false, request),
        ),
        ("GET", ["outputs", raw, "preview"]) => index(raw).map_or_else(
            || Response::error(404, "no such file"),
            |index| jobs.file(id, &Target::Output(index), true, request),
        ),
        ("POST", [action]) => post(jobs, saved, id, action, request, reader)
            .unwrap_or_else(|error| super::failure(&error)),
        _ => Response::error(404, "no such endpoint"),
    }
}
