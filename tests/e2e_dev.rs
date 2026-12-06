use std::io::Write as _;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use pkcs8::{EncodePrivateKey as _, EncodePublicKey as _, LineEnding};
use serde_json::Value;

fn kimoyo(args: &[&str]) -> (String, String, i32) {
    let output = Command::new(env!("CARGO_BIN_EXE_kimoyo"))
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        output.status.code().unwrap_or(-1),
    )
}

fn ok(args: &[&str]) -> String {
    let (stdout, stderr, code) = kimoyo(args);
    assert_eq!(code, 0, "{args:?} failed: {stderr}");
    stdout.trim_end_matches('\n').to_owned()
}

fn json(args: &[&str]) -> Value {
    let mut all = args.to_vec();
    all.push("--json");
    serde_json::from_str(&ok(&all)).unwrap()
}

fn piped(args: &[&str], input: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kimoyo"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    String::from_utf8_lossy(&output.stdout)
        .trim_end_matches('\n')
        .to_owned()
}

fn keys() -> &'static tempfile::TempDir {
    static KEYS: OnceLock<tempfile::TempDir> = OnceLock::new();
    KEYS.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
        let rsa = rsa::PrivateKey::new(&mut getrandom::SysRng, 2048).unwrap();
        write("rsa.pem", &rsa.to_pkcs8_pem(LineEnding::LF).unwrap());
        write(
            "rsa.pub.pem",
            &rsa.to_public_key()
                .to_public_key_pem(LineEnding::LF)
                .unwrap(),
        );
        let ec = (0..64)
            .find_map(|_| p256::SecretKey::from_slice(&rand::random::<[u8; 32]>()).ok())
            .unwrap();
        write("ec256.pem", &ec.to_pkcs8_pem(LineEnding::LF).unwrap());
        write(
            "ec256.pub.pem",
            &ec.public_key().to_public_key_pem(LineEnding::LF).unwrap(),
        );
        dir
    })
}

fn key(name: &str) -> String {
    keys().path().join(name).display().to_string()
}

#[test]
fn encodes_and_decodes() {
    assert_eq!(ok(&["base64-encode", "foobar"]), "Zm9vYmFy");
    assert_eq!(ok(&["base64", "foob"]), "Zm9vYg==");
    assert_eq!(ok(&["base64-decode", "Zm9vYmFy"]), "foobar");
    assert_eq!(ok(&["base32", "foobar"]), "MZXW6YTBOI======");
    assert_eq!(ok(&["base32-decoder", "MZXW6YTBOI======"]), "foobar");
    assert_eq!(ok(&["hex-encode", "Hi"]), "4869");
    assert_eq!(ok(&["url-encode", "a b&c"]), "a%20b%26c");
    assert_eq!(ok(&["binary-converter", "01001000 01101001"]), "Hi");
    assert_eq!(piped(&["base64-encode"], "piped"), "cGlwZWQ=");
}

#[test]
fn writes_binary_output() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("pixel.png");
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    let data = json(&["base64-decode", png, "-o", target.to_str().unwrap()]);
    assert_eq!(data["mime"], "image/png");
    assert_eq!(data["files"][0]["bytes"], 70);
    assert!(target.exists());
    let uri = ok(&["image-to-base64", target.to_str().unwrap()]);
    assert_eq!(uri, format!("data:image/png;base64,{png}"));
}

#[test]
fn signs_and_verifies_jwts() {
    let token = ok(&[
        "jwt-sign",
        "--algorithm",
        "ES256",
        "--key",
        &key("ec256.pem"),
        "--claims",
        "{\"sub\":\"42\"}",
        "--expires-in",
        "10m",
    ]);
    let data = json(&["jwt-decode", &token, "--key", &key("ec256.pub.pem")]);
    assert_eq!(data["verified"], true);
    assert_eq!(data["status"], "active");
    assert_eq!(data["header"]["alg"], "ES256");
    assert_eq!(data["payload"]["sub"], "42");
    let token = ok(&["jwt-generator", "--secret", "shh", "--algorithm", "HS512"]);
    let (stdout, stderr, code) = kimoyo(&["jwt-inspect", &token, "--secret", "nope"]);
    assert_eq!(code, 2, "{stdout}");
    assert!(stderr.contains("does not verify"), "{stderr}");
    let (stdout, _, code) = kimoyo(&["jwt-decode", &token, "--secret", "nope", "--json"]);
    assert_eq!(code, 2);
    let error: Value = serde_json::from_str(&stdout).unwrap();
    assert!(error["error"].as_str().unwrap().contains("HS512 signature"));
    assert_eq!(
        json(&["jwt-decode", &token, "--secret", "shh"])["verified"],
        true
    );
    assert_eq!(json(&["jwt-decode", &token])["verified"], Value::Null);
    let (_, _, code) = kimoyo(&["jwt-decode", &token, "--key", &key("ec256.pub.pem")]);
    assert_eq!(code, 2);
    let (_, stderr, code) = kimoyo(&["jwt-decode", &token, "--key", &key("rsa.pub.pem")]);
    assert_eq!(code, 2);
    assert!(stderr.contains("secret"));
}

#[test]
fn converts_curl() {
    let command = "curl 'https://api.example.com/items' -H 'Authorization: Bearer t0k' -H 'Content-Type: application/json' --data-raw '{\"name\":\"Ann\"}'";
    let fetch = ok(&["curl-convert", command]);
    assert!(fetch.contains("method: \"POST\""));
    assert!(fetch.contains("\"Authorization\": \"Bearer t0k\""));
    let python = ok(&["curl-to-python", command]);
    assert!(python.contains("requests.post("));
    let piped_out = piped(&["curl-convert", "--target", "httpie"], command);
    assert_eq!(
        piped_out,
        "http POST https://api.example.com/items 'Authorization:Bearer t0k' name=Ann"
    );
    let data = json(&["curl-convert", command, "--target", "all"]);
    assert_eq!(data["method"], "POST");
    assert_eq!(data["code"].as_object().unwrap().len(), 8);
    let generated = ok(&[
        "curl-generator",
        "https://x.dev/a",
        "--method",
        "DELETE",
        "--bearer",
        "abc",
    ]);
    assert_eq!(
        generated,
        "curl https://x.dev/a \\\n  -X DELETE \\\n  -H 'Authorization: Bearer abc'"
    );
}

#[test]
fn time_and_cron() {
    let data = json(&["timestamp", "0", "--zone", "UTC"]);
    assert_eq!(data["utc"], "1970-01-01T00:00:00Z");
    assert_eq!(data["weekday"], "Thursday");
    let data = json(&[
        "timestamp",
        "2024-06-01T12:00:00Z",
        "--zone",
        "Australia/Sydney",
    ]);
    assert_eq!(data["local"], "2024-06-01T22:00:00+10:00");
    let data = json(&[
        "cron-helper",
        "0 0 * * SUN",
        "--from",
        "2024-01-01T00:00:00Z",
        "--count",
        "2",
    ]);
    assert_eq!(data["next"][0]["utc"], "2024-01-07T00:00:00Z");
    assert_eq!(data["next"][1]["utc"], "2024-01-14T00:00:00Z");
}

#[test]
fn network_and_numbers() {
    let data = json(&["subnet-calculator", "10.1.2.3/23"]);
    assert_eq!(data["network"], "10.1.2.0");
    assert_eq!(data["broadcast"], "10.1.3.255");
    assert_eq!(data["usable_hosts"], 510);
    assert_eq!(
        ok(&["ip-range-to-cidr", "10.0.0.0", "--end", "10.0.1.255"]),
        "10.0.0.0/23"
    );
    assert_eq!(ok(&["number-base", "255", "--to", "16"]), "ff");
    assert_eq!(json(&["chmod", "-rwxr-x---"])["octal"], "0750");
    assert_eq!(json(&["chmod-calculator", "u=rw,go=r"])["short"], "644");
}

#[test]
fn references_and_generators() {
    assert_eq!(
        json(&["http-status", "404"])["statuses"][0]["phrase"],
        "Not Found"
    );
    assert_eq!(
        json(&["mime-lookup", "report.pdf"])["mime"],
        "application/pdf"
    );
    let gitignore = ok(&["gitignore-generator", "--templates", "node", "macos"]);
    assert!(gitignore.contains("node_modules/") && gitignore.contains(".DS_Store"));
    assert_eq!(
        ok(&["semver-bump", "1.9.9", "--release", "minor"]),
        "1.10.0"
    );
    let ids = ok(&["uuid-generator", "--count", "3", "--version", "v7"]);
    assert_eq!(ids.lines().count(), 3);
    assert_eq!(
        json(&[
            "user-agent",
            "Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0"
        ])["browser"]["name"],
        "Firefox"
    );
    assert_eq!(ok(&["regex-escape", "1+1=2?"]), "1\\+1=2\\?");
}

#[test]
fn rejects_invalid_arguments() {
    for args in [
        vec!["subnet", "10.0.0.1/40"],
        vec!["uuid", "--count", "0"],
        vec!["cron", "61 * * * *"],
        vec!["number-base", "12", "--to", "37"],
        vec!["timestamp", "0", "--zone", "Nowhere/Land"],
        vec!["regex-test", "abc", "--pattern", "("],
        vec!["hex-decode", "abc"],
        vec!["semver-parse", "1.2"],
        vec!["curl-convert", "curl -H 'a: b'"],
    ] {
        let (_, _, code) = kimoyo(&args);
        assert_eq!(code, 2, "{args:?} should exit 2");
    }
    let (_, stderr, code) = kimoyo(&["url-clean", "no links here"]);
    assert_eq!(code, 1, "{stderr}");
    let (stdout, _, code) = kimoyo(&["semver-parse", "nope", "--json"]);
    assert_eq!(code, 2);
    let error: Value = serde_json::from_str(&stdout).unwrap();
    assert!(
        error["error"]
            .as_str()
            .unwrap()
            .contains("not a valid semantic version")
    );
}

fn write(dir: &std::path::Path, name: &str, bytes: &[u8]) -> String {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path.display().to_string()
}

#[test]
fn binary_and_unicode_inputs() {
    let dir = tempfile::tempdir().unwrap();
    let bad = write(dir.path(), "bad.bin", &[0xFF, 0xFE, 0x00, b'a']);
    assert_eq!(ok(&["base64-encode", "--input", &bad]), "//4AYQ==");
    assert_eq!(
        ok(&["hex-encode", "--input", &bad, "--separator", "space"]),
        "ff fe 00 61"
    );
    let (_, stderr, code) = kimoyo(&["base64-encode", "--text-file", &bad]);
    assert_eq!(code, 2);
    assert!(stderr.contains("not UTF-8 text"));
    let crlf = write(dir.path(), "crlf.txt", b"a\r\nb");
    assert_eq!(ok(&["hex-encode", "--text-file", &crlf]), "610d0a62");
    assert_eq!(ok(&["base64-encode", "Zoë 😀"]), "Wm/DqyDwn5iA");
    assert_eq!(ok(&["base64-decode", "Wm_DqyDwn5iA"]), "Zoë 😀");
    assert_eq!(
        ok(&["code-points", "Zoë", "--format", "hex"]),
        "0x5A 0x6F 0xEB"
    );
    assert_eq!(
        ok(&["html-encode", "<é>", "--scope", "non-ascii"]),
        "&lt;&eacute;&gt;"
    );
    assert_eq!(ok(&["url-encode", "Zoë 😀"]), "Zo%C3%AB%20%F0%9F%98%80");
    let (_, _, code) = kimoyo(&["code-points", "U+D800"]);
    assert_eq!(code, 2);
}

#[test]
fn decodes_binary_to_files_with_extensions() {
    let dir = tempfile::tempdir().unwrap();
    let folder = format!("{}/", dir.path().display());
    let data = json(&["base64-decode", "//4AYQ==", "-o", &folder]);
    assert_eq!(data["mime"], "application/octet-stream");
    let path = data["files"][0]["path"].as_str().unwrap();
    assert!(path.ends_with("decoded.bin"), "{path}");
    assert_eq!(std::fs::read(path).unwrap(), [0xFF, 0xFE, 0x00, b'a']);
    let again = json(&["hex-decode", "ff fe 00 61", "-o", &folder]);
    assert!(
        again["files"][0]["path"]
            .as_str()
            .unwrap()
            .ends_with("decoded-2.bin")
    );
    let text = ok(&["hex-to-text", "5a6fc3ab"]);
    assert_eq!(text, "Zoë");
}

#[test]
fn jwt_time_claims_end_to_end() {
    let expired = ok(&[
        "jwt-sign",
        "--secret",
        "k",
        "--no-iat",
        "--claims",
        "{\"exp\":1700000000}",
    ]);
    let data = json(&["jwt-decode", &expired, "--secret", "k"]);
    assert_eq!(data["status"], "expired");
    assert_eq!(data["verified"], true);
    assert_eq!(data["times"]["exp"]["utc"], "2023-11-14T22:13:20Z");
    let future = ok(&[
        "jwt-sign",
        "--secret",
        "k",
        "--not-before",
        "1h",
        "--expires-in",
        "2h",
    ]);
    assert_eq!(json(&["jwt-decode", &future])["status"], "not yet valid");
    assert_eq!(
        json(&["jwt-decode", &future, "--leeway", "3600"])["status"],
        "active"
    );
    let extreme = ok(&[
        "jwt-sign",
        "--secret",
        "k",
        "--no-iat",
        "--claims",
        "{\"exp\":-9223372036854775808,\"nbf\":9223372036854775807}",
    ]);
    let (stdout, stderr, code) = kimoyo(&["jwt-decode", &extreme, "--json"]);
    assert_eq!(code, 0, "{stderr}");
    let data: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(data["status"], "expired");
    let (_, _, code) = kimoyo(&["jwt-decode", "a.b.c.d.e"]);
    assert_eq!(code, 3);
    let (_, _, code) = kimoyo(&["jwt-decode", "a.b.c.d"]);
    assert_eq!(code, 2);
}

#[test]
fn every_curl_target_from_one_command() {
    let command = "curl -sSL -X PUT 'https://api.example.com/v1/items/42?draft=true' -H 'Content-Type: application/json' -H 'X-Trace: Zoë' -u ann:pw --max-time 7 -k --compressed --data-raw '{\"name\":\"Zoë\",\"tags\":[\"a\",\"b\"],\"ok\":true}'";
    let data = json(&["curl-convert", command, "--target", "all"]);
    assert_eq!(data["method"], "PUT");
    assert_eq!(data["timeout_seconds"], 7);
    assert_eq!(data["insecure"], true);
    assert_eq!(data["follow_redirects"], true);
    assert_eq!(data["compressed"], true);
    assert_eq!(data["basic_auth"], "ann");
    let code = data["code"].as_object().unwrap();
    for target in [
        "curl", "fetch", "axios", "python", "go", "php", "httpie", "rust",
    ] {
        let snippet = code[target].as_str().unwrap();
        assert!(
            snippet.contains("api.example.com/v1/items/42"),
            "{target}: {snippet}"
        );
    }
    let round = json(&[
        "curl-convert",
        code["curl"].as_str().unwrap(),
        "--target",
        "curl",
    ]);
    assert_eq!(round["method"], "PUT");
    assert_eq!(round["body"], data["body"]);
    assert_eq!(round["headers"], data["headers"]);
    let data = json(&["curl-convert", "curl -d @payload.json https://x.dev"]);
    assert!(
        data["notes"][0]
            .as_str()
            .unwrap()
            .contains("`payload.json`")
    );
}

#[test]
fn network_edge_prefixes() {
    let data = json(&["subnet", "0.0.0.0/0"]);
    assert_eq!(data["total_addresses"], 4_294_967_296_u64);
    assert_eq!(data["usable_hosts"], 4_294_967_294_u64);
    let data = json(&["subnet", "203.0.113.9/32"]);
    assert_eq!(data["first_host"], "203.0.113.9");
    assert_eq!(data["usable_hosts"], 1);
    let data = json(&["subnet", "203.0.113.9/31"]);
    assert_eq!(data["network"], "203.0.113.8");
    assert_eq!(data["usable_hosts"], 2);
    let data = json(&["subnet", "::/0"]);
    assert_eq!(
        data["total_addresses"],
        "340282366920938463463374607431768211456"
    );
    let data = json(&["ipv6-calculator", "2001:db8::42/128"]);
    assert_eq!(data["total_addresses"], "1");
    assert_eq!(data["last_address"], "2001:db8::42");
    assert_eq!(
        ok(&["ip-range-to-cidr", "0.0.0.0 - 255.255.255.255"]),
        "0.0.0.0/0"
    );
    assert_eq!(
        json(&["ip-to-decimal", "255.255.255.255"])["integer"],
        4_294_967_295_u64
    );
}

#[test]
fn huge_numbers_and_semver_order() {
    let big = "123456789012345678901234567890123456789012345678901234567890";
    let hex = ok(&["decimal-to-hex", big]);
    assert_eq!(hex, "13aaf504e4bc1e62173f87a4378c37b49c8ccff196ce3f0ad2");
    assert_eq!(ok(&["hex-to-decimal", &hex]), big);
    assert_eq!(ok(&["number-base", "--to", "10", "--", "-0b1111"]), "-15");
    let sorted = ok(&[
        "semver-sort",
        "--versions",
        "1.0.0",
        "1.0.0-rc.1",
        "1.0.0-beta.11",
        "1.0.0-beta.2",
        "1.0.0-alpha",
    ]);
    assert_eq!(
        sorted,
        "1.0.0-alpha\n1.0.0-beta.2\n1.0.0-beta.11\n1.0.0-rc.1\n1.0.0"
    );
    let (_, _, code) = kimoyo(&["semver-parse", "01.2.3"]);
    assert_eq!(code, 2);
}

#[test]
fn cron_dst_end_to_end() {
    let data = json(&[
        "cron",
        "30 2 * * *",
        "--zone",
        "America/New_York",
        "--from",
        "2026-03-07",
        "--count",
        "3",
    ]);
    let local: Vec<&str> = data["next"]
        .as_array()
        .unwrap()
        .iter()
        .map(|run| run["local"].as_str().unwrap())
        .collect();
    assert_eq!(
        local,
        [
            "2026-03-07T02:30:00-05:00",
            "2026-03-08T03:00:00-04:00",
            "2026-03-09T02:30:00-04:00"
        ]
    );
    let data = json(&[
        "timestamp",
        "2026-11-01 01:30",
        "--zone",
        "America/New_York",
    ]);
    assert_eq!(data["utc"], "2026-11-01T05:30:00Z");
}

#[test]
fn urls_and_queries() {
    let data = json(&["url-parse", "mailto:a@b.co"]);
    assert_eq!(data["scheme"], "mailto");
    assert_eq!(data["scheme_assumed"], false);
    let data = json(&["url-parse", "localhost:8080/health"]);
    assert_eq!(data["port"], 8080);
    let (_, _, code) = kimoyo(&["url-parse", "http://exa mple.com"]);
    assert_eq!(code, 2);
    let data = json(&["query-string-parse", "a=1&=x&b[]=2"]);
    assert_eq!(
        data["params"],
        serde_json::json!({ "a": "1", "": "x", "b": ["2"] })
    );
    assert_eq!(
        piped(&["url-clean"], "go https://a.dev/?utm_source=x&id=1 now"),
        "go https://a.dev/?id=1 now"
    );
}
