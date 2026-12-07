use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, BufReader, Read as _, Write as _};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use serde_json::{Map, Value, json};

use crate::cli::{describe_value, run_tool};
use crate::registry::{self, Category, Found};
use crate::spec::{self, Kind, Param};

mod http;
mod page;

use http::{Body, Request, Response};

const DEFAULT_PORT: u16 = 5466;
const HOST: &str = "kimoyo.localhost";
const LOCAL_NAMES: [&str; 4] = [HOST, "localhost", "127.0.0.1", "[::1]"];
const JSON_MAX: u64 = 64 * 1024 * 1024;
const NAME_MAX: usize = 200;

const STYLE: &str = include_str!("serve/ui/app.css");
const SCRIPT: &str = include_str!("serve/ui/app.js");
const ICON: &str = include_str!("serve/ui/icon.svg");
const ICONS: &str = include_str!("serve/ui/icons.svg");
const TEXT_PREVIEW_MAX: u64 = 512 * 1024;

pub fn command() -> Command {
    Command::new("serve")
        .about("Open every tool in a local web app with a JSON API, at http://kimoyo.localhost")
        .arg(
            Arg::new("port")
                .long("port")
                .short('p')
                .value_name("PORT")
                .value_parser(value_parser!(u16).range(1..))
                .help(format!("Port to listen on [default: {DEFAULT_PORT}]")),
        )
        .arg(
            Arg::new("no_open")
                .long("no-open")
                .action(ArgAction::SetTrue)
                .help("Do not open the browser"),
        )
}

type Preview = Arc<(Vec<u8>, &'static str)>;

struct Server {
    port: u16,
    workspace: PathBuf,
    next: AtomicU64,
    downloads: Mutex<HashMap<u64, PathBuf>>,
    previews: Mutex<HashMap<u64, Preview>>,
}

impl Server {
    fn id(&self) -> u64 {
        self.next.fetch_add(1, Ordering::Relaxed)
    }

    fn folder(&self, kind: &str) -> Result<PathBuf> {
        let folder = self.workspace.join(kind).join(self.id().to_string());
        fs::create_dir_all(&folder)
            .with_context(|| format!("failed to create {}", folder.display()))?;
        Ok(folder)
    }

    fn publish(&self, path: &Path) -> Value {
        let id = self.id();
        drop(
            self.downloads
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(id, path.to_path_buf()),
        );
        describe_file(&id.to_string(), path)
    }

    fn path_of(&self, id: &str) -> Option<PathBuf> {
        let id = id.parse::<u64>().ok()?;
        self.downloads
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&id)
            .cloned()
    }
}

fn describe_file(id: &str, path: &Path) -> Value {
    let bytes = fs::metadata(path)
        .map(|meta| meta.len())
        .unwrap_or_default();
    let preview = crate::tools::preview::previewable(path).then(|| format!("/files/{id}/preview"));
    let view = page::view_kind(path);
    json!({
        "name": file_name(path),
        "path": path.display().to_string(),
        "bytes": bytes,
        "type": mime_guess::from_path(path).first_or_octet_stream().essence_str(),
        "url": format!("/files/{id}"),
        "preview": preview,
        "view": view,
        "viewer": view.map(|_| format!("/view/{id}")),
    })
}

pub fn run(matches: &ArgMatches, json: bool) -> Result<()> {
    let requested = matches.get_one::<u16>("port").copied();
    let open = !matches.get_flag("no_open");
    let port = requested.unwrap_or(DEFAULT_PORT);
    let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, port)) {
        Ok(listener) => listener,
        Err(error) if error.kind() == io::ErrorKind::AddrInUse => {
            if is_kimoyo(port) {
                let url = address(port);
                announce(&url, json, true)?;
                if open {
                    open_browser(&url);
                }
                return Ok(());
            }
            if requested.is_some() {
                return Err(anyhow::Error::new(spec::Invalid(format!(
                    "port {port} is already in use; pick another with --port"
                ))));
            }
            TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).context("failed to open a local port")?
        }
        Err(error) => return Err(error).context(format!("failed to listen on port {port}")),
    };
    let port = listener.local_addr()?.port();
    let workspace = std::env::temp_dir().join(format!("kimoyo-serve-{port}"));
    match fs::remove_dir_all(&workspace) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            return Err(error).context(format!("failed to clear {}", workspace.display()));
        }
        _ => {}
    }
    fs::create_dir_all(&workspace)
        .with_context(|| format!("failed to create {}", workspace.display()))?;
    crate::cli::ISOLATE.store(true, Ordering::Relaxed);
    let server = Arc::new(Server {
        port,
        workspace,
        next: AtomicU64::new(1),
        downloads: Mutex::new(HashMap::new()),
        previews: Mutex::new(HashMap::new()),
    });
    if let Ok(second) = TcpListener::bind((Ipv6Addr::LOCALHOST, port)) {
        let server = Arc::clone(&server);
        drop(thread::spawn(move || accept(&server, &second)));
    }
    let url = address(port);
    announce(&url, json, false)?;
    if open {
        open_browser(&url);
    }
    accept(&server, &listener);
    Ok(())
}

fn address(port: u16) -> String {
    format!("http://{HOST}:{port}")
}

fn announce(url: &str, json: bool, already: bool) -> Result<()> {
    let mut stdout = io::stdout().lock();
    if json {
        writeln!(
            stdout,
            "{}",
            json!({ "url": url, "already_running": already })
        )?;
    } else if already {
        writeln!(stdout, "Kimoyo is already running at {url}")?;
    } else {
        writeln!(stdout, "Kimoyo is running at {url}\nPress Ctrl+C to stop.")?;
    }
    stdout.flush()?;
    Ok(())
}

fn is_kimoyo(port: u16) -> bool {
    let probe = || -> Result<bool> {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let mut stream = TcpStream::connect_timeout(&address, Duration::from_millis(500))?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        write!(
            stream,
            "GET /api/health HTTP/1.1\r\nHost: {HOST}:{port}\r\nConnection: close\r\n\r\n"
        )?;
        let mut reply = String::new();
        stream.read_to_string(&mut reply)?;
        Ok(reply.contains("\"name\":\"kimoyo\""))
    };
    probe().unwrap_or(false)
}

fn open_browser(url: &str) {
    use std::process::{Command as Process, Stdio};
    let mut command = if cfg!(target_os = "macos") {
        Process::new("open")
    } else if cfg!(windows) {
        let mut command = Process::new("cmd");
        command.args(["/C", "start", ""]);
        command
    } else {
        Process::new("xdg-open")
    };
    drop(
        command
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn(),
    );
}

fn accept(server: &Arc<Server>, listener: &TcpListener) {
    for stream in listener.incoming().flatten() {
        let server = Arc::clone(server);
        drop(thread::spawn(move || handle(&server, stream)));
    }
}

fn handle(server: &Server, stream: TcpStream) {
    drop(stream.set_read_timeout(Some(Duration::from_secs(120))));
    let Ok(read_half) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(read_half);
    let mut writer = stream;
    let response = match http::read_request(&mut reader) {
        Ok(Some(request)) => {
            route(server, &request, &mut reader).compress(request.header("accept-encoding"))
        }
        Ok(None) => return,
        Err(error) => Response::error(400, &format!("{error:#}")),
    };
    drop(http::write_response(&mut writer, response));
}

fn local(value: &str, port: u16, scheme: &str) -> bool {
    LOCAL_NAMES
        .iter()
        .any(|name| value.eq_ignore_ascii_case(&format!("{scheme}{name}:{port}")))
}

fn route(server: &Server, request: &Request, reader: &mut BufReader<TcpStream>) -> Response {
    if !request
        .header("host")
        .is_some_and(|host| local(host, server.port, ""))
    {
        return Response::error(403, "requests must come from this computer");
    }
    let method = request.method.as_str();
    if method != "GET"
        && (request.header("x-kimoyo").is_none()
            || request
                .header("origin")
                .is_some_and(|origin| !local(origin, server.port, "http://")))
    {
        return Response::error(403, "cross-site requests are refused");
    }
    let path = request.path.as_str();
    match (method, path) {
        ("GET", "/app.css") => asset("text/css; charset=utf-8", "app.css", STYLE),
        ("GET", "/app.js") => asset("text/javascript; charset=utf-8", "app.js", SCRIPT),
        ("GET", "/icon.svg") => asset("image/svg+xml", "icon.svg", ICON),
        ("GET", "/icons.svg") => asset("image/svg+xml", "icons.svg", ICONS),
        ("GET", "/") => {
            let query = request.param("q").unwrap_or("").trim();
            let main = if query.is_empty() {
                page::home(request.param("category").and_then(Category::from_slug))
            } else {
                page::results(query)
            };
            html_page(request, "", query, false, &main)
        }
        ("GET", "/api") => {
            let base = format!("http://{}", request.header("host").unwrap_or(HOST));
            html_page(request, "API", "", true, &page::api(&base))
        }
        ("GET", _) if path.starts_with("/view/") => view(server, path.trim_start_matches("/view/")),
        ("GET", "/api/health") => Response::json(
            200,
            &json!({ "name": "kimoyo", "version": env!("CARGO_PKG_VERSION") }),
        ),
        ("GET", "/api/tools") => Response::json(200, &catalog()),
        ("GET", "/api/search") => Response::json(200, &search(request.param("q").unwrap_or(""))),
        ("POST", "/api/upload") => upload(server, request, reader),
        ("GET", _) if path.starts_with("/api/tools/") => {
            describe(path.trim_start_matches("/api/tools/"))
        }
        ("POST", _) if path.starts_with("/api/tools/") => execute(
            server,
            path.trim_start_matches("/api/tools/"),
            request,
            reader,
        ),
        ("GET", _) if path.starts_with("/files/") => {
            let rest = path.trim_start_matches("/files/");
            match rest.split_once('/') {
                Some((id, "preview")) => preview(server, id),
                Some(_) => Response::error(404, "no such file"),
                None => download(server, rest, request),
            }
        }
        ("GET", _) if !path.starts_with("/api/") && path[1..].find('/').is_none() => {
            let name = &path[1..];
            if let Some(found) = find(name) {
                html_page(
                    request,
                    &page::title(found.alias.map_or(found.tool.name, |alias| alias.name)),
                    "",
                    false,
                    &page::tool(&found),
                )
            } else {
                let mut response = html_page(request, "Not found", "", false, &page::not_found());
                response.status = 404;
                response
            }
        }
        (_, _) if path.starts_with("/api/") => Response::error(404, "no such endpoint"),
        _ => Response::error(405, "method not allowed"),
    }
}

fn html(text: String) -> Response {
    Response::new(
        200,
        "text/html; charset=utf-8",
        Body::Bytes(text.into_bytes()),
    )
    .header("Cache-Control", "no-cache".to_owned())
}

fn html_page(request: &Request, title: &str, query: &str, api: bool, main: &str) -> Response {
    if request.header("x-fragment").is_some() {
        return html(main.to_owned());
    }
    let frame = page::Frame {
        theme: page::Theme::from_cookie(request.header("cookie")),
        title,
        query,
        api,
    };
    html(page::layout(&frame, main))
}

fn view(server: &Server, id: &str) -> Response {
    let Some(path) = server.path_of(id) else {
        return Response::error(404, "no such file");
    };
    let file = describe_file(id, &path);
    let text = (file.get("view").and_then(Value::as_str) == Some("text")).then(|| {
        let mut bytes = Vec::new();
        drop(
            File::open(&path)
                .and_then(|handle| handle.take(TEXT_PREVIEW_MAX).read_to_end(&mut bytes)),
        );
        let mut text = String::from_utf8_lossy(&bytes).into_owned();
        let total = file
            .get("bytes")
            .and_then(Value::as_u64)
            .unwrap_or_default();
        if total > TEXT_PREVIEW_MAX {
            text.push_str(&format!(
                "\n\u{2026} showing the first 512 KB of {}",
                crate::output::human_bytes(total)
            ));
        }
        text
    });
    html(page::viewer(&file, text.as_deref()))
}

fn asset(content_type: &str, name: &str, text: &'static str) -> Response {
    let body = live_asset(name).map_or(Body::Static(text.as_bytes()), Body::Bytes);
    Response::new(200, content_type, body).header("Cache-Control", "no-cache".to_owned())
}

#[cfg(debug_assertions)]
fn live_asset(name: &str) -> Option<Vec<u8>> {
    std::env::var_os("KIMOYO_UI_DIR").and_then(|dir| fs::read(Path::new(&dir).join(name)).ok())
}

#[cfg(not(debug_assertions))]
const fn live_asset(_name: &str) -> Option<Vec<u8>> {
    None
}

fn visible(found: &Found) -> bool {
    found.tool.for_agents()
}

fn catalog() -> Value {
    let tools: Vec<Value> = registry::tools()
        .iter()
        .filter(|tool| tool.for_agents())
        .map(|tool| {
            json!({
                "name": tool.name,
                "category": tool.category.slug(),
                "summary": tool.summary,
                "files": tool.params.iter().any(|param| matches!(param.kind, Kind::File | Kind::Files { .. })),
            })
        })
        .collect();
    let categories: Vec<Value> = Category::ALL
        .iter()
        .map(|category| json!({ "slug": category.slug(), "label": category.label() }))
        .collect();
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "categories": categories,
        "tools": tools,
    })
}

fn search(query: &str) -> Value {
    let (_, mut data) = registry::search(query, None).render(60);
    if let Some(items) = data.get_mut("tools").and_then(Value::as_array_mut) {
        items.retain(|item| {
            item.get("name")
                .and_then(Value::as_str)
                .and_then(registry::find)
                .is_some_and(|found| visible(&found))
        });
    }
    data
}

fn find(name: &str) -> Option<Found> {
    registry::find(name).filter(visible)
}

fn describe(name: &str) -> Response {
    let Some(found) = find(name) else {
        return Response::error(404, &format!("no tool named `{name}`"));
    };
    let mut value = describe_value(&found);
    if let Some(object) = value.as_object_mut() {
        drop(object.insert("tool".to_owned(), Value::String(found.tool.name.to_owned())));
        drop(object.insert("params".to_owned(), Value::Array(form(&found))));
    }
    Response::json(200, &value)
}

fn form(found: &Found) -> Vec<Value> {
    let preset = found.preset_values();
    found
        .tool
        .params
        .iter()
        .filter(|param| {
            !matches!(param.kind, Kind::Out)
                && param.name != "overwrite"
                && !preset.contains_key(param.name)
        })
        .map(field)
        .collect()
}

fn field(param: &Param) -> Value {
    let mut value = json!({
        "name": param.name,
        "help": param.help,
        "required": param.required,
        "default": param.default,
    });
    let extra = match param.kind {
        Kind::Text { min, max, .. } => {
            json!({ "kind": "text", "min": min, "max": max, "long": max > spec::SHORT_MAX })
        }
        Kind::Int { min, max } => json!({ "kind": "int", "min": min, "max": max }),
        Kind::Float { min, max } => json!({ "kind": "float", "min": min, "max": max }),
        Kind::Bool => json!({ "kind": "bool" }),
        Kind::Choice(options) => json!({ "kind": "choice", "options": options }),
        Kind::File => json!({ "kind": "file" }),
        Kind::Files { min, max } => json!({ "kind": "files", "min": min, "max": max }),
        Kind::Dir => json!({ "kind": "dir" }),
        Kind::Out => json!({ "kind": "out" }),
        Kind::List { min, max, .. } => json!({ "kind": "list", "min": min, "max": max }),
        Kind::Json => json!({ "kind": "json" }),
    };
    if let (Some(target), Value::Object(source)) = (value.as_object_mut(), extra) {
        target.extend(source);
    }
    value
}

fn read_json(request: &Request, reader: &mut BufReader<TcpStream>) -> Result<Map<String, Value>> {
    if request.length > JSON_MAX {
        return Err(spec::invalid("the request body is too large"));
    }
    let mut bytes = Vec::with_capacity(request.length as usize);
    reader
        .take(request.length)
        .read_to_end(&mut bytes)
        .context("failed to read the request body")?;
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(Map::new());
    }
    match serde_json::from_slice(&bytes) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(spec::invalid("the request body must be a JSON object")),
        Err(error) => Err(spec::invalid(format!(
            "the request body is not valid JSON: {error}"
        ))),
    }
}

fn failure(error: &anyhow::Error) -> Response {
    let kind = spec::ErrorKind::of(error);
    let status = match kind {
        spec::ErrorKind::Invalid | spec::ErrorKind::Unsupported => 422,
        spec::ErrorKind::Cancelled | spec::ErrorKind::Failed => 500,
    };
    Response::json(
        status,
        &json!({ "error": format!("{error:#}"), "kind": kind.label() }),
    )
}

fn execute(
    server: &Server,
    name: &str,
    request: &Request,
    reader: &mut BufReader<TcpStream>,
) -> Response {
    let Some(found) = find(name) else {
        return Response::error(404, &format!("no tool named `{name}`"));
    };
    let mut map = match read_json(request, reader) {
        Ok(map) => map,
        Err(error) => return failure(&error),
    };
    if found.tool.writes && found.tool.param("output").is_some() && !map.contains_key("output") {
        match server.folder("out") {
            Ok(folder) => drop(map.insert(
                "output".to_owned(),
                Value::String(format!("{}{}", folder.display(), std::path::MAIN_SEPARATOR)),
            )),
            Err(error) => return failure(&error),
        }
    }
    match run_tool(&found, map) {
        Ok(output) => {
            let files: Vec<Value> = output
                .files
                .iter()
                .filter(|path| path.is_file())
                .map(|path| server.publish(path))
                .collect();
            if request
                .header("accept")
                .is_some_and(|accept| accept.contains("text/html"))
            {
                return html(page::result(&output.text, &output.data, &files));
            }
            Response::json(
                200,
                &json!({ "text": output.text, "data": output.data, "files": files }),
            )
        }
        Err(error) => failure(&error),
    }
}

fn clean_name(raw: &str) -> String {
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

fn upload(server: &Server, request: &Request, reader: &mut BufReader<TcpStream>) -> Response {
    if request.length > spec::FILE_MAX {
        return Response::error(413, "files larger than 2 GB are not supported");
    }
    let name = clean_name(request.param("name").unwrap_or("file"));
    let saved = server.folder("in").and_then(|folder| {
        let path = folder.join(&name);
        let mut file =
            File::create(&path).with_context(|| format!("failed to create {}", path.display()))?;
        let copied = io::copy(&mut reader.take(request.length), &mut file)
            .context("failed to receive the upload")?;
        if copied != request.length {
            anyhow::bail!("the upload ended early");
        }
        Ok(path)
    });
    match saved {
        Ok(path) => Response::json(200, &server.publish(&path)),
        Err(error) => failure(&error),
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_owned())
}

fn encode(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn preview(server: &Server, id: &str) -> Response {
    let Some(key) = id.parse::<u64>().ok() else {
        return Response::error(404, "no such file");
    };
    let cached = server
        .previews
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&key)
        .cloned();
    let made = if let Some(made) = cached {
        made
    } else {
        let Some(path) = server.path_of(id) else {
            return Response::error(404, "no such file");
        };
        match crate::tools::preview::encode(&path) {
            Ok(made) => {
                let made = Arc::new(made);
                drop(
                    server
                        .previews
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .insert(key, Arc::clone(&made)),
                );
                made
            }
            Err(error) => return failure(&error),
        }
    };
    Response::new(200, made.1, Body::Bytes(made.0.clone()))
        .header("Cache-Control", "private, max-age=3600".to_owned())
}

#[derive(Debug, PartialEq, Eq)]
enum Range {
    Whole,
    Part(u64, u64),
    Unsatisfiable,
}

fn byte_range(header: Option<&str>, length: u64) -> Range {
    parse_range(header, length).unwrap_or(Range::Whole)
}

fn parse_range(header: Option<&str>, length: u64) -> Option<Range> {
    let spec = header?.trim().strip_prefix("bytes=")?;
    if spec.contains(',') {
        return None;
    }
    let (start, end) = spec.split_once('-')?;
    let range = match (start.trim(), end.trim()) {
        ("", suffix) => {
            let suffix: u64 = suffix.parse().ok()?;
            (suffix > 0 && length > 0).then(|| (length.saturating_sub(suffix), length - 1))
        }
        (start, "") => {
            let start: u64 = start.parse().ok()?;
            (start < length).then(|| (start, length - 1))
        }
        (start, end) => {
            let (start, end): (u64, u64) = (start.parse().ok()?, end.parse().ok()?);
            (start <= end && start < length).then(|| (start, end.min(length - 1)))
        }
    };
    Some(range.map_or(Range::Unsatisfiable, |(start, end)| Range::Part(start, end)))
}

fn download(server: &Server, id: &str, request: &Request) -> Response {
    use std::io::{Seek as _, SeekFrom};
    let Some(path) = server.path_of(id) else {
        return Response::error(404, "no such file");
    };
    let opened = File::open(&path).and_then(|file| {
        let length = file.metadata()?.len();
        Ok((file, length))
    });
    let Ok((mut file, length)) = opened else {
        return Response::error(404, "the file is gone");
    };
    let (status, body, range) = match byte_range(request.header("range"), length) {
        Range::Whole => (200, Body::File(file, length), None),
        Range::Unsatisfiable => {
            return Response::error(416, "the requested range is outside the file")
                .header("Content-Range", format!("bytes */{length}"));
        }
        Range::Part(start, end) => {
            if file.seek(SeekFrom::Start(start)).is_err() {
                return Response::error(500, "failed to read the file");
            }
            (
                206,
                Body::File(file, end - start + 1),
                Some(format!("bytes {start}-{end}/{length}")),
            )
        }
    };
    let name = file_name(&path);
    let disposition = if request.param("download").is_some() {
        "attachment"
    } else {
        "inline"
    };
    let fallback: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() && c != '"' && c != '\\' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let mime = mime_guess::from_path(&path).first_or_octet_stream();
    let mut response = Response::new(status, mime.essence_str(), body)
        .header("Accept-Ranges", "bytes".to_owned())
        .header(
            "Content-Disposition",
            format!(
                "{disposition}; filename=\"{fallback}\"; filename*=UTF-8''{}",
                encode(&name)
            ),
        )
        .header("Cache-Control", "no-store".to_owned());
    if let Some(range) = range {
        response = response.header("Content-Range", range);
    }
    if mime.essence_str() != "application/pdf" {
        response = response.header("Content-Security-Policy", "sandbox".to_owned());
    }
    response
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
    fn only_local_hosts_are_accepted() {
        assert!(local("kimoyo.localhost:5466", 5466, ""));
        assert!(local("127.0.0.1:5466", 5466, ""));
        assert!(local("http://localhost:5466", 5466, "http://"));
        assert!(!local("evil.example:5466", 5466, ""));
        assert!(!local("kimoyo.localhost:80", 5466, ""));
    }

    #[test]
    fn every_tool_has_a_form() {
        for tool in registry::tools().iter().filter(|tool| tool.for_agents()) {
            let found = Found { tool, alias: None };
            for item in form(&found) {
                assert!(item["kind"].is_string(), "{}: {item}", tool.name);
            }
        }
    }

    #[test]
    fn byte_ranges_follow_rfc_9110() {
        assert_eq!(byte_range(None, 100), Range::Whole);
        assert_eq!(byte_range(Some("bytes=0-9"), 100), Range::Part(0, 9));
        assert_eq!(byte_range(Some("bytes=90-"), 100), Range::Part(90, 99));
        assert_eq!(byte_range(Some("bytes=-10"), 100), Range::Part(90, 99));
        assert_eq!(byte_range(Some("bytes=50-500"), 100), Range::Part(50, 99));
        assert_eq!(byte_range(Some("bytes=100-"), 100), Range::Unsatisfiable);
        assert_eq!(byte_range(Some("bytes=0-1,5-6"), 100), Range::Whole);
        assert_eq!(byte_range(Some("items=0-1"), 100), Range::Whole);
    }

    #[test]
    fn download_names_are_encoded() {
        assert_eq!(encode("a b.pdf"), "a%20b.pdf");
    }
}
