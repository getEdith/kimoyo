use std::fmt::Write as _;

use anyhow::Result;
use serde_json::{Map, Value, json};
use url::Url;

use super::invalid;
use crate::output::Output;
use crate::registry::{Category, Tool, alias};
use crate::spec::{Args, choice, flag, json_value, list, short, text};
use crate::{aliases, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "url-encode",
            Category::Developer,
            "Percent-encode text for URLs: a component, a whole URI, form data or every reserved character",
            params![
                text("text", "Text to encode").pos(),
                choice(
                    "mode",
                    "component = encodeURIComponent, uri = encodeURI, form = x-www-form-urlencoded (space as +), strict = only A-Z a-z 0-9 - . _ ~ kept",
                    &["component", "uri", "form", "strict"]
                )
                .default("component"),
            ],
            url_encode,
        )
        .aliases(aliases![
            alias("url-encoder", "Percent-encode text for URLs"),
            alias("percent-encode", "Percent-encode text"),
        ]),
        Tool::new(
            "url-decode",
            Category::Developer,
            "Decode percent-encoded URL text; malformed escapes are left as they are",
            params![
                text("text", "Percent-encoded text").pos(),
                flag("plus_as_space", "Treat + as a space, as in form data and query strings"),
            ],
            url_decode,
        )
        .aliases(aliases![
            alias("url-decoder", "Decode percent-encoded text"),
            alias("percent-decode", "Decode %XX escapes"),
        ]),
        Tool::new(
            "url-parse",
            Category::Developer,
            "Split a URL into scheme, user, host, port, path segments, query parameters and fragment",
            params![text("url", "URL to parse; https:// is assumed when no scheme is given").pos().len(1, 100_000).no_file()],
            url_parse,
        )
        .aliases(aliases![alias("url-parser", "Break a URL into its parts")]),
        Tool::new(
            "url-clean",
            Category::Developer,
            "Strip utm_ and other tracking parameters (fbclid, gclid, msclkid, mc_eid, igshid...) from every URL in the text",
            params![
                text("text", "One or more URLs, or text containing URLs").pos(),
                list("remove", "Extra parameter names to strip").default("[]").item_len(200),
                list("keep", "Parameter names to keep even if they look like tracking").default("[]").item_len(200),
                flag("utm_only", "Only strip utm_* parameters"),
                flag("all_params", "Strip the whole query string"),
            ],
            url_clean,
        )
        .aliases(aliases![
            alias("url-cleaner", "Remove tracking junk from links"),
            alias("utm-cleaner", "Remove UTM and click-ID parameters from links"),
            alias("tracking-param-remover", "Strip tracking parameters from URLs"),
        ]),
        Tool::new(
            "utm-build",
            Category::Developer,
            "Add utm_source, utm_medium, utm_campaign and other campaign parameters to a URL",
            params![
                short("url", "Landing page URL").pos(),
                short("source", "utm_source, such as newsletter or google").len(1, 500),
                short("medium", "utm_medium, such as email or cpc").len(1, 500).optional(),
                short("campaign", "utm_campaign, such as spring_sale").len(1, 500).optional(),
                short("term", "utm_term, the paid keyword").len(1, 500).optional(),
                short("content", "utm_content, to tell links apart").len(1, 500).optional(),
                short("id", "utm_id, the campaign ID").len(1, 500).optional(),
            ],
            utm_build,
        )
        .aliases(aliases![
            alias("utm-builder", "Build campaign URLs with UTM parameters"),
            alias("campaign-url-builder", "Tag links for analytics"),
        ]),
        Tool::new(
            "query-string-build",
            Category::Developer,
            "Build a URL query string from a JSON object, with arrays and nested objects",
            params![
                json_value("params", "Parameters as a JSON object; arrays repeat keys, objects nest as a[b]"),
                short("url", "Base URL to append the query to").optional(),
                choice("arrays", "How to write arrays", &["repeat", "brackets", "index", "comma"]).default("repeat"),
                flag("plus_spaces", "Encode spaces as + instead of %20"),
                flag("sort", "Sort keys alphabetically"),
            ],
            query_string_build,
        )
        .aliases(aliases![alias("query-string-builder", "Build a query string from JSON")]),
        Tool::new(
            "query-string-parse",
            Category::Developer,
            "Parse a query string or URL into JSON; repeated and key[] parameters become arrays, a[b] nests",
            params![
                text("text", "Query string, with or without ?, or a full URL").pos().len(1, 1_000_000),
                flag("flat", "Do not interpret key[] and a[b] brackets"),
            ],
            query_string_parse,
        )
        .aliases(aliases![
            alias("query-string-parser", "Turn a query string into JSON"),
            alias("query-params", "List the query parameters of a URL"),
        ]),
        Tool::new(
            "github-url-parse",
            Category::Developer,
            "Read owner, repo, branch, path and lines from any GitHub URL and build raw, clone, zip and API links",
            params![short("url", "GitHub URL: repo, tree, blob, raw, commit, pull, issue, release, SSH clone or owner/repo").pos()],
            github_url_parse,
        )
        .aliases(aliases![
            alias("github-url-parser", "Parse GitHub URLs"),
            alias("github-raw-url", "Raw file link from a GitHub blob URL"),
        ]),
    ]
}

const COMPONENT_SAFE: &str = "-_.!~*'()";
const URI_SAFE: &str = "-_.!~*'();,/?:@&=+$#";
const FORM_SAFE: &str = "-_.*";
const STRICT_SAFE: &str = "-_.~";

pub(super) fn percent_encode(text: &str, safe: &str, plus_spaces: bool) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || safe.as_bytes().contains(&byte) {
            out.push(char::from(byte));
        } else if byte == b' ' && plus_spaces {
            out.push('+');
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

pub(super) fn percent_decode(text: &str, plus_as_space: bool) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'%' {
            let hex = bytes
                .get(index + 1..index + 3)
                .and_then(|pair| std::str::from_utf8(pair).ok())
                .and_then(|pair| u8::from_str_radix(pair, 16).ok());
            if let Some(decoded) = hex {
                out.push(decoded);
                index += 3;
                continue;
            }
        }
        out.push(if byte == b'+' && plus_as_space {
            b' '
        } else {
            byte
        });
        index += 1;
    }
    out
}

fn decode_str(text: &str, plus_as_space: bool) -> String {
    String::from_utf8_lossy(&percent_decode(text, plus_as_space)).into_owned()
}

fn url_encode(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let result = match args.str("mode")? {
        "uri" => percent_encode(text, URI_SAFE, false),
        "form" => percent_encode(text, FORM_SAFE, true),
        "strict" => percent_encode(text, STRICT_SAFE, false),
        _ => percent_encode(text, COMPONENT_SAFE, false),
    };
    Ok(Output::text(result))
}

fn url_decode(args: &Args) -> Result<Output> {
    Ok(Output::text(decode_str(
        args.str("text")?,
        args.bool("plus_as_space"),
    )))
}

pub(super) fn parse_url(raw: &str) -> Result<(Url, bool)> {
    let trimmed = raw.trim();
    match Url::parse(trimmed) {
        Ok(url) if url.has_host() || !trimmed.contains('.') => Ok((url, false)),
        _ => Url::parse(&format!("https://{trimmed}"))
            .map(|url| (url, true))
            .map_err(|error| invalid(format!("`{trimmed}` is not a valid URL: {error}"))),
    }
}

fn query_pairs(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let (key, value) = part.split_once('=').unwrap_or((part, ""));
            (decode_str(key, true), decode_str(value, true))
        })
        .collect()
}

fn url_parse(args: &Args) -> Result<Output> {
    let (url, assumed) = parse_url(args.str("url")?)?;
    let pairs = query_pairs(url.query().unwrap_or_default());
    let segments: Vec<String> = url
        .path_segments()
        .map(|segments| {
            segments
                .filter(|segment| !segment.is_empty())
                .map(|segment| decode_str(segment, false))
                .collect()
        })
        .unwrap_or_default();
    let host_kind = match url.host() {
        Some(url::Host::Domain(_)) => "domain",
        Some(url::Host::Ipv4(_)) => "ipv4",
        Some(url::Host::Ipv6(_)) => "ipv6",
        None => "none",
    };
    let params: Vec<Value> = pairs
        .iter()
        .map(|(key, value)| json!({ "key": key, "value": value }))
        .collect();
    let data = json!({
        "href": url.as_str(),
        "schemeAssumed": assumed,
        "scheme": url.scheme(),
        "username": if url.username().is_empty() { None } else { Some(decode_str(url.username(), false)) },
        "password": url.password().map(|password| decode_str(password, false)),
        "host": url.host_str(),
        "hostType": host_kind,
        "port": url.port(),
        "effectivePort": url.port_or_known_default(),
        "origin": url.origin().ascii_serialization(),
        "path": url.path(),
        "pathSegments": segments,
        "query": url.query(),
        "params": params,
        "fragment": url.fragment(),
    });
    let mut text = String::new();
    for (label, key) in [
        ("URL", "href"),
        ("Scheme", "scheme"),
        ("Username", "username"),
        ("Password", "password"),
        ("Host", "host"),
        ("Port", "effectivePort"),
        ("Origin", "origin"),
        ("Path", "path"),
        ("Query", "query"),
        ("Fragment", "fragment"),
    ] {
        match &data[key] {
            Value::Null => {}
            Value::String(value) => {
                let _ = writeln!(text, "{label:<10} {value}");
            }
            other => {
                let _ = writeln!(text, "{label:<10} {other}");
            }
        }
    }
    if !pairs.is_empty() {
        text.push_str("Parameters:\n");
        for (key, value) in &pairs {
            let _ = writeln!(text, "  {key} = {value}");
        }
    }
    if assumed {
        text.push_str("(no scheme given; https:// assumed)\n");
    }
    Ok(Output::with(text, data))
}

const TRACKING: &[&str] = &[
    "fbclid",
    "gclid",
    "gclsrc",
    "dclid",
    "gbraid",
    "wbraid",
    "gad_source",
    "msclkid",
    "mc_cid",
    "mc_eid",
    "igshid",
    "igsh",
    "yclid",
    "ysclid",
    "twclid",
    "ttclid",
    "li_fat_id",
    "epik",
    "srsltid",
    "rb_clickid",
    "irclickid",
    "wickedid",
    "_hsenc",
    "_hsmi",
    "__hssc",
    "__hstc",
    "__hsfp",
    "hsctatracking",
    "mkt_tok",
    "oly_anon_id",
    "oly_enc_id",
    "vero_id",
    "vero_conv",
    "_ga",
    "_gl",
    "_ke",
    "s_cid",
    "spm",
    "scm",
    "trk",
    "trkcampaign",
    "sc_campaign",
    "sc_channel",
    "sc_content",
    "sc_medium",
    "sc_outcome",
    "sc_geo",
    "sc_country",
    "ref_src",
    "ref_url",
    "cmpid",
    "zanpid",
    "ncid",
    "guccounter",
    "guce_referrer",
    "guce_referrer_sig",
    "_openstat",
    "pk_campaign",
    "pk_kwd",
    "pk_source",
    "pk_medium",
    "pk_content",
    "mtm_campaign",
    "mtm_source",
    "mtm_medium",
    "mtm_content",
    "mtm_keyword",
    "piwik_campaign",
    "piwik_kwd",
    "si",
    "feature",
    "share_id",
    "utm",
    "ref_",
];

fn is_tracking(key: &str, utm_only: bool) -> bool {
    let lower = key.to_ascii_lowercase();
    if lower.starts_with("utm_") {
        return true;
    }
    !utm_only && (TRACKING.contains(&lower.as_str()) || lower.starts_with("hsa_"))
}

fn clean_one(raw: &str, args: &Args, removed: &mut Vec<String>) -> Option<String> {
    let url = Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let query = url.query()?;
    let extra = args.strings("remove");
    let keep = args.strings("keep");
    let kept: Vec<&str> = query
        .split('&')
        .filter(|part| !part.is_empty())
        .filter(|part| {
            let key = decode_str(part.split('=').next().unwrap_or_default(), true);
            let drop_it = !keep.iter().any(|name| name.eq_ignore_ascii_case(&key))
                && (args.bool("all_params")
                    || extra.iter().any(|name| name.eq_ignore_ascii_case(&key))
                    || is_tracking(&key, args.bool("utm_only")));
            if drop_it {
                removed.push(key);
            }
            !drop_it
        })
        .collect();
    let mut cleaned = url.clone();
    if kept.is_empty() {
        cleaned.set_query(None);
    } else {
        cleaned.set_query(Some(&kept.join("&")));
    }
    Some(cleaned.to_string())
}

fn url_clean(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let finder = regex::Regex::new(r#"https?://[^\s<>"'`]+"#)?;
    let mut removed = Vec::new();
    let mut urls = Vec::new();
    let result = finder.replace_all(text, |caps: &regex::Captures<'_>| {
        let found = caps.get(0).map_or("", |m| m.as_str());
        let trimmed = found.trim_end_matches(['.', ',', ')', ']', ';', '!', '?']);
        let tail = found.get(trimmed.len()..).unwrap_or_default();
        let cleaned = clean_one(trimmed, args, &mut removed).unwrap_or_else(|| trimmed.to_owned());
        urls.push(json!({ "original": trimmed, "cleaned": cleaned }));
        format!("{cleaned}{tail}")
    });
    if urls.is_empty() {
        return Err(invalid("no http or https URL found in the text"));
    }
    removed.sort();
    removed.dedup();
    Ok(Output::with(
        result.clone().into_owned(),
        json!({ "result": result, "urls": urls, "removedParams": removed }),
    ))
}

fn utm_build(args: &Args) -> Result<Output> {
    let (mut url, _) = parse_url(args.str("url")?)?;
    let fields = [
        ("utm_source", "source"),
        ("utm_medium", "medium"),
        ("utm_campaign", "campaign"),
        ("utm_term", "term"),
        ("utm_content", "content"),
        ("utm_id", "id"),
    ];
    let mut parts: Vec<String> = url
        .query()
        .unwrap_or_default()
        .split('&')
        .filter(|part| !part.is_empty())
        .filter(|part| {
            let key = part.split('=').next().unwrap_or_default();
            !fields
                .iter()
                .any(|(name, param)| *name == key && args.has(param))
        })
        .map(str::to_owned)
        .collect();
    let mut added = Map::new();
    for (name, param) in fields {
        if let Some(value) = args.opt_str(param) {
            parts.push(format!(
                "{name}={}",
                percent_encode(value.trim(), STRICT_SAFE, false)
            ));
            drop(added.insert(name.to_owned(), json!(value.trim())));
        }
    }
    url.set_query(Some(&parts.join("&")));
    Ok(Output::with(
        url.to_string(),
        json!({ "result": url.as_str(), "params": added }),
    ))
}

fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

fn flatten(prefix: &str, value: &Value, arrays: &str, out: &mut Vec<(String, Option<String>)>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                let name = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}[{key}]")
                };
                flatten(&name, inner, arrays, out);
            }
        }
        Value::Array(items) => {
            if arrays == "comma" && items.iter().all(|item| scalar(item).is_some()) {
                let joined: Vec<String> = items.iter().filter_map(scalar).collect();
                out.push((prefix.to_owned(), Some(joined.join(","))));
                return;
            }
            for (index, item) in items.iter().enumerate() {
                let name = match arrays {
                    "brackets" => format!("{prefix}[]"),
                    "index" => format!("{prefix}[{index}]"),
                    _ => prefix.to_owned(),
                };
                flatten(&name, item, arrays, out);
            }
        }
        Value::Null => out.push((prefix.to_owned(), None)),
        other => out.push((prefix.to_owned(), scalar(other))),
    }
}

fn query_string_build(args: &Args) -> Result<Output> {
    let params = args.json("params")?;
    let Value::Object(map) = params else {
        return Err(invalid("`params` must be a JSON object"));
    };
    let mut entries: Vec<(&String, &Value)> = map.iter().collect();
    if args.bool("sort") {
        entries.sort_by(|a, b| a.0.cmp(b.0));
    }
    let mut pairs = Vec::new();
    for (key, value) in entries {
        flatten(key, value, args.str("arrays")?, &mut pairs);
    }
    let plus = args.bool("plus_spaces");
    let query = pairs
        .iter()
        .map(|(key, value)| {
            let key = percent_encode(key, "-_.~[]", plus);
            match value {
                Some(value) => format!("{key}={}", percent_encode(value, "-_.~,", plus)),
                None => key,
            }
        })
        .collect::<Vec<_>>()
        .join("&");
    let result = match args.opt_str("url") {
        Some(base) => {
            let (url, _) = parse_url(base)?;
            let mut href = url.to_string();
            if let Some(hash) = href.find('#') {
                href.truncate(hash);
            }
            let joiner = if url.query().is_some_and(|q| !q.is_empty()) {
                "&"
            } else if href.ends_with('?') {
                ""
            } else {
                "?"
            };
            let fragment = url.fragment().map(|f| format!("#{f}")).unwrap_or_default();
            format!("{href}{joiner}{query}{fragment}")
        }
        None => query.clone(),
    };
    Ok(Output::with(
        result.clone(),
        json!({ "result": result, "query": query, "count": pairs.len() }),
    ))
}

fn insert_path(target: &mut Value, path: &[String], value: Value) {
    let Some((head, rest)) = path.split_first() else {
        return;
    };
    if head.is_empty() {
        if !target.is_array() {
            *target = Value::Array(Vec::new());
        }
        if let Value::Array(items) = target {
            if rest.is_empty() {
                items.push(value);
            } else {
                let mut child = Value::Null;
                insert_path(&mut child, rest, value);
                items.push(child);
            }
        }
        return;
    }
    if !target.is_object() {
        *target = Value::Object(Map::new());
    }
    let Value::Object(map) = target else {
        return;
    };
    if rest.is_empty() {
        match map.get_mut(head) {
            Some(Value::Array(items)) => items.push(value),
            Some(existing) => {
                let previous = existing.take();
                *existing = Value::Array(vec![previous, value]);
            }
            None => drop(map.insert(head.clone(), value)),
        }
    } else {
        let child = map.entry(head.clone()).or_insert(Value::Null);
        insert_path(child, rest, value);
    }
}

fn key_path(key: &str) -> Vec<String> {
    let Some(open) = key.find('[') else {
        return vec![key.to_owned()];
    };
    if !key.ends_with(']') || open == 0 {
        return vec![key.to_owned()];
    }
    let mut path = vec![key.get(..open).unwrap_or_default().to_owned()];
    let inner = key.get(open + 1..key.len() - 1).unwrap_or_default();
    path.extend(inner.split("][").map(str::to_owned));
    path
}

fn query_string_parse(args: &Args) -> Result<Output> {
    let raw = args.str("text")?.trim();
    let query = if raw.contains("://") {
        let (url, _) = parse_url(raw)?;
        url.query().unwrap_or_default().to_owned()
    } else {
        let without_hash = raw.split('#').next().unwrap_or_default();
        without_hash
            .rsplit_once('?')
            .map_or(without_hash, |(_, query)| query)
            .to_owned()
    };
    let pairs = query_pairs(&query);
    let mut result = Value::Object(Map::new());
    for (key, value) in &pairs {
        let path = if args.bool("flat") {
            vec![key.clone()]
        } else {
            key_path(key)
        };
        insert_path(&mut result, &path, Value::String(value.clone()));
    }
    let list: Vec<Value> = pairs
        .iter()
        .map(|(key, value)| json!({ "key": key, "value": value }))
        .collect();
    Ok(Output::with(
        serde_json::to_string_pretty(&result)?,
        json!({ "params": result, "pairs": list, "count": pairs.len() }),
    ))
}

fn github_url_parse(args: &Args) -> Result<Output> {
    let raw = args.str("url")?.trim();
    let normalized = if let Some(rest) = raw.strip_prefix("git@github.com:") {
        format!("https://github.com/{rest}")
    } else if let Some(rest) = raw.strip_prefix("ssh://git@github.com/") {
        format!("https://github.com/{rest}")
    } else if let Some(rest) = raw.strip_prefix("git://github.com/") {
        format!("https://github.com/{rest}")
    } else if !raw.contains("://") && !raw.contains('.') && raw.matches('/').count() == 1 {
        format!("https://github.com/{raw}")
    } else if raw.contains("://") {
        raw.to_owned()
    } else {
        format!("https://{raw}")
    };
    let url = Url::parse(&normalized)
        .map_err(|error| invalid(format!("`{raw}` is not a URL: {error}")))?;
    let host = url
        .host_str()
        .unwrap_or_default()
        .trim_start_matches("www.");
    let segments: Vec<String> = url
        .path_segments()
        .map(|parts| {
            parts
                .filter(|part| !part.is_empty())
                .map(|part| decode_str(part, false))
                .collect()
        })
        .unwrap_or_default();
    let (owner, repo, rest, kind) = match host {
        "github.com" => {
            let [owner, repo, rest @ ..] = segments.as_slice() else {
                return Err(invalid(
                    "a GitHub URL needs at least an owner and a repository",
                ));
            };
            let kind = rest.first().map_or("repo", String::as_str);
            (owner.clone(), repo.clone(), rest.to_vec(), kind.to_owned())
        }
        "raw.githubusercontent.com" => {
            let [owner, repo, rest @ ..] = segments.as_slice() else {
                return Err(invalid(
                    "a raw GitHub URL needs an owner, repository, ref and path",
                ));
            };
            let mut rest = rest.to_vec();
            if rest.first().is_some_and(|first| first == "refs") && rest.len() > 2 {
                rest.drain(..2);
            }
            let mut with_kind = vec!["raw".to_owned()];
            with_kind.extend(rest);
            (owner.clone(), repo.clone(), with_kind, "raw".to_owned())
        }
        _ => {
            return Err(invalid(format!(
                "`{host}` is not github.com or raw.githubusercontent.com"
            )));
        }
    };
    let repo = repo.trim_end_matches(".git").to_owned();
    let tail: Vec<String> = rest.iter().skip(1).cloned().collect();
    let (kind, reference, path, number) = match kind.as_str() {
        "tree" | "blob" | "raw" | "edit" | "blame" | "commits" => {
            let reference = tail.first().cloned();
            let path = tail
                .get(1..)
                .map(|parts| parts.join("/"))
                .filter(|path| !path.is_empty());
            let kind = if kind == "edit" || kind == "blame" {
                "blob".to_owned()
            } else {
                kind
            };
            (kind, reference, path, None)
        }
        "commit" => ("commit".to_owned(), tail.first().cloned(), None, None),
        "pull" | "issues" => (
            if kind == "pull" {
                "pull".to_owned()
            } else {
                "issue".to_owned()
            },
            None,
            None,
            tail.first().and_then(|n| n.parse::<u64>().ok()),
        ),
        "releases" => (
            "release".to_owned(),
            if tail.first().is_some_and(|t| t == "tag") {
                tail.get(1).cloned()
            } else {
                None
            },
            None,
            None,
        ),
        _ => ("repo".to_owned(), None, None, None),
    };
    let lines = url.fragment().and_then(|fragment| {
        let re = regex::Regex::new(r"^L(\d+)(?:-L(\d+))?$").ok()?;
        let caps = re.captures(fragment)?;
        let start: u64 = caps.get(1)?.as_str().parse().ok()?;
        let end: u64 = caps
            .get(2)
            .and_then(|m| m.as_str().parse().ok())
            .unwrap_or(start);
        Some(json!({ "start": start, "end": end }))
    });
    let base = format!("https://github.com/{owner}/{repo}");
    let mut links = Map::new();
    let mut link = |name: &str, value: String| drop(links.insert(name.to_owned(), json!(value)));
    link("repo", base.clone());
    link("httpsClone", format!("{base}.git"));
    link("sshClone", format!("git@github.com:{owner}/{repo}.git"));
    link(
        "api",
        format!("https://api.github.com/repos/{owner}/{repo}"),
    );
    let archive_ref = match (&kind[..], &reference) {
        ("tree" | "blob" | "raw" | "commits", Some(reference)) => format!("refs/heads/{reference}"),
        ("commit", Some(sha)) => sha.clone(),
        ("release", Some(tag)) => format!("refs/tags/{tag}"),
        _ => "HEAD".to_owned(),
    };
    link("zip", format!("{base}/archive/{archive_ref}.zip"));
    link("tarball", format!("{base}/archive/{archive_ref}.tar.gz"));
    if let (Some(reference), Some(path)) = (&reference, &path) {
        if matches!(kind.as_str(), "blob" | "raw") {
            link("blob", format!("{base}/blob/{reference}/{path}"));
            link(
                "raw",
                format!("https://raw.githubusercontent.com/{owner}/{repo}/{reference}/{path}"),
            );
            link(
                "jsdelivr",
                format!("https://cdn.jsdelivr.net/gh/{owner}/{repo}@{reference}/{path}"),
            );
        } else {
            link("tree", format!("{base}/tree/{reference}/{path}"));
        }
    }
    if let Some(number) = number {
        let section = if kind == "pull" { "pulls" } else { "issues" };
        link(
            "apiItem",
            format!("https://api.github.com/repos/{owner}/{repo}/{section}/{number}"),
        );
        if kind == "pull" {
            link("diff", format!("{base}/pull/{number}.diff"));
            link("patch", format!("{base}/pull/{number}.patch"));
        }
    }
    if kind == "commit" {
        if let Some(sha) = &reference {
            link("patch", format!("{base}/commit/{sha}.patch"));
        }
    }
    let data = json!({
        "owner": owner,
        "repo": repo,
        "type": kind,
        "ref": reference,
        "path": path,
        "number": number,
        "lines": lines,
        "links": links,
    });
    let mut text = format!("Owner:  {owner}\nRepo:   {repo}\nType:   {kind}\n");
    if let Some(reference) = data["ref"].as_str() {
        let _ = writeln!(text, "Ref:    {reference}");
    }
    if let Some(path) = data["path"].as_str() {
        let _ = writeln!(text, "Path:   {path}");
    }
    if let Some(number) = number {
        let _ = writeln!(text, "Number: {number}");
    }
    if let Some(lines) = &data["lines"].as_object() {
        let _ = writeln!(text, "Lines:  {}-{}", lines["start"], lines["end"]);
    }
    text.push_str("\nLinks:\n");
    for (name, value) in &links {
        let _ = writeln!(text, "  {name:<10} {}", value.as_str().unwrap_or_default());
    }
    Ok(Output::with(text, data))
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
    fn encodes_like_javascript() {
        let text = "a b&c=d/é?#";
        assert_eq!(
            run("url-encode", json!({ "text": text })).unwrap().text,
            "a%20b%26c%3Dd%2F%C3%A9%3F%23"
        );
        assert_eq!(
            run("url-encode", json!({ "text": text, "mode": "uri" }))
                .unwrap()
                .text,
            "a%20b&c=d/%C3%A9?#"
        );
        assert_eq!(
            run("url-encode", json!({ "text": "a b*", "mode": "form" }))
                .unwrap()
                .text,
            "a+b*"
        );
        assert_eq!(
            run("url-decode", json!({ "text": "a%20b+c%C3%A9%zz" }))
                .unwrap()
                .text,
            "a b+cé%zz"
        );
        assert_eq!(
            run(
                "url-decode",
                json!({ "text": "a+b", "plus_as_space": true })
            )
            .unwrap()
            .text,
            "a b"
        );
    }

    #[test]
    fn parses_urls() {
        let out = run(
            "url-parse",
            json!({ "url": "https://user:pa%20ss@例え.jp:8443/a/b%20c?x=1&y=two+words&x=3#frag" }),
        )
        .unwrap();
        assert_eq!(out.data["host"], "xn--r8jz45g.jp");
        assert_eq!(out.data["port"], 8443);
        assert_eq!(out.data["password"], "pa ss");
        assert_eq!(out.data["pathSegments"], json!(["a", "b c"]));
        assert_eq!(out.data["params"][1]["value"], "two words");
        assert_eq!(out.data["fragment"], "frag");
        let out = run("url-parse", json!({ "url": "example.com/path" })).unwrap();
        assert_eq!(out.data["schemeAssumed"], true);
        assert_eq!(out.data["effectivePort"], 443);
    }

    #[test]
    fn cleans_tracking() {
        let out = run(
            "url-clean",
            json!({ "text": "See https://shop.example.com/item?id=42&utm_source=x&utm_medium=email&fbclid=abc&color=red#top." }),
        )
        .unwrap();
        assert_eq!(
            out.text,
            "See https://shop.example.com/item?id=42&color=red#top."
        );
        assert_eq!(
            out.data["removedParams"],
            json!(["fbclid", "utm_medium", "utm_source"])
        );
        let out = run(
            "url-clean",
            json!({ "text": "https://x.com/?gclid=1&utm_id=2" }),
        )
        .unwrap();
        assert_eq!(out.text, "https://x.com/");
        let out = run(
            "url-clean",
            json!({ "text": "https://x.com/?gclid=1&utm_id=2", "utm_only": true }),
        )
        .unwrap();
        assert_eq!(out.text, "https://x.com/?gclid=1");
    }

    #[test]
    fn builds_utm_and_queries() {
        let out = run(
            "utm-build",
            json!({ "url": "https://example.com/landing?ref=a&utm_source=old", "source": "news letter", "medium": "email", "campaign": "spring" }),
        )
        .unwrap();
        assert_eq!(
            out.text,
            "https://example.com/landing?ref=a&utm_source=news%20letter&utm_medium=email&utm_campaign=spring"
        );
        let out = run(
            "query-string-build",
            json!({ "params": { "q": "rust lang", "tags": ["a", "b"], "page": 2, "filter": { "lang": "en" }, "flag": null } }),
        )
        .unwrap();
        assert_eq!(
            out.text,
            "q=rust%20lang&tags=a&tags=b&page=2&filter%5Blang%5D=en&flag"
                .replace("%5B", "[")
                .replace("%5D", "]")
        );
        let out = run(
            "query-string-build",
            json!({ "params": { "tags": ["a", "b"] }, "arrays": "brackets", "url": "https://x.dev/s?x=1#f" }),
        )
        .unwrap();
        assert_eq!(out.text, "https://x.dev/s?x=1&tags[]=a&tags[]=b#f");
    }

    #[test]
    fn parses_queries() {
        let out = run(
            "query-string-parse",
            json!({ "text": "?a=1&a=2&b[]=x&b[]=y&user[name]=Ann&user[age]=5&q=hello+world&e" }),
        )
        .unwrap();
        assert_eq!(
            out.data["params"],
            json!({ "a": ["1", "2"], "b": ["x", "y"], "user": { "name": "Ann", "age": "5" }, "q": "hello world", "e": "" })
        );
        let out = run(
            "query-string-parse",
            json!({ "text": "https://x.com/p?k=v#h" }),
        )
        .unwrap();
        assert_eq!(out.data["params"], json!({ "k": "v" }));
    }

    #[test]
    fn parses_github_urls() {
        let out = run(
            "github-url-parse",
            json!({ "url": "https://github.com/rust-lang/rust/blob/master/src/lib.rs#L10-L20" }),
        )
        .unwrap();
        assert_eq!(out.data["owner"], "rust-lang");
        assert_eq!(out.data["type"], "blob");
        assert_eq!(out.data["ref"], "master");
        assert_eq!(out.data["path"], "src/lib.rs");
        assert_eq!(out.data["lines"], json!({ "start": 10, "end": 20 }));
        assert_eq!(
            out.data["links"]["raw"],
            "https://raw.githubusercontent.com/rust-lang/rust/master/src/lib.rs"
        );
        assert_eq!(
            out.data["links"]["zip"],
            "https://github.com/rust-lang/rust/archive/refs/heads/master.zip"
        );
        let out = run(
            "github-url-parse",
            json!({ "url": "git@github.com:tokio-rs/tokio.git" }),
        )
        .unwrap();
        assert_eq!(out.data["repo"], "tokio");
        assert_eq!(
            out.data["links"]["httpsClone"],
            "https://github.com/tokio-rs/tokio.git"
        );
        let out = run(
            "github-url-parse",
            json!({ "url": "https://raw.githubusercontent.com/o/r/refs/heads/main/a/b.txt" }),
        )
        .unwrap();
        assert_eq!(out.data["ref"], "main");
        assert_eq!(out.data["path"], "a/b.txt");
        let out = run(
            "github-url-parse",
            json!({ "url": "https://github.com/o/r/pull/12" }),
        )
        .unwrap();
        assert_eq!(out.data["number"], 12);
        assert_eq!(
            run("github-url-parse", json!({ "url": "serde-rs/serde" }))
                .unwrap()
                .data["owner"],
            "serde-rs"
        );
        assert!(
            run(
                "github-url-parse",
                json!({ "url": "https://gitlab.com/a/b" })
            )
            .is_err()
        );
    }
}
