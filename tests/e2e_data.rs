use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

fn kimoyo_with_input(args: &[&str], input: Option<&str>) -> Run {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kimoyo"))
        .args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(input) = input {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
    }
    let output = child.wait_with_output().unwrap();
    Run {
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

fn kimoyo(args: &[&str]) -> Run {
    kimoyo_with_input(args, None)
}

fn ok(args: &[&str]) -> String {
    let run = kimoyo(args);
    assert_eq!(
        run.code, 0,
        "kimoyo {args:?} failed: {}{}",
        run.stdout, run.stderr
    );
    run.stdout
}

fn json(args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    serde_json::from_str(&ok(&all)).unwrap()
}

fn text(path: &Path) -> String {
    path.display().to_string()
}

fn quote_csv(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_owned()
    }
}

fn sample_csv(rows: usize) -> String {
    let names = [
        "Ada Lovelace",
        "O'Neil, Shaq",
        "Zoë \"Z\" Ångström",
        "李小龙",
        "Line\nBreak",
        "Émile Zola",
    ];
    let cities = ["London", "São Paulo", "Zürich", "東京", "New York, NY", ""];
    let mut out = String::from("id,name,city,score,active,joined\n");
    for index in 0..rows {
        let score = (index * 37 % 1000) as f64 / 4.0;
        let _ = writeln!(
            out,
            "{},{},{},{},{},2024-{:02}-{:02}",
            index + 1,
            quote_csv(&format!("{} {index}", names[index % names.len()])),
            quote_csv(cities[index % cities.len()]),
            score,
            index % 3 == 0,
            index % 12 + 1,
            index % 28 + 1
        );
    }
    out
}

#[test]
fn json_format_minify_and_errors() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.json");
    fs::write(&input, "{\"b\": [1, 2.50], \"a\": {\"x\": \"é\"}}").unwrap();
    assert_eq!(
        ok(&["json-format", "--text-file", &text(&input)]),
        "{\n  \"b\": [\n    1,\n    2.50\n  ],\n  \"a\": {\n    \"x\": \"é\"\n  }\n}\n"
    );
    assert_eq!(
        ok(&["json-minifier", "--text-file", &text(&input)]),
        "{\"b\":[1,2.50],\"a\":{\"x\":\"é\"}}\n"
    );
    assert_eq!(
        ok(&[
            "json-sort-keys",
            "--text-file",
            &text(&input),
            "--indent",
            "0"
        ]),
        "{\"a\":{\"x\":\"é\"},\"b\":[1,2.5]}\n"
    );
    let piped = kimoyo_with_input(
        &["json-format", "--indent", "0"],
        Some("[1, {\"k\": null}]\n"),
    );
    assert_eq!(piped.code, 0);
    assert_eq!(piped.stdout, "[1,{\"k\":null}]\n");
    let bad = kimoyo(&["json-format", "{\"a\": 1,}"]);
    assert_eq!(bad.code, 2);
    assert!(
        bad.stderr
            .contains("invalid JSON at line 1, column 9: trailing comma"),
        "{}",
        bad.stderr
    );
    let report = json(&["json-validate", "{\n  \"a\": tru\n}"]);
    assert_eq!(report["valid"], false);
    assert_eq!(report["line"], 2);
    assert_eq!(report["column"], 11);
    let tree = ok(&["json-viewer", "{\"a\":[1,2]}"]);
    assert!(tree.starts_with("$: object, 1 key, 11 B\n`-- a: array, 2 items, 5 B\n"));
}

#[test]
fn csv_json_round_trip_file_to_file() {
    let dir = tempfile::tempdir().unwrap();
    let csv_path = dir.path().join("people.csv");
    let original = sample_csv(3000);
    fs::write(&csv_path, &original).unwrap();
    let json_path = dir.path().join("people.json");
    let written = json(&[
        "csv-to-json",
        "--text-file",
        &text(&csv_path),
        "--typed",
        "--output",
        &text(&json_path),
    ]);
    assert_eq!(written["rows"], 3000);
    assert_eq!(written["columns"], 6);
    assert_eq!(written["files"][0]["path"], text(&json_path));
    let rows: Vec<Value> = serde_json::from_str(&fs::read_to_string(&json_path).unwrap()).unwrap();
    assert_eq!(rows.len(), 3000);
    assert_eq!(rows[2]["name"], "Zoë \"Z\" Ångström 2");
    assert_eq!(rows[4]["name"], "Line\nBreak 4");
    assert_eq!(rows[3]["active"], true);
    assert_eq!(rows[5]["city"], Value::Null);
    let back_path = dir.path().join("back.csv");
    ok(&[
        "json-to-csv",
        "--text-file",
        &text(&json_path),
        "--output",
        &text(&back_path),
    ]);
    assert_eq!(fs::read_to_string(&back_path).unwrap(), original);
    let tsv = ok(&["csv-to-tsv", "--text-file", &text(&csv_path)]);
    let again = kimoyo_with_input(&["tsv-to-csv"], Some(&tsv));
    assert_eq!(again.code, 0);
    assert_eq!(again.stdout, original);
}

#[test]
fn csv_tools_on_real_files() {
    let dir = tempfile::tempdir().unwrap();
    let csv_path = dir.path().join("people.csv");
    fs::write(&csv_path, sample_csv(500)).unwrap();
    let file = text(&csv_path);
    let profile = json(&["csv-analyzer", "--text-file", &file]);
    assert_eq!(profile["rows"], 500);
    assert_eq!(profile["details"][0]["type"], "integer");
    assert_eq!(profile["details"][0]["unique"], 500);
    assert_eq!(profile["details"][2]["empty"], 83);
    assert_eq!(profile["details"][4]["type"], "boolean");
    assert_eq!(profile["details"][5]["type"], "date");
    let filtered = ok(&[
        "csv-sort-filter",
        "--text-file",
        &file,
        "--where",
        "score >= 200",
        "city = Zürich",
        "--sort",
        "score:desc",
        "id",
        "--select",
        "id",
        "score",
        "--limit",
        "3",
    ]);
    assert_eq!(filtered, "id,score\n27,240.5\n81,240\n135,239.5\n");
    let validation = json(&["csv-validate", "--text-file", &file]);
    assert_eq!(validation["valid"], true);
    assert_eq!(validation["rows"], 500);
    let broken = json(&["csv-validate", "a,b\n1,2,3\n\"x,y\n"]);
    assert_eq!(broken["valid"], false);
    assert_eq!(broken["issues"][0]["line"], 2);
    let unknown = kimoyo(&["csv-sort-filter", "--text-file", &file, "--sort", "nope"]);
    assert_eq!(unknown.code, 2);
    assert!(unknown.stderr.contains("no column named `nope`"));
    let table = ok(&["csv-to-markdown", "a,b\n1,x|y\n"]);
    assert_eq!(table, "| a   | b    |\n| --: | ---- |\n|   1 | x\\|y |\n");
}

#[test]
fn chart_and_sql_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let csv_path = dir.path().join("sales.csv");
    fs::write(
        &csv_path,
        "month,north,south\nJan,10,7\nFeb,14,9\nMar,3,12\n",
    )
    .unwrap();
    let svg_path = dir.path().join("sales.svg");
    let written = json(&[
        "csv-chart",
        "--text-file",
        &text(&csv_path),
        "--chart",
        "line",
        "--title",
        "Sales",
        "--output",
        &text(&svg_path),
    ]);
    assert_eq!(written["points"], 3);
    assert_eq!(written["series"], json!(["north", "south"]));
    let svg = fs::read_to_string(&svg_path).unwrap();
    assert!(
        svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"800\" height=\"500\"")
    );
    assert_eq!(svg.matches("<polyline").count(), 2);
    let sql = ok(&[
        "csv-to-sql",
        "--text-file",
        &text(&csv_path),
        "--table",
        "sales",
        "--dialect",
        "sqlserver",
    ]);
    assert_eq!(
        sql,
        "INSERT INTO [sales] ([month], [north], [south]) VALUES\n  ('Jan', 10, 7),\n  ('Feb', 14, 9),\n  ('Mar', 3, 12);\n"
    );
    let clause = ok(&["sql-in-clause", "a\nb'c\n", "--column", "code"]);
    assert_eq!(clause, "code IN ('a', 'b''c')\n");
    let stats = json(&["standard-deviation", "1 2 3 4 100"]);
    assert_eq!(stats["median"], 3.0);
    assert_eq!(stats["outliers"], json!([100.0]));
}

#[test]
fn conversions_and_mock_data() {
    let yaml = "name: demo\nitems:\n- 1\n- two\n";
    let as_json = ok(&["yaml-to-json", yaml, "--indent", "0"]);
    assert_eq!(as_json, "{\"name\":\"demo\",\"items\":[1,\"two\"]}\n");
    let back = ok(&["json-to-yaml", as_json.trim()]);
    assert_eq!(back, yaml);
    let toml = ok(&["json-to-toml", "{\"a\":{\"b\":1}}"]);
    assert_eq!(toml, "[a]\nb = 1\n");
    let xml = ok(&[
        "xml-to-json",
        "<a x=\"1\"><b>t</b><b>u</b></a>",
        "--indent",
        "0",
    ]);
    assert_eq!(xml, "{\"a\":{\"@x\":\"1\",\"b\":[\"t\",\"u\"]}}\n");
    let bad_xml = kimoyo(&["xml-formatter", "<a><b></a>"]);
    assert_eq!(bad_xml.code, 2);
    let first = ok(&[
        "mock-data",
        "--dataset",
        "orders",
        "--count",
        "50",
        "--seed",
        "11",
    ]);
    let second = ok(&[
        "mock-data",
        "--dataset",
        "orders",
        "--count",
        "50",
        "--seed",
        "11",
    ]);
    assert_eq!(first, second);
    let rows: Vec<Value> = serde_json::from_str(&first).unwrap();
    assert_eq!(rows.len(), 50);
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("mock.csv");
    let written = json(&[
        "mock-csv",
        "--schema",
        "id:id, name:name, age:int(18..65)",
        "--count",
        "1000",
        "--seed",
        "5",
        "--output",
        &text(&out),
    ]);
    assert_eq!(written["records"], 1000);
    assert_eq!(written["seed"], 5);
    let csv = fs::read_to_string(&out).unwrap();
    assert!(csv.starts_with("id,name,age\n1,"));
    assert_eq!(csv.lines().count(), 1001);
    let names = ok(&["random-name", "--count", "3", "--seed", "1"]);
    assert_eq!(names.lines().count(), 3);
    let bad_schema = kimoyo(&["mock-data", "--schema", "x:nope"]);
    assert_eq!(bad_schema.code, 2);
}

#[test]
fn large_streams_match_printed_output() {
    let dir = tempfile::tempdir().unwrap();
    let csv_path = dir.path().join("big.csv");
    let original = sample_csv(20_000);
    fs::write(&csv_path, &original).unwrap();
    for layout in ["objects", "arrays", "ndjson"] {
        let path = dir.path().join(format!("big-{layout}.json"));
        let written = json(&[
            "csv-to-json",
            "--text-file",
            &text(&csv_path),
            "--layout",
            layout,
            "--typed",
            "--output",
            &text(&path),
        ]);
        assert_eq!(written["rows"], 20_000);
        let printed = ok(&[
            "csv-to-json",
            "--text-file",
            &text(&csv_path),
            "--layout",
            layout,
            "--typed",
        ]);
        assert_eq!(fs::read_to_string(&path).unwrap(), printed, "{layout}");
    }
    let lines = fs::read_to_string(dir.path().join("big-ndjson.json")).unwrap();
    assert_eq!(lines.lines().count(), 20_000);
    let back = dir.path().join("back.csv");
    ok(&[
        "json-to-csv",
        "--text-file",
        &text(&dir.path().join("big-objects.json")),
        "--output",
        &text(&back),
    ]);
    let rows = fs::read_to_string(&back).unwrap();
    assert_eq!(
        rows.lines().next(),
        Some("id,name,city,score,active,joined")
    );
    let mock = dir.path().join("users.json");
    let written = json(&[
        "mock-data",
        "--count",
        "20000",
        "--seed",
        "3",
        "--output",
        &text(&mock),
    ]);
    assert_eq!(written["records"], 20_000);
    let users: Vec<Value> = serde_json::from_str(&fs::read_to_string(&mock).unwrap()).unwrap();
    assert_eq!(users.len(), 20_000);
    assert_eq!(users[19_999]["id"], 20_000);
}

#[test]
fn failed_conversions_leave_no_file_and_exit_2() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("never.csv");
    let bad = kimoyo(&["json-to-csv", "[{\"a\":1},5]", "--output", &text(&out)]);
    assert_eq!(bad.code, 2);
    assert!(
        bad.stderr
            .contains("record 2 is a number; every record must be an object"),
        "{}",
        bad.stderr
    );
    assert!(!out.exists());
    let nested = dir.path().join("never.json");
    let clash = kimoyo(&[
        "csv-to-json",
        "a,a.b\n1,2",
        "--unflatten",
        "--output",
        &text(&nested),
    ]);
    assert_eq!(clash.code, 2, "{}", clash.stderr);
    assert!(!nested.exists());
    let binary = dir.path().join("binary.csv");
    fs::write(&binary, [b'a', b'\n', 0xc3, 0x28, b'\n']).unwrap();
    let invalid = kimoyo(&["csv-to-json", "--text-file", &text(&binary)]);
    assert_eq!(invalid.code, 2);
    assert!(
        invalid.stderr.contains("is not UTF-8 text"),
        "{}",
        invalid.stderr
    );
    let empty = kimoyo(&["csv-to-json", ""]);
    assert_eq!(empty.code, 2);
}

#[test]
fn csv_inputs_with_bom_crlf_and_ragged_rows() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("excel.csv");
    fs::write(
        &path,
        "\u{feff}name;note\r\nZoë;\"multi\r\nline\"\r\nBob\r\n李;x;extra\r\n",
    )
    .unwrap();
    assert_eq!(
        ok(&["csv-to-json", "--text-file", &text(&path), "--indent", "0"]),
        "[{\"name\":\"Zoë\",\"note\":\"multi\\r\\nline\",\"column_3\":\"\"},{\"name\":\"Bob\",\"note\":\"\",\"column_3\":\"\"},{\"name\":\"李\",\"note\":\"x\",\"column_3\":\"extra\"}]\n"
    );
    let report = json(&["csv-validate", "--text-file", &text(&path)]);
    assert_eq!(report["errors"], 2);
    let table = ok(&["csv-to-markdown", "--text-file", &text(&path)]);
    assert!(table.contains("| Zoë  | multi\\nline | "), "{table}");
}

#[test]
fn jq_queries_and_yaml_keeps_string_types() {
    let rows = r#"[{"name":"Ada","joined":"2024-01-03","admin":"yes"},{"name":"Alan","joined":"2023-05-09","admin":"no"}]"#;
    let names = ok(&[
        "jq",
        rows,
        "--query",
        "sort_by(.joined) | .[].name",
        "--raw",
    ]);
    assert_eq!(names, "Alan\nAda\n");
    let data = json(&[
        "jq",
        rows,
        "--query",
        "map(select(.admin == \"yes\") | {name})",
    ]);
    assert_eq!(data["results"], json!([[{ "name": "Ada" }]]));
    assert_eq!(kimoyo(&["jq", rows, "--query", ".[] |"]).code, 2);
    let yaml = ok(&["json-to-yaml", rows]);
    assert!(yaml.contains("joined: '2024-01-03'"), "{yaml}");
    assert!(yaml.contains("admin: 'yes'"), "{yaml}");
    let back = json(&["yaml-to-json", yaml.trim_end()]);
    assert_eq!(
        back["result"]
            .as_str()
            .map(|text| serde_json::from_str::<Value>(text).unwrap()),
        Some(serde_json::from_str::<Value>(rows).unwrap())
    );
}

#[test]
fn secret_scanner_reports_har_findings_without_revealing_them() {
    let dir = tempfile::tempdir().unwrap();
    let har = dir.path().join("session.har");
    fs::write(
        &har,
        r#"{"log":{"entries":[{"request":{"url":"https://x.dev/api","headers":[{"name":"Authorization","value":"Bearer abc.def.ghi-123456"}],"cookies":[{"name":"sessionid","value":"q1w2e3r4t5"}]}}]}}"#,
    )
    .unwrap();
    let report = json(&["secret-scanner", &har.display().to_string()]);
    assert_eq!(report["count"], 2);
    assert_eq!(
        report["findings"][0]["path"],
        "log.entries[0].request.headers[0].value"
    );
    assert_eq!(report["findings"][0]["kind"], "authorization_header");
    assert!(!report.to_string().contains("q1w2e3r4t5"));
}

#[test]
fn unreadable_binary_inputs_are_unsupported() {
    let dir = tempfile::tempdir().unwrap();
    let msgpack = dir.path().join("cut.msgpack");
    fs::write(&msgpack, [0x92, 0x01]).unwrap();
    assert_eq!(kimoyo(&["msgpack-to-json", &text(&msgpack)]).code, 3);
    let cbor = dir.path().join("bad.cbor");
    fs::write(&cbor, [0xff, 0xff]).unwrap();
    assert_eq!(kimoyo(&["cbor-to-json", &text(&cbor)]).code, 3);
    let sheet = dir.path().join("fake.xlsx");
    fs::write(&sheet, "hello").unwrap();
    assert_eq!(kimoyo(&["xlsx-to-csv", &text(&sheet)]).code, 3);
    assert_eq!(kimoyo(&["json-format", "{\"a\": 1,}"]).code, 2);
}
