use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Map, Value, json};
use ureq::http::{self, HeaderName, HeaderValue};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::unversioned::multipart::{Form, Part};
use ureq::{Agent, ResponseExt as _};

use super::invalid;
use crate::output::{self, Output, human_bytes};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, file, flag, float, int, list, out, short, text};
use crate::tools::dev::snippets::{self, Request};
use crate::{aliases, examples, params};

const METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
const INLINE_TEXT_MAX: usize = 512 * 1024;
const DEFAULT_TIMEOUT: f64 = 30.0;
const DEFAULT_REDIRECTS: u32 = 10;

pub fn tool() -> Tool {
    Tool::new(
        "http-client",
        Category::Developer,
        "Send a real HTTP or HTTPS request over the network (GET, POST, PUT, PATCH, DELETE, HEAD) with headers, query, JSON, form, raw, file or multipart bodies, basic or bearer auth, redirects and a timeout, then show the status, headers, timing and body. Also runs a pasted curl command. This is the only Kimoyo tool that reaches the network",
        params![
            short("url", "URL to request; https:// is assumed when no scheme is given").pos().len(1, 8_192).optional(),
            text("curl", "A curl command to run instead of `url`, as copied from a browser or docs; the other arguments override its parts").len(5, 1_000_000).optional(),
            choice("method", "HTTP method; defaults to GET, or POST when a body is given", METHODS).optional(),
            list("headers", "Request headers as \"Name: value\"").len(1, 200).optional(),
            list("query", "Query parameters to append as key=value; they are URL-encoded").len(1, 500).optional(),
            text("json_body", "JSON body; sets Content-Type: application/json").optional(),
            list("form", "URL-encoded form fields as key=value; sets Content-Type: application/x-www-form-urlencoded").len(1, 500).optional(),
            text("data", "Raw text body, sent as given").optional(),
            file("body_file", "Send this file's bytes as the body").optional(),
            list("multipart", "multipart/form-data fields as name=value, or name=@path to upload a file").len(1, 200).optional(),
            short("content_type", "Content-Type for the body, overriding the default").len(1, 200).optional(),
            short("user", "Basic auth credentials as user:password").len(1, 1_000).optional(),
            short("bearer", "Bearer token for the Authorization header").len(1, 8_000).optional(),
            int("max_redirects", "Redirects to follow; 0 returns the redirect response itself. Defaults to 10, or to 0 for a curl command without -L", 0, 50).optional(),
            float("timeout", "Give up after this many seconds for the whole request. Defaults to 30, or to the timeout set in the `curl` command", 0.1, 3_600.0).optional(),
            int("max_mb", "Largest response body to read, in megabytes", 1, 2_048).default("100"),
            flag("insecure", "Skip TLS certificate verification, like curl -k; only for local test servers"),
            flag("raw", "Print the body exactly as received instead of pretty-printing JSON"),
            flag("allow_error_status", "Return 4xx and 5xx responses as results instead of failing"),
            out("Save the response body to this file; nothing is written without it, so pass it for binary or very large bodies"),
        ],
        run,
    )
    .writes()
    .network()
    .examples(examples![
        example("GET with a query", r##"{"url":"http://127.0.0.1:8080/get","query":["q=kimoyo tools","page=2"]}"##).expect("200 OK"),
        example("POST JSON with a bearer token", r##"{"url":"http://127.0.0.1:8080/items","method":"POST","json_body":"{\"name\":\"Zoë\",\"admin\":true}","bearer":"secret-token"}"##).expect("\"admin\": true"),
        example("Run a curl command", r##"{"curl":"curl -X PUT http://127.0.0.1:8080/items/7 -H 'Content-Type: application/json' -d '{\"done\":true}'"}"##).expect("\"method\": \"PUT\""),
    ])
    .aliases(aliases![
        alias("api-tester", "Send API requests and inspect the response"),
        alias("rest-client", "REST client for GET, POST, PUT, PATCH and DELETE"),
        alias("http-request", "Send an HTTP request"),
        alias("curl-runner", "Run a curl command and show the response"),
        alias("postman-alternative", "Make API calls without Postman"),
    ])
}

enum Body {
    Empty,
    Bytes(Vec<u8>),
    Multipart(Vec<(String, Field)>),
}

enum Field {
    Text(String),
    File(PathBuf),
}

struct Plan {
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    body: Body,
    insecure: bool,
    max_redirects: u32,
    timeout: Duration,
    notes: Vec<String>,
}

impl Plan {
    fn has_header(&self, name: &str) -> bool {
        self.headers
            .iter()
            .any(|(key, _)| key.eq_ignore_ascii_case(name))
    }

    fn set_header(&mut self, name: &str, value: &str) {
        self.headers
            .retain(|(key, _)| !key.eq_ignore_ascii_case(name));
        self.headers.push((name.to_owned(), value.to_owned()));
    }

    fn default_header(&mut self, name: &str, value: &str) {
        if !self.has_header(name) {
            self.headers.push((name.to_owned(), value.to_owned()));
        }
    }
}

fn split_pair<'a>(item: &'a str, key: &str, separator: char) -> Result<(&'a str, &'a str)> {
    item.split_once(separator)
        .filter(|(name, _)| !name.trim().is_empty())
        .ok_or_else(|| {
            invalid(format!(
                "`{key}` items look like name{separator}value, got {item:?}"
            ))
        })
}

fn from_curl(command: &str) -> Result<Plan> {
    let request: Request = snippets::parse_curl(command)?;
    let mut notes = request.notes.clone();
    if !request.ignored.is_empty() {
        notes.push(format!(
            "ignored curl options: {}",
            request.ignored.join(" ")
        ));
    }
    let body = if request.parts.is_empty() {
        match request.body {
            Some(text) => match text.strip_prefix('@').map(Path::new) {
                Some(path) if path.is_file() => {
                    notes.retain(|note| !note.starts_with("curl reads the body"));
                    Body::Bytes(
                        std::fs::read(path)
                            .with_context(|| format!("failed to read {}", path.display()))?,
                    )
                }
                _ => Body::Bytes(text.into_bytes()),
            },
            None => Body::Empty,
        }
    } else {
        Body::Multipart(
            request
                .parts
                .iter()
                .map(|part| match part {
                    snippets::Part::Field(name, value) => {
                        (name.clone(), Field::Text(value.clone()))
                    }
                    snippets::Part::File(name, path) => {
                        (name.clone(), Field::File(PathBuf::from(path)))
                    }
                })
                .collect(),
        )
    };
    let mut plan = Plan {
        method: request.method.clone(),
        url: request.url.clone(),
        headers: request.headers.clone(),
        body,
        insecure: request.insecure,
        max_redirects: if request.follow { DEFAULT_REDIRECTS } else { 0 },
        timeout: Duration::from_secs(request.timeout.unwrap_or(DEFAULT_TIMEOUT as u64)),
        notes,
    };
    if let Some((user, password)) = &request.user {
        plan.set_header("Authorization", &basic(user, password));
    }
    Ok(plan)
}

fn basic(user: &str, password: &str) -> String {
    format!("Basic {}", STANDARD.encode(format!("{user}:{password}")))
}

fn body_from_args(args: &Args, plan: &mut Plan) -> Result<()> {
    let given: Vec<&str> = ["json_body", "form", "data", "body_file", "multipart"]
        .into_iter()
        .filter(|key| args.has(key))
        .collect();
    if given.len() > 1 {
        return Err(invalid(format!(
            "pass only one body: {} were all given",
            given.join(", ")
        )));
    }
    if let Some(json) = args.opt_str("json_body") {
        serde_json::from_str::<Value>(json)
            .map_err(|error| invalid(format!("`json_body` is not valid JSON: {error}")))?;
        plan.body = Body::Bytes(json.as_bytes().to_vec());
        plan.set_header("Content-Type", "application/json");
    } else if args.has("form") {
        let mut encoder = url::form_urlencoded::Serializer::new(String::new());
        for item in args.strings("form") {
            let (key, value) = split_pair(&item, "form", '=')?;
            encoder.append_pair(key, value);
        }
        plan.body = Body::Bytes(encoder.finish().into_bytes());
        plan.set_header("Content-Type", "application/x-www-form-urlencoded");
    } else if let Some(data) = args.opt_str("data") {
        plan.body = Body::Bytes(data.as_bytes().to_vec());
    } else if let Some(path) = args.opt_path("body_file") {
        let bytes =
            std::fs::read(&path).with_context(|| format!("failed to read {}", path.display()))?;
        plan.body = Body::Bytes(bytes);
        let mime = mime_guess::from_path(&path).first_or_octet_stream();
        plan.default_header("Content-Type", mime.essence_str());
    } else if args.has("multipart") {
        let mut fields = Vec::new();
        for item in args.strings("multipart") {
            let (name, value) = split_pair(&item, "multipart", '=')?;
            let field = match value.strip_prefix('@') {
                Some(path) => {
                    let path = PathBuf::from(path);
                    if !path.is_file() {
                        return Err(invalid(format!(
                            "`multipart`: {} is not a file",
                            path.display()
                        )));
                    }
                    Field::File(path)
                }
                None => Field::Text(value.to_owned()),
            };
            fields.push((name.to_owned(), field));
        }
        plan.body = Body::Multipart(fields);
    }
    Ok(())
}

fn normalize_url(raw: &str, query: &[String]) -> Result<String> {
    let raw = raw.trim();
    let with_scheme = if raw.contains("://") {
        raw.to_owned()
    } else {
        format!("https://{raw}")
    };
    let mut parsed = url::Url::parse(&with_scheme)
        .map_err(|error| invalid(format!("`url` {raw:?} is not a valid URL: {error}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(invalid(format!(
            "only http and https URLs are supported, got {}",
            parsed.scheme()
        )));
    }
    if !query.is_empty() {
        let mut pairs = parsed.query_pairs_mut();
        for item in query {
            let (key, value) = split_pair(item, "query", '=')?;
            pairs.append_pair(key, value);
        }
    }
    Ok(parsed.to_string())
}

fn plan(args: &Args) -> Result<Plan> {
    let mut plan = match (args.opt_str("url"), args.opt_str("curl")) {
        (Some(_), Some(_)) => return Err(invalid("pass either `url` or `curl`, not both")),
        (None, None) => return Err(invalid("pass a `url` to request, or a `curl` command")),
        (None, Some(command)) => from_curl(command)?,
        (Some(url), None) => Plan {
            method: String::new(),
            url: url.to_owned(),
            headers: Vec::new(),
            body: Body::Empty,
            insecure: false,
            max_redirects: DEFAULT_REDIRECTS,
            timeout: Duration::from_secs_f64(DEFAULT_TIMEOUT),
            notes: Vec::new(),
        },
    };
    plan.url = normalize_url(&plan.url, &args.strings("query"))?;
    for item in args.strings("headers") {
        let (name, value) = split_pair(&item, "headers", ':')?;
        plan.set_header(name.trim(), value.trim());
    }
    body_from_args(args, &mut plan)?;
    if let Some(kind) = args.opt_str("content_type") {
        plan.set_header("Content-Type", kind);
    }
    match (args.opt_str("user"), args.opt_str("bearer")) {
        (Some(_), Some(_)) => return Err(invalid("pass either `user` or `bearer`, not both")),
        (Some(user), None) => {
            let (name, password) = user.split_once(':').unwrap_or((user, ""));
            plan.set_header("Authorization", &basic(name, password));
        }
        (None, Some(token)) => plan.set_header("Authorization", &format!("Bearer {token}")),
        (None, None) => {}
    }
    if let Some(method) = args.opt_str("method") {
        method.clone_into(&mut plan.method);
    }
    if plan.method.is_empty() {
        plan.method = if matches!(plan.body, Body::Empty) {
            "GET".to_owned()
        } else {
            "POST".to_owned()
        };
    }
    if let Some(count) = args.opt_int("max_redirects") {
        plan.max_redirects = u32::try_from(count).unwrap_or(DEFAULT_REDIRECTS);
    }
    if let Some(seconds) = args.opt_f64("timeout") {
        plan.timeout = Duration::from_secs_f64(seconds);
    }
    plan.insecure |= args.bool("insecure");
    Ok(plan)
}

fn agent(plan: &Plan) -> Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::WebPki)
        .unversioned_rustls_crypto_provider(Arc::new(rustls_rustcrypto::provider()))
        .disable_verification(plan.insecure)
        .build();
    Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(plan.max_redirects)
        .max_redirects_will_error(false)
        .save_redirect_history(true)
        .timeout_global(Some(plan.timeout))
        .user_agent(format!("kimoyo/{}", env!("CARGO_PKG_VERSION")))
        .tls_config(tls)
        .build()
        .new_agent()
}

fn builder(plan: &Plan) -> Result<http::request::Builder> {
    let mut builder = http::Request::builder()
        .method(plan.method.as_str())
        .uri(plan.url.as_str());
    for (name, value) in &plan.headers {
        let name = HeaderName::from_bytes(name.as_bytes())
            .map_err(|_| invalid(format!("{name:?} is not a valid header name")))?;
        let value = HeaderValue::from_str(value)
            .map_err(|_| invalid(format!("the value of header {name} is not valid")))?;
        builder = builder.header(name, value);
    }
    Ok(builder)
}

fn failure(error: ureq::Error, plan: &Plan) -> anyhow::Error {
    match error {
        ureq::Error::BadUri(_) | ureq::Error::Http(_) | ureq::Error::BodyExceedsLimit(_) => {
            invalid(format!("{} {}: {error}", plan.method, plan.url))
        }
        ureq::Error::Timeout(_) => anyhow::anyhow!(
            "{} {} timed out after {:.1}s",
            plan.method,
            plan.url,
            plan.timeout.as_secs_f64()
        ),
        other => anyhow::anyhow!("{} {} failed: {other}", plan.method, plan.url),
    }
}

fn send(agent: &Agent, plan: &Plan) -> Result<http::Response<ureq::Body>> {
    let builder = builder(plan)?;
    let sent = match &plan.body {
        Body::Empty => builder
            .body(())
            .map(|request| agent.run(request))
            .map_err(|error| invalid(format!("cannot build the request: {error}")))?,
        Body::Bytes(bytes) => builder
            .body(bytes.as_slice())
            .map(|request| agent.run(request))
            .map_err(|error| invalid(format!("cannot build the request: {error}")))?,
        Body::Multipart(fields) => {
            let mut form = Form::new();
            for (name, field) in fields {
                form = match field {
                    Field::Text(value) => form.text(name, value),
                    Field::File(path) => form.part(
                        name,
                        Part::file(path)
                            .with_context(|| format!("failed to read {}", path.display()))?,
                    ),
                };
            }
            let builder = if plan.has_header("content-type") {
                builder
            } else {
                builder.header(
                    http::header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={}", form.boundary()),
                )
            };
            builder
                .body(form)
                .map(|request| agent.run(request))
                .map_err(|error| invalid(format!("cannot build the request: {error}")))?
        }
    };
    sent.map_err(|error| failure(error, plan))
}

fn texty(kind: &str) -> bool {
    let kind = kind.to_ascii_lowercase();
    kind.starts_with("text/")
        || kind.contains("json")
        || kind.contains("xml")
        || kind.contains("javascript")
        || kind.contains("ecmascript")
        || kind.contains("x-www-form-urlencoded")
        || kind.contains("yaml")
        || kind.contains("csv")
        || kind.contains("graphql")
}

fn header_map(headers: &http::HeaderMap) -> Map<String, Value> {
    let mut map = Map::new();
    for (name, value) in headers {
        let value = Value::String(String::from_utf8_lossy(value.as_bytes()).into_owned());
        match map.get_mut(name.as_str()) {
            Some(Value::Array(items)) => items.push(value),
            Some(existing) => {
                let first = existing.take();
                *existing = Value::Array(vec![first, value]);
            }
            None => drop(map.insert(name.as_str().to_owned(), value)),
        }
    }
    map
}

fn extension_for(kind: &str) -> String {
    let essence = kind.split(';').next().unwrap_or_default().trim();
    mime_guess::get_mime_extensions_str(essence)
        .and_then(|extensions| {
            extensions
                .iter()
                .find(|ext| matches!(**ext, "png" | "jpg" | "pdf" | "zip" | "gif" | "webp"))
                .or_else(|| extensions.first())
        })
        .map_or_else(|| "bin".to_owned(), |ext| (*ext).to_owned())
}

fn preview(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.is_empty() {
        return String::new();
    }
    let short: String = flat.chars().take(200).collect();
    if short.len() < flat.len() {
        format!(": {short}...")
    } else {
        format!(": {short}")
    }
}

fn millis(duration: Duration) -> f64 {
    (duration.as_secs_f64() * 10_000.0).round() / 10.0
}

fn run(args: &Args) -> Result<Output> {
    let plan = plan(args)?;
    let agent = agent(&plan);
    let limit = args.int("max_mb")?.unsigned_abs() * 1024 * 1024;
    let started = Instant::now();
    let mut response = send(&agent, &plan)?;
    let first_byte = started.elapsed();
    let bytes = if plan.method == "HEAD" {
        Vec::new()
    } else {
        response
            .body_mut()
            .with_config()
            .limit(limit)
            .read_to_vec()
            .map_err(|error| failure(error, &plan))?
    };
    let total = started.elapsed();
    let status = response.status();
    let reason = status.canonical_reason().unwrap_or_default();
    let accepted = status.is_success()
        || (status.is_redirection() && plan.max_redirects == 0)
        || args.bool("allow_error_status");
    if !accepted {
        return Err(anyhow::anyhow!(
            "{} {} returned {} {reason}{}; pass `allow_error_status` to get the response as a result",
            plan.method,
            response.get_uri(),
            status.as_u16(),
            preview(&bytes)
        ));
    }
    let version = format!("{:?}", response.version());
    let final_url = response.get_uri().to_string();
    let redirects: Vec<String> = response
        .get_redirect_history()
        .filter(|history| history.len() > 1)
        .map(|history| history.iter().map(ToString::to_string).collect())
        .unwrap_or_default();
    let kind = response
        .headers()
        .get(http::header::CONTENT_TYPE)
        .map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned())
        .unwrap_or_default();
    let headers = header_map(response.headers());
    let decoded = String::from_utf8(bytes.clone()).ok();
    let is_text = decoded.as_ref().is_some_and(|text| {
        (kind.is_empty() && !text.contains('\0')) || (!kind.is_empty() && texty(&kind))
    });
    let mut lines = vec![format!("{version} {} {reason}", status.as_u16())];
    if !redirects.is_empty() {
        lines.push(format!("Redirects: {}", redirects.join(" -> ")));
    }
    for (name, value) in response.headers() {
        lines.push(format!(
            "{name}: {}",
            String::from_utf8_lossy(value.as_bytes())
        ));
    }
    lines.push(String::new());
    let mut data = json!({
        "status": status.as_u16(),
        "reason": reason,
        "version": version,
        "method": plan.method,
        "url": final_url,
        "redirects": redirects,
        "headers": headers,
        "content_type": kind,
        "bytes": bytes.len(),
        "timing": { "headers_ms": millis(first_byte), "total_ms": millis(total) },
    });
    let parsed_json = if is_text && kind.to_ascii_lowercase().contains("json") {
        decoded
            .as_deref()
            .and_then(|text| serde_json::from_str::<Value>(text).ok())
    } else {
        None
    };
    let save_to = args
        .has("output")
        .then(|| output::target(args, None, "response", "", &extension_for(&kind)));
    let mut files = Vec::new();
    if let Some(path) = save_to {
        output::write(&path, &bytes)?;
        lines.push(format!(
            "Saved the {} body to {}",
            human_bytes(bytes.len() as u64),
            path.display()
        ));
        if let Some(object) = data.as_object_mut() {
            drop(object.insert("saved".to_owned(), json!(path.display().to_string())));
        }
        files.push(path);
    } else if !bytes.is_empty() && !is_text {
        let note = format!(
            "the {} body is binary ({}) and was not saved; pass `output` to save it",
            human_bytes(bytes.len() as u64),
            if kind.is_empty() {
                "no content type"
            } else {
                kind.as_str()
            }
        );
        lines.push(note.clone());
        if let Some(object) = data.as_object_mut() {
            drop(object.insert("body_note".to_owned(), json!(note)));
        }
    } else if let Some(text) = decoded
        .as_ref()
        .filter(|_| is_text && bytes.len() > INLINE_TEXT_MAX)
    {
        let mut cut = INLINE_TEXT_MAX;
        while !text.is_char_boundary(cut) {
            cut -= 1;
        }
        let shown = text[..cut].to_owned();
        let note = format!(
            "the {} body is longer than {} and was cut; pass `output` to save all of it",
            human_bytes(bytes.len() as u64),
            human_bytes(INLINE_TEXT_MAX as u64)
        );
        lines.push(shown.clone());
        lines.push(note.clone());
        if let Some(object) = data.as_object_mut() {
            drop(object.insert("body".to_owned(), Value::String(shown)));
            drop(object.insert("truncated".to_owned(), json!(true)));
            drop(object.insert("body_note".to_owned(), json!(note)));
        }
    } else if let Some(text) = decoded.filter(|_| is_text) {
        let shown = match &parsed_json {
            Some(value) if !args.bool("raw") => {
                serde_json::to_string_pretty(value).unwrap_or_else(|_| text.clone())
            }
            _ => text.clone(),
        };
        lines.push(shown);
        if let Some(object) = data.as_object_mut() {
            match parsed_json {
                Some(value) => drop(object.insert("json".to_owned(), value)),
                None => drop(object.insert("body".to_owned(), Value::String(text))),
            }
        }
    }
    lines.push(String::new());
    lines.push(format!(
        "{} {reason}, {} in {} (headers after {})",
        status.as_u16(),
        human_bytes(bytes.len() as u64),
        output::elapsed(total),
        output::elapsed(first_byte)
    ));
    if !plan.notes.is_empty() {
        lines.push(format!("Notes: {}", plan.notes.join("; ")));
        if let Some(object) = data.as_object_mut() {
            drop(object.insert("notes".to_owned(), json!(plan.notes)));
        }
    }
    let mut result = Output::with(lines.join("\n"), data);
    result.files = files;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, BufReader, Read as _, Write as _};
    use std::net::{TcpListener, TcpStream};

    use serde_json::json;

    use super::*;
    use crate::cli::run_tool;
    use crate::registry::{Found, find};

    fn reply(stream: &mut TcpStream, status: &str, headers: &[(&str, String)], body: &[u8]) {
        let mut head = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n",
            body.len()
        );
        for (name, value) in headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str("\r\n");
        stream.write_all(head.as_bytes()).unwrap();
        stream.write_all(body).unwrap();
        stream.flush().unwrap();
    }

    fn handle(stream: TcpStream) {
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut request_line = String::new();
        reader.read_line(&mut request_line).unwrap();
        let mut parts = request_line.split_whitespace();
        let method = parts.next().unwrap_or_default().to_owned();
        let target = parts.next().unwrap_or_default().to_owned();
        let mut headers = serde_json::Map::new();
        let mut length = 0;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            if let Some((name, value)) = line.split_once(':') {
                let name = name.trim().to_ascii_lowercase();
                if name == "content-length" {
                    length = value.trim().parse().unwrap();
                }
                headers.insert(name, json!(value.trim()));
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        let mut stream = stream;
        let path = target.split('?').next().unwrap_or_default();
        match path {
            "/redirect" => reply(
                &mut stream,
                "302 Found",
                &[("Location", "/get?from=redirect".to_owned())],
                b"",
            ),
            "/image.png" => reply(
                &mut stream,
                "200 OK",
                &[("Content-Type", "image/png".to_owned())],
                &[0x89, b'P', b'N', b'G', 0, 1, 2, 3],
            ),
            "/missing" => reply(
                &mut stream,
                "404 Not Found",
                &[("Content-Type", "text/plain".to_owned())],
                b"nothing here",
            ),
            "/slow" => {
                std::thread::sleep(Duration::from_millis(1_500));
                reply(&mut stream, "200 OK", &[], b"late");
            }
            _ => {
                let echo = json!({
                    "method": method,
                    "target": target,
                    "headers": headers,
                    "body": String::from_utf8_lossy(&body),
                    "json": serde_json::from_slice::<Value>(&body).ok(),
                });
                reply(
                    &mut stream,
                    "200 OK",
                    &[("Content-Type", "application/json".to_owned())],
                    echo.to_string().as_bytes(),
                );
            }
        }
    }

    fn server() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                std::thread::spawn(move || handle(stream));
            }
        });
        address
    }

    fn call(args: Value) -> Result<Output> {
        let found = Found {
            tool: find("http-client").unwrap().tool,
            alias: None,
        };
        run_tool(&found, args.as_object().cloned().unwrap())
    }

    #[test]
    fn examples_run_against_a_local_server() {
        let address = server();
        let tool = find("http-client").unwrap().tool;
        assert!(tool.network);
        for example in tool.examples {
            let args = example.args.replace("127.0.0.1:8080", &address);
            let output = call(serde_json::from_str(&args).unwrap()).unwrap();
            assert!(
                output.text.contains(example.expect),
                "{}: {}",
                example.title,
                output.text
            );
        }
    }

    #[test]
    fn sends_query_headers_auth_and_bodies() {
        let address = server();
        let out = call(json!({
            "url": format!("http://{address}/get"),
            "query": ["q=a b", "x=1&2"],
            "headers": ["X-Trace: abc"],
            "user": "ann:pw",
        }))
        .unwrap();
        assert_eq!(out.data["status"], 200);
        assert_eq!(out.data["json"]["target"], "/get?q=a+b&x=1%262");
        assert_eq!(out.data["json"]["headers"]["x-trace"], "abc");
        assert_eq!(
            out.data["json"]["headers"]["authorization"],
            "Basic YW5uOnB3"
        );
        let form = call(json!({ "url": format!("http://{address}/f"), "form": ["a=1", "b=x y"] }))
            .unwrap();
        assert_eq!(form.data["json"]["method"], "POST");
        assert_eq!(form.data["json"]["body"], "a=1&b=x+y");
        let multipart =
            call(json!({ "url": format!("http://{address}/m"), "multipart": ["name=Ann"] }))
                .unwrap();
        assert!(
            multipart.data["json"]["headers"]["content-type"]
                .as_str()
                .unwrap()
                .starts_with("multipart/form-data; boundary=")
        );
        assert!(
            multipart.data["json"]["body"]
                .as_str()
                .unwrap()
                .contains("name=\"name\"")
        );
        let head =
            call(json!({ "url": format!("http://{address}/get"), "method": "HEAD" })).unwrap();
        assert_eq!(head.data["bytes"], 0);
    }

    #[test]
    fn follows_or_stops_at_redirects() {
        let address = server();
        let followed = call(json!({ "url": format!("http://{address}/redirect") })).unwrap();
        assert_eq!(followed.data["status"], 200);
        assert_eq!(followed.data["json"]["target"], "/get?from=redirect");
        assert_eq!(followed.data["redirects"].as_array().unwrap().len(), 2);
        let stopped =
            call(json!({ "url": format!("http://{address}/redirect"), "max_redirects": 0 }))
                .unwrap();
        assert_eq!(stopped.data["status"], 302);
        let curl = call(json!({ "curl": format!("curl http://{address}/redirect") })).unwrap();
        assert_eq!(curl.data["status"], 302);
        let curl = call(json!({ "curl": format!("curl -L http://{address}/redirect") })).unwrap();
        assert_eq!(curl.data["status"], 200);
    }

    #[test]
    fn saves_binary_bodies_and_reports_errors() {
        let address = server();
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("logo.png");
        let saved = call(json!({ "url": format!("http://{address}/image.png"), "output": target.display().to_string() })).unwrap();
        assert_eq!(
            std::fs::read(&target).unwrap()[..4],
            [0x89, b'P', b'N', b'G']
        );
        assert_eq!(saved.files, vec![target]);
        let inline = call(json!({ "url": format!("http://{address}/image.png") })).unwrap();
        assert_eq!(inline.files, Vec::<std::path::PathBuf>::new());
        assert_eq!(inline.data["bytes"], 8);
        assert_eq!(inline.data["content_type"], "image/png");
        assert!(
            inline.data["body_note"]
                .as_str()
                .unwrap()
                .contains("pass `output` to save it")
        );
        assert!(inline.data.get("saved").is_none());
        let missing = call(json!({ "url": format!("http://{address}/missing") })).unwrap_err();
        assert_eq!(
            crate::spec::ErrorKind::of(&missing),
            crate::spec::ErrorKind::Failed
        );
        let message = missing.to_string();
        assert!(message.contains("404 Not Found: nothing here"), "{message}");
        assert!(message.contains("allow_error_status"), "{message}");
        let allowed =
            call(json!({ "url": format!("http://{address}/missing"), "allow_error_status": true }))
                .unwrap();
        assert_eq!(allowed.data["status"], 404);
        assert!(allowed.text.contains("nothing here"));
        let slow = call(json!({ "url": format!("http://{address}/slow"), "timeout": 0.3 }));
        assert!(slow.unwrap_err().to_string().contains("timed out"));
        let both =
            call(json!({ "url": format!("http://{address}/x"), "json_body": "{}", "data": "x" }));
        assert!(
            both.unwrap_err()
                .downcast_ref::<crate::spec::Invalid>()
                .is_some()
        );
        let bad = call(json!({ "url": format!("http://{address}/x"), "json_body": "{nope" }));
        assert!(
            bad.unwrap_err()
                .downcast_ref::<crate::spec::Invalid>()
                .is_some()
        );
        let scheme = call(json!({ "url": "ftp://example.com/x" }));
        assert!(
            scheme
                .unwrap_err()
                .downcast_ref::<crate::spec::Invalid>()
                .is_some()
        );
    }

    #[test]
    fn mcp_marks_the_tool_as_open_world() {
        let tool = find("http-client").unwrap().tool;
        assert!(tool.network && tool.writes);
        let other = find("base64").unwrap().tool;
        assert!(!other.network);
    }
}
