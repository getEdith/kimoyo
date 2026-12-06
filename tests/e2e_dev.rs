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
    let data = json(&["jwt-inspect", &token, "--secret", "nope"]);
    assert_eq!(data["verified"], false);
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
    assert_eq!(data["usableHosts"], 510);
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
        vec!["url-clean", "no links here"],
        vec!["curl-convert", "curl -H 'a: b'"],
    ] {
        let (_, _, code) = kimoyo(&args);
        assert_eq!(code, 2, "{args:?} should exit 2");
    }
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
