use anyhow::Result;
use json_patch::{Patch, PatchOperation};
use serde_json::{Map, Value, json};

use super::json::{indent_unit, parse_json, parse_samples, render};
use super::{DATA_MAX, OUT, emit, invalid};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Param, choice, int, text};
use crate::{aliases, examples, params};

const INDENT: Param = int("indent", "Spaces per JSON level; 0 writes one line", 0, 8).default("2");

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "json-patch",
            Category::Data,
            "Apply a JSON Patch (RFC 6902: add, remove, replace, move, copy, test) to a JSON document, all or nothing",
            params![
                text("text", "The JSON document to change").pos().len(1, DATA_MAX),
                text("patch", "The JSON Patch: an array of operations").len(2, DATA_MAX),
                INDENT,
                OUT,
            ],
            json_patch_apply,
        )
        .writes()
        .examples(examples![
            example("Apply operations", r##"{"text":"{\"name\":\"Ada\",\"tags\":[\"math\"]}","patch":"[{\"op\":\"replace\",\"path\":\"/name\",\"value\":\"Ada Lovelace\"},{\"op\":\"add\",\"path\":\"/tags/-\",\"value\":\"code\"},{\"op\":\"add\",\"path\":\"/born\",\"value\":1815}]","indent":0}"##).expect(r#"{"name":"Ada Lovelace","tags":["math","code"],"born":1815}"#),
            example("Guard with a test", r##"{"text_file":"{json}","patch":"[{\"op\":\"test\",\"path\":\"/meta/count\",\"value\":2},{\"op\":\"remove\",\"path\":\"/users/1\"},{\"op\":\"replace\",\"path\":\"/meta/count\",\"value\":1}]","indent":0}"##).expect(r#""meta":{"count":1,"#),
            example("Move and copy", r##"{"text":"{\"a\":{\"b\":1},\"c\":[]}","patch":"[{\"op\":\"move\",\"from\":\"/a/b\",\"path\":\"/b\"},{\"op\":\"copy\",\"from\":\"/b\",\"path\":\"/c/0\"}]","indent":0}"##).expect(r#"{"a":{},"c":[1],"b":1}"#),
        ])
        .aliases(aliases![alias("json-patch-apply", "Apply an RFC 6902 JSON Patch")]),
        Tool::new(
            "json-patch-diff",
            Category::Data,
            "Create the JSON Patch (RFC 6902) that turns one JSON document into another",
            params![
                text("text", "The original JSON").pos().len(1, DATA_MAX),
                text("target", "The changed JSON").len(1, DATA_MAX),
                INDENT,
                OUT,
            ],
            json_patch_diff,
        )
        .writes()
        .examples(examples![
            example("Diff two documents", r##"{"text":"{\"name\":\"Ada\",\"tags\":[\"math\",\"code\"],\"old\":true}","target":"{\"name\":\"Ada L.\",\"tags\":[\"math\"],\"new\":1}","indent":0}"##).expect(r#"{"op":"replace","path":"/name","value":"Ada L."}"#),
            example("Identical documents", r##"{"text":"{\"a\":[1,2]}","target":"{ \"a\" : [1, 2] }"}"##).expect("\"operations\":0"),
        ])
        .aliases(aliases![
            alias("json-patch-create", "Generate an RFC 6902 JSON Patch from two documents"),
            alias("json-patch-generate", "Generate an RFC 6902 JSON Patch from two documents"),
        ]),
        Tool::new(
            "json-merge",
            Category::Data,
            "Deep-merge JSON documents, or apply an RFC 7386 JSON Merge Patch where null deletes a key",
            params![
                text("text", "The base JSON document").pos().len(1, DATA_MAX),
                text("patch", "One or more JSON documents merged on top in order (separate several with new lines)").len(1, DATA_MAX),
                choice("mode", "deep: overlay values recursively, null is kept; merge-patch: RFC 7386, null removes the key", &["deep", "merge-patch"]).default("deep"),
                choice("arrays", "How deep mode combines two arrays", &["replace", "concat", "union"]).default("replace"),
                INDENT,
                OUT,
            ],
            json_merge,
        )
        .writes()
        .examples(examples![
            example("Deep merge settings", r##"{"text":"{\"server\":{\"host\":\"localhost\",\"port\":80},\"tags\":[\"a\"]}","patch":"{\"server\":{\"port\":8080,\"tls\":true},\"tags\":[\"b\"]}","arrays":"union","indent":0}"##).expect(r#"{"server":{"host":"localhost","port":8080,"tls":true},"tags":["a","b"]}"#),
            example("RFC 7386 merge patch", r##"{"text":"{\"title\":\"Goodbye!\",\"author\":{\"givenName\":\"John\",\"familyName\":\"Doe\"},\"tags\":[\"example\",\"sample\"]}","patch":"{\"title\":\"Hello!\",\"author\":{\"familyName\":null},\"tags\":[\"example\"]}","mode":"merge-patch","indent":0}"##).expect(r#"{"title":"Hello!","author":{"givenName":"John"},"tags":["example"]}"#),
            example("Several overlays in order", r##"{"text":"{\"a\":1}","patch":"{\"b\":2}\n{\"a\":3}","indent":0}"##).expect(r#"{"a":3,"b":2}"#),
        ])
        .aliases(aliases![
            alias("json-merge-patch", "Apply an RFC 7386 JSON Merge Patch").preset(&[("mode", "merge-patch")]),
            alias("json-deep-merge", "Deep-merge JSON objects"),
        ]),
    ]
}

fn describe(operation: &PatchOperation) -> String {
    match operation {
        PatchOperation::Add(op) => format!("add {}", op.path),
        PatchOperation::Remove(op) => format!("remove {}", op.path),
        PatchOperation::Replace(op) => format!("replace {}", op.path),
        PatchOperation::Move(op) => format!("move {} to {}", op.from, op.path),
        PatchOperation::Copy(op) => format!("copy {} to {}", op.from, op.path),
        PatchOperation::Test(op) => format!("test {}", op.path),
    }
}

fn parse_patch(text: &str) -> Result<Patch> {
    let value = parse_json(text)?;
    let Value::Array(items) = value else {
        return Err(invalid("a JSON Patch is an array of operations"));
    };
    let mut operations = Vec::with_capacity(items.len());
    for (index, item) in items.into_iter().enumerate() {
        let operation: PatchOperation = serde_json::from_value(item)
            .map_err(|error| invalid(format!("operation {} is not valid: {error}", index + 1)))?;
        operations.push(operation);
    }
    Ok(Patch(operations))
}

pub fn apply(document: &mut Value, patch: &Patch) -> Result<()> {
    json_patch::patch(document, patch).map_err(|error| {
        let detail = patch
            .0
            .get(error.operation)
            .map(describe)
            .unwrap_or_default();
        invalid(format!(
            "operation {} ({detail}) failed: {}",
            error.operation + 1,
            error.kind
        ))
    })
}

fn json_patch_apply(args: &Args) -> Result<Output> {
    let mut document = parse_json(args.str("text")?)?;
    let patch = parse_patch(args.str("patch")?)?;
    apply(&mut document, &patch)?;
    let result = render(&document, indent_unit(args)?.as_deref())?;
    emit(
        args,
        result,
        "patched",
        "json",
        json!({ "operations": patch.0.len() }),
    )
}

fn json_patch_diff(args: &Args) -> Result<Output> {
    let before = parse_json(args.str("text")?)?;
    let after = parse_json(args.str("target")?)?;
    let patch = json_patch::diff(&before, &after);
    let count = patch.0.len();
    let value = serde_json::to_value(&patch)?;
    let result = render(&value, indent_unit(args)?.as_deref())?;
    emit(
        args,
        result,
        "patch",
        "json",
        json!({ "operations": count, "equal": count == 0 }),
    )
}

pub fn deep_merge(base: &mut Value, overlay: Value, arrays: &str) {
    match (base, overlay) {
        (Value::Object(target), Value::Object(source)) => merge_objects(target, source, arrays),
        (Value::Array(target), Value::Array(source)) if arrays == "concat" => {
            target.extend(source);
        }
        (Value::Array(target), Value::Array(source)) if arrays == "union" => {
            for item in source {
                if !target.contains(&item) {
                    target.push(item);
                }
            }
        }
        (slot, other) => *slot = other,
    }
}

fn merge_objects(target: &mut Map<String, Value>, source: Map<String, Value>, arrays: &str) {
    for (key, value) in source {
        match target.get_mut(&key) {
            Some(existing) => deep_merge(existing, value, arrays),
            None => drop(target.insert(key, value)),
        }
    }
}

fn json_merge(args: &Args) -> Result<Output> {
    let mut document = parse_json(args.str("text")?)?;
    let overlays = parse_samples(args.str("patch")?)?;
    let count = overlays.len();
    let mode = args.str("mode")?;
    let arrays = args.str("arrays")?;
    for overlay in overlays {
        if mode == "merge-patch" {
            json_patch::merge(&mut document, &overlay);
        } else {
            deep_merge(&mut document, overlay, arrays);
        }
    }
    let result = render(&document, indent_unit(args)?.as_deref())?;
    emit(
        args,
        result,
        "merged",
        "json",
        json!({ "documents": count + 1, "mode": mode }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(name: &str, args: Value) -> Result<Output> {
        crate::tools::data::run_tool(name, args)
    }

    fn compact(name: &str, args: Value) -> String {
        let mut args = args;
        args["indent"] = json!(0);
        run(name, args).unwrap().text
    }

    fn is_invalid(error: &anyhow::Error) -> bool {
        error.downcast_ref::<crate::spec::Invalid>().is_some()
    }

    #[test]
    fn applies_rfc_6902_examples() {
        assert_eq!(
            compact(
                "json-patch",
                json!({ "text": "{\"foo\":[\"bar\",\"baz\"]}", "patch": "[{\"op\":\"add\",\"path\":\"/foo/1\",\"value\":\"qux\"}]" })
            ),
            r#"{"foo":["bar","qux","baz"]}"#
        );
        assert_eq!(
            compact(
                "json-patch",
                json!({ "text": "{\"foo\":\"bar\"}", "patch": "[{\"op\":\"add\",\"path\":\"/child\",\"value\":{\"grandchild\":{}}}]" })
            ),
            r#"{"foo":"bar","child":{"grandchild":{}}}"#
        );
        assert_eq!(
            compact(
                "json-patch",
                json!({ "text": "{\"/\":0,\"m~n\":1}", "patch": "[{\"op\":\"replace\",\"path\":\"/~1\",\"value\":\"slash\"},{\"op\":\"remove\",\"path\":\"/m~0n\"}]" })
            ),
            r#"{"/":"slash"}"#
        );
        assert_eq!(
            compact(
                "json-patch",
                json!({ "text": "[1,2]", "patch": "[{\"op\":\"replace\",\"path\":\"\",\"value\":{\"whole\":\"Zoë\"}}]" })
            ),
            r#"{"whole":"Zoë"}"#
        );
        assert_eq!(
            compact("json-patch", json!({ "text": "{\"a\":1}", "patch": "[]" })),
            r#"{"a":1}"#
        );
    }

    #[test]
    fn patch_errors_are_atomic_and_named() {
        let failed = run(
            "json-patch",
            json!({ "text": "{\"a\":1}", "patch": "[{\"op\":\"add\",\"path\":\"/b\",\"value\":2},{\"op\":\"test\",\"path\":\"/a\",\"value\":5}]" }),
        )
        .unwrap_err();
        assert!(is_invalid(&failed));
        assert_eq!(
            failed.to_string(),
            "operation 2 (test /a) failed: value did not match"
        );
        let missing = run(
            "json-patch",
            json!({ "text": "{\"a\":[1]}", "patch": "[{\"op\":\"remove\",\"path\":\"/a/5\"}]" }),
        )
        .unwrap_err();
        assert_eq!(
            missing.to_string(),
            "operation 1 (remove /a/5) failed: path is invalid"
        );
        let inside = run(
            "json-patch",
            json!({ "text": "{\"a\":{\"b\":1}}", "patch": "[{\"op\":\"move\",\"from\":\"/a\",\"path\":\"/a/b/c\"}]" }),
        )
        .unwrap_err();
        assert_eq!(
            inside.to_string(),
            "operation 1 (move /a to /a/b/c) failed: cannot move the value inside itself"
        );
        let object = run("json-patch", json!({ "text": "{}", "patch": "{}" })).unwrap_err();
        assert_eq!(object.to_string(), "a JSON Patch is an array of operations");
        let unknown = run(
            "json-patch",
            json!({ "text": "{}", "patch": "[{\"op\":\"frobnicate\",\"path\":\"/a\"}]" }),
        )
        .unwrap_err();
        assert!(is_invalid(&unknown));
        assert!(
            unknown
                .to_string()
                .starts_with("operation 1 is not valid: unknown variant `frobnicate`"),
            "{unknown}"
        );
        let bad_json = run("json-patch", json!({ "text": "{", "patch": "[]" })).unwrap_err();
        assert!(is_invalid(&bad_json));
    }

    #[test]
    fn diff_round_trips() {
        let cases = [
            (
                "{\"a\":1,\"b\":[1,2,3],\"c\":{\"d\":\"x\"}}",
                "{\"a\":2,\"b\":[1,3],\"c\":{},\"e\":null}",
            ),
            ("[1,2,3]", "[3,2,1,0]"),
            (
                "{\"emoji\":\"🎉\",\"k/ey\":{\"t~ilde\":1}}",
                "{\"emoji\":\"✨\",\"k/ey\":{\"t~ilde\":2}}",
            ),
            ("1", "\"scalar\""),
            ("{\"deep\":[[[[[[1]]]]]]}", "{\"deep\":[[[[[[2]]]]]]}"),
        ];
        for (before, after) in cases {
            let patch = compact(
                "json-patch-diff",
                json!({ "text": before, "target": after }),
            );
            let applied = compact("json-patch", json!({ "text": before, "patch": patch }));
            let expected: Value = serde_json::from_str(after).unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(&applied).unwrap(),
                expected,
                "{patch}"
            );
        }
        let escaped = compact(
            "json-patch-diff",
            json!({ "text": "{\"k/ey\":{\"t~ilde\":1}}", "target": "{\"k/ey\":{\"t~ilde\":2}}" }),
        );
        assert_eq!(
            escaped,
            r#"[{"op":"replace","path":"/k~1ey/t~0ilde","value":2}]"#
        );
        let same = run(
            "json-patch-diff",
            json!({ "text": "{\"a\":1.0}", "target": "{\"a\":1.0}" }),
        )
        .unwrap();
        assert_eq!(same.data["equal"], true);
        assert_eq!(same.text, "[]");
    }

    #[test]
    fn merges() {
        assert_eq!(
            compact(
                "json-merge",
                json!({ "text": "{\"a\":{\"b\":1,\"c\":[1,2]},\"d\":1}", "patch": "{\"a\":{\"c\":[2,3],\"e\":null},\"d\":{\"x\":1}}", "arrays": "concat" })
            ),
            r#"{"a":{"b":1,"c":[1,2,2,3],"e":null},"d":{"x":1}}"#
        );
        assert_eq!(
            compact(
                "json-merge",
                json!({ "text": "{\"a\":[{\"id\":1}]}", "patch": "{\"a\":[{\"id\":1},{\"id\":2}]}", "arrays": "union" })
            ),
            r#"{"a":[{"id":1},{"id":2}]}"#
        );
        assert_eq!(
            compact(
                "json-merge-patch",
                json!({ "text": "{\"a\":\"b\",\"c\":{\"d\":\"e\",\"f\":\"g\"}}", "patch": "{\"a\":\"z\",\"c\":{\"f\":null}}" })
            ),
            r#"{"a":"z","c":{"d":"e"}}"#
        );
        assert_eq!(
            compact(
                "json-merge-patch",
                json!({ "text": "[1,2]", "patch": "{\"a\":{\"bb\":{\"ccc\":null}}}" })
            ),
            r#"{"a":{"bb":{}}}"#
        );
        assert_eq!(
            compact("json-merge", json!({ "text": "{\"a\":1}", "patch": "[1]" })),
            "[1]"
        );
        let bad = run("json-merge", json!({ "text": "{}", "patch": "{oops}" })).unwrap_err();
        assert!(is_invalid(&bad));
    }
}
