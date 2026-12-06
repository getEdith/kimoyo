use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

fn kimoyo() -> Command {
    Command::new(env!("CARGO_BIN_EXE_kimoyo"))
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
    assert_eq!(schema["inputSchema"]["additionalProperties"], false);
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
    assert_eq!(names, ["search_tools", "describe_tool", "run_tool"]);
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
        described["result"]["structuredContent"]["inputSchema"]["type"],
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
        for id in 0..20 {
            let message = json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": "run_tool", "arguments": { "name": "case", "arguments": { "text": "x y", "to": "kebab" } } } });
            writeln!(stdin, "{message}").unwrap();
        }
    }
    let output = child.wait_with_output().unwrap();
    let replies = String::from_utf8(output.stdout).unwrap();
    assert_eq!(replies.lines().count(), 20);
}
