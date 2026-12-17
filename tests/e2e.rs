use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

fn kimoyo() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_kimoyo"));
    command.env(
        "KIMOYO_DATA_DIR",
        std::env::temp_dir().join("kimoyo-e2e-data"),
    );
    command
}

fn run(args: &[&str], stdin: Option<&str>) -> (i32, String, String) {
    let mut child = kimoyo()
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut input = child.stdin.take().unwrap();
        if let Some(text) = stdin {
            input.write_all(text.as_bytes()).unwrap();
        }
    }
    let output = child.wait_with_output().unwrap();
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

#[test]
fn tool_reads_positional_and_stdin() {
    let (code, out, _) = run(&["kebab-case", "Hello Big World"], None);
    assert_eq!(code, 0);
    assert_eq!(out, "hello-big-world\n");
    let (code, out, _) = run(&["case", "--to", "snake"], Some("Hello Big World"));
    assert_eq!(code, 0);
    assert_eq!(out, "hello_big_world\n");
}

#[test]
fn positional_also_accepts_its_flag() {
    let (code, out, _) = run(&["kebab-case", "--text", "Hello Big World"], None);
    assert_eq!(code, 0);
    assert_eq!(out, "hello-big-world\n");
    let (code, _, _) = run(&["kebab-case", "--text", "a", "b"], None);
    assert_eq!(code, 2);
}

#[test]
fn list_arguments_accept_negative_numbers() {
    let (code, out, err) = run(
        &[
            "text-redact",
            "--json",
            "phone -6 and -12",
            "--words",
            "-6",
            "-12",
            "--mask",
            "X",
        ],
        None,
    );
    assert_eq!(code, 0, "{err}");
    let value: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(value["result"], "phone X and X");
}

#[test]
fn invalid_arguments_exit_with_two() {
    let (code, _, err) = run(&["lorem-ipsum", "--count", "0"], None);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("count"));
    let (code, _, _) = run(&["no-such-tool"], None);
    assert_eq!(code, 2);
}

#[test]
fn json_output_is_structured() {
    let (code, out, _) = run(&["text-stats", "--json", "one two three."], None);
    assert_eq!(code, 0);
    let value: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(value["words"], 3);
    let (code, out, _) = run(&["lorem-ipsum", "--json", "--count", "0"], None);
    assert_eq!(code, 2);
    let value: Value = serde_json::from_str(&out).unwrap();
    assert!(value["error"].as_str().unwrap().contains("count"));
}

#[test]
fn text_can_come_from_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("words.txt");
    std::fs::write(&path, "b\na\nb\n").unwrap();
    let (code, out, _) = run(
        &["dedupe-lines", "--text-file", path.to_str().unwrap()],
        None,
    );
    assert_eq!(code, 0);
    assert_eq!(out, "b\na\n");
}

#[test]
fn list_search_and_describe() {
    let (code, out, _) = run(&["list", "--json"], None);
    assert_eq!(code, 0);
    let tools: Value = serde_json::from_str(&out).unwrap();
    assert!(tools.as_array().unwrap().len() > 20);
    let (code, out, _) = run(&["search", "kebab"], None);
    assert_eq!(code, 0);
    assert!(out.contains("kebab-case"));
    let (code, out, _) = run(&["describe", "case", "--json"], None);
    assert_eq!(code, 0);
    let schema: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(schema["input_schema"]["additionalProperties"], false);
}

#[test]
fn completions_generate() {
    let (code, out, _) = run(&["completions", "zsh"], None);
    assert_eq!(code, 0);
    assert!(out.contains("kimoyo"));
}

struct Session {
    child: std::process::Child,
    reader: BufReader<std::process::ChildStdout>,
}

impl Session {
    fn start(args: &[&str]) -> Self {
        let mut child = kimoyo()
            .arg("mcp")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let reader = BufReader::new(child.stdout.take().unwrap());
        Self { child, reader }
    }

    fn send(&mut self, message: &Value) {
        let stdin = self.child.stdin.as_mut().unwrap();
        writeln!(stdin, "{message}").unwrap();
        stdin.flush().unwrap();
    }

    fn receive(&mut self) -> Value {
        let mut line = String::new();
        self.reader.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }

    fn initialize(&mut self, capabilities: Value) -> Value {
        let init = self.request(
            0,
            "initialize",
            json!({ "protocolVersion": "2025-06-18", "capabilities": capabilities, "clientInfo": { "name": "test", "version": "1" } }),
        );
        self.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        init
    }

    fn run_tool(&mut self, id: u64, name: &str, arguments: Value) -> Value {
        self.request(
            id,
            "tools/call",
            json!({ "name": "run_tool", "arguments": { "name": name, "arguments": arguments } }),
        )
    }

    fn request(&mut self, id: u64, method: &str, params: Value) -> Value {
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        let reply = self.receive();
        assert_eq!(reply["id"], id);
        reply
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        drop(self.child.wait());
    }
}

#[test]
fn mcp_compact_session() {
    let mut session = Session::start(&[]);
    let init = session.request(
        1,
        "initialize",
        json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } }),
    );
    assert_eq!(init["result"]["serverInfo"]["name"], "kimoyo");
    session.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
    let list = session.request(2, "tools/list", json!({}));
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["search_tools", "describe_tool", "run_tool", "run_pipeline"]
    );
    let found = session.request(
        3,
        "tools/call",
        json!({ "name": "search_tools", "arguments": { "query": "slug" } }),
    );
    assert!(
        found["result"]["structuredContent"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "slug")
    );
    let described = session.request(
        4,
        "tools/call",
        json!({ "name": "describe_tool", "arguments": { "name": "slug" } }),
    );
    assert_eq!(
        described["result"]["structuredContent"]["input_schema"]["type"],
        "object"
    );
    let ran = session.request(
        5,
        "tools/call",
        json!({ "name": "run_tool", "arguments": { "name": "slug", "arguments": { "text": "Hello MCP World" } } }),
    );
    assert_eq!(ran["result"]["isError"], false);
    assert_eq!(ran["result"]["content"][0]["text"], "hello-mcp-world");
    let invalid = session.request(
        6,
        "tools/call",
        json!({ "name": "run_tool", "arguments": { "name": "slug", "arguments": { "text": "x", "max_length": "ten" } } }),
    );
    assert_eq!(invalid["result"]["isError"], true);
    assert!(
        invalid["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("Invalid arguments")
    );
    let unknown = session.request(7, "nope/method", json!({}));
    assert_eq!(unknown["error"]["code"], -32601);
}

#[test]
fn mcp_direct_tools() {
    let mut session = Session::start(&["--tools", "text"]);
    session.initialize(json!({}));
    let list = session.request(1, "tools/list", json!({}));
    let tools = list["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().any(|tool| tool["name"] == "text_stats"));
    assert!(
        tools
            .iter()
            .all(|tool| tool["annotations"]["readOnlyHint"].is_boolean())
    );
    let ran = session.request(
        2,
        "tools/call",
        json!({ "name": "case", "arguments": { "text": "a b", "to": "upper" } }),
    );
    assert_eq!(ran["result"]["content"][0]["text"], "A B");
}

#[test]
fn mcp_answers_every_call_before_exit() {
    let mut child = kimoyo()
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    {
        let mut stdin = child.stdin.take().unwrap();
        writeln!(
            stdin,
            "{}",
            json!({ "jsonrpc": "2.0", "id": "init", "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {} } })
        )
        .unwrap();
        for id in 0..20 {
            let message = json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": "run_tool", "arguments": { "name": "case", "arguments": { "text": "x y", "to": "kebab" } } } });
            writeln!(stdin, "{message}").unwrap();
        }
    }
    let output = child.wait_with_output().unwrap();
    let replies = String::from_utf8(output.stdout).unwrap();
    assert_eq!(replies.lines().count(), 21);
    assert!(!replies.contains("\"error\""), "{replies}");
}

#[test]
fn mcp_requires_initialize_first() {
    let mut session = Session::start(&[]);
    let early = session.request(1, "tools/list", json!({}));
    assert_eq!(early["error"]["code"], -32002);
    let ping = session.request(2, "ping", json!({}));
    assert!(ping["result"].is_object());
}

#[test]
fn mcp_resolves_relative_paths_against_the_client_root() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("note.txt"), "hello root").unwrap();
    let mut session = Session::start(&[]);
    session.initialize(json!({ "roots": { "listChanged": true } }));
    let ask = session.receive();
    assert_eq!(ask["method"], "roots/list");
    let uri = format!("file://{}", dir.path().display());
    session.send(&json!({ "jsonrpc": "2.0", "id": ask["id"], "result": { "roots": [{ "uri": uri, "name": "project" }] } }));
    let ran = session.run_tool(1, "file-hash", json!({ "input": "note.txt" }));
    assert_eq!(ran["result"]["isError"], false, "{ran}");
}

#[test]
fn mcp_spills_large_results_to_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let big = dir.path().join("big.txt");
    std::fs::write(&big, "word ".repeat(40_000)).unwrap();
    let mut session = Session::start(&[]);
    session.initialize(json!({}));
    let ran = session.run_tool(1, "case", json!({ "text_file": big, "to": "upper" }));
    let result = &ran["result"];
    assert_eq!(result["isError"], false);
    assert_eq!(result["structuredContent"]["truncated"], true);
    let full = result["structuredContent"]["full_result"].as_str().unwrap();
    assert_eq!(std::fs::read_to_string(full).unwrap().len(), 200_000);
    assert!(result["content"][0]["text"].as_str().unwrap().len() < 8_000);
    std::fs::remove_file(full).unwrap();
}

#[test]
fn mcp_previews_written_images() {
    let dir = tempfile::tempdir().unwrap();
    let svg = dir.path().join("dot.svg");
    std::fs::write(
        &svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20" fill="teal"/></svg>"#,
    )
    .unwrap();
    let mut session = Session::start(&[]);
    session.initialize(json!({}));
    let ran = session.run_tool(1, "svg-to-png", json!({ "input": svg }));
    let content = ran["result"]["content"].as_array().unwrap();
    let image = content
        .iter()
        .find(|block| block["type"] == "image")
        .unwrap();
    assert_eq!(image["mimeType"], "image/jpeg");
    assert!(image["data"].as_str().unwrap().len() > 100);
    let quiet = session.request(
        2,
        "tools/call",
        json!({ "name": "run_tool", "arguments": { "name": "svg-to-png", "arguments": { "input": svg }, "preview": false } }),
    );
    assert!(
        quiet["result"]["content"]
            .as_array()
            .unwrap()
            .iter()
            .all(|block| block["type"] != "image")
    );
}

#[test]
fn mcp_serves_resources_and_prompts() {
    let mut session = Session::start(&[]);
    session.initialize(json!({}));
    let list = session.request(1, "resources/list", json!({}));
    assert!(list["result"]["resources"].as_array().unwrap().len() >= 15);
    let guide = session.request(2, "resources/read", json!({ "uri": "kimoyo://guide" }));
    assert!(
        guide["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .contains("overwrite")
    );
    let missing = session.request(3, "resources/read", json!({ "uri": "kimoyo://nope" }));
    assert!(missing["error"].is_object());
    let prompts = session.request(4, "prompts/list", json!({}));
    assert_eq!(prompts["result"]["prompts"].as_array().unwrap().len(), 3);
    let level = session.request(5, "logging/setLevel", json!({ "level": "info" }));
    assert!(level["result"].is_object());
}

#[test]
fn mcp_pipelines_chain_steps() {
    let dir = tempfile::tempdir().unwrap();
    let svg = dir.path().join("logo.svg");
    std::fs::write(
        &svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="200"><rect width="400" height="200" fill="orange"/></svg>"#,
    )
    .unwrap();
    let mut session = Session::start(&[]);
    session.initialize(json!({}));
    let ran = session.request(
        1,
        "tools/call",
        json!({ "name": "run_pipeline", "arguments": { "steps": [
            { "name": "svg-to-png", "arguments": { "input": svg } },
            { "name": "image-resize", "arguments": { "input": "$previous", "width": 100 } },
            { "name": "image-convert", "arguments": { "input": "$previous", "format": "jpg" } }
        ] } }),
    );
    let result = &ran["result"];
    assert_eq!(result["isError"], false, "{ran}");
    let files = result["structuredContent"]["files"].as_array().unwrap();
    assert_eq!(files.len(), 1);
    let path = std::path::PathBuf::from(files[0]["path"].as_str().unwrap());
    assert_eq!(path.parent().unwrap(), dir.path());
    assert_eq!(path.extension().unwrap(), "jpg");
    assert!(
        result["content"]
            .as_array()
            .unwrap()
            .iter()
            .any(|block| block["type"] == "image")
    );
    let broken = session.request(
        2,
        "tools/call",
        json!({ "name": "run_pipeline", "arguments": { "steps": [
            { "name": "slug", "arguments": { "text": "a b" } },
            { "name": "image-resize", "arguments": { "input": "$previous", "width": 10 } }
        ] } }),
    );
    assert_eq!(broken["result"]["isError"], true);
    assert!(
        broken["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("previous step wrote no files")
    );
}

#[test]
fn mcp_survives_a_crashing_isolated_tool() {
    let mut session = Session::start(&[]);
    session.initialize(json!({}));
    let fine = session.run_tool(1, "jq", json!({ "text": "{\"a\":[1,2]}", "query": ".a[]" }));
    assert_eq!(fine["result"]["isError"], false, "{fine}");
    assert_eq!(
        fine["result"]["structuredContent"]["results"],
        json!([1, 2])
    );
    let crash = session.run_tool(
        2,
        "jq",
        json!({ "text": "null", "query": "def f: f + 1; f" }),
    );
    assert_eq!(crash["result"]["isError"], true, "{crash}");
    let bad = session.run_tool(3, "jq", json!({ "text": "null", "query": "def" }));
    assert!(
        bad["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("Invalid arguments"),
        "{bad}"
    );
    let ping = session.request(4, "ping", json!({}));
    assert!(ping["result"].is_object());
}

#[test]
fn serve_runs_in_the_background_and_stops() {
    let port = std::net::TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
        .to_string();
    let dir = tempfile::tempdir().unwrap();
    let captured = dir.path().join("serve.out");
    let status = kimoyo()
        .args(["--json", "serve", "-b", "--port", &port])
        .stdin(Stdio::null())
        .stdout(std::fs::File::create(&captured).unwrap())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    let out = std::fs::read_to_string(&captured).unwrap();
    assert!(status.success(), "{out}");
    let started: Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(started["background"], true, "{out}");
    #[cfg(unix)]
    {
        let pid = rustix::process::Pid::from_raw(started["pid"].as_i64().unwrap() as i32).unwrap();
        assert_eq!(
            rustix::process::getsid(Some(pid)).unwrap(),
            pid,
            "the background server must lead its own session so closing the terminal does not stop it"
        );
    }
    let (_, out, _) = run(&["--json", "serve", "--status", "--port", &port], None);
    let status: Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(status["running"], true, "{out}");
    assert_eq!(status["sessions"][0]["pid"], started["pid"], "{out}");
    let (_, out, _) = run(&["--json", "serve", "--status"], None);
    let every: Value = serde_json::from_str(out.trim()).unwrap();
    assert!(
        every["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|session| session["pid"] == started["pid"]),
        "--status without --port must find a server on any port: {out}"
    );
    let (code, out, _) = run(&["--json", "serve", "--stop", "--port", &port], None);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        serde_json::from_str::<Value>(out.trim()).unwrap()["stopped"][0],
        started["url"]
    );
    let (_, out, _) = run(&["--json", "serve", "--status", "--port", &port], None);
    assert_eq!(
        serde_json::from_str::<Value>(out.trim()).unwrap()["running"],
        false
    );
}

fn http_with(port: &str, method: &str, path: &str, headers: &str, body: &[u8]) -> (u16, Vec<u8>) {
    use std::io::Read as _;
    let mut stream =
        std::net::TcpStream::connect(("127.0.0.1", port.parse::<u16>().unwrap())).unwrap();
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Kimoyo: 1\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .unwrap();
    stream.write_all(body).unwrap();
    let mut reply = Vec::new();
    stream.read_to_end(&mut reply).unwrap();
    let split = reply
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap();
    let head = String::from_utf8_lossy(&reply[..split]).into_owned();
    let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, reply[split + 4..].to_vec())
}

fn http(port: &str, method: &str, path: &str, body: &[u8]) -> (u16, Vec<u8>) {
    http_with(port, method, path, "", body)
}

fn http_json(port: &str, method: &str, path: &str, body: &Value) -> (u16, Value) {
    let (code, reply) = http(port, method, path, &serde_json::to_vec(body).unwrap());
    (code, serde_json::from_slice(&reply).unwrap_or(Value::Null))
}

fn framed(manifest: &Value, files: &[u8]) -> Vec<u8> {
    let manifest = serde_json::to_vec(manifest).unwrap();
    let mut body = (manifest.len() as u32).to_be_bytes().to_vec();
    body.extend_from_slice(&manifest);
    body.extend_from_slice(files);
    body
}

fn finished_job(port: &str, id: &str) -> Value {
    for _ in 0..300 {
        let (code, reply) = http(port, "GET", &format!("/api/jobs/{id}"), b"");
        assert_eq!(code, 200, "{}", String::from_utf8_lossy(&reply));
        let job: Value = serde_json::from_slice(&reply).unwrap();
        if job["state"] != "running" {
            return job;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    panic!("job {id} did not finish");
}

#[test]
fn serve_keeps_every_job_on_disk() {
    let port = std::net::TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
        .to_string();
    let data = tempfile::tempdir().unwrap();
    let start = || {
        let status = kimoyo()
            .env("KIMOYO_DATA_DIR", data.path())
            .args(["serve", "-b", "--port", &port])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
    };
    start();
    let body = framed(
        &json!({
            "args": { "algorithm": "md5" },
            "files": [{ "field": "input", "name": "hello.txt", "size": 5 }],
        }),
        b"hello",
    );
    let (code, reply) = http(&port, "POST", "/run/file-hash", &body);
    assert_eq!(code, 200, "{}", String::from_utf8_lossy(&reply));
    let first: Value = serde_json::from_slice(&reply).unwrap();
    let first = first["id"].as_str().unwrap().to_owned();
    assert!(first.contains("-file-hash-"), "{first}");
    let job = finished_job(&port, &first);
    assert_eq!(job["state"], "done", "{job}");
    assert_eq!(job["tool"], "file-hash");
    assert_eq!(job["form"]["algorithm"], "md5");
    assert_eq!(job["inputs"][0]["name"], "hello.txt");
    let md5 = "5d41402abc4b2a76b9719d911017c592";
    assert!(job["html"].as_str().unwrap().contains(md5), "{job}");
    assert!(
        data.path()
            .join("jobs")
            .join(&first)
            .join("job.json")
            .is_file()
    );

    let (code, reply) = http(&port, "GET", &format!("/api/jobs/{first}/inputs/0"), b"");
    assert_eq!((code, reply.as_slice()), (200, b"hello".as_slice()));
    let (code, reply) = http_with(
        &port,
        "GET",
        &format!("/api/jobs/{first}/inputs/0"),
        "Range: bytes=1-3\r\n",
        b"",
    );
    assert_eq!((code, reply.as_slice()), (206, b"ell".as_slice()));

    let again = framed(
        &json!({
            "args": { "algorithm": "sha256" },
            "files": [{ "field": "input", "name": "hello.txt", "size": 5, "from": { "job": first, "input": 0 } }],
        }),
        b"",
    );
    let (code, reply) = http(&port, "POST", "/run/file-hash", &again);
    assert_eq!(code, 200, "{}", String::from_utf8_lossy(&reply));
    let second: Value = serde_json::from_slice(&reply).unwrap();
    let second = second["id"].as_str().unwrap().to_owned();
    let job = finished_job(&port, &second);
    assert!(
        job["html"]
            .as_str()
            .unwrap()
            .contains("2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"),
        "{job}"
    );

    let (code, listing) = http_json(&port, "GET", "/api/jobs", &Value::Null);
    assert_eq!(code, 200);
    assert_eq!(listing["jobs"].as_array().unwrap().len(), 2, "{listing}");
    let (code, page) = http(&port, "GET", "/jobs", b"");
    assert_eq!(code, 200);
    assert!(String::from_utf8_lossy(&page).contains(&first));
    let (code, page) = http(&port, "GET", &format!("/jobs/{first}"), b"");
    assert_eq!(code, 200);
    assert!(String::from_utf8_lossy(&page).contains("hello.txt"));

    let (code, reply) = http_json(
        &port,
        "POST",
        &format!("/api/jobs/{first}/pin"),
        &json!({ "pinned": true }),
    );
    assert_eq!((code, &reply["pinned"]), (200, &json!(true)));
    let (code, _) = http_json(&port, "POST", "/api/settings", &json!({ "keep_days": 3 }));
    assert_eq!(code, 422);
    let (code, reply) = http_json(&port, "POST", "/api/settings", &json!({ "keep_days": 7 }));
    assert_eq!((code, &reply["settings"]["keep_days"]), (200, &json!(7)));

    let (code, out, _) = run(&["--json", "serve", "--stop", "--port", &port], None);
    assert_eq!(code, 0, "{out}");
    start();
    let job = finished_job(&port, &first);
    assert_eq!(
        (&job["state"], &job["pinned"]),
        (&json!("done"), &json!(true))
    );

    let (code, reply) = http_json(&port, "POST", "/api/jobs/clear", &json!({ "scope": "all" }));
    assert_eq!((code, &reply["removed"]), (200, &json!(1)), "{reply}");
    let (code, _) = http(&port, "GET", &format!("/api/jobs/{second}"), b"");
    assert_eq!(code, 404);
    let (code, reply) = http(&port, "DELETE", &format!("/api/jobs/{first}"), b"");
    assert_eq!(code, 200, "{}", String::from_utf8_lossy(&reply));
    assert!(!data.path().join("jobs").join(&first).exists());
    let (code, _) = http(&port, "GET", "/api/jobs/bad.id", b"");
    assert_eq!(code, 404);

    let (code, out, _) = run(&["--json", "serve", "--stop", "--port", &port], None);
    assert_eq!(code, 0, "{out}");
}
