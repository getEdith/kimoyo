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
    let modified = html["modified"].as_str().unwrap();
    assert!(
        modified.parse::<jiff::Timestamp>().is_ok(),
        "{modified} is not ISO 8601 with an offset"
    );
    let dest = dir.path().join("unzipped");
    let data = json(&["zip-extract", &text(&archive), "-o", &text(&dest)]);
    assert_eq!(data["file_count"], 2);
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
    assert_eq!(kimoyo(&["zip-list", &text(&not_zip)]).code, 3);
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
    assert_eq!(folder["file_count"], 1);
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
        "--separator",
        " | ",
    ]);
    assert_eq!(
        data["passphrases"][0]
            .as_str()
            .unwrap()
            .split(" | ")
            .count(),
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

fn noise(len: usize, seed: u64) -> Vec<u8> {
    let mut state = seed | 1;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u8
        })
        .collect()
}

#[test]
fn zip_stores_incompressible_files_and_deflates_text() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("mixed data");
    fs::create_dir_all(folder.join("empty folder")).unwrap();
    fs::create_dir_all(folder.join("deep/er/still")).unwrap();
    let random = noise(3 * 1024 * 1024 + 5, 7);
    let prose = "All work and no play makes Jack a dull boy.\n".repeat(40_000);
    fs::write(folder.join("random.bin"), &random).unwrap();
    fs::write(folder.join("deep/er/still/prose.txt"), &prose).unwrap();
    fs::write(folder.join("zero bytes.txt"), "").unwrap();
    fs::write(folder.join("résumé ✓.md"), "# Ünïcode\n").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(folder.join("random.bin"), folder.join("link.bin")).unwrap();
    let archive = dir.path().join("mixed.zip");
    let data = json(&["zip-create", &text(&folder), "-o", &text(&archive)]);
    assert_eq!(data["stored_entries"], 1);
    #[cfg(unix)]
    assert_eq!(data["skipped_links"], 1);
    let listing = json(&["zip-list", &text(&archive), "--test"]);
    assert_eq!(listing["ok"], true);
    let entry = |name: &str| {
        listing["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["name"] == name)
            .cloned()
            .unwrap_or_else(|| panic!("{name} missing"))
    };
    assert_eq!(entry("mixed data/random.bin")["method"], "Stored");
    assert_eq!(
        entry("mixed data/random.bin")["compressed_size"],
        random.len()
    );
    assert_eq!(
        entry("mixed data/deep/er/still/prose.txt")["method"],
        "Deflated"
    );
    assert!(
        entry("mixed data/deep/er/still/prose.txt")["ratio"]
            .as_f64()
            .unwrap()
            > 99.0
    );
    assert_eq!(entry("mixed data/zero bytes.txt")["size"], 0);
    assert_eq!(entry("mixed data/empty folder/")["directory"], true);
    let dest = dir.path().join("out");
    json(&["zip-extract", &text(&archive), "-o", &text(&dest)]);
    let root = dest.join("mixed data");
    assert_eq!(fs::read(root.join("random.bin")).unwrap(), random);
    assert_eq!(
        fs::read_to_string(root.join("deep/er/still/prose.txt")).unwrap(),
        prose
    );
    assert_eq!(fs::read(root.join("zero bytes.txt")).unwrap(), b"");
    assert_eq!(
        fs::read_to_string(root.join("résumé ✓.md")).unwrap(),
        "# Ünïcode\n"
    );
    assert!(root.join("empty folder").is_dir());
    assert!(!root.join("link.bin").exists());
    let stored = json(&[
        "zip-create",
        &text(&folder.join("deep/er/still/prose.txt")),
        "--level",
        "0",
        "-o",
        &text(&dir.path().join("stored.zip")),
    ]);
    assert_eq!(stored["stored_entries"], 1);
    assert_eq!(stored["ratio"], 0.0);
}

#[test]
fn zip_extract_refuses_absolute_and_parent_paths() {
    use std::io::Write as _;
    let dir = tempfile::tempdir().unwrap();
    for (index, evil) in [
        "/tmp/kimoyo-absolute.txt",
        "a/../../up.txt",
        "..\\windows.txt",
    ]
    .into_iter()
    .enumerate()
    {
        let archive = dir.path().join(format!("evil-{index}.zip"));
        let mut writer = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        writer.start_file("safe.txt", options).unwrap();
        writer.write_all(b"fine").unwrap();
        writer.start_file(evil, options).unwrap();
        writer.write_all(b"escaped").unwrap();
        writer.finish().unwrap();
        let dest = dir.path().join(format!("dest-{index}"));
        let run = kimoyo(&["zip-extract", &text(&archive), "-o", &text(&dest)]);
        assert_eq!(run.code, 3, "{evil}: {}{}", run.stdout, run.stderr);
        assert!(
            run.stderr.contains("outside the destination"),
            "{}",
            run.stderr
        );
        assert!(!dest.join("safe.txt").exists());
    }
    assert!(!dir.path().join("up.txt").exists());
}

#[test]
fn tar_round_trips_every_compression() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("proj ect");
    fs::create_dir_all(folder.join("a/b/c")).unwrap();
    fs::create_dir_all(folder.join("empty")).unwrap();
    fs::write(folder.join("a/b/c/deep.txt"), "deep\n".repeat(5000)).unwrap();
    fs::write(folder.join("naïve.txt"), "unicode name").unwrap();
    fs::write(folder.join("blank"), "").unwrap();
    for (compression, ext) in [
        ("gzip", "tar.gz"),
        ("xz", "tar.xz"),
        ("bzip2", "tar.bz2"),
        ("zstd", "tar.zst"),
        ("none", "tar"),
    ] {
        let data = json(&["tar-create", &text(&folder), "--compression", compression]);
        let archive = dir.path().join(format!("proj ect.{ext}"));
        assert_eq!(data["files"][0]["path"], text(&archive), "{compression}");
        let listing = json(&["tar-list", &text(&archive)]);
        assert_eq!(listing["ok"], true);
        assert_eq!(listing["count"], 8, "{compression}");
        let data = json(&["tar-extract", &text(&archive)]);
        let dest = std::path::PathBuf::from(data["folder"].as_str().unwrap());
        assert_eq!(
            dest.file_name().unwrap().to_string_lossy(),
            "proj ect-2",
            "{compression}"
        );
        assert_eq!(data["file_count"], 3);
        let root = dest.join("proj ect");
        assert_eq!(
            fs::read_to_string(root.join("a/b/c/deep.txt")).unwrap(),
            "deep\n".repeat(5000)
        );
        assert_eq!(
            fs::read_to_string(root.join("naïve.txt")).unwrap(),
            "unicode name"
        );
        assert!(root.join("empty").is_dir());
        fs::remove_dir_all(&dest).unwrap();
        fs::remove_file(&archive).unwrap();
    }
    let broken = dir.path().join("broken.tar.xz");
    json(&[
        "tar-create",
        &text(&folder),
        "--compression",
        "xz",
        "-o",
        &text(&broken),
    ]);
    let bytes = fs::read(&broken).unwrap();
    fs::write(&broken, &bytes[..bytes.len() / 2]).unwrap();
    assert_eq!(kimoyo(&["tar-list", &text(&broken)]).code, 3);
}

#[test]
fn compress_and_decompress_single_files() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("log file ✓.txt");
    let body = "2026-12-06 GET /index.html 200\n".repeat(30_000);
    fs::write(&file, &body).unwrap();
    for (format, ext) in [
        ("gzip", "gz"),
        ("xz", "xz"),
        ("bzip2", "bz2"),
        ("zstd", "zst"),
    ] {
        let data = json(&[
            "compress-file",
            &text(&file),
            "--format",
            format,
            "--level",
            "9",
        ]);
        let packed = dir.path().join(format!("log file ✓.txt.{ext}"));
        assert_eq!(data["files"][0]["path"], text(&packed), "{format}");
        assert_eq!(data["original_bytes"], body.len());
        assert!(data["compressed_bytes"].as_u64().unwrap() * 20 < body.len() as u64);
        let out = dir.path().join(format!("restored-{format}"));
        let data = json(&[
            "decompress-file",
            &text(&packed),
            "-o",
            &format!("{}/", text(&out)),
        ]);
        assert_eq!(data["format"], format);
        assert_eq!(
            fs::read_to_string(out.join("log file ✓.txt")).unwrap(),
            body
        );
        let alias = match format {
            "gzip" => "gunzip",
            "xz" => "unxz",
            "bzip2" => "bunzip2",
            _ => "zstd-decompress",
        };
        let again = json(&[alias, &text(&packed)]);
        assert_eq!(
            again["files"][0]["path"],
            text(&dir.path().join("log file ✓-2.txt"))
        );
        fs::remove_file(dir.path().join("log file ✓-2.txt")).unwrap();
        let bytes = fs::read(&packed).unwrap();
        let cut = dir.path().join(format!("cut.{ext}"));
        fs::write(&cut, &bytes[..bytes.len() - 9]).unwrap();
        let target = dir.path().join(format!("cut-{format}.txt"));
        let run = kimoyo(&["decompress-file", &text(&cut), "-o", &text(&target)]);
        assert_eq!(run.code, 3, "{format}: {}", run.stderr);
        assert!(!target.exists());
    }
    let empty = dir.path().join("empty.dat");
    fs::write(&empty, "").unwrap();
    json(&["gzip", &text(&empty)]);
    let data = json(&[
        "gunzip",
        &text(&dir.path().join("empty.dat.gz")),
        "-o",
        &text(&dir.path().join("empty-back.dat")),
    ]);
    assert_eq!(data["original_bytes"], 0);
    assert_eq!(fs::read(dir.path().join("empty-back.dat")).unwrap(), b"");
    assert_eq!(kimoyo(&["decompress-file", &text(&file)]).code, 3);
    assert_eq!(
        kimoyo(&["compress-file", &text(&file), "--format", "lz4"]).code,
        2
    );
}

#[test]
fn hashes_many_files_in_order_with_new_algorithms() {
    let dir = tempfile::tempdir().unwrap();
    let mut paths = Vec::new();
    for index in 0..12 {
        let path = dir.path().join(format!("file {index:02}.bin"));
        fs::write(&path, noise(100_000 + index * 997, index as u64 + 3)).unwrap();
        paths.push(text(&path));
    }
    let abc = dir.path().join("abc.txt");
    fs::write(&abc, "abc").unwrap();
    paths.push(text(&abc));
    let mut args: Vec<&str> = vec!["file-hash"];
    args.extend(paths.iter().map(String::as_str));
    args.extend(["--algorithm", "sha512-256"]);
    let data = json(&args);
    let files = data["files"].as_array().unwrap();
    assert_eq!(files.len(), 13);
    for (item, path) in files.iter().zip(&paths) {
        assert_eq!(item["path"], path.as_str());
    }
    assert_eq!(
        files[12]["digests"]["sha512-256"],
        "53048e2681941ef99b2e29b76b4c7dabe4c2d0c634fc6d46e0e2f13107e7af23"
    );
    let empty = dir.path().join("empty");
    fs::write(&empty, "").unwrap();
    let data = json(&["file-hash", &text(&empty), "--algorithm", "all"]);
    let digests = &data["files"][0]["digests"];
    assert_eq!(digests["xxh64"], "ef46db3751d8e999");
    assert_eq!(digests["xxh3-64"], "2d06800538d394c2");
    assert_eq!(digests["xxh3-128"], "99aa06d3014798d86001c324468d497f");
    let data = json(&["file-hash", &text(&empty), "--expected", "ef46db3751d8e999"]);
    assert_eq!(data["verified"], true);
    assert_eq!(data["files"][0]["matched_algorithm"], "xxh64");
    let data = json(&["hash-generator", "abc", "--algorithm", "sha512-256"]);
    assert_eq!(
        data["digest"],
        "53048e2681941ef99b2e29b76b4c7dabe4c2d0c634fc6d46e0e2f13107e7af23"
    );
    assert_eq!(
        kimoyo(&[
            "hash-generator",
            "abc",
            "--algorithm",
            "xxh64",
            "--key",
            "k"
        ])
        .code,
        2
    );
}

#[test]
fn encrypted_files_resist_wrong_passwords_and_truncation() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("tax return 2026.pdf");
    let body = noise(200_000, 11);
    fs::write(&file, &body).unwrap();
    json(&["encrypt-file", &text(&file), "--password", "correct-horse"]);
    let sealed = dir.path().join("tax return 2026.pdf.enc");
    let target = dir.path().join("opened.pdf");
    let wrong = kimoyo(&[
        "decrypt-file",
        &text(&sealed),
        "--password",
        "wrong-horse",
        "-o",
        &text(&target),
    ]);
    assert_eq!(wrong.code, 2);
    assert!(wrong.stderr.contains("wrong password"));
    assert!(!target.exists());
    let bytes = fs::read(&sealed).unwrap();
    for cut in [10, 60, bytes.len() - 1, bytes.len() - 16 - 1] {
        let truncated = dir.path().join(format!("cut-{cut}.enc"));
        fs::write(&truncated, &bytes[..cut]).unwrap();
        let run = kimoyo(&[
            "decrypt-file",
            &text(&truncated),
            "--password",
            "correct-horse",
            "-o",
            &text(&target),
        ]);
        assert!(matches!(run.code, 2 | 3), "cut at {cut}: {}", run.stderr);
        assert!(!target.exists());
    }
    json(&[
        "decrypt-file",
        &text(&sealed),
        "--password",
        "correct-horse",
        "-o",
        &text(&target),
    ]);
    assert_eq!(fs::read(&target).unwrap(), body);
    let leftovers: Vec<String> = fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".part"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn password_hashes_and_certificates() {
    let hashed = kimoyo(&[
        "password-hash",
        "--password",
        "hunter2",
        "--algorithm",
        "bcrypt",
        "--cost",
        "4",
    ]);
    assert_eq!(hashed.code, 0, "{}", hashed.stderr);
    let hash = hashed.stdout.lines().next().unwrap().to_owned();
    assert!(hash.starts_with("$2b$04$"));
    let data = json(&[
        "password-verify",
        "--password",
        "hunter2",
        "--verify",
        &hash,
    ]);
    assert_eq!(data["matches"], true);
    let data = json(&[
        "password-verify",
        "--password",
        "hunter3",
        "--verify",
        &hash,
    ]);
    assert_eq!(data["matches"], false);
    let data = json(&[
        "argon2-hash",
        "--password",
        "pw",
        "--memory-mib",
        "8",
        "--iterations",
        "1",
    ]);
    assert!(
        data["hash"]
            .as_str()
            .unwrap()
            .starts_with("$argon2id$v=19$m=8192,t=1,p=1$")
    );
    let dir = tempfile::tempdir().unwrap();
    let pem = "-----BEGIN CERTIFICATE-----
MIIB/zCCAaSgAwIBAgIUfT3rLxczlhVdr56UktngWW4WQOEwCgYIKoZIzj0EAwIw
OTELMAkGA1UEBhMCSU4xFDASBgNVBAoMC0tpbW95byBUZXN0MRQwEgYDVQQDDAtr
aW1veW8udGVzdDAgFw0yNjEyMDYxMTM3NDhaGA8yMTI2MTExMjExMzc0OFowOTEL
MAkGA1UEBhMCSU4xFDASBgNVBAoMC0tpbW95byBUZXN0MRQwEgYDVQQDDAtraW1v
eW8udGVzdDBZMBMGByqGSM49AgEGCCqGSM49AwEHA0IABJipjHw5sR1bvsFAllzj
6LHnase1nQfsC9I5amO6rEUvnxrNC0ZZMGBEoYnjFTUhI1UqOUS3KvKtQk5AlL+5
f0ujgYcwgYQwHQYDVR0OBBYEFHpX1XVFZkuyrW6BkDETWSh2PdtoMA8GA1UdEwEB
/wQFMAMBAf8wLQYDVR0RBCYwJIILa2ltb3lvLnRlc3SCD3d3dy5raW1veW8udGVz
dIcEfwAAATATBgNVHSUEDDAKBggrBgEFBQcDATAOBgNVHQ8BAf8EBAMCB4AwCgYI
KoZIzj0EAwIDSQAwRgIhAOWgthqKWt4ab5K31V3zPmX1g9jK+r9319qTXRnUsSq5
AiEAzq7qmYFPUavZ17MzeD8qbliZGlktx9zpcJOe2NPuEkU=
-----END CERTIFICATE-----
";
    let cert = dir.path().join("server cert.pem");
    fs::write(&cert, pem).unwrap();
    let report = json(&["certificate-inspector", &text(&cert)]);
    assert_eq!(report["count"], 1);
    let data = &report["certificates"][0];
    assert_eq!(data["subject"], "CN=kimoyo.test,O=Kimoyo Test,C=IN");
    assert_eq!(data["not_after"], "2126-11-12T11:37:48Z");
    assert_eq!(data["public_key"]["curve"], "secp256r1");
    assert_eq!(data["extended_key_usage"][0], "id-kp-serverAuth");
    let truncated = dir.path().join("cut.pem");
    fs::write(&truncated, &pem[..400]).unwrap();
    assert_eq!(
        kimoyo(&["certificate-inspector", &text(&truncated)]).code,
        3
    );
    let key = dir.path().join("key.pem");
    fs::write(
        &key,
        "-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----\n",
    )
    .unwrap();
    let run = kimoyo(&["x509-decoder", &text(&key)]);
    assert_eq!(run.code, 3);
    assert!(run.stderr.contains("private keys are not inspected"));
}

#[test]
fn folder_compare_reports_every_difference() {
    let dir = tempfile::tempdir().unwrap();
    let (left, right) = (dir.path().join("left"), dir.path().join("right"));
    for (root, body) in [(&left, "before"), (&right, "after!")] {
        fs::create_dir_all(root.join("docs")).unwrap();
        fs::create_dir_all(root.join("node_modules")).unwrap();
        fs::write(root.join("docs/guide.md"), body).unwrap();
        fs::write(root.join("node_modules/lib.js"), body).unwrap();
        fs::write(root.join("same.txt"), "same").unwrap();
    }
    fs::write(left.join("old.txt"), "old").unwrap();
    fs::write(right.join("new.txt"), "new").unwrap();
    let (left, right) = (text(&left), text(&right));
    let data = json(&["folder-compare", &left, "--right", &right]);
    assert_eq!(data["left"], left);
    assert_eq!(data["right"], right);
    assert_eq!(
        data["exclusions"],
        serde_json::json!([".git", ".DS_Store", "node_modules", ".build"])
    );
    assert_eq!(
        data["items"],
        serde_json::json!([
            { "path": "docs", "status": "changed", "left": "directory", "right": "directory" },
            { "path": "docs/guide.md", "status": "changed", "left": "file", "right": "file" },
            { "path": "new.txt", "status": "onlyInRight", "left": null, "right": "file" },
            { "path": "old.txt", "status": "onlyInLeft", "left": "file", "right": null },
            { "path": "same.txt", "status": "identical", "left": "file", "right": "file" },
        ])
    );
    assert_eq!(
        data["counts"],
        serde_json::json!({ "onlyInLeft": 1, "onlyInRight": 1, "changed": 2, "identical": 1 })
    );
    let data = json(&[
        "folder-compare",
        &left,
        "--right",
        &right,
        "--exclude",
        "docs/*",
        "n*",
        "old.*",
    ]);
    assert_eq!(data["counts"]["identical"], 2);
    assert_eq!(data["items"].as_array().unwrap().len(), 2);
    let plain = kimoyo(&["folder-compare", &left, "--right", &right]);
    assert!(
        plain.stdout.contains("only in left   old.txt"),
        "{}",
        plain.stdout
    );
}

#[test]
fn folder_compare_rejects_bad_input() {
    let dir = tempfile::tempdir().unwrap();
    let root = text(dir.path());
    let file = dir.path().join("file.txt");
    fs::write(&file, "not a folder").unwrap();
    let long = "a".repeat(1025);
    let wide = "é".repeat(513);
    let many = vec!["a"; 101];
    assert_eq!(
        kimoyo(&["folder-compare", &root, "--right", &text(&file)]).code,
        2
    );
    assert_eq!(kimoyo(&["folder-compare", &root]).code, 2);
    for patterns in [vec![long.as_str()], vec![wide.as_str()], many] {
        let mut args = vec!["folder-compare", &root, "--right", &root, "--exclude"];
        args.extend(patterns);
        assert_eq!(kimoyo(&args).code, 2);
    }
}

#[test]
fn file_thumbnail_reports_each_file_of_a_batch() {
    let dir = tempfile::tempdir().unwrap();
    let icon = dir.path().join("icon.svg");
    fs::write(
        &icon,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="300" height="100"><rect width="300" height="100" fill="red"/></svg>"#,
    )
    .unwrap();
    let notes = dir.path().join("notes.txt");
    fs::write(&notes, "just words").unwrap();
    let out = dir.path().join("thumbs");
    let data = json(&[
        "file-thumbnail",
        &text(&notes),
        &text(&icon),
        "--max-width",
        "90",
        "--max-height",
        "90",
        "-o",
        &text(&out),
    ]);
    assert_eq!(data["failed"], 1);
    assert!(data["results"][0]["error"].is_string());
    let made = &data["results"][1];
    assert_eq!(made["kind"], "svg");
    assert_eq!((&made["width"], &made["height"]), (&90.into(), &30.into()));
    let picture = image::open(out.join("icon-thumbnail.png")).unwrap();
    assert_eq!((picture.width(), picture.height()), (90, 30));
}
