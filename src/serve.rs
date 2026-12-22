use std::fs;
use std::io::{self, BufReader, Read as _, Write as _};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
#[cfg(debug_assertions)]
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use serde_json::{Map, Value, json};

use crate::cli::{describe_value, run_tool};
use crate::registry::{self, Category, Found};
use crate::spec::{self, Kind, Param};

mod copy;
mod editors;
mod history;
mod http;
mod job;
pub(crate) mod page;
mod save;
pub(crate) mod shapes;
mod store;
pub(crate) mod workspace;

use http::{Body, Request, Response};

const DEFAULT_PORT: u16 = 5466;
const PORT_SPAN: u16 = 100;
const HOST: &str = "kimoyo.localhost";
const LOCAL_NAMES: [&str; 4] = [HOST, "localhost", "127.0.0.1", "[::1]"];
const JSON_MAX: u64 = 64 * 1024 * 1024;
const WORKSPACE_PREFIX: &str = "kimoyo-serve-";
const DRAIN_MAX: u64 = 64 * 1024 * 1024;
const CLEAN_EVERY: Duration = Duration::from_hours(1);

const STYLE: &str = include_str!("serve/ui/app.css");
const SCRIPT: &str = include_str!("serve/ui/app.js");
const ICON: &str = include_str!("serve/ui/icon.svg");
const ICONS: &str = include_str!("serve/ui/icons.svg");

pub fn command() -> Command {
    Command::new("serve")
        .about("Open every tool in a local web app with a JSON API, at http://kimoyo.localhost")
        .arg(
            Arg::new("port")
                .long("port")
                .short('p')
                .value_name("PORT")
                .value_parser(value_parser!(u16).range(1..))
                .help(format!(
                    "Port to listen on [default: the first free port from {DEFAULT_PORT}]"
                )),
        )
        .arg(
            Arg::new("no_open")
                .long("no-open")
                .action(ArgAction::SetTrue)
                .help("Do not open the browser"),
        )
        .arg(
            Arg::new("background")
                .long("background")
                .short('b')
                .action(ArgAction::SetTrue)
                .help("Keep serving in the background and return to the prompt, without opening a browser; closing the terminal does not stop it"),
        )
        .arg(
            Arg::new("status")
                .long("status")
                .action(ArgAction::SetTrue)
                .conflicts_with_all(["background", "no_open"])
                .help("Show every running Kimoyo server, or only the one on --port"),
        )
        .arg(
            Arg::new("stop")
                .long("stop")
                .action(ArgAction::SetTrue)
                .conflicts_with_all(["background", "no_open", "status"])
                .help("Stop every running Kimoyo server, or only the one on --port"),
        )
        .arg(
            Arg::new("detached")
                .long("detached")
                .action(ArgAction::SetTrue)
                .hide(true),
        )
}

struct Server {
    port: u16,
    workspace: PathBuf,
    jobs: job::Jobs,
    saved: save::Saved,
    background: bool,
}

pub fn run(matches: &ArgMatches, json: bool) -> Result<()> {
    let requested = matches.get_one::<u16>("port").copied();
    let open = !matches.get_flag("no_open");
    if matches.get_flag("status") {
        return status(requested, json);
    }
    if matches.get_flag("stop") {
        return stop(requested, json);
    }
    if matches.get_flag("background") {
        return background(requested, json);
    }
    let detached = matches.get_flag("detached");
    if detached {
        leave_terminal()?;
    }
    let listener = match claim(requested)? {
        Slot::Free(listener) => listener,
        Slot::Running(port) => {
            let url = address(port);
            announce(&url, json, true)?;
            if open {
                open_browser(&url);
            }
            return Ok(());
        }
    };
    let port = listener.local_addr()?.port();
    let workspace = std::env::temp_dir().join(format!("{WORKSPACE_PREFIX}{port}"));
    match fs::remove_dir_all(&workspace) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            return Err(error).context(format!("failed to clear {}", workspace.display()));
        }
        _ => {}
    }
    fs::create_dir_all(&workspace)
        .with_context(|| format!("failed to create {}", workspace.display()))?;
    crate::cli::ISOLATE.store(true, Ordering::Relaxed);
    let jobs = job::Jobs::open(store::Store::open(store::Store::locate()?)?);
    let sweeper = jobs.clone();
    drop(thread::spawn(move || {
        loop {
            sweeper.clean();
            thread::sleep(CLEAN_EVERY);
        }
    }));
    let server = Arc::new(Server {
        port,
        workspace,
        jobs,
        saved: save::Saved::default(),
        background: detached,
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

enum Slot {
    Free(TcpListener),
    Running(u16),
}

fn claim(requested: Option<u16>) -> Result<Slot> {
    let ports = requested.map_or(
        DEFAULT_PORT..=DEFAULT_PORT.saturating_add(PORT_SPAN),
        |port| port..=port,
    );
    for port in ports {
        if !answers(port) {
            match TcpListener::bind((Ipv4Addr::LOCALHOST, port)) {
                Ok(listener) => return Ok(Slot::Free(listener)),
                Err(error) if error.kind() == io::ErrorKind::AddrInUse => {}
                Err(error) => {
                    return Err(error).context(format!("failed to listen on port {port}"));
                }
            }
        }
        if health(port).is_some() {
            return Ok(Slot::Running(port));
        }
    }
    let message = requested.map_or_else(
        || {
            format!(
                "every port from {DEFAULT_PORT} to {} is in use; pick one with --port",
                DEFAULT_PORT.saturating_add(PORT_SPAN)
            )
        },
        |port| format!("port {port} is already in use; pick another with --port"),
    );
    Err(anyhow::Error::new(spec::Invalid(message)))
}

fn answers(port: u16) -> bool {
    [
        SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
        SocketAddr::from((Ipv6Addr::LOCALHOST, port)),
    ]
    .iter()
    .any(|address| TcpStream::connect_timeout(address, Duration::from_millis(300)).is_ok())
}

pub fn address(port: u16) -> String {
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

fn local_request(port: u16, method: &str, path: &str) -> Result<(u16, String)> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_millis(500))?;
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: {HOST}:{port}\r\nX-Kimoyo: 1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply)?;
    let status = reply
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap_or_default();
    let body = reply
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.to_owned())
        .unwrap_or_default();
    Ok((status, body))
}

fn health(port: u16) -> Option<Value> {
    let (status, body) = local_request(port, "GET", "/api/health").ok()?;
    let value: Value = serde_json::from_str(&body).ok()?;
    (status == 200 && value.get("name").and_then(Value::as_str) == Some("kimoyo")).then_some(value)
}

fn print_line(json: bool, value: &Value, text: &str) -> Result<()> {
    let mut stdout = io::stdout().lock();
    if json {
        writeln!(stdout, "{value}")?;
    } else {
        writeln!(stdout, "{text}")?;
    }
    stdout.flush()?;
    Ok(())
}

fn port_hint(port: u16) -> String {
    if port == DEFAULT_PORT {
        String::new()
    } else {
        format!(" --port {port}")
    }
}

fn running(requested: Option<u16>) -> Vec<Session> {
    requested.map_or_else(sessions, |port| session(port).into_iter().collect())
}

fn not_running(requested: Option<u16>) -> String {
    requested.map_or_else(
        || "Kimoyo is not running".to_owned(),
        |port| format!("Kimoyo is not running on port {port}"),
    )
}

fn status(requested: Option<u16>, json: bool) -> Result<()> {
    let found = running(requested);
    let lines: Vec<String> = found
        .iter()
        .map(|session| {
            format!(
                "Kimoyo {} is running at {} (process {}{})",
                session.version,
                address(session.port),
                session.pid,
                if session.background {
                    ", in the background"
                } else {
                    ""
                }
            )
        })
        .collect();
    let text = if lines.is_empty() {
        not_running(requested)
    } else {
        lines.join("\n")
    };
    let listed: Vec<Value> = found.iter().map(Session::describe).collect();
    print_line(
        json,
        &json!({ "running": !listed.is_empty(), "sessions": listed }),
        &text,
    )
}

fn stop(requested: Option<u16>, json: bool) -> Result<()> {
    let found = running(requested);
    let mut stopped = Vec::new();
    let mut lines = Vec::new();
    for session in &found {
        halt(session.port)?;
        let url = address(session.port);
        lines.push(format!("Stopped Kimoyo at {url}"));
        stopped.push(url);
    }
    let text = if lines.is_empty() {
        not_running(requested)
    } else {
        lines.join("\n")
    };
    print_line(json, &json!({ "stopped": stopped }), &text)
}

pub fn halt(port: u16) -> Result<()> {
    let (code, _) = local_request(port, "POST", "/api/shutdown")?;
    if code != 200 {
        anyhow::bail!("Kimoyo on port {port} refused to stop (HTTP {code})");
    }
    for _ in 0..100 {
        if health(port).is_none() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(100));
    }
    anyhow::bail!("Kimoyo on port {port} did not stop in time")
}

pub struct Session {
    pub port: u16,
    pub pid: u64,
    pub version: String,
    pub background: bool,
}

impl Session {
    fn describe(&self) -> Value {
        json!({
            "url": address(self.port),
            "port": self.port,
            "pid": self.pid,
            "version": self.version,
            "background": self.background,
        })
    }
}

fn session(port: u16) -> Option<Session> {
    let info = health(port)?;
    let pid = info.get("pid").and_then(Value::as_u64).unwrap_or_default();
    Some(Session {
        port,
        pid,
        version: info.get("version")?.as_str()?.to_owned(),
        background: info
            .get("background")
            .and_then(Value::as_bool)
            .unwrap_or_else(|| leads_session(pid)),
    })
}

pub fn sessions() -> Vec<Session> {
    let Ok(entries) = fs::read_dir(std::env::temp_dir()) else {
        return Vec::new();
    };
    let mut ports: Vec<u16> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| {
            entry
                .file_name()
                .to_str()?
                .strip_prefix(WORKSPACE_PREFIX)?
                .parse()
                .ok()
        })
        .collect();
    ports.sort_unstable();
    ports.dedup();
    ports.into_iter().filter_map(session).collect()
}

#[cfg(unix)]
fn leads_session(pid: u64) -> bool {
    i32::try_from(pid)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
        .is_some_and(|pid| rustix::process::getsid(Some(pid)).is_ok_and(|session| session == pid))
}

#[cfg(not(unix))]
const fn leads_session(_pid: u64) -> bool {
    false
}

#[cfg(unix)]
fn leave_terminal() -> Result<()> {
    rustix::process::setsid().context("cannot leave the terminal session")?;
    Ok(())
}

#[cfg(not(unix))]
#[expect(clippy::unnecessary_wraps)]
fn leave_terminal() -> Result<()> {
    Ok(())
}

#[cfg(windows)]
fn detach(command: &mut std::process::Command) {
    use std::os::windows::process::CommandExt as _;
    command.creation_flags(0x0000_0008 | 0x0000_0200);
}

#[cfg(not(windows))]
fn detach(_command: &mut std::process::Command) {}

fn background(requested: Option<u16>, json: bool) -> Result<()> {
    use std::process::{Command as Process, Stdio};
    let port = match claim(requested)? {
        Slot::Free(listener) => listener.local_addr()?.port(),
        Slot::Running(port) => return announce(&address(port), json, true),
    };
    let log = std::env::temp_dir().join(format!("kimoyo-serve-{port}.log"));
    let output =
        fs::File::create(&log).with_context(|| format!("failed to create {}", log.display()))?;
    let errors = output.try_clone()?;
    let mut command =
        Process::new(std::env::current_exe().context("cannot find the kimoyo binary")?);
    command
        .args([
            "serve",
            "--no-open",
            "--detached",
            "--port",
            &port.to_string(),
        ])
        .stdin(Stdio::null())
        .stdout(output)
        .stderr(errors);
    detach(&mut command);
    let mut child = command
        .spawn()
        .context("cannot start Kimoyo in the background")?;
    for _ in 0..100 {
        if health(port).is_some() {
            let url = address(port);
            let hint = port_hint(port);
            print_line(
                json,
                &json!({ "url": url, "pid": child.id(), "background": true, "log": log.display().to_string() }),
                &format!(
                    "Kimoyo is running in the background at {url}\nStop it with `kimoyo serve --stop{hint}`, check it with `kimoyo serve --status{hint}`."
                ),
            )?;
            return Ok(());
        }
        if let Some(exit) = child.try_wait()? {
            let reason = fs::read_to_string(&log).unwrap_or_default();
            anyhow::bail!("Kimoyo stopped right away ({exit}): {}", reason.trim());
        }
        thread::sleep(Duration::from_millis(100));
    }
    anyhow::bail!(
        "Kimoyo did not answer on port {port} in time; see {}",
        log.display()
    )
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
    let (response, shutdown) = match http::read_request(&mut reader) {
        Ok(Some(request)) => {
            let response =
                route(server, &request, &mut reader).compress(request.header("accept-encoding"));
            let shutdown = request.method == "POST"
                && request.path == "/api/shutdown"
                && response.status == 200;
            (response, shutdown)
        }
        Ok(None) => return,
        Err(error) => (Response::error(400, &format!("{error:#}")), false),
    };
    drop(http::write_response(&mut writer, response));
    drop(writer.shutdown(std::net::Shutdown::Write));
    drop(writer.set_read_timeout(Some(Duration::from_secs(2))));
    drop(io::copy(
        &mut (&mut reader).take(DRAIN_MAX),
        &mut io::sink(),
    ));
    if shutdown {
        drop(fs::remove_dir_all(&server.workspace));
        std::process::exit(0);
    }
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
            html_page(server, request, "", query, None, "home", &main)
        }
        ("GET", "/api") => {
            let base = format!("http://{}", request.header("host").unwrap_or(HOST));
            html_page(server, request, "API", "", None, "api", &page::api(&base))
        }
        ("GET", "/api/health") => Response::json(
            200,
            &json!({
                "name": "kimoyo",
                "version": env!("CARGO_PKG_VERSION"),
                "pid": std::process::id(),
                "background": server.background,
                "running": server.jobs.running(),
            }),
        ),
        ("POST", "/api/shutdown") => Response::json(200, &json!({ "stopping": true })),
        ("GET", "/api/tools") => Response::json(200, &catalog()),
        ("GET", "/api/search") => Response::json(200, &search(request.param("q").unwrap_or(""))),
        ("GET", _) if path.starts_with("/api/tools/") => {
            describe(path.trim_start_matches("/api/tools/"))
        }
        ("POST", _) if path.starts_with("/api/tools/") => {
            execute(path.trim_start_matches("/api/tools/"), request, reader)
        }
        ("POST", "/preview") => {
            job::preview(&server.workspace, request, reader).unwrap_or_else(|error| failure(&error))
        }
        ("POST", "/copy") => copy::copy(request, reader).unwrap_or_else(|error| failure(&error)),
        ("POST", "/save") => {
            save::save(&server.saved, request, reader).unwrap_or_else(|error| failure(&error))
        }
        ("POST", "/reveal") => {
            save::reveal(&server.saved, request, reader).unwrap_or_else(|error| failure(&error))
        }
        ("POST", "/pages") => job::pages(&server.workspace, &server.jobs, request, reader)
            .unwrap_or_else(|error| failure(&error)),
        ("GET", "/jobs") => {
            let filter = history::Filter::from_request(request);
            let main = history::list(&server.jobs, &filter);
            html_page(server, request, "Jobs", "", None, "jobs", &main)
        }
        ("GET", _) if path.starts_with("/jobs/") => {
            let id = &path["/jobs/".len()..];
            if let Some(record) = server.jobs.load(id) {
                let title = format!("{} job", page::title(&record.tool));
                let main = history::detail(&server.jobs, &record);
                html_page(server, request, &title, "", None, "job", &main)
            } else {
                let mut response = html_page(
                    server,
                    request,
                    "Not found",
                    "",
                    None,
                    "jobs",
                    &history::missing(),
                );
                response.status = 404;
                response
            }
        }
        ("GET", "/api/jobs") => Response::json(200, &history::listing(&server.jobs, request)),
        ("POST", "/api/jobs/reveal") => save::show(&server.jobs.store().jobs()).map_or_else(
            |error| failure(&error),
            |()| Response::json(200, &json!({ "revealed": true })),
        ),
        ("POST", "/api/jobs/clean") => {
            let cleaned = server.jobs.clean();
            Response::json(
                200,
                &json!({ "removed": cleaned.removed, "freed": cleaned.freed }),
            )
        }
        ("POST", "/api/jobs/clear") => {
            history::clear(&server.jobs, request, reader).unwrap_or_else(|error| failure(&error))
        }
        ("GET", "/api/settings") => Response::json(200, &json!(server.jobs.store().settings())),
        ("POST", "/api/settings") => history::update_settings(&server.jobs, request, reader)
            .unwrap_or_else(|error| failure(&error)),
        (_, _) if path.starts_with("/api/jobs/") => history::api(
            &server.jobs,
            &server.saved,
            method,
            &path["/api/jobs/".len()..],
            request,
            reader,
        ),
        ("POST", _) if path.starts_with("/run/") => {
            let name = path.trim_start_matches("/run/");
            match find(name) {
                Some(found) => job::run(&found, &server.workspace, &server.jobs, request, reader)
                    .unwrap_or_else(|error| failure(&error)),
                None => Response::error(404, &format!("no tool named `{name}`")),
            }
        }
        ("GET", _) if !path.starts_with("/api/") && path[1..].find('/').is_none() => {
            let name = &path[1..];
            if let Some(found) = find(name) {
                html_page(
                    server,
                    request,
                    &page::title(found.alias.map_or(found.tool.name, |alias| alias.name)),
                    "",
                    Some((found.tool.category, found.tool.name)),
                    "tool",
                    &workspace::render(&found),
                )
            } else {
                let mut response = html_page(
                    server,
                    request,
                    "Not found",
                    "",
                    None,
                    "home",
                    &page::not_found(),
                );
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

fn html_page(
    server: &Server,
    request: &Request,
    title: &str,
    query: &str,
    current: Option<(Category, &str)>,
    kind: &str,
    main: &str,
) -> Response {
    if request.header("x-fragment").is_some() {
        return html(main.to_owned());
    }
    let frame = page::Frame {
        theme: page::Theme::from_cookie(request.header("cookie")),
        title,
        query,
        current,
        page: kind,
        running: server.jobs.running(),
    };
    html(page::layout(&frame, main))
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

pub(crate) fn field(param: &Param) -> Value {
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

pub(crate) fn read_json(
    request: &Request,
    reader: &mut BufReader<TcpStream>,
) -> Result<Map<String, Value>> {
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

pub(crate) fn failure_body(error: &anyhow::Error) -> (u16, Value) {
    let kind = spec::ErrorKind::of(error);
    let status = match kind {
        spec::ErrorKind::Invalid | spec::ErrorKind::Unsupported => 422,
        spec::ErrorKind::Cancelled | spec::ErrorKind::Failed => 500,
    };
    let report = json!({ "error": format!("{error:#}"), "kind": kind.label() });
    (status, spec::describe_failure(error, report))
}

pub(crate) fn failure(error: &anyhow::Error) -> Response {
    let (status, body) = failure_body(error);
    Response::json(status, &body)
}

fn execute(name: &str, request: &Request, reader: &mut BufReader<TcpStream>) -> Response {
    let Some(found) = find(name) else {
        return Response::error(404, &format!("no tool named `{name}`"));
    };
    let map = match read_json(request, reader) {
        Ok(map) => map,
        Err(error) => return failure(&error),
    };
    match run_tool(&found, map) {
        Ok(output) => {
            let files: Vec<String> = output
                .files
                .iter()
                .map(|path| path.display().to_string())
                .collect();
            Response::json(
                200,
                &json!({ "text": output.text, "data": output.data, "files": files }),
            )
        }
        Err(error) => failure(&error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
