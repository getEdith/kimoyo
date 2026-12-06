use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

use anyhow::{Context, Result};
use regex::Regex;
use serde_json::{Value, json};

use super::{invalid, unsupported};
use crate::output::Output;
use crate::progress::Tracker;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, files, text};
use crate::{aliases, examples, params};

const MAX_FILE: u64 = 256 * 1024 * 1024;
const MAX_FINDINGS: usize = 10_000;

struct Rule {
    kind: &'static str,
    label: &'static str,
    pattern: &'static str,
    group: usize,
}

const RULES: &[Rule] = &[
    Rule {
        kind: "private_key",
        label: "private key block",
        pattern: r"-----BEGIN (?:[A-Z0-9]+ )*PRIVATE KEY(?: BLOCK)?-----",
        group: 0,
    },
    Rule {
        kind: "aws_access_key_id",
        label: "AWS access key ID",
        pattern: r"\b(?:AKIA|ASIA|AGPA|AIDA|AROA|AIPA|ANPA|ANVA)[A-Z0-9]{16}\b",
        group: 0,
    },
    Rule {
        kind: "aws_secret_access_key",
        label: "AWS secret access key",
        pattern: r#"(?i)aws.{0,20}?(?:secret|private).{0,20}?["'=:\s]+([A-Za-z0-9/+=]{40})\b"#,
        group: 1,
    },
    Rule {
        kind: "github_token",
        label: "GitHub token",
        pattern: r"\b(?:gh[pousr]_[A-Za-z0-9]{36,255}|github_pat_[A-Za-z0-9_]{60,255})\b",
        group: 0,
    },
    Rule {
        kind: "gitlab_token",
        label: "GitLab token",
        pattern: r"\bglpat-[A-Za-z0-9_-]{20,}\b",
        group: 0,
    },
    Rule {
        kind: "slack_token",
        label: "Slack token",
        pattern: r"\bxox[abposr]-[A-Za-z0-9-]{10,}\b",
        group: 0,
    },
    Rule {
        kind: "slack_webhook",
        label: "Slack webhook URL",
        pattern: r"https://hooks\.slack\.com/services/[A-Za-z0-9/_-]{20,}",
        group: 0,
    },
    Rule {
        kind: "stripe_key",
        label: "Stripe secret key",
        pattern: r"\b(?:sk|rk)_(?:live|test)_[A-Za-z0-9]{16,}\b",
        group: 0,
    },
    Rule {
        kind: "google_api_key",
        label: "Google API key",
        pattern: r"\bAIza[0-9A-Za-z_-]{35}\b",
        group: 0,
    },
    Rule {
        kind: "anthropic_key",
        label: "Anthropic API key",
        pattern: r"\bsk-ant-[A-Za-z0-9_-]{32,}",
        group: 0,
    },
    Rule {
        kind: "openai_key",
        label: "OpenAI API key",
        pattern: r"\bsk-(?:proj-|svcacct-|admin-)?[A-Za-z0-9_-]{32,}",
        group: 0,
    },
    Rule {
        kind: "npm_token",
        label: "npm token",
        pattern: r"\bnpm_[A-Za-z0-9]{36}\b",
        group: 0,
    },
    Rule {
        kind: "sendgrid_key",
        label: "SendGrid API key",
        pattern: r"\bSG\.[A-Za-z0-9_-]{22}\.[A-Za-z0-9_-]{43}\b",
        group: 0,
    },
    Rule {
        kind: "twilio_key",
        label: "Twilio API key",
        pattern: r"\bSK[0-9a-fA-F]{32}\b",
        group: 0,
    },
    Rule {
        kind: "jwt",
        label: "JSON Web Token",
        pattern: r"\beyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}",
        group: 0,
    },
    Rule {
        kind: "authorization_header",
        label: "Authorization header credentials",
        pattern: r#"(?i)\bauthorization["']?\s*[:=]\s*["']?(?:bearer|basic|token|digest)\s+([A-Za-z0-9._~+/=-]{8,})"#,
        group: 1,
    },
    Rule {
        kind: "url_credentials",
        label: "password inside a URL",
        pattern: r"\b[a-z][a-z0-9+.-]*://[^/\s:@]+:([^/\s:@]{3,})@",
        group: 1,
    },
    Rule {
        kind: "assigned_secret",
        label: "secret assigned to a variable",
        pattern: r#"(?i)\b[A-Z0-9_.-]*(?:password|passwd|pwd|secret|api[_-]?key|apikey|access[_-]?token|auth[_-]?token|refresh[_-]?token|client[_-]?secret|private[_-]?key)["']?\s*[:=]\s*["']?([^\s"',;&<>]{6,})"#,
        group: 1,
    },
];

const SENSITIVE_NAMES: &[&str] = &[
    "authorization",
    "proxy-authorization",
    "cookie",
    "set-cookie",
    "x-api-key",
    "api-key",
    "apikey",
    "api_key",
    "x-auth-token",
    "x-access-token",
    "x-csrf-token",
    "x-xsrf-token",
    "access_token",
    "refresh_token",
    "id_token",
    "token",
    "auth",
    "password",
    "passwd",
    "secret",
    "client_secret",
    "session",
    "sessionid",
    "session_id",
    "sid",
    "sig",
    "signature",
    "private_key",
];

const PLACEHOLDERS: &[&str] = &[
    "changeme",
    "password",
    "example",
    "xxxxxx",
    "your_",
    "your-",
    "<",
    "${",
    "{{",
    "redacted",
    "*****",
    "null",
    "undefined",
    "true",
    "false",
];

fn compiled() -> &'static [(&'static Rule, Regex)] {
    static RULE_SET: OnceLock<Vec<(&'static Rule, Regex)>> = OnceLock::new();
    RULE_SET.get_or_init(|| {
        RULES
            .iter()
            .filter_map(|rule| Regex::new(rule.pattern).ok().map(|regex| (rule, regex)))
            .collect()
    })
}

fn placeholder(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    PLACEHOLDERS.iter().any(|word| lower.contains(word))
        || value
            .chars()
            .all(|c| c == value.chars().next().unwrap_or(c))
}

fn preview(secret: &str) -> String {
    let count = secret.chars().count();
    let shown: String = secret
        .chars()
        .take(if count > 12 { 4 } else { 2 })
        .collect();
    format!("{shown}... ({count} characters)")
}

#[derive(Clone)]
struct Finding {
    file: String,
    line: usize,
    column: usize,
    kind: &'static str,
    label: &'static str,
    secret: String,
    path: Option<String>,
}

impl Finding {
    fn to_json(&self) -> Value {
        let mut item = json!({
            "file": self.file,
            "line": self.line,
            "column": self.column,
            "kind": self.kind,
            "description": self.label,
            "preview": preview(&self.secret),
        });
        if let Some(path) = &self.path {
            item["path"] = json!(path);
        }
        item
    }
}

fn position(text: &str, offset: usize) -> (usize, usize) {
    let before = &text[..offset.min(text.len())];
    let line = before.matches('\n').count() + 1;
    let start = before.rfind('\n').map_or(0, |index| index + 1);
    (line, before[start..].chars().count() + 1)
}

fn scan_text(file: &str, text: &str, found: &mut Vec<Finding>) {
    let mut seen: Vec<(usize, usize)> = Vec::new();
    for (rule, regex) in compiled() {
        for captures in regex.captures_iter(text) {
            let Some(hit) = captures.get(rule.group) else {
                continue;
            };
            if rule.kind == "assigned_secret" && placeholder(hit.as_str()) {
                continue;
            }
            if seen
                .iter()
                .any(|(start, end)| hit.start() < *end && *start < hit.end())
            {
                continue;
            }
            seen.push((hit.start(), hit.end()));
            let (line, column) = position(text, hit.start());
            found.push(Finding {
                file: file.to_owned(),
                line,
                column,
                kind: rule.kind,
                label: rule.label,
                secret: hit.as_str().to_owned(),
                path: None,
            });
        }
    }
}

fn sensitive(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    SENSITIVE_NAMES.contains(&lower.as_str())
        || [
            "password", "secret", "token", "api_key", "apikey", "api-key",
        ]
        .iter()
        .any(|part| lower.contains(part))
}

fn child_path(parent: &str, key: &str) -> String {
    if !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        if parent.is_empty() {
            key.to_owned()
        } else {
            format!("{parent}.{key}")
        }
    } else {
        format!("{parent}[{}]", Value::String(key.to_owned()))
    }
}

struct JsonScan<'a> {
    file: &'a str,
    raw: &'a str,
    cursor: usize,
    found: Vec<Finding>,
}

impl JsonScan<'_> {
    fn locate(&mut self, secret: &str) -> (usize, usize) {
        let encoded = Value::String(secret.to_owned()).to_string();
        let needle = encoded.trim_matches('"').to_owned();
        let after = |from: usize, what: &str| {
            self.raw
                .get(from..)
                .and_then(|rest| rest.find(what))
                .map(|offset| offset + from)
        };
        let found = after(self.cursor, &needle)
            .or_else(|| after(self.cursor, secret))
            .or_else(|| after(0, &needle))
            .or_else(|| after(0, secret));
        match found {
            Some(offset) => {
                self.cursor = offset + 1;
                while !self.raw.is_char_boundary(self.cursor) {
                    self.cursor += 1;
                }
                position(self.raw, offset)
            }
            None => (0, 0),
        }
    }

    fn named(&mut self, path: &str, name: &str, value: &str) {
        if value.trim().is_empty() || placeholder(value) || !sensitive(name) {
            return;
        }
        let kind = match name.to_ascii_lowercase().as_str() {
            "cookie" | "set-cookie" => "cookie",
            "authorization" | "proxy-authorization" => "authorization_header",
            _ => "sensitive_field",
        };
        let label = match kind {
            "cookie" => "cookie value",
            "authorization_header" => "Authorization header credentials",
            _ => "value of a field named like a secret",
        };
        let (line, column) = self.locate(value);
        self.found.push(Finding {
            file: self.file.to_owned(),
            line,
            column,
            kind,
            label,
            secret: value.to_owned(),
            path: Some(path.to_owned()),
        });
    }

    fn string(&mut self, path: &str, value: &str) {
        let mut inner = Vec::new();
        scan_text(self.file, value, &mut inner);
        for finding in inner {
            if self
                .found
                .iter()
                .any(|known| known.secret.contains(&finding.secret))
            {
                continue;
            }
            let (line, column) = self.locate(&finding.secret);
            self.found.push(Finding {
                line,
                column,
                path: Some(path.to_owned()),
                ..finding
            });
        }
    }

    fn walk(&mut self, path: &str, value: &Value) {
        if self.found.len() >= MAX_FINDINGS {
            return;
        }
        match value {
            Value::Object(map) => {
                if let (Some(Value::String(name)), Some(Value::String(inner))) =
                    (map.get("name"), map.get("value"))
                {
                    self.named(&child_path(path, "value"), name, inner);
                }
                for (key, child) in map {
                    let next = child_path(path, key);
                    match child {
                        Value::String(text) if key != "value" || !map.contains_key("name") => {
                            self.named(&next, key, text);
                            self.string(&next, text);
                        }
                        Value::String(text) => self.string(&next, text),
                        other => self.walk(&next, other),
                    }
                }
            }
            Value::Array(items) => {
                for (index, item) in items.iter().enumerate() {
                    let next = format!("{path}[{index}]");
                    match item {
                        Value::String(text) => self.string(&next, text),
                        other => self.walk(&next, other),
                    }
                }
            }
            Value::String(text) => self.string(path, text),
            _ => {}
        }
    }
}

fn scan_source(file: &str, raw: &str) -> (Vec<Finding>, &'static str) {
    let trimmed = raw.trim_start_matches('\u{feff}').trim_start();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
            let format = if value.pointer("/log/entries").is_some() {
                "har"
            } else {
                "json"
            };
            let mut scan = JsonScan {
                file,
                raw,
                cursor: 0,
                found: Vec::new(),
            };
            scan.walk("", &value);
            let mut found = scan.found;
            let mut unique: Vec<Finding> = Vec::new();
            for finding in found.drain(..) {
                if !unique
                    .iter()
                    .any(|known| known.secret == finding.secret && known.path == finding.path)
                {
                    unique.push(finding);
                }
            }
            return (unique, format);
        }
    }
    let mut found = Vec::new();
    scan_text(file, raw, &mut found);
    found.sort_by_key(|finding| (finding.line, finding.column));
    (found, "text")
}

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "secret-scanner",
            Category::Security,
            "Find leaked secrets in text, logs, .env, JSON and HAR files: API keys and tokens (AWS, GitHub, Slack, Stripe, Google, OpenAI, Anthropic, npm), private keys, JWTs, Authorization headers, cookies and passwords, with the file, line, column and JSON path of each; secrets are shown only as a short preview",
            params![
                files("input", "Files to scan, such as .har, .json, .env, .log or source files").len(1, 1_000).pos().optional(),
                text("text", "Text to scan instead of files").len(1, 64 * 1024 * 1024).optional(),
            ],
            secret_scanner,
        )
        .examples(examples![
            example("Scan pasted config", r##"{"text":"DEBUG=true\nGITHUB_TOKEN=ghp_0123456789abcdefghijABCDEFGHIJ012345\n"}"##).expect("github_token"),
            example("Scan a HAR capture", r##"{"input":["{har}"]}"##).expect("files_scanned"),
        ])
        .aliases(aliases![
            alias("secrets-scan", "Scan files for leaked API keys, tokens and passwords"),
            alias("har-secrets", "Find tokens, cookies and passwords in a HAR file"),
            alias("leak-detector", "Detect leaked credentials in text or files"),
        ]),
    ]
}

fn secret_scanner(args: &Args) -> Result<Output> {
    let inputs: Vec<PathBuf> = args.paths("input");
    let pasted = args.opt_str("text");
    if inputs.is_empty() && pasted.is_none() {
        return Err(invalid("give `input` files or `text` to scan"));
    }
    let tracker = Tracker::new(inputs.len() as u64, "files");
    let mut findings = Vec::new();
    let mut formats = BTreeMap::new();
    if let Some(text) = pasted {
        let (found, format) = scan_source("text", text);
        *formats.entry(format).or_insert(0) += 1;
        findings.extend(found);
    }
    for path in &inputs {
        let size = fs::metadata(path)
            .with_context(|| format!("failed to read {}", path.display()))?
            .len();
        if size > MAX_FILE {
            return Err(unsupported(format!(
                "{} is {} MB; scan files up to {} MB",
                path.display(),
                size / 1024 / 1024,
                MAX_FILE / 1024 / 1024
            )));
        }
        let bytes = fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
        let raw = String::from_utf8_lossy(&bytes);
        let (found, format) = scan_source(&path.display().to_string(), &raw);
        *formats.entry(format).or_insert(0) += 1;
        findings.extend(found);
        tracker.advance(1)?;
    }
    let truncated = findings.len() > MAX_FINDINGS;
    findings.truncate(MAX_FINDINGS);
    let mut by_kind: BTreeMap<&str, usize> = BTreeMap::new();
    for finding in &findings {
        *by_kind.entry(finding.kind).or_insert(0) += 1;
    }
    let scanned = inputs.len() + usize::from(pasted.is_some());
    let mut lines = Vec::new();
    for finding in &findings {
        let place = finding
            .path
            .as_ref()
            .map_or_else(String::new, |path| format!(" at {path}"));
        lines.push(format!(
            "{}:{}:{}  {}{place}  {}",
            finding.file,
            finding.line,
            finding.column,
            finding.label,
            preview(&finding.secret)
        ));
    }
    lines.push(if findings.is_empty() {
        format!("No secrets found in {scanned} source(s)")
    } else {
        format!(
            "{} possible secret(s) in {scanned} source(s)",
            findings.len()
        )
    });
    let mut data = json!({
        "count": findings.len(),
        "files_scanned": scanned,
        "formats": formats,
        "by_kind": by_kind,
        "findings": findings.iter().map(Finding::to_json).collect::<Vec<_>>(),
    });
    if truncated {
        data["truncated"] = json!(true);
    }
    Ok(Output::with(lines.join("\n"), data))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::spec::validate;

    fn run(args: Value) -> Result<Output> {
        let tool = tools().into_iter().next().unwrap();
        (tool.run)(&validate(tool.params, args.as_object().cloned().unwrap())?)
    }

    #[test]
    fn finds_tokens_in_text_with_positions() {
        let text = "DEBUG=true\nexport AWS_ACCESS_KEY_ID=AKIAIOSFODNN7EXAMPLE\nurl=https://ann:hunter22@db.example.com/x\npassword = changeme\n-----BEGIN RSA PRIVATE KEY-----\n";
        let output = run(json!({ "text": text })).unwrap();
        let kinds: Vec<&str> = output.data["findings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["kind"].as_str().unwrap())
            .collect();
        assert_eq!(
            kinds,
            ["aws_access_key_id", "url_credentials", "private_key"]
        );
        assert_eq!(output.data["findings"][0]["line"], 2);
        assert_eq!(output.data["findings"][0]["column"], 26);
        assert_eq!(
            output.data["findings"][0]["preview"],
            "AKIA... (20 characters)"
        );
        assert!(!output.text.contains("AKIAIOSFODNN7EXAMPLE"));
        assert!(!output.data.to_string().contains("hunter22"));
    }

    #[test]
    fn finds_headers_cookies_and_query_tokens_in_har() {
        let har = json!({ "log": { "entries": [
            { "request": {
                "url": "https://api.example.com/v1/me?access_token=abcdef123456",
                "headers": [
                    { "name": "Accept", "value": "application/json" },
                    { "name": "Authorization", "value": "Bearer eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NSJ9.c2lnbmF0dXJlLXZhbHVl" }
                ],
                "queryString": [{ "name": "access_token", "value": "abcdef123456" }],
                "cookies": [{ "name": "session", "value": "s3ss10n-v4lu3" }]
            },
            "response": { "headers": [{ "name": "Set-Cookie", "value": "sid=xyz987654; HttpOnly" }] } }
        ] } });
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("capture.har");
        fs::write(&path, serde_json::to_string_pretty(&har).unwrap()).unwrap();
        let output = run(json!({ "input": [path.display().to_string()] })).unwrap();
        assert_eq!(output.data["formats"]["har"], 1);
        let findings = output.data["findings"].as_array().unwrap();
        let paths: Vec<&str> = findings
            .iter()
            .map(|item| item["path"].as_str().unwrap())
            .collect();
        assert!(
            paths.contains(&"log.entries[0].request.headers[1].value"),
            "{paths:?}"
        );
        assert!(
            paths.contains(&"log.entries[0].request.queryString[0].value"),
            "{paths:?}"
        );
        assert!(
            paths.contains(&"log.entries[0].request.cookies[0].value"),
            "{paths:?}"
        );
        assert!(
            paths.contains(&"log.entries[0].response.headers[0].value"),
            "{paths:?}"
        );
        assert!(
            findings
                .iter()
                .all(|item| item["line"].as_u64().unwrap() > 1)
        );
        assert!(!output.text.contains("s3ss10n-v4lu3"));
    }

    #[test]
    fn reports_clean_files_and_needs_input() {
        let output = run(json!({ "text": "hello world" })).unwrap();
        assert_eq!(output.data["count"], 0);
        assert!(output.text.contains("No secrets found"));
        let error = run(json!({})).unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
    }
}
