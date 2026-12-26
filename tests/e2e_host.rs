use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

fn kimoyo() -> Command {
    Command::new(env!("CARGO_BIN_EXE_kimoyo"))
}

fn events(stdout: &[u8]) -> Vec<Value> {
    String::from_utf8_lossy(stdout)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn run(tool: &str, args: &Value) -> (i32, Vec<Value>) {
    let output = kimoyo()
        .args(["run", tool, "--args", &args.to_string()])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (output.status.code().unwrap_or(-1), events(&output.stdout))
}

fn fixture(name: &str) -> String {
    format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn run_ends_with_one_result_event() {
    let (code, events) = run("kebab-case", &json!({ "text": "Hello Big World" }));
    assert_eq!(code, 0, "{events:?}");
    let last = events.last().unwrap();
    assert_eq!(last["event"], "result");
    assert_eq!(last["text"], "hello-big-world");
    assert_eq!(last["files"], json!([]));
}

#[test]
fn run_reads_arguments_from_standard_input() {
    let mut child = kimoyo()
        .args(["run", "kebab-case"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(br#"{"text":"From Standard Input"}"#)
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        events(&output.stdout).last().unwrap()["text"],
        "from-standard-input"
    );
}

#[test]
fn run_reports_error_kinds_and_exit_codes() {
    let (code, events) = run("no-such-tool", &json!({}));
    assert_eq!(code, 2);
    assert_eq!(events.last().unwrap()["kind"], "invalid");
    let (code, events) = run("image-resize", &json!({ "width": 0 }));
    assert_eq!(code, 2);
    assert_eq!(events.last().unwrap()["event"], "error");
    let dir = tempfile::tempdir().unwrap();
    let fake = dir.path().join("fake.png");
    std::fs::write(&fake, b"not an image").unwrap();
    let (code, events) = run("image-resize", &json!({ "input": fake, "width": 10 }));
    assert_ne!(code, 0);
    assert_eq!(events.last().unwrap()["event"], "error");
    let (_, events) = run("image-view", &json!({}));
    assert_eq!(events.last().unwrap()["kind"], "invalid");
}

#[test]
fn run_streams_progress_and_lists_written_files() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("frames.mp4");
    let (code, events) = run(
        "video-converter",
        &json!({ "input": fixture("tiny-vp9.webm"), "output": target }),
    );
    assert_eq!(code, 0, "{events:?}");
    assert!(
        events.iter().any(|event| event["event"] == "progress"),
        "{events:?}"
    );
    let last = events.last().unwrap();
    assert_eq!(last["event"], "result");
    assert_eq!(last["files"], json!([target.display().to_string()]));
    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".part"))
        .collect();
    assert!(leftovers.is_empty());
}

#[cfg(unix)]
#[test]
fn a_terminated_run_reports_cancelled() {
    let mut child = kimoyo()
        .args(["run", "kebab-case"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut first = String::new();
    stdout.read_line(&mut first).unwrap();
    let started: Value = serde_json::from_str(&first).unwrap();
    assert_eq!(started["event"], "started");
    let status = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    child
        .stdin
        .take()
        .unwrap()
        .write_all(br#"{"text":"too late"}"#)
        .unwrap();
    let mut rest = Vec::new();
    stdout.read_to_end(&mut rest).unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(130));
    let events = events(&rest);
    assert_eq!(events.last().unwrap()["kind"], "cancelled", "{events:?}");
}

#[test]
fn catalog_lists_every_tool_with_parameters() {
    let output = kimoyo().arg("catalog").output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    let catalog: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(catalog["protocol"], 1);
    assert_eq!(catalog["version"], env!("CARGO_PKG_VERSION"));
    let tools = catalog["tools"].as_array().unwrap();
    assert!(tools.len() > 400);
    let resize = tools
        .iter()
        .find(|tool| tool["name"] == "image-resize")
        .unwrap();
    assert_eq!(resize["title"], "Image resize");
    assert_eq!(resize["input"], "input");
    assert!(
        resize["accepts"]
            .as_array()
            .unwrap()
            .contains(&json!("png"))
    );
    assert!(
        resize["params"]
            .as_array()
            .unwrap()
            .iter()
            .any(|param| param["name"] == "width" && param["kind"] == "int")
    );
}

#[test]
fn catalog_describes_record_and_row_fields() {
    let output = kimoyo().arg("catalog").output().unwrap();
    let catalog: Value = serde_json::from_slice(&output.stdout).unwrap();
    let document = catalog["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "business-document")
        .unwrap();
    let param = |name: &str| {
        document["params"]
            .as_array()
            .unwrap()
            .iter()
            .find(|param| param["name"] == name)
            .unwrap()
            .clone()
    };
    let seller = param("seller");
    assert_eq!(seller["shape"], "record");
    assert_eq!(seller["help"], "You, the business issuing the document.");
    let fields = seller["fields"].as_array().unwrap();
    assert_eq!(fields[0]["name"], "name");
    assert_eq!(fields[0]["main"], true);
    assert!(
        fields
            .iter()
            .any(|field| field["name"] == "address" && field["kind"] == "long")
    );
    let items = param("items");
    assert_eq!(items["shape"], "rows");
    assert_eq!(items["rows"]["canvas"], "none");
    let variants = items["rows"]["variants"].as_array().unwrap();
    assert_eq!(variants.len(), 1);
    let quantity = variants[0]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|field| field["name"] == "quantity")
        .unwrap();
    assert_eq!(quantity["kind"], "number");
    assert_eq!(quantity["decimals"], true);
    assert_eq!(quantity["main"], true);
}

#[test]
fn folder_compare_streams_progress() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "same").unwrap();
    let (code, events) = run(
        "folder-compare",
        &json!({ "left": dir.path(), "right": dir.path() }),
    );
    assert_eq!(code, 0, "{events:?}");
    assert!(
        events.iter().any(|event| event["event"] == "progress"),
        "{events:?}"
    );
}
