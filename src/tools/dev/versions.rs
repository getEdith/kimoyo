use std::cmp::Ordering;
use std::fmt::Write as _;

use anyhow::Result;
use nodejs_semver::{Range, Version};
use serde_json::{Map, Value, json};

use super::invalid;
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, list, short};
use crate::{aliases, examples, params};

const RELEASES: &[&str] = &[
    "major",
    "minor",
    "patch",
    "premajor",
    "preminor",
    "prepatch",
    "prerelease",
];

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "semver-parse",
            Category::Developer,
            "Parse a semantic version into major, minor, patch, prerelease and build, with its next versions",
            params![short("version", "Version such as 1.4.2-beta.3+sha.5 (a leading v is allowed)").len(1, 256).pos()],
            semver_parse,
        )
        .examples(examples![
            example("Prerelease with build metadata", r##"{"version":"v1.4.2-beta.3+sha.5"}"##).expect("Prerelease: beta.3"),
            example("Next versions of a release", r##"{"version":"2.0.0"}"##).expect("premajor    3.0.0-0"),
        ])
        .aliases(aliases![
            alias("semver-parser", "Parse semantic versions"),
            alias("semver-validate", "Check a semantic version"),
        ]),
        Tool::new(
            "semver-compare",
            Category::Developer,
            "Compare two semantic versions, or sort a list of them, using semver precedence",
            params![
                list("versions", "Two versions to compare, or more to sort").len(2, 1000).item_len(256),
                flag("descending", "Sort newest first"),
            ],
            semver_compare,
        )
        .examples(examples![
            example("Compare two versions", r##"{"versions":["1.2.3","2.0.0"]}"##).expect("1.2.3 < 2.0.0 (major difference)"),
            example("Sort prereleases", r##"{"versions":["1.0.0","1.0.0-rc.1","1.0.0-beta.11","1.0.0-beta.2","1.0.0-alpha"]}"##).expect("1.0.0-alpha\n1.0.0-beta.2\n1.0.0-beta.11\n1.0.0-rc.1\n1.0.0"),
            example("Newest first", r##"{"versions":["1.10.0","1.2.0","0.9.9"],"descending":true}"##).expect("1.10.0\n1.2.0\n0.9.9"),
        ])
        .aliases(aliases![alias("semver-sort", "Sort versions by semver precedence")]),
        Tool::new(
            "semver-bump",
            Category::Developer,
            "Increment a version the way npm version does: major, minor, patch, pre* or prerelease",
            params![
                short("version", "Current version").len(1, 256).pos(),
                choice("release", "Which part to bump", RELEASES).default("patch"),
                short("preid", "Prerelease identifier such as alpha, beta or rc").len(1, 50).optional(),
            ],
            semver_bump,
        )
        .examples(examples![
            example("Minor release", r##"{"version":"1.2.3","release":"minor"}"##).expect("1.3.0"),
            example("First release candidate", r##"{"version":"1.2.3","release":"premajor","preid":"rc"}"##).expect("2.0.0-rc.0"),
            example("Next prerelease", r##"{"version":"1.2.3-rc.0","release":"prerelease"}"##).expect("1.2.3-rc.1"),
        ])
        .aliases(aliases![alias("version-bump", "Bump a semantic version")]),
        Tool::new(
            "semver-range",
            Category::Developer,
            "Check versions against an npm range (^1.2, ~1.2.3, >=1 <2, 1.x, 1 - 2, ||) and find the best match",
            params![
                short("range", "npm-style range").len(1, 1000).pos(),
                list("versions", "Versions to test").default("[]").len(0, 10_000).item_len(256),
                flag("include_prerelease", "Let prereleases satisfy ranges without a prerelease tag"),
            ],
            semver_range,
        )
        .examples(examples![
            example("Caret range", r##"{"range":"^1.2.0","versions":["1.1.9","1.2.0","1.9.3","2.0.0"]}"##).expect("Best match:  1.9.3"),
            example("Union of ranges", r##"{"range":"~0.3.1 || >=2 <2.1","versions":["0.3.9","0.4.0","2.0.5"]}"##).expect("Best match:  2.0.5"),
            example("Explain a range", r##"{"range":"1.x"}"##).expect("Means:       >=1.0.0 <2.0.0-0"),
        ])
        .aliases(aliases![
            alias("semver-calculator", "Which versions an npm range allows"),
            alias("semver-checker", "Does a version satisfy a range"),
            alias("npm-range", "Explain an npm semver range"),
        ]),
    ]
}

fn parse(raw: &str) -> Result<Version> {
    let text = raw.trim();
    let body = text.strip_prefix(['v', 'V']).unwrap_or(text);
    let without_build = body.split('+').next().unwrap_or_default();
    let (core, prerelease) = without_build.split_once('-').unwrap_or((without_build, ""));
    let leading_zero = |part: &str| {
        part.len() > 1 && part.starts_with('0') && part.chars().all(|c| c.is_ascii_digit())
    };
    if core.split('.').any(leading_zero) || prerelease.split('.').any(leading_zero) {
        return Err(invalid(format!(
            "`{text}` is not a valid semantic version: numbers must not have leading zeros"
        )));
    }
    Version::parse(text).map_err(|_| invalid(format!("`{text}` is not a valid semantic version")))
}

fn without_build(version: &Version) -> String {
    let text = version.to_string();
    text.split('+').next().unwrap_or_default().to_owned()
}

fn ids(items: &[nodejs_semver::Identifier]) -> Vec<String> {
    items.iter().map(ToString::to_string).collect()
}

fn semver_parse(args: &Args) -> Result<Output> {
    let version = parse(args.str("version")?)?;
    let mut next = Map::new();
    for release in RELEASES {
        if let Ok(bumped) = version.inc(release, None, None) {
            drop(next.insert((*release).to_owned(), json!(without_build(&bumped))));
        }
    }
    let data = json!({
        "version": version.to_string(),
        "major": version.major(),
        "minor": version.minor(),
        "patch": version.patch(),
        "prerelease": ids(version.pre_release()),
        "build": ids(version.build()),
        "is_prerelease": version.is_prerelease(),
        "is_stable": version.major() > 0 && !version.is_prerelease(),
        "next": next,
    });
    let mut text = format!(
        "Version:    {}\nMajor:      {}\nMinor:      {}\nPatch:      {}\n",
        version,
        version.major(),
        version.minor(),
        version.patch()
    );
    if version.is_prerelease() {
        let _ = writeln!(text, "Prerelease: {}", ids(version.pre_release()).join("."));
    }
    if !version.build().is_empty() {
        let _ = writeln!(text, "Build:      {}", ids(version.build()).join("."));
    }
    text.push_str("Next:\n");
    for (release, value) in &next {
        let _ = writeln!(
            text,
            "  {release:<11} {}",
            value.as_str().unwrap_or_default()
        );
    }
    Ok(Output::with(text, data))
}

fn semver_compare(args: &Args) -> Result<Output> {
    let raw = args.strings("versions");
    let mut versions: Vec<Version> = raw.iter().map(|item| parse(item)).collect::<Result<_>>()?;
    if versions.len() == 2 {
        let (a, b) = (&versions[0], &versions[1]);
        let order = a.cmp(b);
        let (symbol, number) = match order {
            Ordering::Less => ("<", -1),
            Ordering::Equal => ("=", 0),
            Ordering::Greater => (">", 1),
        };
        let difference = a.diff(b).map(|diff| diff.to_string());
        let text = format!(
            "{a} {symbol} {b}{}",
            difference
                .as_deref()
                .map(|diff| format!(" ({diff} difference)"))
                .unwrap_or_default()
        );
        return Ok(Output::with(
            text,
            json!({ "a": a.to_string(), "b": b.to_string(), "comparison": number, "difference": difference, "newest": if order == Ordering::Less { b.to_string() } else { a.to_string() } }),
        ));
    }
    versions.sort();
    if args.bool("descending") {
        versions.reverse();
    }
    let sorted: Vec<String> = versions.iter().map(ToString::to_string).collect();
    Ok(Output::with(sorted.join("\n"), json!({ "sorted": sorted })))
}

fn semver_bump(args: &Args) -> Result<Output> {
    let version = parse(args.str("version")?)?;
    let release = args.str("release")?;
    let bumped = version
        .inc(release, args.opt_str("preid"), None)
        .map_err(|error| invalid(format!("cannot bump {version} by {release}: {error}")))?;
    let result = without_build(&bumped);
    Ok(Output::with(
        result.clone(),
        json!({ "from": version.to_string(), "release": release, "result": result }),
    ))
}

fn semver_range(args: &Args) -> Result<Output> {
    let raw = args.str("range")?;
    let range = Range::parse(raw.trim())
        .map_err(|_| invalid(format!("`{raw}` is not a valid npm semver range")))?;
    let include = args.bool("include_prerelease");
    let versions: Vec<Version> = args
        .strings("versions")
        .iter()
        .map(|item| parse(item))
        .collect::<Result<_>>()?;
    let results: Vec<Value> = versions
        .iter()
        .map(|version| json!({ "version": version.to_string(), "satisfies": range.satisfies_with_prerelease(version, include) }))
        .collect();
    let matching: Vec<&Version> = versions
        .iter()
        .filter(|version| range.satisfies_with_prerelease(version, include))
        .collect();
    let max = matching.iter().max().map(ToString::to_string);
    let min = matching.iter().min().map(ToString::to_string);
    let floor = range.min_version().map(|version| version.to_string());
    let mut text = format!("Range:       {raw}\nMeans:       {range}\n");
    if let Some(floor) = &floor {
        let _ = writeln!(text, "Lowest:      {floor}");
    }
    for result in &results {
        let mark = if result["satisfies"] == true {
            "yes"
        } else {
            "no "
        };
        let _ = writeln!(
            text,
            "  {mark} {}",
            result["version"].as_str().unwrap_or_default()
        );
    }
    if let Some(max) = &max {
        let _ = writeln!(text, "Best match:  {max}");
    } else if !versions.is_empty() {
        text.push_str("No version satisfies the range\n");
    }
    Ok(Output::with(
        text,
        json!({
            "range": raw,
            "normalized": range.to_string(),
            "min_version": floor,
            "results": results,
            "max_satisfying": max,
            "min_satisfying": min,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::validate;

    fn run(name: &str, args: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn parses_versions() {
        let out = run("semver-parse", json!({ "version": "v1.4.2-beta.3+sha.5" })).unwrap();
        assert_eq!(out.data["major"], 1);
        assert_eq!(out.data["prerelease"], json!(["beta", "3"]));
        assert_eq!(out.data["build"], json!(["sha", "5"]));
        assert_eq!(out.data["next"]["patch"], "1.4.2");
        assert_eq!(out.data["next"]["prerelease"], "1.4.2-beta.4");
        assert!(run("semver-parse", json!({ "version": "1.2" })).is_err());
    }

    #[test]
    fn compares_and_sorts() {
        let out = run(
            "semver-compare",
            json!({ "versions": ["1.0.0-rc.1", "1.0.0"] }),
        )
        .unwrap();
        assert_eq!(out.data["comparison"], -1);
        assert_eq!(out.data["newest"], "1.0.0");
        let out = run(
            "semver-compare",
            json!({ "versions": ["1.10.0", "1.2.0", "1.2.0-alpha", "0.9.9"] }),
        )
        .unwrap();
        assert_eq!(
            out.data["sorted"],
            json!(["0.9.9", "1.2.0-alpha", "1.2.0", "1.10.0"])
        );
    }

    #[test]
    fn bumps_like_npm() {
        let bump = |version: &str, release: &str, preid: Option<&str>| {
            let mut args = json!({ "version": version, "release": release });
            if let Some(preid) = preid {
                args["preid"] = json!(preid);
            }
            run("semver-bump", args).unwrap().text
        };
        assert_eq!(bump("1.2.3", "major", None), "2.0.0");
        assert_eq!(bump("1.2.3", "minor", None), "1.3.0");
        assert_eq!(bump("1.2.3", "patch", None), "1.2.4");
        assert_eq!(bump("1.2.3-beta.1", "patch", None), "1.2.3");
        assert_eq!(bump("1.2.3", "premajor", Some("rc")), "2.0.0-rc.0");
        assert_eq!(bump("1.2.3-rc.0", "prerelease", Some("rc")), "1.2.3-rc.1");
    }

    #[test]
    fn checks_ranges() {
        let out = run(
            "semver-range",
            json!({ "range": "^1.2.0", "versions": ["1.1.9", "1.2.0", "1.9.3", "2.0.0", "1.10.0-beta.1"] }),
        )
        .unwrap();
        let satisfied: Vec<bool> = out.data["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["satisfies"].as_bool().unwrap())
            .collect();
        assert_eq!(satisfied, [false, true, true, false, false]);
        assert_eq!(out.data["max_satisfying"], "1.9.3");
        assert_eq!(out.data["min_version"], "1.2.0");
        let out = run(
            "semver-range",
            json!({ "range": "~0.3.1 || >=2 <2.1", "versions": ["0.3.9", "0.4.0", "2.0.5"] }),
        )
        .unwrap();
        assert_eq!(out.data["max_satisfying"], "2.0.5");
        assert_eq!(out.data["results"][1]["satisfies"], false);
        assert!(run("semver-range", json!({ "range": ">>1" })).is_err());
    }

    #[test]
    fn precedence_follows_the_spec() {
        let out = run(
            "semver-compare",
            json!({ "versions": ["1.0.0", "1.0.0-rc.1", "1.0.0-beta.11", "1.0.0-beta.2", "1.0.0-beta", "1.0.0-alpha.beta", "1.0.0-alpha.1", "1.0.0-alpha"] }),
        )
        .unwrap();
        assert_eq!(
            out.text,
            "1.0.0-alpha\n1.0.0-alpha.1\n1.0.0-alpha.beta\n1.0.0-beta\n1.0.0-beta.2\n1.0.0-beta.11\n1.0.0-rc.1\n1.0.0"
        );
        let compare = |a: &str, b: &str| {
            run("semver-compare", json!({ "versions": [a, b] }))
                .unwrap()
                .text
        };
        assert_eq!(
            compare("1.0.0+build.1", "1.0.0+build.2"),
            "1.0.0+build.1 = 1.0.0+build.2"
        );
        assert_eq!(
            compare("1.0.0-2", "1.0.0-10"),
            "1.0.0-2 < 1.0.0-10 (prerelease difference)"
        );
        assert_eq!(
            compare("1.0.0", "1.0.1-rc.1"),
            "1.0.0 < 1.0.1-rc.1 (prepatch difference)"
        );
        assert_eq!(
            compare("2.0.0", "1.9.9"),
            "2.0.0 > 1.9.9 (major difference)"
        );
        let out = run(
            "semver-compare",
            json!({ "versions": ["1.0.0", "1.0.0", "0.1.0"], "descending": true }),
        )
        .unwrap();
        assert_eq!(out.text, "1.0.0\n1.0.0\n0.1.0");
    }

    #[test]
    fn rejects_leading_zeros_and_junk() {
        for bad in [
            "01.2.3", "1.02.3", "1.2.03", "1.2.3-01", "1.2", "1.2.3.4", "=v1.2.3", "v", "1.2.3-",
        ] {
            let error = run("semver-parse", json!({ "version": bad })).unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{bad}"
            );
        }
        let out = run(
            "semver-parse",
            json!({ "version": " V1.0.0-0.3.7+exp.sha.5114f85 " }),
        )
        .unwrap();
        assert_eq!(out.data["prerelease"], json!(["0", "3", "7"]));
        assert_eq!(out.data["build"], json!(["exp", "sha", "5114f85"]));
        let out = run("semver-parse", json!({ "version": "1.2.3-0a.01b" })).unwrap();
        assert_eq!(out.data["prerelease"], json!(["0a", "01b"]));
        let out = run("semver-parse", json!({ "version": "9007199254740991.0.0" })).unwrap();
        assert_eq!(out.data["major"], 9_007_199_254_740_991_u64);
        assert!(
            run(
                "semver-parse",
                json!({ "version": "99999999999999999999.0.0" })
            )
            .is_err()
        );
    }

    #[test]
    fn bumps_and_ranges_with_prereleases() {
        let bump = |version: &str, release: &str, preid: Option<&str>| {
            let mut args = json!({ "version": version, "release": release });
            if let Some(preid) = preid {
                args["preid"] = json!(preid);
            }
            run("semver-bump", args).unwrap().text
        };
        assert_eq!(bump("1.2.3", "prerelease", None), "1.2.4-0");
        assert_eq!(
            bump("1.2.3-alpha.9", "prerelease", Some("beta")),
            "1.2.3-beta.0"
        );
        assert_eq!(bump("1.2.3-alpha.9", "prerelease", None), "1.2.3-alpha.10");
        assert_eq!(bump("1.2.3+build.7", "patch", None), "1.2.4");
        assert_eq!(bump("1.2.3", "preminor", Some("rc")), "1.3.0-rc.0");
        assert_eq!(bump("1.2.3", "prepatch", None), "1.2.4-0");
        let range = |range: &str, versions: &[&str], include: bool| {
            run(
                "semver-range",
                json!({ "range": range, "versions": versions, "include_prerelease": include }),
            )
            .unwrap()
            .data
        };
        let data = range(
            ">=1.0.0-beta <1.0.0",
            &["1.0.0-beta.2", "1.0.0-rc.1", "0.9.0"],
            false,
        );
        assert_eq!(data["max_satisfying"], "1.0.0-rc.1");
        assert_eq!(data["min_satisfying"], "1.0.0-beta.2");
        assert_eq!(
            range("^1.0.0", &["1.1.0-beta.1"], false)["max_satisfying"],
            Value::Null
        );
        assert_eq!(
            range("^1.0.0", &["1.1.0-beta.1"], true)["max_satisfying"],
            "1.1.0-beta.1"
        );
        let data = range("^0.0.3", &["0.0.3", "0.0.4"], false);
        assert_eq!(data["normalized"], ">=0.0.3 <0.0.4-0");
        assert_eq!(data["max_satisfying"], "0.0.3");
        assert_eq!(
            range("1.2.3 - 2.3", &[], false)["normalized"],
            ">=1.2.3 <2.4.0-0"
        );
        assert_eq!(
            range("*", &["0.0.0", "99.0.0"], false)["max_satisfying"],
            "99.0.0"
        );
        let out = run(
            "semver-range",
            json!({ "range": "^2", "versions": ["1.0.0"] }),
        )
        .unwrap();
        assert!(out.text.ends_with("No version satisfies the range\n"));
    }
}
