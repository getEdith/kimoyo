use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::Value;

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

fn kimoyo(args: &[&str]) -> Run {
    let output = Command::new(env!("CARGO_BIN_EXE_kimoyo"))
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    Run {
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

fn json(args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    let run = kimoyo(&all);
    assert_eq!(
        run.code, 0,
        "kimoyo {args:?} failed: {}{}",
        run.stdout, run.stderr
    );
    serde_json::from_str(&run.stdout).unwrap()
}

fn text(path: &Path) -> String {
    path.display().to_string()
}

#[test]
fn file_hash_matches_known_digests() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("abc.txt");
    fs::write(&file, "abc").unwrap();
    let run = kimoyo(&["file-hash", &text(&file)]);
    assert_eq!(run.code, 0);
    assert!(
        run.stdout
            .starts_with("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  ")
    );
    let data = json(&["file-hash", &text(&file), "--algorithm", "all"]);
    assert_eq!(
        data["files"][0]["digests"]["md5"],
        "900150983cd24fb0d6963f7d28e17f72"
    );
    assert_eq!(
        data["files"][0]["digests"]["blake3"],
        "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85"
    );
    let data = json(&[
        "file-hash",
        &text(&file),
        "--expected",
        "a9993e364706816aba3e25717850c26c9cd0d89d",
    ]);
    assert_eq!(data["verified"], true);
    assert_eq!(
        kimoyo(&["file-hash", &text(&file), "--algorithm", "sha999"]).code,
        2
    );
    assert_eq!(
        kimoyo(&["file-hash", &text(&dir.path().join("missing"))]).code,
        2
    );
}

#[test]
fn encrypt_and_decrypt_files() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("photo.jpg");
    let bytes: Vec<u8> = (0..3_000_000u32)
        .map(|n| (n.wrapping_mul(2_654_435_761) >> 9) as u8)
        .collect();
    fs::write(&file, &bytes).unwrap();
    let data = json(&["encrypt-file", &text(&file), "--password", "open sesame"]);
    let sealed = dir.path().join("photo.jpg.enc");
    assert_eq!(data["files"][0]["path"], text(&sealed));
    let wrong = kimoyo(&["decrypt-file", &text(&sealed), "--password", "close sesame"]);
    assert_eq!(wrong.code, 2);
    assert!(wrong.stderr.contains("wrong password"));
    let password_file = dir.path().join("pw.txt");
    fs::write(&password_file, "open sesame\n").unwrap();
    let out = dir.path().join("restored.jpg");
    let data = json(&[
        "decrypt-file",
        &text(&sealed),
        "--password-file",
        &text(&password_file),
        "-o",
        &text(&out),
    ]);
    assert_eq!(data["plaintext_bytes"], 3_000_000);
    assert_eq!(fs::read(&out).unwrap(), bytes);
    assert_eq!(
        kimoyo(&["encrypt-file", &text(&file), "--password", "short"]).code,
        2
    );
}

#[test]
fn text_encryption_round_trip() {
    let sealed = kimoyo(&["encrypt-text", "meet at noon", "--password", "rendezvous"]);
    assert_eq!(sealed.code, 0);
    let opened = kimoyo(&[
        "decrypt-text",
        sealed.stdout.trim(),
        "--password",
        "rendezvous",
    ]);
    assert_eq!(opened.stdout.trim(), "meet at noon");
    assert_eq!(
        kimoyo(&["decrypt-text", sealed.stdout.trim(), "--password", "nope"]).code,
        2
    );
}

#[test]
fn zip_round_trip_and_listing() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("site");
    fs::create_dir_all(folder.join("css")).unwrap();
    fs::write(folder.join("index.html"), "<h1>hi</h1>\n".repeat(500)).unwrap();
    fs::write(folder.join("css/app.css"), "body{margin:0}\n").unwrap();
    let data = json(&["zip-create", &text(&folder), "--level", "9"]);
    let archive = dir.path().join("site.zip");
    assert_eq!(data["files"][0]["path"], text(&archive));
    assert_eq!(data["entries"], 4);
    let listing = json(&["zip-list", &text(&archive), "--test"]);
    assert_eq!(listing["ok"], true);
    assert_eq!(listing["count"], 4);
    let html = listing["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"] == "site/index.html")
        .unwrap();
    assert_eq!(html["size"], 6000);
    assert!(html["ratio"].as_f64().unwrap() > 90.0);
    let dest = dir.path().join("unzipped");
    let data = json(&["zip-extract", &text(&archive), "-o", &text(&dest)]);
    assert_eq!(data["files"], 2);
    assert_eq!(
        fs::read(dest.join("site/css/app.css")).unwrap(),
        b"body{margin:0}\n"
    );
    let again = kimoyo(&["zip-extract", &text(&archive), "-o", &text(&dest)]);
    assert_eq!(again.code, 2);
    assert_eq!(
        kimoyo(&["zip-create", &text(&folder), "--level", "10"]).code,
        2
    );
    let not_zip = dir.path().join("fake.zip");
    fs::write(&not_zip, "plain text").unwrap();
    assert_eq!(kimoyo(&["zip-list", &text(&not_zip)]).code, 2);
}

#[test]
fn tar_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("notes.txt");
    fs::write(&file, "tar me").unwrap();
    let data = json(&["tar-create", &text(&file)]);
    let archive = dir.path().join("notes.tar.gz");
    assert_eq!(data["files"][0]["path"], text(&archive));
    let listing = json(&["tar-list", &text(&archive)]);
    assert_eq!(listing["entries"][0]["name"], "notes.txt");
    let dest = dir.path().join("out");
    json(&["tar-extract", &text(&archive), "-o", &text(&dest)]);
    assert_eq!(
        fs::read_to_string(dest.join("notes.txt")).unwrap(),
        "tar me"
    );
}

#[test]
fn batch_rename_previews_then_applies() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["b.TXT", "a.TXT"] {
        fs::write(dir.path().join(name), name).unwrap();
    }
    let a = text(&dir.path().join("a.TXT"));
    let b = text(&dir.path().join("b.TXT"));
    let preview = json(&[
        "batch-rename",
        &a,
        &b,
        "--pattern",
        "note-{n:02}{ext}",
        "--ext-case",
        "lower",
    ]);
    assert_eq!(preview["applied"], false);
    assert!(dir.path().join("a.TXT").exists());
    assert_eq!(
        preview["renames"][0]["to"],
        text(&dir.path().join("note-01.txt"))
    );
    let applied = json(&[
        "batch-rename",
        &a,
        &b,
        "--pattern",
        "note-{n:02}{ext}",
        "--ext-case",
        "lower",
        "--apply",
    ]);
    assert_eq!(applied["changed"], 2);
    assert_eq!(
        fs::read_to_string(dir.path().join("note-02.txt")).unwrap(),
        "b.TXT"
    );
    let clash = kimoyo(&[
        "batch-rename",
        &text(&dir.path().join("note-01.txt")),
        &text(&dir.path().join("note-02.txt")),
        "--pattern",
        "same.txt",
        "--apply",
    ]);
    assert_eq!(clash.code, 2);
}

#[test]
fn inspects_and_detects_files() {
    let dir = tempfile::tempdir().unwrap();
    let fake = dir.path().join("document.pdf");
    fs::write(
        &fake,
        [
            0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, b'I', b'H', b'D', b'R',
        ],
    )
    .unwrap();
    let data = json(&["file-type-detector", &text(&fake)]);
    assert_eq!(data["files"][0]["mime"], "image/png");
    assert_eq!(data["files"][0]["extension_mismatch"], true);
    let info = json(&["file-inspector", &text(&fake)]);
    assert_eq!(info["size"], 16);
    assert!(info["hashes"]["sha256"].is_string());
    let dump = kimoyo(&["hex-viewer", &text(&fake), "--length", "8", "--width", "8"]);
    assert_eq!(
        dump.stdout.trim_end(),
        "00000000  89 50 4e 47 0d 0a 1a 0a  |.PNG....|"
    );
    let folder = json(&["folder-inspector", &text(dir.path())]);
    assert_eq!(folder["files"], 1);
    assert_eq!(kimoyo(&["folder-inspector", &text(&fake)]).code, 2);
    let copy = dir.path().join("copy.pdf");
    fs::copy(&fake, &copy).unwrap();
    let dupes = json(&["duplicate-files", &text(dir.path())]);
    assert_eq!(dupes["groups"][0]["files"].as_array().unwrap().len(), 2);
    let compare = json(&["file-compare", &text(&fake), &text(&copy)]);
    assert_eq!(compare["identical"], true);
}

#[test]
fn security_generators() {
    let data = json(&["password-generator", "--length", "32", "--count", "3"]);
    assert_eq!(data["passwords"].as_array().unwrap().len(), 3);
    assert_eq!(kimoyo(&["password-generator", "--length", "3"]).code, 2);
    let data = json(&[
        "passphrase-generator",
        "--words",
        "4",
        "--wordlist",
        "short",
    ]);
    assert_eq!(
        data["passphrases"][0].as_str().unwrap().split('-').count(),
        4
    );
    let data = json(&["random-hex", "--bytes", "8"]);
    assert_eq!(data["secrets"][0].as_str().unwrap().len(), 16);
    let data = json(&["pin-generator", "--length", "4"]);
    assert_eq!(data["pins"][0].as_str().unwrap().len(), 4);
    let run = kimoyo(&["hash-generator", "abc", "--algorithm", "sha256"]);
    assert_eq!(
        run.stdout.trim(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let data = json(&[
        "totp-generator",
        "--secret",
        "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ",
        "--time",
        "59",
        "--digits",
        "8",
    ]);
    assert_eq!(data["code"], "94287082");
    let data = json(&["password-strength", "--password", "Tr0ub4dor&3"]);
    assert!(data["score"].as_u64().unwrap() <= 4);
    assert_eq!(kimoyo(&["totp-generator"]).code, 2);
}

#[test]
fn key_pairs_are_written_privately() {
    let dir = tempfile::tempdir().unwrap();
    let key = dir.path().join("deploy_key");
    let run = kimoyo(&[
        "ssh-key-generator",
        "--comment",
        "ci@example.com",
        "-o",
        &text(&key),
    ]);
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert!(!run.stdout.contains("PRIVATE KEY"));
    assert!(
        fs::read_to_string(&key)
            .unwrap()
            .starts_with("-----BEGIN OPENSSH PRIVATE KEY-----")
    );
    assert!(
        fs::read_to_string(dir.path().join("deploy_key.pub"))
            .unwrap()
            .starts_with("ssh-ed25519 ")
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        assert_eq!(
            fs::metadata(&key).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    assert_eq!(kimoyo(&["ssh-key-generator", "-o", &text(&key)]).code, 2);
    let data = json(&[
        "key-pair-generator",
        "--type",
        "ecdsa-p256",
        "--format",
        "jwk",
        "--print-private",
    ]);
    assert_eq!(data["private_key"]["crv"], "P-256");
    assert_eq!(
        kimoyo(&["key-pair-generator", "--type", "rsa-1024"]).code,
        2
    );
}
