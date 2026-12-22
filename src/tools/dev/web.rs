use std::fmt::Write as _;

use anyhow::Result;
use serde_json::{Map, Value, json};
use url::Url;

use super::invalid;
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, json_value, list, short, text};
use crate::{aliases, examples, params};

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
        .examples(examples![
            example("Encode a component", r##"{"text":"a b&c=d/é"}"##).expect("a%20b%26c%3Dd%2F%C3%A9"),
            example("Form encoding", r##"{"text":"a b&c=d/é","mode":"form"}"##).expect("a+b%26c%3Dd%2F%C3%A9"),
            example("Encode a whole URI", r##"{"text":"https://x.dev/a b?q=é","mode":"uri"}"##).expect("https://x.dev/a%20b?q=%C3%A9"),
        ])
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
        .examples(examples![
            example("Decode escapes", r##"{"text":"caf%C3%A9%20%26%20bar"}"##).expect("café & bar"),
            example("Query string with plus signs", r##"{"text":"q=rust+lang%21","plus_as_space":true}"##).expect("q=rust lang!"),
        ])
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
        .examples(examples![
            example("Full URL", r##"{"url":"https://user:p%40ss@example.com:8443/a/b%20c?q=1&q=2#frag"}"##).expect("Password   p@ss"),
            example("Internationalized host", r##"{"url":"https://例え.jp/パス"}"##).expect("Host       xn--r8jz45g.jp"),
            example("No scheme", r##"{"url":"example.com/docs?page=2"}"##).expect("https:// assumed"),
        ])
        .aliases(aliases![alias("url-parser", "Break a URL into its parts")]),
        Tool::new(
            "url-clean",
            Category::Developer,
            "Strip utm_ and other tracking parameters (fbclid, gclid, msclkid, mc_eid, igshid...) from every URL in the text",
            params![
                text("text", "One or more URLs, or text containing URLs").pos(),
                list("remove", "Extra parameter names to strip").default("[]").len(0, 200).item_len(200),
                list("keep", "Parameter names to keep even if they look like tracking").default("[]").len(0, 200).item_len(200),
                flag("utm_only", "Only strip utm_* parameters"),
                flag("all_params", "Strip the whole query string"),
            ],
            url_clean,
        )
        .examples(examples![
            example("Strip tracking from text", r##"{"text":"See https://shop.dev/p?id=9&utm_source=x&fbclid=abc. Thanks"}"##).expect("See https://shop.dev/p?id=9. Thanks"),
            example("Only utm parameters", r##"{"text":"https://a.dev/?utm_medium=cpc&gclid=1","utm_only":true}"##).expect("https://a.dev/?gclid=1"),
            example("Drop the whole query", r##"{"text":"https://a.dev/page?x=1&y=2","all_params":true}"##).expect("https://a.dev/page"),
        ])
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
        .examples(examples![
            example("Newsletter link", r##"{"url":"https://example.com/landing?ref=home","source":"newsletter","medium":"email","campaign":"spring sale"}"##).expect("https://example.com/landing?ref=home&utm_source=newsletter&utm_medium=email&utm_campaign=spring%20sale"),
            example("Replace an existing source", r##"{"url":"https://example.com/?utm_source=old","source":"google","medium":"cpc","term":"running shoes"}"##).expect("https://example.com/?utm_source=google&utm_medium=cpc&utm_term=running%20shoes"),
        ])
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
        .examples(examples![
            example("Arrays with brackets", r##"{"params":{"q":"rust lang","tags":["a","b"],"filter":{"min":1}},"arrays":"brackets"}"##).expect("q=rust%20lang&tags[]=a&tags[]=b&filter[min]=1"),
            example("Append to a URL", r##"{"params":{"page":2,"sort":"new"},"url":"https://x.dev/list#top"}"##).expect("https://x.dev/list?page=2&sort=new#top"),
            example("Comma arrays, sorted, plus spaces", r##"{"params":{"z":"a b","ids":[3,1,2]},"arrays":"comma","sort":true,"plus_spaces":true}"##).expect("ids=3,1,2&z=a+b"),
        ])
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
        .examples(examples![
            example("Nested and repeated keys", r##"{"text":"https://x.dev/s?q=rust+lang&tags[]=a&tags[]=b&f[min]=1#top"}"##).expect("\"tags\": [\n    \"a\",\n    \"b\"\n  ]"),
            example("Flat keys", r##"{"text":"?a[b]=1&a[b]=2","flat":true}"##).expect("\"a[b]\": [\n    \"1\",\n    \"2\"\n  ]"),
        ])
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
        .examples(examples![
            example("Blob with a line range", r##"{"url":"https://github.com/rust-lang/rust/blob/master/src/main.rs#L10-L20"}"##).expect("raw        https://raw.githubusercontent.com/rust-lang/rust/master/src/main.rs"),
            example("SSH clone address", r##"{"url":"git@github.com:getEdith/kimoyo.git"}"##).expect("Repo:   kimoyo"),
            example("Pull request", r##"{"url":"https://github.com/o/r/pull/42"}"##).expect("diff       https://github.com/o/r/pull/42.diff"),
        ])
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

pub(in crate::tools) fn percent_decode(text: &str, plus_as_space: bool) -> Vec<u8> {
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

const HOSTLESS_SCHEMES: &[&str] = &[
    "mailto",
    "tel",
    "sms",
    "data",
    "urn",
    "file",
    "about",
    "blob",
    "javascript",
    "magnet",
    "news",
];

pub(super) fn parse_url(raw: &str) -> Result<(Url, bool)> {
    let trimmed = raw.trim();
    let parsed = Url::parse(trimmed);
    match &parsed {
        Ok(url) if url.has_host() || HOSTLESS_SCHEMES.contains(&url.scheme()) => {
            return Ok((url.clone(), false));
        }
        Err(error) if trimmed.contains("://") => {
            return Err(invalid(format!("`{trimmed}` is not a valid URL: {error}")));
        }
        _ => {}
    }
    match (Url::parse(&format!("https://{trimmed}")), parsed) {
        (Ok(url), _) => Ok((url, true)),
        (Err(_), Ok(url)) => Ok((url, false)),
        (Err(error), Err(_)) => Err(invalid(format!("`{trimmed}` is not a valid URL: {error}"))),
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
        "scheme_assumed": assumed,
        "scheme": url.scheme(),
        "username": if url.username().is_empty() { None } else { Some(decode_str(url.username(), false)) },
        "password": url.password().map(|password| decode_str(password, false)),
        "host": url.host_str(),
        "host_type": host_kind,
        "port": url.port(),
        "effective_port": url.port_or_known_default(),
        "origin": url.origin().ascii_serialization(),
        "path": url.path(),
        "path_segments": segments,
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
        ("Port", "effective_port"),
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
        return Err(anyhow::anyhow!("no http or https URL found in the text"));
    }
    removed.sort();
    removed.dedup();
    Ok(Output::with(
        result.clone().into_owned(),
        json!({ "result": result, "urls": urls, "removed_params": removed }),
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

fn insert_path(target: &mut Value, path: &[String], value: Value, top: bool) {
    let Some((head, rest)) = path.split_first() else {
        return;
    };
    if head.is_empty() && !top {
        if !target.is_array() {
            *target = Value::Array(Vec::new());
        }
        if let Value::Array(items) = target {
            if rest.is_empty() {
                items.push(value);
            } else {
                let mut child = Value::Null;
                insert_path(&mut child, rest, value, false);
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
        insert_path(child, rest, value, false);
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
        insert_path(&mut result, &path, Value::String(value.clone()), true);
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
    link("https_clone", format!("{base}.git"));
    link("ssh_clone", format!("git@github.com:{owner}/{repo}.git"));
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
            "api_item",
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
        assert_eq!(out.data["path_segments"], json!(["a", "b c"]));
        assert_eq!(out.data["params"][1]["value"], "two words");
        assert_eq!(out.data["fragment"], "frag");
        let out = run("url-parse", json!({ "url": "example.com/path" })).unwrap();
        assert_eq!(out.data["scheme_assumed"], true);
        assert_eq!(out.data["effective_port"], 443);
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
            out.data["removed_params"],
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
        let none = run("url-clean", json!({ "text": "no links here" })).unwrap_err();
        assert_eq!(
            crate::spec::ErrorKind::of(&none),
            crate::spec::ErrorKind::Failed
        );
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
            out.data["links"]["https_clone"],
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

    #[test]
    fn encode_decode_edges() {
        let encode = |text: &str, mode: &str| {
            run("url-encode", json!({ "text": text, "mode": mode }))
                .unwrap()
                .text
        };
        assert_eq!(encode("~!*'()", "strict"), "~%21%2A%27%28%29");
        assert_eq!(encode("~!*'()", "component"), "~!*'()");
        assert_eq!(encode("😀", "component"), "%F0%9F%98%80");
        assert_eq!(encode("a b+c", "form"), "a+b%2Bc");
        let decode = |text: &str| run("url-decode", json!({ "text": text })).unwrap().text;
        assert_eq!(decode("%F0%9F%98%80%2"), "😀%2");
        assert_eq!(decode("%ff%fe"), "\u{FFFD}\u{FFFD}");
        assert_eq!(decode("a+b%zz%"), "a+b%zz%");
        assert_eq!(decode("%E2%9C%93"), "✓");
    }

    #[test]
    fn parses_unusual_urls() {
        let data = |url: &str| run("url-parse", json!({ "url": url })).unwrap().data;
        let ipv6 = data("http://[::1]:80/");
        assert_eq!(ipv6["host"], "[::1]");
        assert_eq!(ipv6["host_type"], "ipv6");
        assert_eq!(ipv6["port"], Value::Null);
        assert_eq!(ipv6["effective_port"], 80);
        let mail = data("mailto:a@b.co");
        assert_eq!(mail["scheme"], "mailto");
        assert_eq!(mail["path"], "a@b.co");
        assert_eq!(mail["scheme_assumed"], false);
        let local = data("localhost:3000/api");
        assert_eq!(local["host"], "localhost");
        assert_eq!(local["port"], 3000);
        assert_eq!(local["scheme_assumed"], true);
        let ip = data("http://192.168.0.1:8080/x");
        assert_eq!(ip["host_type"], "ipv4");
        assert_eq!(ip["origin"], "http://192.168.0.1:8080");
        let unicode = data("https://例え.jp/パス?q=ü#frag");
        assert_eq!(unicode["host"], "xn--r8jz45g.jp");
        assert_eq!(unicode["path_segments"], json!(["パス"]));
        assert_eq!(unicode["params"][0]["value"], "ü");
        let error = run("url-parse", json!({ "url": "http://exa mple.com" })).unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
    }

    #[test]
    fn cleans_and_builds() {
        let clean = |args: Value| run("url-clean", args).unwrap().text;
        assert_eq!(
            clean(
                json!({ "text": "(https://a.dev/x?utm_source=1&id=2), https://b.dev/?fbclid=z!" })
            ),
            "(https://a.dev/x?id=2), https://b.dev/!"
        );
        assert_eq!(
            clean(json!({ "text": "https://a.dev/?ref=1&q=2", "remove": ["REF"], "keep": ["q"] })),
            "https://a.dev/?q=2"
        );
        assert_eq!(
            clean(
                json!({ "text": "https://a.dev/?utm_source=x&utm_medium=y", "keep": ["utm_source"] })
            ),
            "https://a.dev/?utm_source=x"
        );
        assert_eq!(
            clean(json!({ "text": "https://a.dev/?hsa_cam=1&x=%20y#top" })),
            "https://a.dev/?x=%20y#top"
        );
        let out = run(
            "utm-build",
            json!({ "url": "example.com", "source": " Zoë & co ", "id": "42" }),
        )
        .unwrap();
        assert_eq!(
            out.text,
            "https://example.com/?utm_source=Zo%C3%AB%20%26%20co&utm_id=42"
        );
        let build = |args: Value| run("query-string-build", args).unwrap().text;
        assert_eq!(
            build(
                json!({ "params": { "a": null, "b": true, "c": 1.5, "d": [{ "x": 1 }, { "x": 2 }], "é": "ü" }, "arrays": "index" })
            ),
            "a&b=true&c=1.5&d[0][x]=1&d[1][x]=2&%C3%A9=%C3%BC"
        );
        assert_eq!(
            build(json!({ "params": { "t": ["a", "b"] }, "url": "https://x.dev/?p=1" })),
            "https://x.dev/?p=1&t=a&t=b"
        );
        assert_eq!(build(json!({ "params": {} })), "");
        assert!(run("query-string-build", json!({ "params": [1] })).is_err());
    }

    #[test]
    fn parses_query_strings() {
        let out = run(
            "query-string-parse",
            json!({ "text": "a=1&a=2&b[c][d]=3&e[]=x&e[]=y&f&=g&h=%E2%9C%93" }),
        )
        .unwrap();
        assert_eq!(
            out.data["params"],
            json!({ "a": ["1", "2"], "b": { "c": { "d": "3" } }, "e": ["x", "y"], "f": "", "": "g", "h": "✓" })
        );
        assert_eq!(out.data["count"], 8);
        let out = run(
            "query-string-parse",
            json!({ "text": "https://x.dev/p?q=a+b#frag" }),
        )
        .unwrap();
        assert_eq!(out.data["params"], json!({ "q": "a b" }));
        let out = run("query-string-parse", json!({ "text": "?" })).unwrap();
        assert_eq!(out.data["count"], 0);
        assert_eq!(out.text, "{}");
    }

    #[test]
    fn github_url_kinds() {
        let data = |url: &str| run("github-url-parse", json!({ "url": url })).unwrap().data;
        let raw = data("https://raw.githubusercontent.com/o/r/refs/heads/main/a/b.md");
        assert_eq!(raw["type"], "raw");
        assert_eq!(raw["ref"], "main");
        assert_eq!(raw["path"], "a/b.md");
        assert_eq!(
            raw["links"]["blob"],
            "https://github.com/o/r/blob/main/a/b.md"
        );
        let release = data("https://github.com/o/r/releases/tag/v1.0");
        assert_eq!(
            release["links"]["zip"],
            "https://github.com/o/r/archive/refs/tags/v1.0.zip"
        );
        let commit = data("https://github.com/o/r/commit/abc123");
        assert_eq!(
            commit["links"]["patch"],
            "https://github.com/o/r/commit/abc123.patch"
        );
        let short = data("o/r");
        assert_eq!(short["type"], "repo");
        assert_eq!(short["links"]["ssh_clone"], "git@github.com:o/r.git");
        let issue = data("https://www.github.com/o/r/issues/7");
        assert_eq!(issue["type"], "issue");
        assert_eq!(issue["number"], 7);
        assert_eq!(
            issue["links"]["api_item"],
            "https://api.github.com/repos/o/r/issues/7"
        );
        let tree = data("https://github.com/o/r/tree/dev/src%20dir");
        assert_eq!(tree["path"], "src dir");
        assert_eq!(
            tree["links"]["tree"],
            "https://github.com/o/r/tree/dev/src dir"
        );
        let line = data("https://github.com/o/r/blob/main/x.rs#L5");
        assert_eq!(line["lines"], json!({ "start": 5, "end": 5 }));
        for bad in ["https://gitlab.com/o/r", "https://github.com/o"] {
            let error = run("github-url-parse", json!({ "url": bad })).unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{bad}"
            );
        }
    }
}
