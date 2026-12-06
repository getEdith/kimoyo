use std::fmt::Write as _;

use anyhow::Result;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Map, Value, json};

use super::invalid;
use super::web::percent_encode;
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, int, list, short, text};
use crate::{aliases, examples, params};

const TARGETS: &[&str] = &[
    "curl", "fetch", "axios", "python", "go", "php", "httpie", "rust", "all",
];
const METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "curl-convert",
            Category::Developer,
            "Convert a curl command into fetch, axios, Python requests, Go, PHP, HTTPie or Rust reqwest code",
            params![
                text("command", "The curl command, as copied from a browser or docs (bash, zsh or cmd quoting)").pos().len(5, 1_000_000),
                choice("target", "Language to generate, or all", TARGETS).default("fetch"),
            ],
            curl_convert,
        )
        .examples(examples![
            example("JSON POST to fetch", r##"{"command":"curl -X POST https://api.example.com/users -H 'Content-Type: application/json' -d '{\"name\":\"Zoë\",\"admin\":true}'"}"##).expect("body: JSON.stringify({\n    \"name\": \"Zoë\",\n    \"admin\": true\n  }),"),
            example("To Python requests", r##"{"command":"curl -X POST https://api.example.com/users -H 'Content-Type: application/json' -d '{\"name\":\"Zoë\",\"admin\":true}'","target":"python"}"##).expect("json_data = {\n    \"name\": \"Zoë\",\n    \"admin\": True,\n}"),
            example("Auth, timeout and TLS flags to Go", r##"{"command":"curl -sL -u ann:pw --max-time 10 -k https://x.dev/api -o out.json","target":"go"}"##).expect("Ignored curl options: -o out.json"),
        ])
        .aliases(aliases![
            alias("curl-converter", "Convert curl to code"),
            alias("curl-to-fetch", "curl to JavaScript fetch").preset(&[("target", "fetch")]),
            alias("curl-to-python", "curl to Python requests").preset(&[("target", "python")]),
            alias("curl-to-go", "curl to Go net/http").preset(&[("target", "go")]),
            alias("curl-to-axios", "curl to axios").preset(&[("target", "axios")]),
            alias("curl-to-php", "curl to PHP cURL").preset(&[("target", "php")]),
            alias("curl-to-rust", "curl to Rust reqwest").preset(&[("target", "rust")]),
            alias("curl-to-httpie", "curl to HTTPie").preset(&[("target", "httpie")]),
        ]),
        Tool::new(
            "http-snippet",
            Category::Developer,
            "Generate an HTTP request as curl, fetch, axios, Python, Go, PHP, HTTPie or Rust code from method, URL, headers and body",
            params![
                short("url", "Request URL").len(1, 8000).pos(),
                choice("method", "HTTP method", METHODS).default("GET"),
                list("headers", "Headers as `Name: value`").default("[]").len(0, 100).item_len(8000),
                text("body", "Raw request body; JSON is detected").optional(),
                list("form", "Multipart fields as name=value, or name=@path for files").default("[]").len(0, 100).item_len(4000),
                short("user", "Basic auth as user:password").len(1, 1000).optional(),
                short("bearer", "Bearer token for the Authorization header").len(1, 8000).optional(),
                int("timeout", "Timeout in seconds (0 for none)", 0, 3600).default("0"),
                flag("insecure", "Skip TLS certificate checks"),
                flag("follow", "Follow redirects"),
                choice("target", "Language to generate, or all", TARGETS).default("curl"),
            ],
            http_snippet,
        )
        .examples(examples![
            example("POST JSON as curl", r##"{"url":"https://api.example.com/items","method":"POST","headers":["Accept: application/json"],"body":"{\"a\":1}"}"##).expect("curl https://api.example.com/items \\\n  -H 'Accept: application/json' \\\n  -H 'Content-Type: application/json' \\\n  --data-raw '{\"a\":1}'"),
            example("Bearer token with fetch", r##"{"url":"https://api.example.com/me","bearer":"tok123","target":"fetch"}"##).expect("\"Authorization\": \"Bearer tok123\","),
            example("Multipart upload with HTTPie", r##"{"url":"x.dev/up","method":"POST","form":["n=1","f=@a.txt"],"target":"httpie"}"##).expect("http --multipart POST https://x.dev/up n=1 f@a.txt"),
        ])
        .aliases(aliases![
            alias("curl-generator", "Build a curl command").preset(&[("target", "curl")]),
            alias("fetch-generator", "Build a fetch() call").preset(&[("target", "fetch")]),
            alias("axios-generator", "Build an axios request").preset(&[("target", "axios")]),
            alias("httpie-generator", "Build an HTTPie command").preset(&[("target", "httpie")]),
            alias("python-requests-generator", "Build a Python requests call").preset(&[("target", "python")]),
        ]),
    ]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Part {
    Field(String, String),
    File(String, String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Request {
    pub(crate) method: String,
    pub(crate) url: String,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Option<String>,
    pub(crate) parts: Vec<Part>,
    pub(crate) user: Option<(String, String)>,
    pub(crate) insecure: bool,
    pub(crate) follow: bool,
    pub(crate) compressed: bool,
    pub(crate) timeout: Option<u64>,
    pub(crate) ignored: Vec<String>,
    pub(crate) notes: Vec<String>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    fn set_header(&mut self, name: &str, value: &str) {
        if let Some(entry) = self
            .headers
            .iter_mut()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
        {
            value.clone_into(&mut entry.1);
        } else {
            self.headers.push((name.to_owned(), value.to_owned()));
        }
    }

    fn json_body(&self) -> Option<Value> {
        let body = self.body.as_deref()?;
        let json_type = self
            .header("content-type")
            .is_none_or(|kind| kind.contains("json"));
        if !json_type {
            return None;
        }
        serde_json::from_str::<Value>(body)
            .ok()
            .filter(|value| value.is_object() || value.is_array())
    }

    fn form_body(&self) -> Option<Vec<(String, String)>> {
        let kind = self.header("content-type")?;
        if !kind.contains("x-www-form-urlencoded") {
            return None;
        }
        let body = self.body.as_deref()?;
        if serde_json::from_str::<Value>(body).is_ok()
            || body.split('&').any(|pair| !pair.contains('='))
        {
            return None;
        }
        Some(
            body.split('&')
                .filter(|pair| !pair.is_empty())
                .map(|pair| {
                    let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
                    let decode = |text: &str| {
                        String::from_utf8_lossy(&super::web::percent_decode(text, true))
                            .into_owned()
                    };
                    (decode(key), decode(value))
                })
                .collect(),
        )
    }

    fn summary(&self) -> Value {
        let headers: Map<String, Value> = self
            .headers
            .iter()
            .map(|(key, value)| (key.clone(), Value::String(value.clone())))
            .collect();
        let parts: Vec<Value> = self
            .parts
            .iter()
            .map(|part| match part {
                Part::Field(name, value) => json!({ "name": name, "value": value }),
                Part::File(name, path) => json!({ "name": name, "file": path }),
            })
            .collect();
        json!({
            "method": self.method,
            "url": self.url,
            "headers": headers,
            "body": self.body,
            "multipart": parts,
            "basic_auth": self.user.as_ref().map(|(user, _)| user),
            "insecure": self.insecure,
            "follow_redirects": self.follow,
            "compressed": self.compressed,
            "timeout_seconds": self.timeout,
            "ignored_options": self.ignored,
            "notes": self.notes,
        })
    }
}

fn read_ansi_c(chars: &[char], index: &mut usize, out: &mut String) {
    while *index < chars.len() {
        let c = chars[*index];
        *index += 1;
        match c {
            '\'' => return,
            '\\' => {
                let Some(next) = chars.get(*index).copied() else {
                    return;
                };
                *index += 1;
                match next {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    '0' => out.push('\0'),
                    'e' | 'E' => out.push('\u{1b}'),
                    'x' | 'u' | 'U' => {
                        let max = match next {
                            'x' => 2,
                            'u' => 4,
                            _ => 8,
                        };
                        let digits: String = chars
                            .iter()
                            .skip(*index)
                            .take(max)
                            .take_while(|c| c.is_ascii_hexdigit())
                            .collect();
                        *index += digits.len();
                        if let Some(decoded) = u32::from_str_radix(&digits, 16)
                            .ok()
                            .and_then(char::from_u32)
                        {
                            out.push(decoded);
                        }
                    }
                    other => out.push(other),
                }
            }
            other => out.push(other),
        }
    }
}

fn cmd_words(command: &str) -> Result<Vec<String>> {
    let mut plain = String::with_capacity(command.len());
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '^' {
            match chars.next() {
                Some('\r') => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                }
                Some('\n') | None => {}
                Some(other) => plain.push(other),
            }
        } else {
            plain.push(c);
        }
    }
    let mut words = Vec::new();
    let mut current = String::new();
    let mut in_word = false;
    let mut quoted = false;
    let mut chars = plain.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'"') => {
                chars.next();
                current.push('"');
                in_word = true;
            }
            '"' => {
                quoted = !quoted;
                in_word = true;
            }
            c if c.is_whitespace() && !quoted => {
                if in_word {
                    words.push(std::mem::take(&mut current));
                    in_word = false;
                }
            }
            other => {
                current.push(other);
                in_word = true;
            }
        }
    }
    if quoted {
        return Err(invalid("unterminated double quote in the command"));
    }
    if in_word {
        words.push(current);
    }
    Ok(words)
}

fn shell_words(command: &str) -> Result<Vec<String>> {
    if command.contains("^\"") || command.contains(" ^\n") || command.contains(" ^\r\n") {
        return cmd_words(command);
    }
    let chars: Vec<char> = command.chars().collect();
    let mut words = Vec::new();
    let mut current = String::new();
    let mut in_word = false;
    let mut index = 0;
    while index < chars.len() {
        let c = chars[index];
        index += 1;
        match c {
            '\\' => {
                if let Some(next) = chars.get(index).copied() {
                    index += 1;
                    if next == '\r' && chars.get(index) == Some(&'\n') {
                        index += 1;
                    } else if next != '\n' {
                        current.push(next);
                        in_word = true;
                    }
                }
            }
            '$' if chars.get(index) == Some(&'\'') => {
                index += 1;
                in_word = true;
                read_ansi_c(&chars, &mut index, &mut current);
            }
            '\'' => {
                in_word = true;
                let start = index;
                while index < chars.len() && chars[index] != '\'' {
                    index += 1;
                }
                if index >= chars.len() {
                    return Err(invalid("unterminated single quote in the command"));
                }
                current.extend(&chars[start..index]);
                index += 1;
            }
            '"' => {
                in_word = true;
                loop {
                    let Some(next) = chars.get(index).copied() else {
                        return Err(invalid("unterminated double quote in the command"));
                    };
                    index += 1;
                    match next {
                        '"' => break,
                        '\\' if matches!(chars.get(index), Some('"' | '\\' | '$' | '`' | '\n')) => {
                            let escaped = chars.get(index).copied().unwrap_or('\\');
                            index += 1;
                            if escaped != '\n' {
                                current.push(escaped);
                            }
                        }
                        other => current.push(other),
                    }
                }
            }
            c if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut current));
                    in_word = false;
                }
            }
            other => {
                current.push(other);
                in_word = true;
            }
        }
    }
    if in_word {
        words.push(current);
    }
    Ok(words)
}

const VALUE_FLAGS: &[&str] = &[
    "-X",
    "--request",
    "-H",
    "--header",
    "-d",
    "--data",
    "--data-raw",
    "--data-ascii",
    "--data-binary",
    "--data-urlencode",
    "--json",
    "-F",
    "--form",
    "--form-string",
    "-u",
    "--user",
    "-b",
    "--cookie",
    "-A",
    "--user-agent",
    "-e",
    "--referer",
    "--url",
    "-m",
    "--max-time",
    "--connect-timeout",
    "-o",
    "--output",
    "-x",
    "--proxy",
    "--retry",
    "-w",
    "--write-out",
    "-c",
    "--cookie-jar",
    "--cacert",
    "--cert",
    "--key",
    "-E",
    "-T",
    "--upload-file",
    "--resolve",
    "--limit-rate",
    "-r",
    "--range",
    "--oauth2-bearer",
    "--aws-sigv4",
    "--retry-delay",
    "--retry-max-time",
    "-D",
    "--dump-header",
];

const SHORT_WITH_VALUE: &str = "XHdFubAemoxwcErTD";

fn expand_short(word: &str) -> Vec<String> {
    let body = &word[1..];
    let mut out = Vec::new();
    for (index, c) in body.char_indices() {
        if SHORT_WITH_VALUE.contains(c) {
            out.push(format!("-{c}"));
            let rest = &body[index + c.len_utf8()..];
            if !rest.is_empty() {
                out.push(rest.to_owned());
            }
            return out;
        }
        out.push(format!("-{c}"));
    }
    out
}

pub(crate) fn parse_curl(command: &str) -> Result<Request> {
    let words = shell_words(command.trim())?;
    let mut iter = words.into_iter().peekable();
    match iter.peek().map(String::as_str) {
        Some(first)
            if first == "curl"
                || first.ends_with("/curl")
                || first.eq_ignore_ascii_case("curl.exe") =>
        {
            drop(iter.next());
        }
        _ => {}
    }
    let mut args = Vec::new();
    for word in iter {
        if word.starts_with("--") && word.contains('=') && word.len() > 2 {
            let (name, value) = word.split_once('=').unwrap_or((&word, ""));
            if VALUE_FLAGS.contains(&name) {
                args.push(name.to_owned());
                args.push(value.to_owned());
                continue;
            }
        }
        if word.len() > 2 && word.starts_with('-') && !word.starts_with("--") {
            args.extend(expand_short(&word));
        } else {
            args.push(word);
        }
    }
    let mut request = Request {
        method: String::new(),
        ..Request::default()
    };
    let mut data: Vec<String> = Vec::new();
    let mut get_mode = false;
    let mut head = false;
    let mut json_mode = false;
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].clone();
        index += 1;
        let takes_value = VALUE_FLAGS.contains(&flag.as_str());
        let value = if takes_value {
            let value = args
                .get(index)
                .cloned()
                .ok_or_else(|| invalid(format!("`{flag}` needs a value")))?;
            index += 1;
            value
        } else {
            String::new()
        };
        match flag.as_str() {
            "-X" | "--request" => request.method = value.to_uppercase(),
            "-H" | "--header" => {
                if let Some((name, header_value)) = value.split_once(':') {
                    let header_value = header_value.trim();
                    if !header_value.is_empty() {
                        request
                            .headers
                            .push((name.trim().to_owned(), header_value.to_owned()));
                    }
                } else if let Some(name) = value.strip_suffix(';') {
                    request
                        .headers
                        .push((name.trim().to_owned(), String::new()));
                }
            }
            "-d" | "--data" | "--data-ascii" | "--data-binary" => {
                if let Some(path) = value.strip_prefix('@') {
                    request.notes.push(format!(
                        "curl reads the body from the file `{path}`; the code sends the text `{value}`, so load that file's contents instead"
                    ));
                }
                if flag == "--data-binary" {
                    data.push(value);
                } else {
                    data.push(value.replace(['\r', '\n'], ""));
                }
            }
            "--data-raw" => data.push(value),
            "--data-urlencode" => {
                let encoded = match value.split_once('=') {
                    Some((name, content)) if !name.is_empty() => {
                        format!("{name}={}", percent_encode(content, "-_.~", false))
                    }
                    Some((_, content)) => percent_encode(content, "-_.~", false),
                    None => percent_encode(&value, "-_.~", false),
                };
                data.push(encoded);
            }
            "--json" => {
                json_mode = true;
                data.push(value);
            }
            "-F" | "--form" | "--form-string" => {
                let (name, content) = value.split_once('=').unwrap_or((value.as_str(), ""));
                if flag != "--form-string" && content.starts_with('@') {
                    let path = content
                        .trim_start_matches('@')
                        .split(';')
                        .next()
                        .unwrap_or_default();
                    request
                        .parts
                        .push(Part::File(name.to_owned(), path.to_owned()));
                } else {
                    request
                        .parts
                        .push(Part::Field(name.to_owned(), content.to_owned()));
                }
            }
            "-u" | "--user" => {
                let (user, password) = value.split_once(':').unwrap_or((value.as_str(), ""));
                request.user = Some((user.to_owned(), password.to_owned()));
            }
            "--oauth2-bearer" => request.set_header("Authorization", &format!("Bearer {value}")),
            "-b" | "--cookie" => request.set_header("Cookie", &value),
            "-A" | "--user-agent" => request.set_header("User-Agent", &value),
            "-e" | "--referer" => request.set_header("Referer", &value),
            "--url" => request.url = value,
            "-m" | "--max-time" => {
                request.timeout = value
                    .parse::<f64>()
                    .ok()
                    .map(|seconds| seconds.ceil() as u64);
            }
            "-G" | "--get" => get_mode = true,
            "-I" | "--head" => head = true,
            "-k" | "--insecure" => request.insecure = true,
            "-L" | "--location" => request.follow = true,
            "--compressed" => request.compressed = true,
            "-s"
            | "--silent"
            | "-S"
            | "--show-error"
            | "-v"
            | "--verbose"
            | "-i"
            | "--include"
            | "-f"
            | "--fail"
            | "--fail-with-body"
            | "-O"
            | "--remote-name"
            | "-#"
            | "--progress-bar"
            | "-N"
            | "--no-buffer"
            | "--http1.1"
            | "--http2"
            | "--http2-prior-knowledge"
            | "--http3"
            | "-g"
            | "--globoff"
            | "-n"
            | "--netrc"
            | "-4"
            | "-6"
            | "--ipv4"
            | "--ipv6"
            | "--tlsv1.2"
            | "--tlsv1.3"
            | "-Z"
            | "--parallel" => {}
            other if other.starts_with('-') && other.len() > 1 => {
                if takes_value {
                    request.ignored.push(format!("{other} {value}"));
                } else {
                    request.ignored.push(other.to_owned());
                }
            }
            _ => {
                if request.url.is_empty() {
                    request.url = flag;
                } else {
                    request.ignored.push(flag);
                }
            }
        }
    }
    if request.url.is_empty() {
        return Err(invalid("no URL found in the curl command"));
    }
    if !request.url.contains("://") {
        request.url = format!("http://{}", request.url);
    }
    let joined = data.join("&");
    if json_mode {
        if request.header("content-type").is_none() {
            request
                .headers
                .push(("Content-Type".to_owned(), "application/json".to_owned()));
        }
        if request.header("accept").is_none() {
            request
                .headers
                .push(("Accept".to_owned(), "application/json".to_owned()));
        }
    }
    if get_mode {
        if !joined.is_empty() {
            let separator = if request.url.contains('?') { '&' } else { '?' };
            request.url = format!("{}{separator}{joined}", request.url);
        }
    } else if !data.is_empty() {
        if request.header("content-type").is_none() {
            request.headers.push((
                "Content-Type".to_owned(),
                "application/x-www-form-urlencoded".to_owned(),
            ));
            if serde_json::from_str::<Value>(&joined)
                .is_ok_and(|value| value.is_object() || value.is_array())
            {
                request.notes.push(
                    "the body is JSON but no Content-Type was given, so curl sends it as application/x-www-form-urlencoded; add -H 'Content-Type: application/json' if the API expects JSON".to_owned(),
                );
            }
        }
        request.body = Some(joined);
    }
    if request.method.is_empty() {
        request.method = if head {
            "HEAD".to_owned()
        } else if request.body.is_some() || !request.parts.is_empty() {
            "POST".to_owned()
        } else {
            "GET".to_owned()
        };
    }
    Ok(request)
}

fn shell_quote(text: &str) -> String {
    if !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:=@%+,".contains(c))
    {
        return text.to_owned();
    }
    format!("'{}'", text.replace('\'', "'\\''"))
}

fn js_str(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| format!("\"{text}\""))
}

fn php_str(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
}

fn rust_str(text: &str) -> String {
    if text.contains('"') || text.contains('\\') {
        let mut hashes = String::from("#");
        while text.contains(&format!("\"{hashes}")) {
            hashes.push('#');
        }
        format!("r{hashes}\"{text}\"{hashes}")
    } else {
        format!("{text:?}")
    }
}

fn go_raw(text: &str) -> String {
    if text.contains('`') {
        js_str(text)
    } else {
        format!("`{text}`")
    }
}

fn indent_json(value: &Value, pad: &str) -> String {
    serde_json::to_string_pretty(value)
        .unwrap_or_default()
        .lines()
        .enumerate()
        .map(|(index, line)| {
            if index == 0 {
                line.to_owned()
            } else {
                format!("{pad}{line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn python_literal(value: &Value, depth: usize) -> String {
    let pad = "    ".repeat(depth + 1);
    let close = "    ".repeat(depth);
    match value {
        Value::Null => "None".to_owned(),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        Value::Number(number) => number.to_string(),
        Value::String(text) => js_str(text),
        Value::Array(items) if items.is_empty() => "[]".to_owned(),
        Value::Array(items) => {
            let inner: Vec<String> = items
                .iter()
                .map(|item| format!("{pad}{},", python_literal(item, depth + 1)))
                .collect();
            format!("[\n{}\n{close}]", inner.join("\n"))
        }
        Value::Object(map) if map.is_empty() => "{}".to_owned(),
        Value::Object(map) => {
            let inner: Vec<String> = map
                .iter()
                .map(|(key, item)| {
                    format!("{pad}{}: {},", js_str(key), python_literal(item, depth + 1))
                })
                .collect();
            format!("{{\n{}\n{close}}}", inner.join("\n"))
        }
    }
}

fn basic_token(user: &(String, String)) -> String {
    STANDARD.encode(format!("{}:{}", user.0, user.1))
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn to_curl(request: &Request) -> String {
    let mut lines = vec![format!("curl {}", shell_quote(&request.url))];
    let implied = request.method == "GET"
        || (request.method == "POST" && (request.body.is_some() || !request.parts.is_empty()));
    if request.method == "HEAD" {
        lines.push("  -I".to_owned());
    } else if !implied {
        lines.push(format!("  -X {}", request.method));
    }
    for (name, value) in &request.headers {
        lines.push(format!("  -H {}", shell_quote(&format!("{name}: {value}"))));
    }
    if let Some(user) = &request.user {
        lines.push(format!(
            "  -u {}",
            shell_quote(&format!("{}:{}", user.0, user.1))
        ));
    }
    if let Some(body) = &request.body {
        lines.push(format!("  --data-raw {}", shell_quote(body)));
    }
    for part in &request.parts {
        match part {
            Part::Field(name, value) => {
                lines.push(format!("  -F {}", shell_quote(&format!("{name}={value}"))));
            }
            Part::File(name, path) => {
                lines.push(format!("  -F {}", shell_quote(&format!("{name}=@{path}"))));
            }
        }
    }
    if let Some(timeout) = request.timeout {
        lines.push(format!("  --max-time {timeout}"));
    }
    if request.follow {
        lines.push("  -L".to_owned());
    }
    if request.insecure {
        lines.push("  -k".to_owned());
    }
    if request.compressed {
        lines.push("  --compressed".to_owned());
    }
    lines.join(" \\\n")
}

fn js_headers(request: &Request, with_auth: bool, pad: &str) -> Vec<String> {
    let mut headers: Vec<(String, String)> = request
        .headers
        .iter()
        .filter(|(name, _)| request.parts.is_empty() || !name.eq_ignore_ascii_case("content-type"))
        .cloned()
        .collect();
    if with_auth {
        if let Some(user) = &request.user {
            headers.push((
                "Authorization".to_owned(),
                format!("Basic {}", basic_token(user)),
            ));
        }
    }
    headers
        .iter()
        .map(|(name, value)| format!("{pad}{}: {},", js_str(name), js_str(value)))
        .collect()
}

fn js_form(request: &Request, out: &mut String) -> bool {
    if request.parts.is_empty() {
        return false;
    }
    if request
        .parts
        .iter()
        .any(|part| matches!(part, Part::File(..)))
    {
        out.push_str(FS_IMPORT);
    }
    out.push_str("const form = new FormData();\n");
    for part in &request.parts {
        match part {
            Part::Field(name, value) => {
                let _ = writeln!(out, "form.append({}, {});", js_str(name), js_str(value));
            }
            Part::File(name, path) => {
                let _ = writeln!(
                    out,
                    "form.append({}, new Blob([await readFile({})]), {});",
                    js_str(name),
                    js_str(path),
                    js_str(file_name(path))
                );
            }
        }
    }
    out.push('\n');
    true
}

fn to_fetch(request: &Request) -> String {
    let mut out = String::new();
    let form = js_form(request, &mut out);
    let _ = writeln!(
        out,
        "const response = await fetch({}, {{",
        js_str(&request.url)
    );
    let _ = writeln!(out, "  method: {},", js_str(&request.method));
    let headers = js_headers(request, true, "    ");
    if !headers.is_empty() {
        let _ = writeln!(out, "  headers: {{\n{}\n  }},", headers.join("\n"));
    }
    if form {
        out.push_str("  body: form,\n");
    } else if let Some(value) = request.json_body() {
        let _ = writeln!(
            out,
            "  body: JSON.stringify({}),",
            indent_json(&value, "  ")
        );
    } else if let Some(body) = &request.body {
        let _ = writeln!(out, "  body: {},", js_str(body));
    }
    if request.follow {
        out.push_str("  redirect: \"follow\",\n");
    }
    if let Some(timeout) = request.timeout {
        let _ = writeln!(out, "  signal: AbortSignal.timeout({}),", timeout * 1000);
    }
    out.push_str("});\n\n");
    let json_reply = request
        .header("accept")
        .is_some_and(|accept| accept.contains("json"))
        || request.json_body().is_some();
    if json_reply {
        out.push_str("const data = await response.json();\nconsole.log(data);");
    } else {
        out.push_str("const text = await response.text();\nconsole.log(response.status, text);");
    }
    out
}

const FS_IMPORT: &str = "import { readFile } from \"node:fs/promises\";\n\n";

fn to_axios(request: &Request) -> String {
    let mut form_out = String::new();
    let form = js_form(request, &mut form_out);
    let mut out = String::from("import axios from \"axios\";\n");
    if form_out.starts_with(FS_IMPORT) {
        out.push_str("import { readFile } from \"node:fs/promises\";\n");
    }
    out.push('\n');
    out.push_str(form_out.trim_start_matches(FS_IMPORT));
    out.push_str("const response = await axios({\n");
    let _ = writeln!(out, "  method: {},", js_str(&request.method.to_lowercase()));
    let _ = writeln!(out, "  url: {},", js_str(&request.url));
    let headers = js_headers(request, false, "    ");
    if !headers.is_empty() {
        let _ = writeln!(out, "  headers: {{\n{}\n  }},", headers.join("\n"));
    }
    if let Some(user) = &request.user {
        let _ = writeln!(
            out,
            "  auth: {{ username: {}, password: {} }},",
            js_str(&user.0),
            js_str(&user.1)
        );
    }
    if form {
        out.push_str("  data: form,\n");
    } else if let Some(value) = request.json_body() {
        let _ = writeln!(out, "  data: {},", indent_json(&value, "  "));
    } else if let Some(body) = &request.body {
        let _ = writeln!(out, "  data: {},", js_str(body));
    }
    if let Some(timeout) = request.timeout {
        let _ = writeln!(out, "  timeout: {},", timeout * 1000);
    }
    if !request.follow {
        out.push_str("  maxRedirects: 0,\n");
    }
    out.push_str("});\n\nconsole.log(response.status, response.data);");
    out
}

fn to_python(request: &Request) -> String {
    let mut out = String::from("import requests\n\n");
    let mut call_args = vec![js_str(&request.url)];
    let headers: Vec<String> = request
        .headers
        .iter()
        .filter(|(name, _)| request.parts.is_empty() || !name.eq_ignore_ascii_case("content-type"))
        .map(|(name, value)| format!("    {}: {},", js_str(name), js_str(value)))
        .collect();
    if !headers.is_empty() {
        let _ = writeln!(out, "headers = {{\n{}\n}}\n", headers.join("\n"));
        call_args.push("headers=headers".to_owned());
    }
    if !request.parts.is_empty() {
        let fields: Vec<String> = request
            .parts
            .iter()
            .filter_map(|part| match part {
                Part::Field(name, value) => {
                    Some(format!("    {}: {},", js_str(name), js_str(value)))
                }
                Part::File(..) => None,
            })
            .collect();
        let files: Vec<String> = request
            .parts
            .iter()
            .filter_map(|part| match part {
                Part::File(name, path) => Some(format!(
                    "    {}: open({}, \"rb\"),",
                    js_str(name),
                    js_str(path)
                )),
                Part::Field(..) => None,
            })
            .collect();
        if !fields.is_empty() {
            let _ = writeln!(out, "data = {{\n{}\n}}\n", fields.join("\n"));
            call_args.push("data=data".to_owned());
        }
        if !files.is_empty() {
            let _ = writeln!(out, "files = {{\n{}\n}}\n", files.join("\n"));
            call_args.push("files=files".to_owned());
        }
    } else if let Some(value) = request.json_body() {
        let _ = writeln!(out, "json_data = {}\n", python_literal(&value, 0));
        call_args.push("json=json_data".to_owned());
    } else if let Some(pairs) = request.form_body() {
        out.push_str("data = {\n");
        for (key, value) in pairs {
            let _ = writeln!(out, "    {}: {},", js_str(&key), js_str(&value));
        }
        out.push_str("}\n\n");
        call_args.push("data=data".to_owned());
    } else if let Some(body) = &request.body {
        let _ = writeln!(out, "data = {}\n", js_str(body));
        call_args.push("data=data".to_owned());
    }
    if let Some(user) = &request.user {
        call_args.push(format!("auth=({}, {})", js_str(&user.0), js_str(&user.1)));
    }
    if request.insecure {
        call_args.push("verify=False".to_owned());
    }
    if let Some(timeout) = request.timeout {
        call_args.push(format!("timeout={timeout}"));
    }
    let method = request.method.to_lowercase();
    let call = if matches!(
        method.as_str(),
        "get" | "post" | "put" | "patch" | "delete" | "head" | "options"
    ) {
        format!("requests.{method}(")
    } else {
        call_args.insert(0, js_str(&request.method));
        "requests.request(".to_owned()
    };
    if call_args.len() <= 2 && call_args.iter().map(String::len).sum::<usize>() < 70 {
        let _ = writeln!(out, "response = {call}{})", call_args.join(", "));
    } else {
        let _ = writeln!(
            out,
            "response = {call}\n    {},\n)",
            call_args.join(",\n    ")
        );
    }
    out.push_str("print(response.status_code)\nprint(response.text)");
    out
}

fn to_go(request: &Request) -> String {
    let multipart = !request.parts.is_empty();
    let has_files = request
        .parts
        .iter()
        .any(|part| matches!(part, Part::File(..)));
    let mut imports = vec!["\"fmt\"", "\"io\"", "\"net/http\""];
    if multipart {
        imports.extend(["\"bytes\"", "\"mime/multipart\""]);
        if has_files {
            imports.extend(["\"os\"", "\"path/filepath\""]);
        }
    } else if request.body.is_some() {
        imports.push("\"strings\"");
    }
    if request.insecure {
        imports.push("\"crypto/tls\"");
    }
    if request.timeout.is_some() {
        imports.push("\"time\"");
    }
    imports.sort_unstable();
    let mut out = format!(
        "package main\n\nimport (\n{}\n)\n\nfunc main() {{\n",
        imports
            .iter()
            .map(|line| format!("\t{line}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let body_var = if multipart {
        out.push_str("\tvar body bytes.Buffer\n\twriter := multipart.NewWriter(&body)\n");
        for part in &request.parts {
            match part {
                Part::Field(name, value) => {
                    let _ = writeln!(
                        out,
                        "\tif err := writer.WriteField({}, {}); err != nil {{\n\t\tpanic(err)\n\t}}",
                        js_str(name),
                        js_str(value)
                    );
                }
                Part::File(name, path) => {
                    let _ = writeln!(
                        out,
                        "\t{{\n\t\tfile, err := os.Open({path})\n\t\tif err != nil {{\n\t\t\tpanic(err)\n\t\t}}\n\t\tdefer file.Close()\n\t\tpart, err := writer.CreateFormFile({name}, filepath.Base({path}))\n\t\tif err != nil {{\n\t\t\tpanic(err)\n\t\t}}\n\t\tif _, err := io.Copy(part, file); err != nil {{\n\t\t\tpanic(err)\n\t\t}}\n\t}}",
                        path = js_str(path),
                        name = js_str(name)
                    );
                }
            }
        }
        out.push_str("\tif err := writer.Close(); err != nil {\n\t\tpanic(err)\n\t}\n\n");
        "&body"
    } else if let Some(body) = &request.body {
        let _ = writeln!(out, "\tbody := strings.NewReader({})\n", go_raw(body));
        "body"
    } else {
        "nil"
    };
    let _ = writeln!(
        out,
        "\treq, err := http.NewRequest({}, {}, {body_var})\n\tif err != nil {{\n\t\tpanic(err)\n\t}}",
        js_str(&request.method),
        js_str(&request.url)
    );
    for (name, value) in &request.headers {
        if multipart && name.eq_ignore_ascii_case("content-type") {
            continue;
        }
        let _ = writeln!(out, "\treq.Header.Set({}, {})", js_str(name), js_str(value));
    }
    if multipart {
        out.push_str("\treq.Header.Set(\"Content-Type\", writer.FormDataContentType())\n");
    }
    if let Some(user) = &request.user {
        let _ = writeln!(
            out,
            "\treq.SetBasicAuth({}, {})",
            js_str(&user.0),
            js_str(&user.1)
        );
    }
    out.push_str("\n\tclient := &http.Client{");
    let mut fields = Vec::new();
    if let Some(timeout) = request.timeout {
        fields.push(format!("\t\tTimeout: {timeout} * time.Second,"));
    }
    if request.insecure {
        fields.push("\t\tTransport: &http.Transport{TLSClientConfig: &tls.Config{InsecureSkipVerify: true}},".to_owned());
    }
    if !request.follow {
        fields.push("\t\tCheckRedirect: func(req *http.Request, via []*http.Request) error {\n\t\t\treturn http.ErrUseLastResponse\n\t\t},".to_owned());
    }
    if fields.is_empty() {
        out.push_str("}\n");
    } else {
        let _ = writeln!(out, "\n{}\n\t}}", fields.join("\n"));
    }
    out.push_str("\tresp, err := client.Do(req)\n\tif err != nil {\n\t\tpanic(err)\n\t}\n\tdefer resp.Body.Close()\n\n\tdata, err := io.ReadAll(resp.Body)\n\tif err != nil {\n\t\tpanic(err)\n\t}\n\tfmt.Println(resp.Status)\n\tfmt.Println(string(data))\n}");
    out
}

fn to_php(request: &Request) -> String {
    let mut out = String::from("<?php\n\n$ch = curl_init();\n");
    let _ = writeln!(
        out,
        "curl_setopt($ch, CURLOPT_URL, {});",
        php_str(&request.url)
    );
    out.push_str("curl_setopt($ch, CURLOPT_RETURNTRANSFER, true);\n");
    match request.method.as_str() {
        "GET" => {}
        "HEAD" => out.push_str("curl_setopt($ch, CURLOPT_NOBODY, true);\n"),
        method => {
            let _ = writeln!(
                out,
                "curl_setopt($ch, CURLOPT_CUSTOMREQUEST, {});",
                php_str(method)
            );
        }
    }
    let headers: Vec<String> = request
        .headers
        .iter()
        .filter(|(name, _)| request.parts.is_empty() || !name.eq_ignore_ascii_case("content-type"))
        .map(|(name, value)| format!("    {},", php_str(&format!("{name}: {value}"))))
        .collect();
    if !headers.is_empty() {
        let _ = writeln!(
            out,
            "curl_setopt($ch, CURLOPT_HTTPHEADER, [\n{}\n]);",
            headers.join("\n")
        );
    }
    if let Some(user) = &request.user {
        let _ = writeln!(
            out,
            "curl_setopt($ch, CURLOPT_USERPWD, {});",
            php_str(&format!("{}:{}", user.0, user.1))
        );
    }
    if !request.parts.is_empty() {
        let fields: Vec<String> = request
            .parts
            .iter()
            .map(|part| match part {
                Part::Field(name, value) => format!("    {} => {},", php_str(name), php_str(value)),
                Part::File(name, path) => {
                    format!("    {} => new CURLFile({}),", php_str(name), php_str(path))
                }
            })
            .collect();
        let _ = writeln!(
            out,
            "curl_setopt($ch, CURLOPT_POSTFIELDS, [\n{}\n]);",
            fields.join("\n")
        );
    } else if let Some(body) = &request.body {
        let _ = writeln!(
            out,
            "curl_setopt($ch, CURLOPT_POSTFIELDS, {});",
            php_str(body)
        );
    }
    if request.follow {
        out.push_str("curl_setopt($ch, CURLOPT_FOLLOWLOCATION, true);\n");
    }
    if request.insecure {
        out.push_str("curl_setopt($ch, CURLOPT_SSL_VERIFYPEER, false);\ncurl_setopt($ch, CURLOPT_SSL_VERIFYHOST, 0);\n");
    }
    if request.compressed {
        out.push_str("curl_setopt($ch, CURLOPT_ENCODING, '');\n");
    }
    if let Some(timeout) = request.timeout {
        let _ = writeln!(out, "curl_setopt($ch, CURLOPT_TIMEOUT, {timeout});");
    }
    out.push_str("\n$response = curl_exec($ch);\nif ($response === false) {\n    echo 'Error: ' . curl_error($ch);\n}\ncurl_close($ch);\n\necho $response;");
    out
}

fn to_httpie(request: &Request) -> String {
    let mut parts: Vec<String> = vec!["http".to_owned()];
    let multipart = !request.parts.is_empty();
    let form_pairs = request.form_body();
    if multipart {
        parts.push("--multipart".to_owned());
    } else if form_pairs.is_some() {
        parts.push("--form".to_owned());
    }
    if request.follow {
        parts.push("--follow".to_owned());
    }
    if request.insecure {
        parts.push("--verify=no".to_owned());
    }
    if let Some(timeout) = request.timeout {
        parts.push(format!("--timeout={timeout}"));
    }
    if let Some(user) = &request.user {
        parts.push(format!(
            "-a {}",
            shell_quote(&format!("{}:{}", user.0, user.1))
        ));
    }
    let json = request.json_body();
    let flat = json.as_ref().and_then(Value::as_object).filter(|map| {
        map.values()
            .all(|value| !value.is_object() && !value.is_array())
    });
    let raw_body = request.body.is_some() && flat.is_none() && form_pairs.is_none() && !multipart;
    if let (true, Some(body)) = (raw_body, &request.body) {
        parts.push(format!("--raw {}", shell_quote(body)));
    }
    parts.push(request.method.clone());
    parts.push(shell_quote(&request.url));
    for (name, value) in &request.headers {
        let skip = (name.eq_ignore_ascii_case("content-type")
            && (multipart || form_pairs.is_some() || flat.is_some()))
            || (name.eq_ignore_ascii_case("accept") && flat.is_some() && value.contains("json"));
        if !skip {
            parts.push(shell_quote(&format!("{name}:{value}")));
        }
    }
    if let Some(map) = flat {
        for (key, value) in map {
            match value {
                Value::String(text) => parts.push(shell_quote(&format!("{key}={text}"))),
                other => parts.push(shell_quote(&format!("{key}:={other}"))),
            }
        }
    }
    if let Some(pairs) = form_pairs {
        for (key, value) in pairs {
            parts.push(shell_quote(&format!("{key}={value}")));
        }
    }
    for part in &request.parts {
        match part {
            Part::Field(name, value) => parts.push(shell_quote(&format!("{name}={value}"))),
            Part::File(name, path) => parts.push(shell_quote(&format!("{name}@{path}"))),
        }
    }
    let line = parts.join(" ");
    if line.len() <= 100 {
        return line;
    }
    let head_len = parts
        .iter()
        .position(|part| *part == shell_quote(&request.url))
        .map_or(1, |index| index + 1);
    let (head, tail) = parts.split_at(head_len);
    let mut out = head.join(" ");
    for item in tail {
        out.push_str(" \\\n  ");
        out.push_str(item);
    }
    out
}

fn to_rust(request: &Request) -> String {
    let mut out = String::from(
        "use reqwest::blocking::Client;\n\nfn main() -> Result<(), Box<dyn std::error::Error>> {\n",
    );
    let mut builder = Vec::new();
    if request.insecure {
        builder.push(".danger_accept_invalid_certs(true)".to_owned());
    }
    if !request.follow {
        builder.push(".redirect(reqwest::redirect::Policy::none())".to_owned());
    }
    if let Some(timeout) = request.timeout {
        builder.push(format!(
            ".timeout(std::time::Duration::from_secs({timeout}))"
        ));
    }
    if builder.is_empty() {
        out.push_str("    let client = Client::new();\n");
    } else {
        let _ = writeln!(
            out,
            "    let client = Client::builder()\n        {}\n        .build()?;",
            builder.join("\n        ")
        );
    }
    if !request.parts.is_empty() {
        out.push_str("    let form = reqwest::blocking::multipart::Form::new()");
        for part in &request.parts {
            match part {
                Part::Field(name, value) => {
                    let _ = write!(
                        out,
                        "\n        .text({}, {})",
                        rust_str(name),
                        rust_str(value)
                    );
                }
                Part::File(name, path) => {
                    let _ = write!(
                        out,
                        "\n        .file({}, {})?",
                        rust_str(name),
                        rust_str(path)
                    );
                }
            }
        }
        out.push_str(";\n");
    }
    let method = request.method.to_lowercase();
    let start = if matches!(
        method.as_str(),
        "get" | "post" | "put" | "patch" | "delete" | "head"
    ) {
        format!("client.{method}({})", rust_str(&request.url))
    } else {
        format!(
            "client.request(reqwest::Method::from_bytes(b{:?})?, {})",
            request.method,
            rust_str(&request.url)
        )
    };
    let _ = write!(out, "    let response = {start}");
    for (name, value) in &request.headers {
        if !request.parts.is_empty() && name.eq_ignore_ascii_case("content-type") {
            continue;
        }
        let _ = write!(
            out,
            "\n        .header({}, {})",
            rust_str(name),
            rust_str(value)
        );
    }
    if let Some(user) = &request.user {
        let _ = write!(
            out,
            "\n        .basic_auth({}, Some({}))",
            rust_str(&user.0),
            rust_str(&user.1)
        );
    }
    if !request.parts.is_empty() {
        out.push_str("\n        .multipart(form)");
    } else if let Some(body) = &request.body {
        let _ = write!(out, "\n        .body({})", rust_str(body));
    }
    out.push_str("\n        .send()?;\n\n    println!(\"{}\", response.status());\n    println!(\"{}\", response.text()?);\n    Ok(())\n}");
    out
}

fn generate(request: &Request, target: &str) -> String {
    match target {
        "fetch" => to_fetch(request),
        "axios" => to_axios(request),
        "python" => to_python(request),
        "go" => to_go(request),
        "php" => to_php(request),
        "httpie" => to_httpie(request),
        "rust" => to_rust(request),
        _ => to_curl(request),
    }
}

fn render(request: &Request, target: &str) -> Output {
    let mut data = request.summary();
    if target == "all" {
        let mut text = String::new();
        let mut code = Map::new();
        for name in TARGETS.iter().filter(|name| **name != "all") {
            let snippet = generate(request, name);
            let _ = write!(text, "== {name} ==\n{snippet}\n\n");
            drop(code.insert((*name).to_owned(), Value::String(snippet)));
        }
        if let Some(object) = data.as_object_mut() {
            drop(object.insert("code".to_owned(), Value::Object(code)));
        }
        return Output::with(text.trim_end().to_owned(), data);
    }
    let snippet = generate(request, target);
    if let Some(object) = data.as_object_mut() {
        drop(object.insert("target".to_owned(), json!(target)));
        drop(object.insert("code".to_owned(), json!(snippet)));
    }
    let mut text = snippet;
    if !request.ignored.is_empty() {
        let _ = write!(
            text,
            "\n\nIgnored curl options: {}",
            request.ignored.join(", ")
        );
    }
    for note in &request.notes {
        let _ = write!(text, "\n\nNote: {note}");
    }
    Output::with(text, data)
}

fn curl_convert(args: &Args) -> Result<Output> {
    let request = parse_curl(args.str("command")?)?;
    Ok(render(&request, args.str("target")?))
}

fn http_snippet(args: &Args) -> Result<Output> {
    let url = args.str("url")?.trim();
    let mut request = Request {
        method: args.str("method")?.to_owned(),
        url: if url.contains("://") {
            url.to_owned()
        } else {
            format!("https://{url}")
        },
        insecure: args.bool("insecure"),
        follow: args.bool("follow"),
        timeout: args.opt_int("timeout").filter(|t| *t > 0).map(|t| t as u64),
        ..Request::default()
    };
    for header in args.strings("headers") {
        let (name, value) = header
            .split_once(':')
            .ok_or_else(|| invalid(format!("header `{header}` must look like `Name: value`")))?;
        request
            .headers
            .push((name.trim().to_owned(), value.trim().to_owned()));
    }
    if let Some(user) = args.opt_str("user") {
        let (name, password) = user.split_once(':').unwrap_or((user, ""));
        request.user = Some((name.to_owned(), password.to_owned()));
    }
    if let Some(token) = args.opt_str("bearer") {
        request.set_header("Authorization", &format!("Bearer {token}"));
    }
    for field in args.strings("form") {
        let (name, value) = field.split_once('=').ok_or_else(|| {
            invalid(format!(
                "form field `{field}` must look like name=value or name=@path"
            ))
        })?;
        request.parts.push(match value.strip_prefix('@') {
            Some(path) => Part::File(name.to_owned(), path.to_owned()),
            None => Part::Field(name.to_owned(), value.to_owned()),
        });
    }
    if let Some(body) = args.opt_str("body") {
        if !request.parts.is_empty() {
            return Err(invalid("pass either `body` or `form`, not both"));
        }
        if request.header("content-type").is_none() {
            let kind = if serde_json::from_str::<Value>(body)
                .is_ok_and(|value| value.is_object() || value.is_array())
            {
                "application/json"
            } else {
                "text/plain"
            };
            request
                .headers
                .push(("Content-Type".to_owned(), kind.to_owned()));
        }
        request.body = Some(body.to_owned());
    }
    if matches!(request.method.as_str(), "GET" | "HEAD")
        && (request.body.is_some() || !request.parts.is_empty())
    {
        return Err(invalid(format!(
            "{} requests cannot carry a body; use POST, PUT or PATCH",
            request.method
        )));
    }
    Ok(render(&request, args.str("target")?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::validate;

    fn run(name: &str, args: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn parses_browser_copy() {
        let command = "curl 'https://api.example.com/v1/items?page=2' \\\n  -H 'accept: application/json' \\\n  -H 'authorization: Bearer abc.def' \\\n  -H $'x-note: it\\'s' \\\n  --data-raw $'{\"name\":\"Ann\\\\n\",\"tags\":[\"a\"]}' \\\n  --compressed";
        let request = parse_curl(command).unwrap();
        assert_eq!(request.method, "POST");
        assert_eq!(request.url, "https://api.example.com/v1/items?page=2");
        assert_eq!(request.header("authorization"), Some("Bearer abc.def"));
        assert_eq!(request.header("x-note"), Some("it's"));
        assert_eq!(
            request.body.as_deref(),
            Some("{\"name\":\"Ann\\n\",\"tags\":[\"a\"]}")
        );
        assert!(request.compressed);
    }

    #[test]
    fn parses_flags() {
        let request =
            parse_curl("curl -sSL -XPUT -u admin:s3cr3t -d a=1 -d 'b=two words' https://x.dev/api")
                .unwrap();
        assert_eq!(request.method, "PUT");
        assert!(request.follow);
        assert_eq!(
            request.user,
            Some(("admin".to_owned(), "s3cr3t".to_owned()))
        );
        assert_eq!(request.body.as_deref(), Some("a=1&b=two words"));
        assert_eq!(
            request.header("content-type"),
            Some("application/x-www-form-urlencoded")
        );
        let request = parse_curl("curl --json '{\"ok\":true}' https://x.dev").unwrap();
        assert_eq!(request.method, "POST");
        assert_eq!(request.header("accept"), Some("application/json"));
        let request =
            parse_curl("curl -G -d q=rust --data-urlencode 'tag=a b' https://x.dev/search")
                .unwrap();
        assert_eq!(request.method, "GET");
        assert_eq!(request.url, "https://x.dev/search?q=rust&tag=a%20b");
        let request =
            parse_curl("curl -F name=Ann -F photo=@me.jpg --header=X-A:1 https://x.dev/up")
                .unwrap();
        assert_eq!(
            request.parts,
            vec![
                Part::Field("name".into(), "Ann".into()),
                Part::File("photo".into(), "me.jpg".into())
            ]
        );
        assert_eq!(request.header("x-a"), Some("1"));
        let request = parse_curl(
            "curl \"https://x.dev/a\" ^\n  -H ^\"Accept: */*^\" ^\n  --data-raw ^\"x=1^\"",
        )
        .unwrap();
        assert_eq!(request.header("accept"), Some("*/*"));
        assert_eq!(request.body.as_deref(), Some("x=1"));
        let request = parse_curl("curl https://x.dev -d '{\"a\":1}'").unwrap();
        assert_eq!(
            request.header("content-type"),
            Some("application/x-www-form-urlencoded")
        );
        assert_eq!(request.notes.len(), 1);
        assert!(request.form_body().is_none());
        assert!(to_httpie(&request).starts_with("http --raw '{\"a\":1}' POST https://x.dev"));
        assert!(parse_curl("curl -H 'a: b'").is_err());
        assert!(parse_curl("curl 'https://x.dev").is_err());
    }

    #[test]
    fn converts_to_each_language() {
        let command = "curl -X POST https://api.example.com/users -H 'Content-Type: application/json' -u ann:pw -d '{\"name\":\"Ann\",\"admin\":true,\"age\":30}'";
        let fetch = run("curl-convert", json!({ "command": command }))
            .unwrap()
            .text;
        assert!(
            fetch.contains("const response = await fetch(\"https://api.example.com/users\", {")
        );
        assert!(fetch.contains("\"Authorization\": \"Basic YW5uOnB3\","));
        assert!(fetch.contains("body: JSON.stringify({\n    \"name\": \"Ann\","));
        let python = run(
            "curl-convert",
            json!({ "command": command, "target": "python" }),
        )
        .unwrap()
        .text;
        assert!(python.contains(
            "json_data = {\n    \"name\": \"Ann\",\n    \"admin\": True,\n    \"age\": 30,\n}"
        ));
        assert!(python.contains("auth=(\"ann\", \"pw\")"));
        let go = run(
            "curl-convert",
            json!({ "command": command, "target": "go" }),
        )
        .unwrap()
        .text;
        assert!(
            go.contains(
                "body := strings.NewReader(`{\"name\":\"Ann\",\"admin\":true,\"age\":30}`)"
            )
        );
        assert!(go.contains("req.SetBasicAuth(\"ann\", \"pw\")"));
        let httpie = run(
            "curl-convert",
            json!({ "command": command, "target": "httpie" }),
        )
        .unwrap()
        .text;
        assert_eq!(
            httpie,
            "http -a ann:pw POST https://api.example.com/users name=Ann admin:=true age:=30"
        );
        let rust = run(
            "curl-convert",
            json!({ "command": command, "target": "rust" }),
        )
        .unwrap()
        .text;
        assert!(rust.contains(".basic_auth(\"ann\", Some(\"pw\"))"));
        assert!(rust.contains(".body(r#\"{\"name\":\"Ann\",\"admin\":true,\"age\":30}\"#)"));
        let php = run(
            "curl-convert",
            json!({ "command": command, "target": "php" }),
        )
        .unwrap()
        .text;
        assert!(php.contains("curl_setopt($ch, CURLOPT_CUSTOMREQUEST, 'POST');"));
        let axios = run(
            "curl-convert",
            json!({ "command": command, "target": "axios" }),
        )
        .unwrap()
        .text;
        assert!(axios.contains("auth: { username: \"ann\", password: \"pw\" },"));
        let all = run(
            "curl-convert",
            json!({ "command": command, "target": "all" }),
        )
        .unwrap();
        assert_eq!(all.data["code"].as_object().unwrap().len(), 8);
    }

    #[test]
    fn generates_snippets() {
        let out = run(
            "http-snippet",
            json!({ "url": "https://api.example.com/items", "method": "POST", "headers": ["Accept: application/json"], "body": "{\"a\":1}", "target": "curl" }),
        )
        .unwrap();
        assert_eq!(
            out.text,
            "curl https://api.example.com/items \\\n  -H 'Accept: application/json' \\\n  -H 'Content-Type: application/json' \\\n  --data-raw '{\"a\":1}'"
        );
        let round = parse_curl(&out.text).unwrap();
        assert_eq!(round.method, "POST");
        assert_eq!(round.body.as_deref(), Some("{\"a\":1}"));
        let out = run("http-snippet", json!({ "url": "x.dev/up", "method": "POST", "form": ["n=1", "f=@a.txt"], "target": "httpie" })).unwrap();
        assert_eq!(
            out.text,
            "http --multipart POST https://x.dev/up n=1 f@a.txt"
        );
        assert!(run("http-snippet", json!({ "url": "x.dev", "body": "a" })).is_err());
    }

    fn summary(command: &str) -> Value {
        parse_curl(command).unwrap().summary()
    }

    #[test]
    fn curl_flag_combinations() {
        let data = summary("curl -I https://x.dev");
        assert_eq!(data["method"], "HEAD");
        let data = summary(
            "curl --head --url https://x.dev/a -A 'Bot/1' -e https://ref.dev -b 'a=1; b=2' --oauth2-bearer tok",
        );
        assert_eq!(data["method"], "HEAD");
        assert_eq!(
            data["headers"],
            json!({ "User-Agent": "Bot/1", "Referer": "https://ref.dev", "Cookie": "a=1; b=2", "Authorization": "Bearer tok" })
        );
        let data = summary(
            "curl -X patch https://x.dev -H 'X-Empty;' -H 'X-Drop:' --data-binary @file.json -H 'Content-Type: application/json'",
        );
        assert_eq!(data["method"], "PATCH");
        assert_eq!(
            data["headers"],
            json!({ "X-Empty": "", "Content-Type": "application/json" })
        );
        assert_eq!(data["body"], "@file.json");
        assert!(data["notes"][0].as_str().unwrap().contains("`file.json`"));
        let data = summary(
            "curl https://x.dev --form-string 'note=@literal' -F 'doc=@a.pdf;type=application/pdf'",
        );
        assert_eq!(data["method"], "POST");
        assert_eq!(
            data["multipart"],
            json!([{ "name": "note", "value": "@literal" }, { "name": "doc", "file": "a.pdf" }])
        );
        let data =
            summary("curl.exe x.dev/path -m 2.5 --connect-timeout 3 -x proxy:8080 --retry 3");
        assert_eq!(data["url"], "http://x.dev/path");
        assert_eq!(data["timeout_seconds"], 3);
        assert_eq!(
            data["ignored_options"],
            json!(["--connect-timeout 3", "-x proxy:8080", "--retry 3"])
        );
        let data = summary("curl -sSfL --compressed -H $'X-Tab: a\\tb' https://x.dev");
        assert_eq!(data["follow_redirects"], true);
        assert_eq!(data["compressed"], true);
        assert_eq!(data["headers"]["X-Tab"], "a\tb");
        assert_eq!(data["ignored_options"], json!([]));
        let data = summary("curl https://x.dev -d 'a=1' -G --data-urlencode 'q=héllo wörld'");
        assert_eq!(data["method"], "GET");
        assert_eq!(data["url"], "https://x.dev?a=1&q=h%C3%A9llo%20w%C3%B6rld");
        assert!(data["body"].is_null());
        let data = summary("curl --json '[1,2]' -H 'Accept: text/plain' https://x.dev");
        assert_eq!(
            data["headers"],
            json!({ "Accept": "text/plain", "Content-Type": "application/json" })
        );
        assert_eq!(data["body"], "[1,2]");
        assert_eq!(
            summary("/usr/bin/curl -d $'line1\\nline2' https://x.dev")["body"],
            "line1line2"
        );
        assert_eq!(
            summary("curl --data-raw $'line1\\nline2' https://x.dev")["body"],
            "line1\nline2"
        );
        assert_eq!(
            summary("curl --data-binary $'a\\nb' https://x.dev")["body"],
            "a\nb"
        );
        let data = summary("curl -kLv --user=ann https://x.dev --request=DELETE");
        assert_eq!(data["method"], "DELETE");
        assert_eq!(data["insecure"], true);
        assert_eq!(data["basic_auth"], "ann");
        let data = summary("curl -u ann:pa:ss -H 'X-A: 1' -H 'X-A: 2' https://x.dev extra");
        assert_eq!(data["ignored_options"], json!(["extra"]));
        assert_eq!(data["basic_auth"], "ann");
        let request = parse_curl("curl -u ann:pa:ss https://x.dev").unwrap();
        assert_eq!(request.user, Some(("ann".to_owned(), "pa:ss".to_owned())));
        let data = summary("curl \"https://x.dev/?q=\\$HOME\" -H \"X-Q: \\\"quoted\\\"\"");
        assert_eq!(data["url"], "https://x.dev/?q=$HOME");
        assert_eq!(data["headers"]["X-Q"], "\"quoted\"");
        let data = summary("curl https://x.dev \\\r\n  -H 'A: b'");
        assert_eq!(data["headers"]["A"], "b");
        let data = summary("curl $'https://x.dev/\\u00e9\\x41\\U0001F600'");
        assert_eq!(data["url"], "https://x.dev/éA😀");
        for bad in [
            "curl -X",
            "curl -H",
            "curl 'https://x.dev",
            "curl \"x",
            "curl -s -L",
        ] {
            let error = parse_curl(bad).unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{bad}"
            );
        }
    }

    #[test]
    fn every_target_renders_every_request() {
        let commands = [
            "curl https://x.dev",
            "curl -I https://x.dev",
            "curl -X DELETE -u a:b -k -L -m 9 https://x.dev",
            "curl -H 'Content-Type: application/x-www-form-urlencoded' -d 'a=1&b=two%20words' https://x.dev",
            "curl -F n=Zoë -F 'f=@my file.png' https://x.dev/up",
            "curl --json '{\"emoji\":\"😀\",\"quote\":\"it'\\''s\",\"nested\":{\"a\":[1,null,true]}}' https://x.dev",
            "curl -d 'raw text with \"quotes\" and `ticks` and $vars' -H 'Content-Type: text/plain' https://x.dev",
        ];
        for command in commands {
            let request = parse_curl(command).unwrap();
            for target in TARGETS.iter().filter(|target| **target != "all") {
                let code = generate(&request, target);
                assert!(!code.is_empty(), "{target} {command}");
                assert!(code.contains("x.dev"), "{target} {command}");
            }
        }
        let request = parse_curl("curl -d 'a=1&b=two%20words' https://x.dev").unwrap();
        assert_eq!(
            request.form_body(),
            Some(vec![
                ("a".to_owned(), "1".to_owned()),
                ("b".to_owned(), "two words".to_owned())
            ])
        );
        let python = generate(&request, "python");
        assert!(python.contains("\"b\": \"two words\""), "{python}");
    }

    #[test]
    fn snippet_options() {
        let out = run(
            "http-snippet",
            json!({ "url": "https://x.dev/a b", "method": "PUT", "user": "ann:p w", "timeout": 5, "insecure": true, "follow": true, "body": "héllo" }),
        )
        .unwrap();
        assert_eq!(
            out.text,
            "curl 'https://x.dev/a b' \\\n  -X PUT \\\n  -H 'Content-Type: text/plain' \\\n  -u 'ann:p w' \\\n  --data-raw 'héllo' \\\n  --max-time 5 \\\n  -L \\\n  -k"
        );
        let round = parse_curl(&out.text).unwrap();
        assert_eq!(round.method, "PUT");
        assert_eq!(round.timeout, Some(5));
        assert_eq!(round.user, Some(("ann".to_owned(), "p w".to_owned())));
        assert!(round.insecure && round.follow);
        let out = run(
            "http-snippet",
            json!({ "url": "x.dev", "method": "POST", "form": ["n=Zoë", "f=@my file.png"] }),
        )
        .unwrap();
        assert_eq!(
            out.text,
            "curl https://x.dev \\\n  -F 'n=Zoë' \\\n  -F 'f=@my file.png'"
        );
        let out = run(
            "http-snippet",
            json!({ "url": "x.dev", "method": "HEAD", "target": "python" }),
        )
        .unwrap();
        assert!(out.text.contains("requests.head(\"https://x.dev\")"));
        for bad in [
            json!({ "url": "x.dev", "headers": ["NoColon"] }),
            json!({ "url": "x.dev", "method": "POST", "body": "a", "form": ["b=1"] }),
            json!({ "url": "x.dev", "method": "POST", "form": ["novalue"] }),
            json!({ "url": "x.dev", "method": "HEAD", "body": "a" }),
        ] {
            let error = run("http-snippet", bad.clone()).unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{bad}"
            );
        }
    }
}
