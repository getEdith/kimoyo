use std::collections::HashSet;
use std::fmt::Write as _;

use anyhow::Result;
use regex::{Regex, RegexBuilder};
use serde_json::{Map, Value, json};

use super::{char_offset, invalid};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Param, choice, flag, int, short, text};
use crate::{aliases, examples, params};

const TEXT_IN: Param = text("text", "Text to search").pos();
const PATTERN: Param = short(
    "pattern",
    "Regular expression (Rust syntax), optionally written as /pattern/flags with flags i, m, s, x, U",
);
const IGNORE_CASE: Param = flag("ignore_case", "Case-insensitive matching (flag i)");
const MULTILINE: Param = flag("multiline", "^ and $ match at line breaks (flag m)");
const DOT_ALL: Param = flag("dot_all", ". also matches newlines (flag s)");
const EXTENDED: Param = flag(
    "extended",
    "Ignore whitespace and # comments in the pattern (flag x)",
);

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "regex-test",
            Category::Developer,
            "Run a regular expression against text and list every match with positions, numbered and named groups",
            params![
                TEXT_IN,
                PATTERN,
                IGNORE_CASE,
                MULTILINE,
                DOT_ALL,
                EXTENDED,
                short(
                    "replace",
                    "Also show the text with every match replaced; $1 or ${name} refer to groups"
                )
                .len(0, 2000)
                .optional(),
                int("max_matches", "Stop after this many matches", 1, 100_000).default("1000"),
            ],
            regex_test,
        )
        .examples(examples![
            example("Named groups and a replacement", r##"{"text":"née 2024-05-01 and 1999-12-31","pattern":"(?<year>\\d{4})-(\\d{2})-(\\d{2})","replace":"$year"}"##).expect("Match 1 at 4..14 (line 1, column 5): \"2024-05-01\""),
            example("JavaScript literal with flags", r##"{"text":"Foo foo FOO","pattern":"/foo/gi"}"##).expect("3 matches"),
            example("Emails in a file", r##"{"text_file":"{txt}","pattern":"[\\w.+-]+@[\\w-]+\\.\\w+"}"##).expect("\"a@b.co\""),
        ])
        .aliases(aliases![
            alias("regex-tester", "Test a regular expression and inspect its matches"),
            alias("regex-match", "Find every match of a regular expression"),
        ]),
        Tool::new(
            "regex-library",
            Category::Developer,
            "Ready-made regular expressions for emails, URLs, IPs, dates, UUIDs, colors, phones, postal codes, semver and more; list, show or test them",
            params![
                choice("name", "Pattern to show or test; leave out to list all", LIBRARY_NAMES).optional().pos(),
                text("text", "Text to test, one candidate per line, and to search for matches").optional(),
            ],
            regex_library,
        )
        .examples(examples![
            example("Test candidates", r##"{"name":"email","text":"a@b.co\nnope"}"##).expect("1 of 2 lines are valid email"),
            example("Show a pattern", r##"{"name":"uuid"}"##).expect("Anchored:"),
            example("List every pattern", r##"{}"##).expect("hex-color"),
        ])
        .aliases(aliases![
            alias("common-regex", "Common regular expressions for everyday validation"),
            alias("regex-cheatsheet", "Browse a library of named regular expressions"),
        ]),
        Tool::new(
            "regex-escape",
            Category::Developer,
            "Escape text so it matches literally inside a regular expression",
            params![
                text("text", "Text to escape").pos().len(1, 1_000_000),
                choice("flavor", "Regex dialect to escape for", &["rust", "js", "pcre"]).default("rust"),
            ],
            regex_escape,
        )
        .examples(examples![
            example("Escape for Rust", r##"{"text":"price: $5.00 (approx.)"}"##).expect("price: \\$5\\.00 \\(approx\\.\\)"),
            example("Escape for JavaScript", r##"{"text":"1/2 [a]","flavor":"js"}"##).expect("1\\/2 \\[a\\]"),
        ])
        .aliases(aliases![alias("escape-regex", "Escape special regex characters")]),
        Tool::new(
            "regex-split",
            Category::Developer,
            "Split text wherever a regular expression matches",
            params![
                TEXT_IN,
                PATTERN,
                IGNORE_CASE,
                MULTILINE,
                DOT_ALL,
                EXTENDED,
                int("limit", "Maximum number of pieces (0 for no limit)", 0, 1_000_000).default("0"),
                flag("trim", "Trim spaces around every piece"),
                flag("remove_empty", "Drop empty pieces"),
            ],
            regex_split,
        )
        .examples(examples![
            example("Split on commas", r##"{"text":"a, b,,c","pattern":",\\s*","remove_empty":true}"##).expect("a\nb\nc"),
            example("At most two pieces", r##"{"text":"key=value=more","pattern":"=","limit":2}"##).expect("key\nvalue=more"),
        ])
        .aliases(aliases![alias("regex-splitter", "Split text on a regular expression")]),
        Tool::new(
            "regex-extract",
            Category::Developer,
            "Pull out every match of a regular expression, or one capture group of it, one per line",
            params![
                TEXT_IN,
                PATTERN,
                IGNORE_CASE,
                MULTILINE,
                DOT_ALL,
                EXTENDED,
                short("group", "Capture group to output: a number or a group name (0 is the whole match)")
                    .len(1, 64)
                    .default("0"),
                flag("unique", "Drop repeated values"),
                flag("sort", "Sort the values"),
            ],
            regex_extract,
        )
        .examples(examples![
            example("Unique named group", r##"{"text":"a=1, b=2, a=1","pattern":"(?<key>\\w)=(\\d)","group":"key","unique":true}"##).expect("a\nb"),
            example("Sorted numbers", r##"{"text":"v10 v2 v33","pattern":"v(\\d+)","group":"1","sort":true}"##).expect("10\n2\n33"),
        ])
        .aliases(aliases![
            alias("regex-match-extractor", "Extract regex matches or groups from text"),
            alias("regex-extractor", "Extract every regex match from text"),
        ]),
    ]
}

fn parse_literal(raw: &str) -> Option<(&str, &str)> {
    let body = raw.strip_prefix('/')?;
    let end = body.rfind('/')?;
    let (pattern, flags) = body.split_at(end);
    let flags = flags.get(1..)?;
    if pattern.is_empty() || !flags.chars().all(|c| "gimsuxyUd".contains(c)) {
        return None;
    }
    Some((pattern, flags))
}

pub(super) fn build_regex(args: &Args) -> Result<Regex> {
    let raw = args.str("pattern")?;
    let (pattern, flags) = parse_literal(raw).unwrap_or((raw, ""));
    let has = |c: char| flags.contains(c);
    RegexBuilder::new(pattern)
        .case_insensitive(args.bool("ignore_case") || has('i'))
        .multi_line(args.bool("multiline") || has('m'))
        .dot_matches_new_line(args.bool("dot_all") || has('s'))
        .ignore_whitespace(args.bool("extended") || has('x'))
        .swap_greed(has('U'))
        .size_limit(50 * 1024 * 1024)
        .build()
        .map_err(|error| {
            invalid(format!(
                "`pattern` is not a valid regular expression: {error}"
            ))
        })
}

fn line_col(text: &str, byte: usize) -> (usize, usize) {
    let prefix = text.get(..byte).unwrap_or_default();
    let line = prefix.matches('\n').count() + 1;
    let column = prefix
        .rsplit('\n')
        .next()
        .map_or(0, |tail| tail.chars().count())
        + 1;
    (line, column)
}

fn regex_test(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let re = build_regex(args)?;
    let limit = args.usize("max_matches")?;
    let names: Vec<Option<&str>> = re.capture_names().collect();
    let mut matches = Vec::new();
    let mut out = String::new();
    let mut truncated = false;
    for (index, caps) in re.captures_iter(text).enumerate() {
        if index >= limit {
            truncated = true;
            break;
        }
        let Some(whole) = caps.get(0) else { continue };
        let (line, column) = line_col(text, whole.start());
        let mut groups = Vec::new();
        let mut named = Map::new();
        let _ = writeln!(
            out,
            "Match {} at {}..{} (line {line}, column {column}): {:?}",
            index + 1,
            char_offset(text, whole.start()),
            char_offset(text, whole.end()),
            whole.as_str()
        );
        for (group, name) in names.iter().enumerate().skip(1) {
            let found = caps.get(group);
            let value = found.map(|m| m.as_str());
            if let Some(name) = name {
                drop(named.insert((*name).to_owned(), json!(value)));
            }
            let label = name.map_or_else(|| format!("{group}"), |name| format!("{group} <{name}>"));
            let _ = writeln!(
                out,
                "  group {label}: {}",
                value.map_or_else(|| "(no match)".to_owned(), |value| format!("{value:?}"))
            );
            groups.push(json!({
                "index": group,
                "name": name,
                "value": value,
                "start": found.map(|m| char_offset(text, m.start())),
                "end": found.map(|m| char_offset(text, m.end())),
            }));
        }
        matches.push(json!({
            "match": whole.as_str(),
            "start": char_offset(text, whole.start()),
            "end": char_offset(text, whole.end()),
            "byte_start": whole.start(),
            "byte_end": whole.end(),
            "line": line,
            "column": column,
            "groups": groups,
            "named": named,
        }));
    }
    let count = matches.len();
    let mut header = match count {
        0 => "No matches".to_owned(),
        1 => "1 match".to_owned(),
        n => format!("{n} matches"),
    };
    if truncated {
        header.push_str(&format!(" (stopped at {limit})"));
    }
    let mut data = json!({
        "pattern": re.as_str(),
        "match_count": count,
        "truncated": truncated,
        "group_count": names.len().saturating_sub(1),
        "matches": matches,
    });
    let mut text_out = format!("{header}\n{out}");
    if let Some(replacement) = args.opt_str("replace") {
        let replaced = re.replace_all(text, replacement).into_owned();
        text_out.push_str(&format!("\nReplaced:\n{replaced}"));
        if let Some(object) = data.as_object_mut() {
            drop(object.insert("replaced".to_owned(), Value::String(replaced)));
        }
    }
    Ok(Output::with(text_out.trim_end().to_owned(), data))
}

fn regex_escape(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let escaped = match args.str("flavor")? {
        "js" => escape_with(text, r"\^$.*+?()[]{}|/"),
        "pcre" => escape_with(text, r"\^$.*+?()[]{}|/#-"),
        _ => regex::escape(text),
    };
    Ok(Output::text(escaped))
}

fn escape_with(text: &str, special: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for c in text.chars() {
        if special.contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn regex_split(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let re = build_regex(args)?;
    let limit = args.usize("limit")?;
    let pieces: Vec<&str> = if limit == 0 {
        re.split(text).collect()
    } else {
        re.splitn(text, limit).collect()
    };
    let parts: Vec<String> = pieces
        .into_iter()
        .map(|piece| {
            if args.bool("trim") {
                piece.trim().to_owned()
            } else {
                piece.to_owned()
            }
        })
        .filter(|piece| !args.bool("remove_empty") || !piece.is_empty())
        .collect();
    Ok(Output::with(
        parts.join("\n"),
        json!({ "count": parts.len(), "parts": parts }),
    ))
}

fn regex_extract(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let re = build_regex(args)?;
    let group = args.str("group")?;
    let index = group.parse::<usize>().ok();
    match index {
        Some(number) if number >= re.captures_len() => {
            return Err(invalid(format!(
                "`group` {number} does not exist; the pattern has {} capture groups",
                re.captures_len() - 1
            )));
        }
        None if !re.capture_names().flatten().any(|name| name == group) => {
            return Err(invalid(format!(
                "`group` `{group}` is not a named group in the pattern"
            )));
        }
        _ => {}
    }
    let mut values: Vec<String> = re
        .captures_iter(text)
        .filter_map(|caps| match index {
            Some(number) => caps.get(number),
            None => caps.name(group),
        })
        .map(|m| m.as_str().to_owned())
        .collect();
    if args.bool("unique") {
        let mut seen = HashSet::new();
        values.retain(|value| seen.insert(value.clone()));
    }
    if args.bool("sort") {
        values.sort();
    }
    Ok(Output::with(
        values.join("\n"),
        json!({ "count": values.len(), "values": values }),
    ))
}

struct Entry {
    name: &'static str,
    summary: &'static str,
    pattern: &'static str,
    valid: &'static [&'static str],
    invalid: &'static [&'static str],
}

const LIBRARY_NAMES: &[&str] = &[
    "email",
    "url",
    "domain",
    "ipv4",
    "ipv4-cidr",
    "ipv6",
    "mac-address",
    "port",
    "uuid",
    "hex-color",
    "rgb-color",
    "date-iso",
    "date-us",
    "date-eu",
    "time-24h",
    "time-12h",
    "datetime-iso",
    "phone-e164",
    "phone-us",
    "postal-us",
    "postal-uk",
    "postal-ca",
    "postal-in",
    "postal-de",
    "postal-jp",
    "semver",
    "slug",
    "username",
    "credit-card",
    "ssn-us",
    "iban",
    "hashtag",
    "mention",
    "jwt",
    "base64",
    "md5",
    "sha1",
    "sha256",
    "git-sha",
    "html-tag",
    "html-comment",
    "markdown-link",
    "integer",
    "number",
    "currency-usd",
    "latitude",
    "longitude",
    "unix-path",
    "windows-path",
    "emoji",
];

const IPV4: &str =
    r"(?:(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)\.){3}(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)";

const LIBRARY: &[Entry] = &[
    Entry {
        name: "email",
        summary: "Email address (practical HTML5-style check)",
        pattern: r"[A-Za-z0-9.!#$%&'*+/=?^_`{|}~-]+@[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?(?:\.[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?)*\.[A-Za-z]{2,}",
        valid: &["user@example.com", "first.last+tag@mail.example.co.uk"],
        invalid: &[
            "user@",
            "@example.com",
            "user@example",
            "user name@example.com",
        ],
    },
    Entry {
        name: "url",
        summary: "http or https URL with an optional port, path, query and fragment",
        pattern: r"https?://(?:localhost|(?:\d{1,3}\.){3}\d{1,3}|(?:[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?\.)+[A-Za-z]{2,})(?::\d{1,5})?(?:[/?#]\S*)?",
        valid: &[
            "https://example.com",
            "http://localhost:3000/path?q=1",
            "https://sub.example.co.uk/a/b#top",
        ],
        invalid: &["ftp://example.com", "https://", "example.com"],
    },
    Entry {
        name: "domain",
        summary: "Domain name such as example.com",
        pattern: r"(?:[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?\.)+[A-Za-z]{2,63}",
        valid: &["example.com", "sub.domain.io"],
        invalid: &["-example.com", "example", "example..com"],
    },
    Entry {
        name: "ipv4",
        summary: "IPv4 address in dotted decimal",
        pattern: IPV4,
        valid: &["192.168.1.1", "0.0.0.0", "255.255.255.255"],
        invalid: &["256.1.1.1", "1.2.3", "01.2.3.4"],
    },
    Entry {
        name: "ipv4-cidr",
        summary: "IPv4 network in CIDR notation",
        pattern: r"(?:(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)\.){3}(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)/(?:3[0-2]|[12]?\d)",
        valid: &["10.0.0.0/8", "192.168.1.0/24"],
        invalid: &["10.0.0.0/33", "10.0.0.0"],
    },
    Entry {
        name: "ipv6",
        summary: "IPv6 address, full or compressed, including IPv4-mapped forms",
        pattern: r"(?:[0-9A-Fa-f]{1,4}:){7}[0-9A-Fa-f]{1,4}|(?:[0-9A-Fa-f]{1,4}:){1,7}:|(?:[0-9A-Fa-f]{1,4}:){1,6}:[0-9A-Fa-f]{1,4}|(?:[0-9A-Fa-f]{1,4}:){1,5}(?::[0-9A-Fa-f]{1,4}){1,2}|(?:[0-9A-Fa-f]{1,4}:){1,4}(?::[0-9A-Fa-f]{1,4}){1,3}|(?:[0-9A-Fa-f]{1,4}:){1,3}(?::[0-9A-Fa-f]{1,4}){1,4}|(?:[0-9A-Fa-f]{1,4}:){1,2}(?::[0-9A-Fa-f]{1,4}){1,5}|[0-9A-Fa-f]{1,4}:(?::[0-9A-Fa-f]{1,4}){1,6}|:(?:(?::[0-9A-Fa-f]{1,4}){1,7}|:)|fe80:(?::[0-9A-Fa-f]{0,4}){0,4}%[0-9A-Za-z]+|::(?:ffff(?::0{1,4})?:)?(?:(?:25[0-5]|(?:2[0-4]|1?\d)?\d)\.){3}(?:25[0-5]|(?:2[0-4]|1?\d)?\d)|(?:[0-9A-Fa-f]{1,4}:){1,4}:(?:(?:25[0-5]|(?:2[0-4]|1?\d)?\d)\.){3}(?:25[0-5]|(?:2[0-4]|1?\d)?\d)",
        valid: &[
            "2001:db8::1",
            "::1",
            "fe80::1ff:fe23:4567:890a",
            "2001:0db8:85a3:0000:0000:8a2e:0370:7334",
            "::ffff:192.0.2.128",
        ],
        invalid: &["2001:db8:::1", "12345::1", "1.2.3.4"],
    },
    Entry {
        name: "mac-address",
        summary: "MAC address with colons or dashes",
        pattern: r"(?:[0-9A-Fa-f]{2}[:-]){5}[0-9A-Fa-f]{2}",
        valid: &["00:1A:2B:3C:4D:5E", "00-1a-2b-3c-4d-5e"],
        invalid: &["00:1A:2B:3C:4D", "00:1G:2B:3C:4D:5E"],
    },
    Entry {
        name: "port",
        summary: "TCP or UDP port number, 0 to 65535",
        pattern: r"(?:6553[0-5]|655[0-2]\d|65[0-4]\d\d|6[0-4]\d{3}|[1-5]\d{4}|[1-9]\d{0,3}|0)",
        valid: &["0", "80", "8080", "65535"],
        invalid: &["65536", "080", "-1"],
    },
    Entry {
        name: "uuid",
        summary: "UUID versions 1 to 8 with the RFC 9562 variant",
        pattern: r"[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[1-8][0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}",
        valid: &[
            "123e4567-e89b-12d3-a456-426614174000",
            "0190c6f2-8f4e-7c2a-9b1d-3e5f7a9c1b2d",
        ],
        invalid: &[
            "123e4567-e89b-02d3-a456-426614174000",
            "123e4567e89b12d3a456426614174000",
        ],
    },
    Entry {
        name: "hex-color",
        summary: "CSS hex color with 3, 4, 6 or 8 digits",
        pattern: r"#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3,4})\b",
        valid: &["#fff", "#FFAA00", "#ffaa0080", "#abcd"],
        invalid: &["#ff", "#12345", "fff", "#ggg"],
    },
    Entry {
        name: "rgb-color",
        summary: "CSS rgb() or rgba() color",
        pattern: r"rgba?\(\s*\d{1,3}%?\s*,\s*\d{1,3}%?\s*,\s*\d{1,3}%?\s*(?:,\s*(?:0|1|0?\.\d+|\d{1,3}%)\s*)?\)",
        valid: &["rgb(255, 0, 0)", "rgba(0,0,0,0.5)"],
        invalid: &["rgb(255,0)", "rgb(a,b,c)"],
    },
    Entry {
        name: "date-iso",
        summary: "Calendar date as YYYY-MM-DD",
        pattern: r"\d{4}-(?:0[1-9]|1[0-2])-(?:0[1-9]|[12]\d|3[01])",
        valid: &["2024-02-29", "1999-12-31"],
        invalid: &["2024-13-01", "2024-1-1", "2024-00-10"],
    },
    Entry {
        name: "date-us",
        summary: "US date as MM/DD/YYYY",
        pattern: r"(?:0?[1-9]|1[0-2])/(?:0?[1-9]|[12]\d|3[01])/\d{4}",
        valid: &["12/31/2024", "1/5/2024"],
        invalid: &["13/01/2024", "2024/01/01"],
    },
    Entry {
        name: "date-eu",
        summary: "European date as DD/MM/YYYY or DD.MM.YYYY",
        pattern: r"(?:0?[1-9]|[12]\d|3[01])[/.](?:0?[1-9]|1[0-2])[/.]\d{4}",
        valid: &["31/12/2024", "05.01.2024"],
        invalid: &["32/01/2024", "01/13/2024"],
    },
    Entry {
        name: "time-24h",
        summary: "24-hour time as HH:MM or HH:MM:SS",
        pattern: r"(?:[01]\d|2[0-3]):[0-5]\d(?::[0-5]\d)?",
        valid: &["23:59", "00:00:00"],
        invalid: &["24:00", "12:60", "9:30"],
    },
    Entry {
        name: "time-12h",
        summary: "12-hour time with AM or PM",
        pattern: r"(?:0?[1-9]|1[0-2]):[0-5]\d(?::[0-5]\d)?\s?[AaPp][Mm]",
        valid: &["9:30 AM", "12:00pm", "07:15:30 PM"],
        invalid: &["13:00 PM", "9:30"],
    },
    Entry {
        name: "datetime-iso",
        summary: "ISO 8601 / RFC 3339 date and time with optional fraction and offset",
        pattern: r"\d{4}-(?:0[1-9]|1[0-2])-(?:0[1-9]|[12]\d|3[01])[T ](?:[01]\d|2[0-3]):[0-5]\d(?::[0-5]\d(?:\.\d{1,9})?)?(?:Z|[+-](?:[01]\d|2[0-3]):?[0-5]\d)?",
        valid: &[
            "2024-05-01T12:30:00Z",
            "2024-05-01T12:30:00.123+05:30",
            "2024-05-01 08:00",
        ],
        invalid: &["2024-05-01T25:00:00Z", "2024-05-01"],
    },
    Entry {
        name: "phone-e164",
        summary: "International phone number in E.164 form",
        pattern: r"\+[1-9]\d{6,14}",
        valid: &["+14155552671", "+447911123456"],
        invalid: &["14155552671", "+0123456789", "+1 415 555 2671"],
    },
    Entry {
        name: "phone-us",
        summary: "North American phone number with common separators",
        pattern: r"(?:\+?1[ .-]?)?\(?[2-9]\d{2}\)?[ .-]?[2-9]\d{2}[ .-]?\d{4}",
        valid: &["(415) 555-2671", "415-555-2671", "+1 415 555 2671"],
        invalid: &["123-456-7890", "555-2671"],
    },
    Entry {
        name: "postal-us",
        summary: "US ZIP or ZIP+4 code",
        pattern: r"\d{5}(?:-\d{4})?",
        valid: &["94103", "94103-1234"],
        invalid: &["9410", "941031"],
    },
    Entry {
        name: "postal-uk",
        summary: "UK postcode",
        pattern: r"(?i:[A-Z]{1,2}\d[A-Z\d]?\s*\d[A-Z]{2})",
        valid: &["SW1A 1AA", "EC1A1BB", "m1 1ae"],
        invalid: &["12345", "SW1A 1A"],
    },
    Entry {
        name: "postal-ca",
        summary: "Canadian postal code",
        pattern: r"[ABCEGHJ-NPRSTVXY]\d[ABCEGHJ-NPRSTV-Z][ -]?\d[ABCEGHJ-NPRSTV-Z]\d",
        valid: &["K1A 0B1", "M5V3L9"],
        invalid: &["D1A 0B1", "K1A 0B"],
    },
    Entry {
        name: "postal-in",
        summary: "Indian PIN code",
        pattern: r"[1-9]\d{2}\s?\d{3}",
        valid: &["110001", "560 001"],
        invalid: &["012345", "11001"],
    },
    Entry {
        name: "postal-de",
        summary: "German postal code (PLZ)",
        pattern: r"(?:0[1-9]|[1-9]\d)\d{3}",
        valid: &["10115", "01067"],
        invalid: &["1011", "00123"],
    },
    Entry {
        name: "postal-jp",
        summary: "Japanese postal code",
        pattern: r"\d{3}-\d{4}",
        valid: &["100-0001"],
        invalid: &["1000001", "10-0001"],
    },
    Entry {
        name: "semver",
        summary: "Semantic version (official semver.org expression)",
        pattern: r"(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)(?:-(?:(?:0|[1-9]\d*|\d*[a-zA-Z-][0-9a-zA-Z-]*)(?:\.(?:0|[1-9]\d*|\d*[a-zA-Z-][0-9a-zA-Z-]*))*))?(?:\+(?:[0-9a-zA-Z-]+(?:\.[0-9a-zA-Z-]+)*))?",
        valid: &["1.0.0", "2.1.3-beta.1+build.5", "0.0.1-alpha"],
        invalid: &["1.0", "01.0.0", "1.0.0-"],
    },
    Entry {
        name: "slug",
        summary: "Lowercase URL slug",
        pattern: r"[a-z0-9]+(?:-[a-z0-9]+)*",
        valid: &["hello-world", "post-123"],
        invalid: &["Hello-World", "hello--world", "-hello"],
    },
    Entry {
        name: "username",
        summary: "Username: a letter, then 2 to 29 letters, digits or underscores",
        pattern: r"[A-Za-z][A-Za-z0-9_]{2,29}",
        valid: &["john_doe", "User123"],
        invalid: &["1user", "ab", "john doe"],
    },
    Entry {
        name: "credit-card",
        summary: "Visa, Mastercard, American Express, Discover, Diners or JCB card number without spaces",
        pattern: r"(?:4\d{12}(?:\d{3})?|5[1-5]\d{14}|2(?:2[2-9][1-9]|2[3-9]\d|[3-6]\d\d|7[01]\d|720)\d{12}|3[47]\d{13}|6(?:011|5\d\d)\d{12}|3(?:0[0-5]|[68]\d)\d{11}|(?:2131|1800|35\d{3})\d{11})",
        valid: &["4111111111111111", "5500000000000004", "340000000000009"],
        invalid: &["1234567812345678", "411111111111"],
    },
    Entry {
        name: "ssn-us",
        summary: "US Social Security number as AAA-GG-SSSS",
        pattern: r"(?:00[1-9]|0[1-9]\d|[1-578]\d\d|6[0-57-9]\d|66[0-57-9])-(?:0[1-9]|[1-9]\d)-(?:000[1-9]|00[1-9]\d|0[1-9]\d\d|[1-9]\d{3})",
        valid: &["123-45-6789"],
        invalid: &["000-12-3456", "666-12-3456", "123-00-6789"],
    },
    Entry {
        name: "iban",
        summary: "IBAN without spaces (format only, no checksum)",
        pattern: r"[A-Z]{2}\d{2}[A-Z0-9]{11,30}",
        valid: &["DE89370400440532013000", "GB29NWBK60161331926819"],
        invalid: &["DE89", "1234567890123456"],
    },
    Entry {
        name: "hashtag",
        summary: "Hashtag in any script",
        pattern: r"#[\p{L}\p{N}_]+",
        valid: &["#rust", "#día_2"],
        invalid: &["# rust", "rust"],
    },
    Entry {
        name: "mention",
        summary: "@mention of up to 30 letters, digits or underscores",
        pattern: r"@[A-Za-z0-9_]{1,30}",
        valid: &["@jellykit", "@a_b"],
        invalid: &["jellykit", "@ name"],
    },
    Entry {
        name: "jwt",
        summary: "JSON Web Token (three base64url parts)",
        pattern: r"eyJ[A-Za-z0-9_-]*\.eyJ[A-Za-z0-9_-]*\.[A-Za-z0-9_-]*",
        valid: &["eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.abc"],
        invalid: &["abc.def.ghi"],
    },
    Entry {
        name: "base64",
        summary: "Standard padded base64",
        pattern: r"(?:[A-Za-z0-9+/]{4})+(?:[A-Za-z0-9+/]{2}==|[A-Za-z0-9+/]{3}=)?|[A-Za-z0-9+/]{2}==|[A-Za-z0-9+/]{3}=",
        valid: &["SGVsbG8=", "TWFu", "YQ=="],
        invalid: &["SGVsbG8", "abc$"],
    },
    Entry {
        name: "md5",
        summary: "MD5 hash in hex",
        pattern: r"\b[a-fA-F0-9]{32}\b",
        valid: &["d41d8cd98f00b204e9800998ecf8427e"],
        invalid: &["d41d8cd9", "z41d8cd98f00b204e9800998ecf8427e"],
    },
    Entry {
        name: "sha1",
        summary: "SHA-1 hash in hex",
        pattern: r"\b[a-fA-F0-9]{40}\b",
        valid: &["da39a3ee5e6b4b0d3255bfef95601890afd80709"],
        invalid: &["da39a3ee"],
    },
    Entry {
        name: "sha256",
        summary: "SHA-256 hash in hex",
        pattern: r"\b[a-fA-F0-9]{64}\b",
        valid: &["e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"],
        invalid: &["e3b0c442"],
    },
    Entry {
        name: "git-sha",
        summary: "Full or abbreviated git commit hash",
        pattern: r"\b[0-9a-f]{7,40}\b",
        valid: &["a1b2c3d", "da39a3ee5e6b4b0d3255bfef95601890afd80709"],
        invalid: &["xyz1234", "a1b2c3"],
    },
    Entry {
        name: "html-tag",
        summary: "Opening, closing or self-closing HTML tag",
        pattern: r"</?[A-Za-z][A-Za-z0-9-]*(?:\s+[^<>]*)?/?>",
        valid: &["<div>", "</p>", "<img src=\"a.png\" />"],
        invalid: &["< div>", "<>"],
    },
    Entry {
        name: "html-comment",
        summary: "HTML comment",
        pattern: r"<!--[\s\S]*?-->",
        valid: &["<!-- note -->"],
        invalid: &["<!- note ->"],
    },
    Entry {
        name: "markdown-link",
        summary: "Markdown inline link [text](url \"title\")",
        pattern: r#"\[[^\]]+\]\([^)\s]+(?:\s+"[^"]*")?\)"#,
        valid: &["[docs](https://example.com)", "[a](b.md \"Title\")"],
        invalid: &["[docs]", "(https://example.com)"],
    },
    Entry {
        name: "integer",
        summary: "Whole number with an optional sign",
        pattern: r"[-+]?\d+",
        valid: &["42", "-7", "+3"],
        invalid: &["4.2", "abc"],
    },
    Entry {
        name: "number",
        summary: "Decimal number with optional sign and exponent",
        pattern: r"[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?",
        valid: &["3.14", "-0.5", ".5", "1e10"],
        invalid: &["1.2.3", "abc"],
    },
    Entry {
        name: "currency-usd",
        summary: "US dollar amount such as $1,234.56",
        pattern: r"\$\d{1,3}(?:,\d{3})*(?:\.\d{2})?",
        valid: &["$1,234.56", "$5"],
        invalid: &["$1,23", "1234"],
    },
    Entry {
        name: "latitude",
        summary: "Latitude in decimal degrees, -90 to 90",
        pattern: r"[-+]?(?:90(?:\.0+)?|[1-8]?\d(?:\.\d+)?)",
        valid: &["45.5", "-90", "0"],
        invalid: &["91", "-90.1"],
    },
    Entry {
        name: "longitude",
        summary: "Longitude in decimal degrees, -180 to 180",
        pattern: r"[-+]?(?:180(?:\.0+)?|(?:1[0-7]\d|[1-9]?\d)(?:\.\d+)?)",
        valid: &["180", "-122.4194"],
        invalid: &["181", "180.5"],
    },
    Entry {
        name: "unix-path",
        summary: "Absolute Unix file path",
        pattern: r"/(?:[^/\x00\s]+/?)*",
        valid: &["/usr/local/bin", "/"],
        invalid: &["relative/path"],
    },
    Entry {
        name: "windows-path",
        summary: "Absolute Windows file path",
        pattern: r#"[A-Za-z]:\\(?:[^\\/:*?"<>|\r\n]+\\?)*"#,
        valid: &[r"C:\Users\me\file.txt", r"D:\"],
        invalid: &["/usr/bin", r"C:/Users"],
    },
    Entry {
        name: "emoji",
        summary: "A single pictographic emoji",
        pattern: r"\p{Extended_Pictographic}",
        valid: &["😀", "❤"],
        invalid: &["a", "1"],
    },
];

fn entry(name: &str) -> Result<&'static Entry> {
    LIBRARY
        .iter()
        .find(|entry| entry.name == name)
        .ok_or_else(|| invalid(format!("no pattern called `{name}`")))
}

fn anchored(pattern: &str) -> Result<Regex> {
    Regex::new(&format!("^(?:{pattern})$")).map_err(Into::into)
}

fn regex_library(args: &Args) -> Result<Output> {
    let Some(name) = args.opt_str("name") else {
        if args.has("text") {
            return Err(invalid(
                "pass `name` to choose which pattern to test the text with",
            ));
        }
        let mut out = String::new();
        let items: Vec<Value> = LIBRARY
            .iter()
            .map(|entry| {
                let _ = writeln!(
                    out,
                    "{:<14} {}\n{:<14} {}",
                    entry.name, entry.summary, "", entry.pattern
                );
                json!({ "name": entry.name, "summary": entry.summary, "pattern": entry.pattern })
            })
            .collect();
        return Ok(Output::with(
            out,
            json!({ "count": items.len(), "patterns": items }),
        ));
    };
    let found = entry(name)?;
    let full = anchored(found.pattern)?;
    let Some(text) = args.opt_str("text") else {
        let mut out = format!(
            "{}: {}\n\nPattern:\n{}\n\nAnchored:\n^(?:{})$\n\nMatches: {}\nRejects: {}",
            found.name,
            found.summary,
            found.pattern,
            found.pattern,
            found.valid.join(", "),
            found.invalid.join(", ")
        );
        out.push('\n');
        return Ok(Output::with(
            out,
            json!({
                "name": found.name,
                "summary": found.summary,
                "pattern": found.pattern,
                "anchored": full.as_str(),
                "examples": { "valid": found.valid, "invalid": found.invalid },
            }),
        ));
    };
    let finder = Regex::new(found.pattern)?;
    let mut out = String::new();
    let lines: Vec<Value> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let candidate = line.trim();
            let valid = full.is_match(candidate);
            let _ = writeln!(
                out,
                "{} {candidate}",
                if valid { "valid  " } else { "invalid" }
            );
            json!({ "value": candidate, "valid": valid })
        })
        .collect();
    let found_items: Vec<&str> = finder
        .find_iter(text)
        .map(|m| m.as_str())
        .filter(|m| !m.is_empty())
        .collect();
    let valid_count = lines.iter().filter(|line| line["valid"] == true).count();
    out.push_str(&format!(
        "\n{valid_count} of {} lines are valid {}; {} matches found in the text",
        lines.len(),
        found.name,
        found_items.len()
    ));
    Ok(Output::with(
        out,
        json!({
            "name": found.name,
            "pattern": found.pattern,
            "valid_count": valid_count,
            "lines": lines,
            "matches": found_items,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::Map;

    use super::*;
    use crate::spec::validate;

    fn run(name: &str, args: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn library_examples_hold() {
        assert_eq!(LIBRARY.len(), LIBRARY_NAMES.len());
        for (entry, name) in LIBRARY.iter().zip(LIBRARY_NAMES) {
            assert_eq!(entry.name, *name);
            let re = anchored(entry.pattern).unwrap();
            for sample in entry.valid {
                assert!(re.is_match(sample), "{} should accept {sample}", entry.name);
            }
            for sample in entry.invalid {
                assert!(
                    !re.is_match(sample),
                    "{} should reject {sample}",
                    entry.name
                );
            }
        }
    }

    #[test]
    fn tests_regex_with_groups() {
        let out = run(
            "regex-test",
            json!({ "text": "née 2024-05-01 and 1999-12-31", "pattern": r"(?<year>\d{4})-(\d{2})-(\d{2})", "replace": "$year" }),
        )
        .unwrap();
        assert_eq!(out.data["match_count"], 2);
        assert_eq!(out.data["matches"][0]["start"], 4);
        assert_eq!(out.data["matches"][0]["byte_start"], 5);
        assert_eq!(out.data["matches"][1]["named"]["year"], "1999");
        assert_eq!(out.data["matches"][0]["groups"][1]["value"], "05");
        assert_eq!(out.data["replaced"], "née 2024 and 1999");
    }

    #[test]
    fn accepts_js_literal() {
        let out = run(
            "regex-test",
            json!({ "text": "Foo foo", "pattern": "/foo/gi" }),
        )
        .unwrap();
        assert_eq!(out.data["match_count"], 2);
        let error = run("regex-test", json!({ "text": "x", "pattern": "(" })).unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
    }

    #[test]
    fn extracts_and_splits() {
        let out = run(
            "regex-extract",
            json!({ "text": "a=1, b=2, a=1", "pattern": r"(?<key>\w)=(\d)", "group": "key", "unique": true }),
        )
        .unwrap();
        assert_eq!(out.text, "a\nb");
        let out = run(
            "regex-split",
            json!({ "text": "a, b,,c", "pattern": r",\s*", "remove_empty": true }),
        )
        .unwrap();
        assert_eq!(out.data["parts"], json!(["a", "b", "c"]));
        assert!(
            run(
                "regex-extract",
                json!({ "text": "a", "pattern": "a", "group": "3" })
            )
            .is_err()
        );
    }

    #[test]
    fn escapes() {
        assert_eq!(
            run("regex-escape", json!({ "text": "a.b*c" }))
                .unwrap()
                .text,
            r"a\.b\*c"
        );
        assert_eq!(
            run("regex-escape", json!({ "text": "1/2-3", "flavor": "js" }))
                .unwrap()
                .text,
            r"1\/2-3"
        );
    }

    #[test]
    fn library_tests_lines() {
        let out = run(
            "regex-library",
            json!({ "name": "email", "text": "a@b.co\nnope" }),
        )
        .unwrap();
        assert_eq!(out.data["valid_count"], 1);
        assert_eq!(out.data["matches"], json!(["a@b.co"]));
    }

    #[test]
    fn positions_count_characters_not_bytes() {
        let out = run(
            "regex-test",
            json!({ "text": "line1\nzoë 42\nend", "pattern": r"^\w+ (\d+)$", "multiline": true }),
        )
        .unwrap();
        let first = &out.data["matches"][0];
        assert_eq!(first["line"], 2);
        assert_eq!(first["column"], 1);
        assert_eq!(first["start"], 6);
        assert_eq!(first["end"], 12);
        assert_eq!(first["byte_end"], 13);
        assert_eq!(first["groups"][0]["value"], "42");
        let out = run("regex-test", json!({ "text": "😀a😀a", "pattern": "a" })).unwrap();
        assert_eq!(out.data["matches"][1]["start"], 3);
        assert_eq!(out.data["matches"][1]["byte_start"], 9);
    }

    #[test]
    fn flags_limits_and_replacements() {
        let out = run(
            "regex-test",
            json!({ "text": "aaaa", "pattern": "a", "max_matches": 2 }),
        )
        .unwrap();
        assert_eq!(out.data["match_count"], 2);
        assert_eq!(out.data["truncated"], true);
        assert!(out.text.starts_with("2 matches (stopped at 2)"));
        let out = run("regex-test", json!({ "text": "abc", "pattern": "x" })).unwrap();
        assert_eq!(out.text, "No matches");
        let out = run(
            "regex-test",
            json!({ "text": "a.b", "pattern": "/a . b/x" }),
        )
        .unwrap();
        assert_eq!(out.data["match_count"], 1);
        let out = run(
            "regex-test",
            json!({ "text": "AB", "pattern": "/a(b)/i", "replace": "[$1]" }),
        )
        .unwrap();
        assert_eq!(out.data["replaced"], "[B]");
        let out = run(
            "regex-test",
            json!({ "text": "a\nb", "pattern": "a.b", "dot_all": true }),
        )
        .unwrap();
        assert_eq!(out.data["match_count"], 1);
        let out = run(
            "regex-test",
            json!({ "text": "<a><b>", "pattern": "/<.+>/U" }),
        )
        .unwrap();
        assert_eq!(out.data["matches"][0]["match"], "<a>");
        let out = run(
            "regex-test",
            json!({ "text": "x", "pattern": "/(?<n>x)|(y)/" }),
        )
        .unwrap();
        assert_eq!(out.data["matches"][0]["groups"][1]["value"], Value::Null);
        assert!(out.text.contains("group 2: (no match)"));
        assert_eq!(
            run("regex-test", json!({ "text": "a/b", "pattern": "/" }))
                .unwrap()
                .data["match_count"],
            1
        );
    }

    #[test]
    fn split_extract_escape_edges() {
        let out = run(
            "regex-split",
            json!({ "text": "a1b22c", "pattern": r"\d+", "limit": 2 }),
        )
        .unwrap();
        assert_eq!(out.data["parts"], json!(["a", "b22c"]));
        let out = run(
            "regex-split",
            json!({ "text": " a , b ", "pattern": ",", "trim": true }),
        )
        .unwrap();
        assert_eq!(out.text, "a\nb");
        let out = run(
            "regex-split",
            json!({ "text": ",,", "pattern": ",", "remove_empty": true }),
        )
        .unwrap();
        assert_eq!(out.data["count"], 0);
        let out = run(
            "regex-extract",
            json!({ "text": "b2 a1 b2", "pattern": r"[a-z]\d", "unique": true, "sort": true }),
        )
        .unwrap();
        assert_eq!(out.text, "a1\nb2");
        for bad in [
            json!({ "text": "x", "pattern": "(?<n>x)", "group": "nope" }),
            json!({ "text": "x", "pattern": "x", "group": "1" }),
            json!({ "text": "x", "pattern": "[" }),
        ] {
            let error = run("regex-extract", bad.clone()).unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{bad}"
            );
        }
        assert_eq!(
            run("regex-escape", json!({ "text": "a-b#c", "flavor": "pcre" }))
                .unwrap()
                .text,
            r"a\-b\#c"
        );
        assert_eq!(
            run("regex-escape", json!({ "text": "Zoë 😀 [x]" }))
                .unwrap()
                .text,
            r"Zoë 😀 \[x\]"
        );
        let escaped = run("regex-escape", json!({ "text": r"^$.*+?()[]{}|\/" }))
            .unwrap()
            .text;
        let re = Regex::new(&format!("^{escaped}$")).unwrap();
        assert!(re.is_match(r"^$.*+?()[]{}|\/"));
    }

    #[test]
    fn library_lists_shows_and_rejects() {
        let out = run("regex-library", json!({})).unwrap();
        assert_eq!(out.data["count"], LIBRARY.len());
        let out = run("regex-library", json!({ "name": "hex-color" })).unwrap();
        assert!(out.data["anchored"].as_str().unwrap().starts_with("^(?:"));
        let out = run(
            "regex-library",
            json!({ "name": "ipv4", "text": "1.2.3.4\n256.1.1.1\n\n  10.0.0.1  " }),
        )
        .unwrap();
        assert_eq!(out.data["valid_count"], 2);
        assert_eq!(out.data["lines"].as_array().unwrap().len(), 3);
        assert_eq!(out.data["lines"][2]["value"], "10.0.0.1");
        assert!(run("regex-library", json!({ "text": "x" })).is_err());
    }
}
