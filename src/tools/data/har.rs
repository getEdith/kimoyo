use std::collections::BTreeMap;
use std::fmt::Write as _;

use anyhow::Result;
use serde_json::{Value, json};

use super::json::parse_json;
use super::{DATA_MAX, invalid};
use crate::output::{Output, human_bytes};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, int, text};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "har-summary",
            Category::Data,
            "Summarize a browser .har capture: requests, bytes, timing, status codes, slowest and largest requests, by domain and type",
            params![
                text("text", "The HAR file contents (JSON)").pos().len(2, DATA_MAX),
                int("top", "How many slowest, largest and failed requests to list", 1, 1000).default("5"),
            ],
            har_summary,
        )
        .examples(examples![
            example("Summarize a capture", r##"{"text_file":"{har}"}"##).expect("6 requests, 53.4 KB transferred"),
            example("Only the slowest request", r##"{"text_file":"{har}","top":1}"##).expect("310ms  POST 401 https://api.example.com/v1/login"),
        ])
        .aliases(aliases![
            alias("har-analyze", "Analyze a HAR network capture"),
            alias("har-viewer", "Summarize a HAR network capture"),
        ]),
    ]
}

struct Request {
    method: String,
    url: String,
    host: String,
    status: i64,
    kind: &'static str,
    time: f64,
    transfer: u64,
    content: u64,
    wait: Option<f64>,
    start: Option<jiff::Timestamp>,
}

fn number(value: &Value) -> Option<f64> {
    value.as_f64().filter(|number| number.is_finite())
}

fn positive(value: &Value) -> Option<u64> {
    number(value)
        .filter(|number| *number >= 0.0)
        .map(|number| number as u64)
}

fn kind_of(mime: &str, url: &str) -> &'static str {
    let essence = mime
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let path = url.split(['?', '#']).next().unwrap_or_default();
    let ext = |wanted: &[&str]| {
        std::path::Path::new(path)
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| wanted.iter().any(|item| ext.eq_ignore_ascii_case(item)))
    };
    if essence.contains("html") {
        "html"
    } else if essence.contains("css") || ext(&["css"]) {
        "css"
    } else if essence.contains("javascript")
        || essence.contains("ecmascript")
        || ext(&["js", "mjs"])
    {
        "script"
    } else if essence.contains("json") || essence.contains("xml") {
        "data"
    } else if essence.starts_with("image/") {
        "image"
    } else if essence.starts_with("font/")
        || essence.contains("woff")
        || ext(&["woff2", "ttf", "otf"])
    {
        "font"
    } else if essence.starts_with("video/") || essence.starts_with("audio/") {
        "media"
    } else if essence.is_empty() {
        "none"
    } else {
        "other"
    }
}

fn read_request(entry: &Value) -> Request {
    let request = &entry["request"];
    let response = &entry["response"];
    let url = request["url"].as_str().unwrap_or_default().to_owned();
    let host = url::Url::parse(&url)
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_owned))
        .unwrap_or_default();
    let transfer = positive(&response["_transferSize"]).unwrap_or_else(|| {
        positive(&response["headersSize"]).unwrap_or(0)
            + positive(&response["bodySize"]).unwrap_or(0)
    });
    let content = positive(&response["content"]["size"]).unwrap_or(0);
    let mime = response["content"]["mimeType"].as_str().unwrap_or_default();
    Request {
        method: request["method"].as_str().unwrap_or("GET").to_owned(),
        host,
        status: response["status"].as_i64().unwrap_or(0),
        kind: kind_of(mime, &url),
        time: number(&entry["time"])
            .filter(|time| *time >= 0.0)
            .unwrap_or(0.0),
        transfer,
        content,
        wait: number(&entry["timings"]["wait"]).filter(|wait| *wait >= 0.0),
        start: entry["startedDateTime"]
            .as_str()
            .and_then(|stamp| stamp.parse::<jiff::Timestamp>().ok()),
        url,
    }
}

fn millis(value: f64) -> String {
    if value >= 10_000.0 {
        format!("{:.2}s", value / 1000.0)
    } else {
        format!("{}ms", (value * 10.0).round() / 10.0)
    }
}

fn short_url(url: &str) -> String {
    if url.chars().count() <= 100 {
        url.to_owned()
    } else {
        format!("{}...", url.chars().take(97).collect::<String>())
    }
}

fn request_line(request: &Request, lead: &str) -> String {
    format!(
        "  {lead}  {} {} {}",
        request.method,
        request.status,
        short_url(&request.url)
    )
}

fn request_json(request: &Request) -> Value {
    json!({
        "method": request.method,
        "url": request.url,
        "status": request.status,
        "type": request.kind,
        "time_ms": request.time,
        "transfer_bytes": request.transfer,
        "content_bytes": request.content,
    })
}

#[derive(Default)]
struct Bucket {
    count: usize,
    bytes: u64,
}

fn bucket_lines(title: &str, buckets: &BTreeMap<String, Bucket>, out: &mut String) -> Value {
    let mut sorted: Vec<(&String, &Bucket)> = buckets.iter().collect();
    sorted.sort_by(|a, b| {
        b.1.count
            .cmp(&a.1.count)
            .then(b.1.bytes.cmp(&a.1.bytes))
            .then(a.0.cmp(b.0))
    });
    let _ = writeln!(out, "\n{title}");
    let mut items = Vec::new();
    for (name, bucket) in sorted {
        let _ = writeln!(
            out,
            "  {name}: {} request{}, {}",
            bucket.count,
            if bucket.count == 1 { "" } else { "s" },
            human_bytes(bucket.bytes)
        );
        items.push(
            json!({ "name": name, "requests": bucket.count, "transfer_bytes": bucket.bytes }),
        );
    }
    Value::Array(items)
}

fn har_summary(args: &Args) -> Result<Output> {
    let document = parse_json(args.str("text")?)?;
    let Some(entries) = document["log"]["entries"].as_array() else {
        return Err(invalid("not a HAR file: there is no log.entries array"));
    };
    let top = args.usize("top")?;
    let requests: Vec<Request> = entries.iter().map(read_request).collect();
    let creator = &document["log"]["creator"];
    let creator_text = match (creator["name"].as_str(), creator["version"].as_str()) {
        (Some(name), Some(version)) => format!("{name} {version}"),
        (Some(name), None) => name.to_owned(),
        _ => String::new(),
    };
    let pages = document["log"]["pages"].as_array().map_or(0, Vec::len);
    let transfer: u64 = requests.iter().map(|request| request.transfer).sum();
    let content: u64 = requests.iter().map(|request| request.content).sum();
    let first = requests.iter().filter_map(|request| request.start).min();
    let last = requests
        .iter()
        .filter_map(|request| {
            request.start.and_then(|start| {
                start
                    .checked_add(jiff::SignedDuration::from_micros(
                        (request.time * 1000.0) as i64,
                    ))
                    .ok()
            })
        })
        .max();
    let span = match (first, last) {
        (Some(first), Some(last)) => Some(last.duration_since(first).as_secs_f64() * 1000.0),
        _ => None,
    };
    let waits: Vec<f64> = requests.iter().filter_map(|request| request.wait).collect();
    let average_wait = if waits.is_empty() {
        None
    } else {
        Some(waits.iter().sum::<f64>() / waits.len() as f64)
    };
    let mut statuses: BTreeMap<String, usize> = BTreeMap::new();
    let mut domains: BTreeMap<String, Bucket> = BTreeMap::new();
    let mut kinds: BTreeMap<String, Bucket> = BTreeMap::new();
    for request in &requests {
        let class = if request.status <= 0 {
            "failed".to_owned()
        } else {
            format!("{}xx", request.status / 100)
        };
        *statuses.entry(class).or_insert(0) += 1;
        let host = if request.host.is_empty() {
            "(none)".to_owned()
        } else {
            request.host.clone()
        };
        let domain = domains.entry(host).or_default();
        domain.count += 1;
        domain.bytes += request.transfer;
        let kind = kinds.entry(request.kind.to_owned()).or_default();
        kind.count += 1;
        kind.bytes += request.transfer;
    }
    let mut text = format!(
        "{} request{}, {} transferred, {} uncompressed",
        requests.len(),
        if requests.len() == 1 { "" } else { "s" },
        human_bytes(transfer),
        human_bytes(content)
    );
    if let Some(span) = span {
        let _ = write!(
            text,
            ", {} from first request to last response",
            millis(span)
        );
    }
    text.push('\n');
    if !creator_text.is_empty() {
        let _ = writeln!(
            text,
            "Captured by {creator_text}, {pages} page{}",
            if pages == 1 { "" } else { "s" }
        );
    }
    if let Some(average) = average_wait {
        let _ = writeln!(
            text,
            "Average wait (time to first byte): {}",
            millis(average)
        );
    }
    let status_text: Vec<String> = statuses
        .iter()
        .map(|(class, count)| format!("{class}: {count}"))
        .collect();
    let _ = writeln!(text, "Status: {}", status_text.join(", "));
    let by_type = bucket_lines("By type", &kinds, &mut text);
    let by_domain = bucket_lines("By domain", &domains, &mut text);
    let mut order: Vec<&Request> = requests.iter().collect();
    order.sort_by(|a, b| b.time.total_cmp(&a.time));
    let slowest: Vec<&Request> = order.iter().copied().take(top).collect();
    if !slowest.is_empty() {
        let _ = writeln!(text, "\nSlowest");
        for request in &slowest {
            let _ = writeln!(text, "{}", request_line(request, &millis(request.time)));
        }
    }
    order.sort_by_key(|request| std::cmp::Reverse(request.transfer));
    let largest: Vec<&Request> = order
        .iter()
        .copied()
        .filter(|request| request.transfer > 0)
        .take(top)
        .collect();
    if !largest.is_empty() {
        let _ = writeln!(text, "\nLargest");
        for request in &largest {
            let _ = writeln!(
                text,
                "{}",
                request_line(request, &human_bytes(request.transfer))
            );
        }
    }
    let failed: Vec<&Request> = requests
        .iter()
        .filter(|request| request.status <= 0 || request.status >= 400)
        .take(top)
        .collect();
    if !failed.is_empty() {
        let _ = writeln!(text, "\nFailed");
        for request in &failed {
            let label = if request.status <= 0 {
                "blocked".to_owned()
            } else {
                request.status.to_string()
            };
            let _ = writeln!(text, "{}", request_line(request, &label));
        }
    }
    let data = json!({
        "requests": requests.len(),
        "pages": pages,
        "creator": creator_text,
        "transfer_bytes": transfer,
        "content_bytes": content,
        "span_ms": span,
        "average_wait_ms": average_wait,
        "status": statuses,
        "by_type": by_type,
        "by_domain": by_domain,
        "slowest": slowest.iter().map(|request| request_json(request)).collect::<Vec<_>>(),
        "largest": largest.iter().map(|request| request_json(request)).collect::<Vec<_>>(),
        "failed": failed.iter().map(|request| request_json(request)).collect::<Vec<_>>(),
    });
    Ok(Output::with(text.trim_end().to_owned(), data))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: Value) -> Result<Output> {
        crate::tools::data::run_tool("har-summary", args)
    }

    const HAR: &str = r#"{"log":{"version":"1.2","creator":{"name":"WebInspector","version":"537.36"},"pages":[{"id":"page_1"}],"entries":[{"startedDateTime":"2026-12-06T10:00:00.000Z","time":180.5,"request":{"method":"GET","url":"https://example.com/"},"response":{"status":200,"content":{"size":15360,"mimeType":"text/html; charset=utf-8"},"bodySize":5400},"timings":{"wait":100}},{"startedDateTime":"2026-12-06T10:00:00.200Z","time":240,"request":{"method":"GET","url":"https://cdn.example.com/app.js"},"response":{"status":200,"content":{"size":120000,"mimeType":"application/javascript"},"bodySize":40000},"timings":{"wait":150}},{"startedDateTime":"2026-12-06T10:00:00.210Z","time":95.25,"request":{"method":"GET","url":"https://cdn.example.com/logo.png"},"response":{"status":200,"content":{"size":8000,"mimeType":"image/png"},"bodySize":8200},"timings":{"wait":60}},{"startedDateTime":"2026-12-06T10:00:00.220Z","time":45,"request":{"method":"GET","url":"https://example.com/missing.css"},"response":{"status":404,"content":{"size":512,"mimeType":"text/html"},"bodySize":700},"timings":{"wait":40}},{"startedDateTime":"2026-12-06T10:00:00.450Z","time":310,"request":{"method":"POST","url":"https://api.example.com/v1/login"},"response":{"status":401,"content":{"size":60,"mimeType":"application/json"},"bodySize":400},"timings":{"wait":160}},{"startedDateTime":"2026-12-06T10:00:00.500Z","time":0,"request":{"method":"GET","url":"https://tracker.example.net/pixel"},"response":{"status":0,"content":{"size":0,"mimeType":""},"bodySize":-1},"timings":{"wait":-1}}]}}"#;

    #[test]
    fn summarizes_a_capture() {
        let output = run(json!({ "text": HAR, "top": 2 })).unwrap();
        assert_eq!(
            output.text,
            "6 requests, 53.4 KB transferred, 140.6 KB uncompressed, 760ms from first request to last response
Captured by WebInspector 537.36, 1 page
Average wait (time to first byte): 102ms
Status: 2xx: 3, 4xx: 2, failed: 1

By type
  html: 2 requests, 6.0 KB
  script: 1 request, 39.1 KB
  image: 1 request, 8.0 KB
  data: 1 request, 400 B
  none: 1 request, 0 B

By domain
  cdn.example.com: 2 requests, 47.1 KB
  example.com: 2 requests, 6.0 KB
  api.example.com: 1 request, 400 B
  tracker.example.net: 1 request, 0 B

Slowest
  310ms  POST 401 https://api.example.com/v1/login
  240ms  GET 200 https://cdn.example.com/app.js

Largest
  39.1 KB  GET 200 https://cdn.example.com/app.js
  8.0 KB  GET 200 https://cdn.example.com/logo.png

Failed
  404  GET 404 https://example.com/missing.css
  401  POST 401 https://api.example.com/v1/login"
        );
        assert_eq!(output.data["transfer_bytes"], 54700);
        assert_eq!(output.data["content_bytes"], 143932);
        assert_eq!(output.data["span_ms"], 760.0);
        assert_eq!(output.data["status"]["failed"], 1);
        assert_eq!(output.data["slowest"][0]["type"], "data");
    }

    #[test]
    fn handles_odd_captures() {
        let empty = run(json!({ "text": "{\"log\":{\"entries\":[]}}" })).unwrap();
        assert_eq!(
            empty.text,
            "0 requests, 0 B transferred, 0 B uncompressed\nStatus: \n\nBy type\n\nBy domain"
        );
        let sparse = run(json!({ "text": "{\"log\":{\"entries\":[{\"request\":{\"url\":\"data:text/plain,hi\"},\"response\":{\"_transferSize\":12,\"status\":200},\"time\":-1}]}}" })).unwrap();
        assert!(
            sparse
                .text
                .starts_with("1 request, 12 B transferred, 0 B uncompressed\nStatus: 2xx: 1"),
            "{}",
            sparse.text
        );
        assert!(
            sparse.text.contains("(none): 1 request, 12 B"),
            "{}",
            sparse.text
        );
        let not_har = run(json!({ "text": "{\"log\":{}}" })).unwrap_err();
        assert!(not_har.downcast_ref::<crate::spec::Invalid>().is_some());
        assert_eq!(
            not_har.to_string(),
            "not a HAR file: there is no log.entries array"
        );
        let broken = run(json!({ "text": "{\"log\":" })).unwrap_err();
        assert!(broken.downcast_ref::<crate::spec::Invalid>().is_some());
    }
}
