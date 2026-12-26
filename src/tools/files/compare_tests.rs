use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use serde_json::Value;

use super::*;
use crate::progress::{Notify, Reporter, scope};
use crate::spec::{ErrorKind, validate};

struct Pair(tempfile::TempDir);

impl Pair {
    fn new() -> Self {
        let pair = Self(tempfile::tempdir().unwrap());
        fs::create_dir(pair.left("")).unwrap();
        fs::create_dir(pair.right("")).unwrap();
        pair
    }

    fn left(&self, path: &str) -> PathBuf {
        self.0.path().join("left").join(path)
    }

    fn right(&self, path: &str) -> PathBuf {
        self.0.path().join("right").join(path)
    }

    fn write(&self, path: &str, left: Option<&str>, right: Option<&str>) {
        for (file, body) in [(self.left(path), left), (self.right(path), right)] {
            if let Some(body) = body {
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(file, body).unwrap();
            }
        }
    }

    fn run(&self, exclude: Option<Value>) -> Result<Output> {
        let mut args = json!({ "left": self.left(""), "right": self.right("") });
        if let Some(exclude) = exclude {
            args["exclude"] = exclude;
        }
        let tool = tools().into_iter().next().unwrap();
        (tool.run)(&validate(tool.params, args.as_object().cloned().unwrap())?)
    }

    fn items(&self) -> Vec<Value> {
        listed(&self.run(None).unwrap())
    }

    fn scan(&self, max_entries: usize) -> Result<(Folder, Folder)> {
        let tracker = Tracker::new(0, "items scanned");
        Ok((
            scan(&self.left(""), &[], max_entries, &tracker)?,
            scan(&self.right(""), &[], max_entries, &tracker)?,
        ))
    }
}

fn listed(output: &Output) -> Vec<Value> {
    output.data["items"].as_array().unwrap().clone()
}

fn item(path: &str, status: &str, left: Option<&str>, right: Option<&str>) -> Value {
    json!({ "path": path, "status": status, "left": left, "right": right })
}

fn failure<T>(result: Result<T>) -> (ErrorKind, String) {
    let error = result.err().unwrap();
    (ErrorKind::of(&error), error.to_string())
}

const FILE: Option<&str> = Some("file");
const DIRECTORY: Option<&str> = Some("directory");

#[test]
fn reports_every_status_in_path_order() {
    let pair = Pair::new();
    pair.write("same.txt", Some("same"), Some("same"));
    pair.write("edited.txt", Some("aaaa"), Some("aaab"));
    pair.write("longer.txt", Some("a"), Some("aa"));
    pair.write("gone/old.txt", Some("old"), None);
    pair.write("added/new.txt", None, Some("new"));
    let output = pair.run(None).unwrap();
    assert_eq!(
        listed(&output),
        [
            item("added", "onlyInRight", None, DIRECTORY),
            item("added/new.txt", "onlyInRight", None, FILE),
            item("edited.txt", "changed", FILE, FILE),
            item("gone", "onlyInLeft", DIRECTORY, None),
            item("gone/old.txt", "onlyInLeft", FILE, None),
            item("longer.txt", "changed", FILE, FILE),
            item("same.txt", "identical", FILE, FILE),
        ]
    );
    assert_eq!(
        output.data["counts"],
        json!({ "onlyInLeft": 2, "onlyInRight": 2, "changed": 2, "identical": 1 })
    );
    assert!(
        output
            .text
            .starts_with("2 only in left, 2 only in right, 2 changed, 1 identical")
    );
}

#[test]
fn differences_reach_every_folder_above_them() {
    let pair = Pair::new();
    pair.write("a/b/c/deep.txt", Some("one"), Some("two"));
    pair.write("a/calm/still.txt", Some("same"), Some("same"));
    pair.write("a b/still.txt", Some("same"), Some("same"));
    pair.write("extra/kept.txt", Some("same"), Some("same"));
    pair.write("extra/more.txt", None, Some("more"));
    assert_eq!(
        pair.items(),
        [
            item("a", "changed", DIRECTORY, DIRECTORY),
            item("a b", "identical", DIRECTORY, DIRECTORY),
            item("a b/still.txt", "identical", FILE, FILE),
            item("a/b", "changed", DIRECTORY, DIRECTORY),
            item("a/b/c", "changed", DIRECTORY, DIRECTORY),
            item("a/b/c/deep.txt", "changed", FILE, FILE),
            item("a/calm", "identical", DIRECTORY, DIRECTORY),
            item("a/calm/still.txt", "identical", FILE, FILE),
            item("extra", "changed", DIRECTORY, DIRECTORY),
            item("extra/kept.txt", "identical", FILE, FILE),
            item("extra/more.txt", "onlyInRight", None, FILE),
        ]
    );
}

#[test]
fn different_kinds_are_changed() {
    let pair = Pair::new();
    pair.write("thing", Some("a file"), None);
    pair.write("thing/inside.txt", None, Some("in a folder"));
    assert_eq!(
        pair.items(),
        [
            item("thing", "changed", FILE, DIRECTORY),
            item("thing/inside.txt", "onlyInRight", None, FILE),
        ]
    );
}

#[test]
fn compares_past_the_first_chunk() {
    let pair = Pair::new();
    let body = "x".repeat(CHUNK_BYTES as usize * 2 + 5);
    pair.write("same.bin", Some(&body), Some(&body));
    pair.write(
        "tail.bin",
        Some(&format!("{body}a")),
        Some(&format!("{body}b")),
    );
    assert_eq!(
        pair.items(),
        [
            item("same.bin", "identical", FILE, FILE),
            item("tail.bin", "changed", FILE, FILE),
        ]
    );
}

#[test]
fn hard_links_are_identical() {
    let pair = Pair::new();
    pair.write("linked.txt", Some("shared"), None);
    fs::hard_link(pair.left("linked.txt"), pair.right("linked.txt")).unwrap();
    assert_eq!(pair.items(), [item("linked.txt", "identical", FILE, FILE)]);
}

#[test]
fn composed_and_decomposed_names_are_the_same_item() {
    let pair = Pair::new();
    pair.write("caf\u{e9}/menu.txt", Some("same"), None);
    pair.write("cafe\u{301}/menu.txt", None, Some("same"));
    assert_eq!(
        pair.items(),
        [
            item("caf\u{e9}", "identical", DIRECTORY, DIRECTORY),
            item("caf\u{e9}/menu.txt", "identical", FILE, FILE),
        ]
    );
}

#[test]
fn exclusions_default_to_tool_folders_and_can_be_replaced() {
    let pair = Pair::new();
    pair.write(".git/HEAD", Some("main"), None);
    pair.write("src/node_modules/x.js", Some("x"), None);
    pair.write("src/main.rs", Some("same"), Some("same"));
    let output = pair.run(None).unwrap();
    assert_eq!(output.data["counts"]["identical"], 2);
    assert_eq!(listed(&output).len(), 2);
    assert_eq!(
        output.data["exclusions"],
        json!([".git", ".DS_Store", "node_modules", ".build"])
    );
    for nothing in [json!([]), json!([""])] {
        let output = pair.run(Some(nothing.clone())).unwrap();
        assert_eq!(output.data["exclusions"], nothing);
        assert_eq!(output.data["counts"]["onlyInLeft"], 4);
        assert_eq!(output.data["counts"]["changed"], 1);
    }
    let output = pair.run(Some(json!(["src/*", ".git"]))).unwrap();
    assert_eq!(
        listed(&output),
        [item("src", "identical", DIRECTORY, DIRECTORY)]
    );
}

#[test]
fn patterns_follow_fnmatch() {
    for (pattern, path, expected) in [
        ("*.txt", "a/b.txt", true),
        ("*.txt", "a/b.txt.bak", false),
        ("*", "a/.hidden", true),
        ("**", "a/b", true),
        ("a/*", "a/b", true),
        ("a/*", "a/b/c", false),
        ("a/**", "a/b/c", false),
        ("*/c", "a/b/c", false),
        ("a?b/c", "a/b/c", false),
        ("a/b", "x/a/b", false),
        ("/a", "a", false),
        ("a/", "a", false),
        ("?", "é", true),
        ("??", "a", false),
        ("[a-c]x", "bx", true),
        ("[!a-c]x", "bx", false),
        ("[^a-c]x", "dx", true),
        ("[]-]", "]", true),
        ("[]-]", "-", true),
        ("[a-]", "-", true),
        ("[a&&b]", "&", true),
        ("[c-a]", "b", false),
        ("[!c-a]", "b", true),
        ("[[:digit:]_]", "7", true),
        ("[[:digit:]_]", "d", false),
        ("[\\]]", "]", true),
        ("x/[!a]", "x/b", true),
        ("x[!a]y/z", "x/y/z", false),
        ("x[a/]y", "x/y", false),
        ("[open", "[open", true),
        ("\\*", "*", true),
        ("\\*", "a", false),
        ("end\\", "end\\", true),
        ("{a,b}", "a", false),
        ("a.c", "abc", false),
        ("A", "a", false),
        ("line*", "line\nbreak", true),
        ("line", "line\n", false),
        ("", "a", false),
    ] {
        let name = path.rsplit('/').next().unwrap();
        assert_eq!(
            Exclusion::new(pattern).unwrap().matches(name, path),
            expected,
            "{pattern} against {path}"
        );
    }
    for pattern in ["*".repeat(1024), "?".repeat(1024), "/[!a]".repeat(204)] {
        assert!(Exclusion::new(&pattern).is_ok(), "{pattern}");
    }
}

#[test]
fn rejects_bad_patterns() {
    let pair = Pair::new();
    for patterns in [
        json!(vec!["a"; 101]),
        json!(["a".repeat(1025)]),
        json!(["é".repeat(513)]),
        json!(["nul\0"]),
    ] {
        assert_eq!(failure(pair.run(Some(patterns))).0, ErrorKind::Invalid);
    }
    assert!(pair.run(Some(json!(vec!["a"; 100]))).is_ok());
    assert!(pair.run(Some(json!(["é".repeat(512)]))).is_ok());
}

#[test]
fn stops_at_the_entry_limit() {
    let pair = Pair::new();
    pair.write("a/one.txt", Some("1"), Some("1"));
    pair.write("two.txt", Some("2"), None);
    assert!(pair.scan(3).is_ok());
    assert_eq!(
        failure(pair.scan(2)),
        (
            ErrorKind::Unsupported,
            "Each folder can hold at most 100,000 items to compare.".to_owned()
        )
    );
}

#[test]
fn stops_at_the_depth_limit() {
    let pair = Pair::new();
    let nested = |levels: usize| vec!["d"; levels].join("/");
    fs::create_dir_all(pair.left(&nested(MAX_DEPTH - 1))).unwrap();
    assert_eq!(pair.items().len(), MAX_DEPTH - 1);
    fs::create_dir_all(pair.left(&nested(MAX_DEPTH))).unwrap();
    let (kind, message) = failure(pair.run(None));
    assert_eq!(kind, ErrorKind::Invalid);
    assert!(message.ends_with("is not a readable folder."), "{message}");
}

#[test]
fn notices_files_that_change_during_the_run() {
    let pair = Pair::new();
    pair.write("shared.txt", Some("same"), Some("same"));
    pair.write("alone.txt", Some("alone"), None);
    for path in ["shared.txt", "alone.txt"] {
        let (left, right) = pair.scan(MAX_ENTRIES).unwrap();
        assert!(compare(&left, &right).is_ok());
        fs::write(pair.left(path), "rewritten").unwrap();
        let (kind, message) = failure(compare(&left, &right));
        assert_eq!(kind, ErrorKind::Failed);
        assert_eq!(
            message,
            format!(
                "{} changed during the comparison. Compare again.",
                pair.left(path).display()
            )
        );
    }
    let (left, right) = pair.scan(MAX_ENTRIES).unwrap();
    fs::remove_file(pair.left("alone.txt")).unwrap();
    let (_, message) = failure(compare(&left, &right));
    assert!(message.ends_with("could not be read."), "{message}");
}

#[test]
fn reports_progress_and_stops_when_cancelled() {
    let pair = Pair::new();
    pair.write("a.txt", Some("four"), Some("four"));
    pair.write("b.txt", Some("abcd"), Some("abce"));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let notify: Notify = Arc::new(move |_, _, message| {
        sink.lock().unwrap().push(message.unwrap().to_owned());
    });
    let cancel = Arc::new(AtomicBool::new(false));
    let reporter = Reporter::new(Arc::clone(&cancel), Some(notify));
    scope(reporter.clone(), || pair.run(None)).unwrap();
    let messages = seen.lock().unwrap().clone();
    assert_eq!(messages.first().unwrap(), "1 items scanned");
    assert!(messages.contains(&"8 of 8 bytes compared".to_owned()));
    let folders = pair.scan(MAX_ENTRIES).unwrap();
    cancel.store(true, Ordering::Relaxed);
    let (kind, _) = failure(scope(reporter.clone(), || compare(&folders.0, &folders.1)));
    assert_eq!(kind, ErrorKind::Cancelled);
    let (kind, _) = failure(scope(reporter, || pair.run(None)));
    assert_eq!(kind, ErrorKind::Cancelled);
}

#[test]
fn reports_standardized_paths() {
    let pair = Pair::new();
    let tool = tools().into_iter().next().unwrap();
    let args = json!({
        "left": pair.left("").join("..").join("left"),
        "right": pair.right("").join("."),
    });
    let args = validate(tool.params, args.as_object().cloned().unwrap()).unwrap();
    let output = (tool.run)(&args).unwrap();
    let shown = |name: &str| pair.0.path().join(name).display().to_string();
    assert_eq!(output.data["left"], shown("left"));
    assert_eq!(output.data["right"], shown("right"));
}

#[cfg(unix)]
mod unix {
    use std::os::unix::fs::symlink;

    use super::*;

    const SYMLINK: Option<&str> = Some("symlink");

    #[test]
    fn symlinks_compare_their_targets_and_are_never_followed() {
        let pair = Pair::new();
        for (name, left, right) in [
            ("same", "missing", "missing"),
            ("moved", "one", "two"),
            ("loop", ".", "."),
        ] {
            symlink(left, pair.left(name)).unwrap();
            symlink(right, pair.right(name)).unwrap();
        }
        symlink("same.txt", pair.left("mixed")).unwrap();
        pair.write("mixed", None, Some("a file"));
        assert_eq!(
            pair.items(),
            [
                item("loop", "identical", SYMLINK, SYMLINK),
                item("mixed", "changed", SYMLINK, FILE),
                item("moved", "changed", SYMLINK, SYMLINK),
                item("same", "identical", SYMLINK, SYMLINK),
            ]
        );
    }

    #[test]
    fn a_symlink_is_not_a_folder_to_compare() {
        let pair = Pair::new();
        fs::remove_dir(pair.right("")).unwrap();
        symlink("left", pair.0.path().join("right")).unwrap();
        let (kind, message) = failure(pair.run(None));
        assert_eq!(kind, ErrorKind::Invalid);
        assert!(
            message.ends_with("right is not a readable folder."),
            "{message}"
        );
    }

    #[test]
    fn special_files_only_fail_on_both_sides() {
        let pair = Pair::new();
        let bind = |path: PathBuf| std::os::unix::net::UnixListener::bind(path).unwrap();
        let _left = bind(pair.left("s"));
        assert_eq!(pair.items(), [item("s", "onlyInLeft", Some("other"), None)]);
        let _right = bind(pair.right("s"));
        assert_eq!(
            failure(pair.run(None)),
            (
                ErrorKind::Unsupported,
                "s is a special file that cannot be compared.".to_owned()
            )
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
fn unusual_names_stay_separate() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt as _;
    let pair = Pair::new();
    fs::write(pair.left("").join(OsStr::from_bytes(b"x\xe8")), "1").unwrap();
    fs::write(pair.right("").join(OsStr::from_bytes(b"x\xe9")), "1").unwrap();
    pair.write("caf\u{e9}", Some("1"), Some("1"));
    pair.write("cafe\u{301}", Some("2"), Some("2"));
    assert_eq!(
        pair.items(),
        [
            item("cafe\u{301}", "identical", FILE, FILE),
            item("caf\u{e9}", "identical", FILE, FILE),
            item("x\\xe8", "onlyInLeft", FILE, None),
            item("x\\xe9", "onlyInRight", None, FILE),
        ]
    );
}
