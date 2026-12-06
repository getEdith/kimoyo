use std::fmt::Write as _;

use anyhow::Result;
use serde_json::json;

use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Param, choice, flag, int, text};
use crate::{aliases, examples, params};

const HTML_IN: Param = text("html", "HTML markup").pos();
const CSS_IN: Param = text("css", "CSS stylesheet").pos();

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "html-encode",
            Category::Developer,
            "Escape text as HTML entities: just the special characters, or every non-ASCII character too",
            params![
                text("text", "Text to escape").pos(),
                choice("scope", "minimal = & < > \" ', non-ascii = also every non-ASCII character", &["minimal", "non-ascii"]).default("minimal"),
                choice("style", "Entity style for non-ASCII characters", &["named", "hex", "decimal"]).default("named"),
            ],
            html_encode,
        )
        .examples(examples![
            example("Escape markup", r##"{"text":"<a href=\"x\">Café & Zoë</a>"}"##).expect("&lt;a href=&quot;x&quot;&gt;Café &amp; Zoë&lt;/a&gt;"),
            example("Named entities for accents", r##"{"text":"Café ©","scope":"non-ascii"}"##).expect("Caf&eacute; &copy;"),
            example("Hex entities for emoji", r##"{"text":"Café 😀","scope":"non-ascii","style":"hex"}"##).expect("Caf&#xE9; &#x1F600;"),
        ])
        .aliases(aliases![
            alias("html-entities", "Encode text as HTML entities"),
            alias("html-encoder", "Escape HTML special characters"),
            alias("html-escape", "Escape HTML"),
        ]),
        Tool::new(
            "html-decode",
            Category::Developer,
            "Decode HTML entities (named, decimal and hex) back to plain characters",
            params![text("text", "Text with entities like &amp;, &eacute;, &#233; or &#xE9;").pos()],
            html_decode,
        )
        .examples(examples![
            example("Named, decimal and hex", r##"{"text":"&lt;p&gt;Caf&eacute; &#233; &#xE9; &euro;"}"##).expect("<p>Café é é €"),
            example("Decode a file", r##"{"text_file":"{html}"}"##).expect("Hello & welcome"),
        ])
        .aliases(aliases![
            alias("html-entity-decoder", "Decode HTML entities"),
            alias("html-unescape", "Unescape HTML entities"),
        ]),
        Tool::new(
            "html-format",
            Category::Developer,
            "Pretty-print HTML with consistent indentation, keeping pre, textarea, script and style content intact",
            params![HTML_IN, int("indent", "Spaces per indentation level", 1, 8).default("2"), flag("tabs", "Indent with tabs")],
            html_format,
        )
        .examples(examples![
            example("Indent nested tags", r##"{"html":"<div><p>Hello <b>world</b></p><ul><li>One</li><li>Two</li></ul></div>"}"##).expect("<div>\n  <p>Hello <b>world</b></p>\n  <ul>\n    <li>One</li>"),
            example("Format a page with tabs", r##"{"html_file":"{html}","tabs":true}"##).expect("\t<head>"),
        ])
        .aliases(aliases![
            alias("html-formatter", "Format and indent HTML"),
            alias("html-beautifier", "Beautify HTML"),
        ]),
        Tool::new(
            "html-minify",
            Category::Developer,
            "Minify HTML: drop comments and collapse whitespace, keeping pre and textarea exact and minifying inline CSS",
            params![HTML_IN, flag("keep_comments", "Keep HTML comments")],
            html_minify,
        )
        .examples(examples![
            example("Collapse whitespace and inline CSS", r##"{"html":"<!-- note --><div>\n   <p>Hello   <b>world</b></p>\n<style> a { color : red ; } </style></div>"}"##).expect("<style>a{color:red}</style>"),
            example("Keep comments", r##"{"html":"<!-- keep --><p>  a  </p>","keep_comments":true}"##).expect("<!-- keep -->"),
        ])
        .aliases(aliases![alias("html-minifier", "Shrink HTML")]),
        Tool::new(
            "css-format",
            Category::Developer,
            "Pretty-print CSS one declaration per line, with strings, url() and comments kept intact",
            params![CSS_IN, int("indent", "Spaces per indentation level", 1, 8).default("2"), flag("tabs", "Indent with tabs")],
            css_format,
        )
        .examples(examples![
            example("Expand rules", r##"{"css":"a{color:red;background:url(\"a b.png\")}"}"##).expect("a {\n  color: red;\n  background: url(\"a b.png\");\n}"),
            example("Media query with 4 spaces", r##"{"css":"@media (max-width:600px){.x{margin:0 auto}}","indent":4}"##).expect("    .x {\n        margin: 0 auto;"),
        ])
        .aliases(aliases![
            alias("css-formatter", "Format CSS"),
            alias("css-beautifier", "Beautify CSS"),
        ]),
        Tool::new(
            "css-minify",
            Category::Developer,
            "Minify CSS by removing comments and whitespace, leaving strings and url() untouched",
            params![CSS_IN, flag("keep_license", "Keep /*! license */ comments")],
            css_minify,
        )
        .examples(examples![
            example("Strip comments and spaces", r##"{"css":"/* c */ a { color : red ; content: \"a  b\" }"}"##).expect("a{color:red;content:\"a  b\"}"),
            example("Keep license comments", r##"{"css":"/*! MIT */ a { color: red }","keep_license":true}"##).expect("/*! MIT */a{color:red}"),
        ])
        .aliases(aliases![alias("css-minifier", "Shrink CSS")]),
    ]
}

const LATIN1: [&str; 96] = [
    "nbsp", "iexcl", "cent", "pound", "curren", "yen", "brvbar", "sect", "uml", "copy", "ordf",
    "laquo", "not", "shy", "reg", "macr", "deg", "plusmn", "sup2", "sup3", "acute", "micro",
    "para", "middot", "cedil", "sup1", "ordm", "raquo", "frac14", "frac12", "frac34", "iquest",
    "Agrave", "Aacute", "Acirc", "Atilde", "Auml", "Aring", "AElig", "Ccedil", "Egrave", "Eacute",
    "Ecirc", "Euml", "Igrave", "Iacute", "Icirc", "Iuml", "ETH", "Ntilde", "Ograve", "Oacute",
    "Ocirc", "Otilde", "Ouml", "times", "Oslash", "Ugrave", "Uacute", "Ucirc", "Uuml", "Yacute",
    "THORN", "szlig", "agrave", "aacute", "acirc", "atilde", "auml", "aring", "aelig", "ccedil",
    "egrave", "eacute", "ecirc", "euml", "igrave", "iacute", "icirc", "iuml", "eth", "ntilde",
    "ograve", "oacute", "ocirc", "otilde", "ouml", "divide", "oslash", "ugrave", "uacute", "ucirc",
    "uuml", "yacute", "thorn", "yuml",
];

const GREEK_UPPER: [&str; 25] = [
    "Alpha", "Beta", "Gamma", "Delta", "Epsilon", "Zeta", "Eta", "Theta", "Iota", "Kappa",
    "Lambda", "Mu", "Nu", "Xi", "Omicron", "Pi", "Rho", "", "Sigma", "Tau", "Upsilon", "Phi",
    "Chi", "Psi", "Omega",
];

const GREEK_LOWER: [&str; 25] = [
    "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta", "iota", "kappa",
    "lambda", "mu", "nu", "xi", "omicron", "pi", "rho", "sigmaf", "sigma", "tau", "upsilon", "phi",
    "chi", "psi", "omega",
];

const OTHER_ENTITIES: &[(&str, u32)] = &[
    ("amp", 0x26),
    ("lt", 0x3C),
    ("gt", 0x3E),
    ("quot", 0x22),
    ("apos", 0x27),
    ("OElig", 0x152),
    ("oelig", 0x153),
    ("Scaron", 0x160),
    ("scaron", 0x161),
    ("Yuml", 0x178),
    ("fnof", 0x192),
    ("circ", 0x2C6),
    ("tilde", 0x2DC),
    ("thetasym", 0x3D1),
    ("upsih", 0x3D2),
    ("piv", 0x3D6),
    ("ensp", 0x2002),
    ("emsp", 0x2003),
    ("thinsp", 0x2009),
    ("zwnj", 0x200C),
    ("zwj", 0x200D),
    ("lrm", 0x200E),
    ("rlm", 0x200F),
    ("hyphen", 0x2010),
    ("ndash", 0x2013),
    ("mdash", 0x2014),
    ("lsquo", 0x2018),
    ("rsquo", 0x2019),
    ("sbquo", 0x201A),
    ("ldquo", 0x201C),
    ("rdquo", 0x201D),
    ("bdquo", 0x201E),
    ("dagger", 0x2020),
    ("Dagger", 0x2021),
    ("bull", 0x2022),
    ("hellip", 0x2026),
    ("permil", 0x2030),
    ("prime", 0x2032),
    ("Prime", 0x2033),
    ("lsaquo", 0x2039),
    ("rsaquo", 0x203A),
    ("oline", 0x203E),
    ("frasl", 0x2044),
    ("euro", 0x20AC),
    ("image", 0x2111),
    ("weierp", 0x2118),
    ("real", 0x211C),
    ("trade", 0x2122),
    ("alefsym", 0x2135),
    ("larr", 0x2190),
    ("uarr", 0x2191),
    ("rarr", 0x2192),
    ("darr", 0x2193),
    ("harr", 0x2194),
    ("crarr", 0x21B5),
    ("lArr", 0x21D0),
    ("uArr", 0x21D1),
    ("rArr", 0x21D2),
    ("dArr", 0x21D3),
    ("hArr", 0x21D4),
    ("forall", 0x2200),
    ("part", 0x2202),
    ("exist", 0x2203),
    ("empty", 0x2205),
    ("nabla", 0x2207),
    ("isin", 0x2208),
    ("notin", 0x2209),
    ("ni", 0x220B),
    ("prod", 0x220F),
    ("sum", 0x2211),
    ("minus", 0x2212),
    ("lowast", 0x2217),
    ("radic", 0x221A),
    ("prop", 0x221D),
    ("infin", 0x221E),
    ("ang", 0x2220),
    ("and", 0x2227),
    ("or", 0x2228),
    ("cap", 0x2229),
    ("cup", 0x222A),
    ("int", 0x222B),
    ("there4", 0x2234),
    ("sim", 0x223C),
    ("cong", 0x2245),
    ("asymp", 0x2248),
    ("ne", 0x2260),
    ("equiv", 0x2261),
    ("le", 0x2264),
    ("ge", 0x2265),
    ("sub", 0x2282),
    ("sup", 0x2283),
    ("nsub", 0x2284),
    ("sube", 0x2286),
    ("supe", 0x2287),
    ("oplus", 0x2295),
    ("otimes", 0x2297),
    ("perp", 0x22A5),
    ("sdot", 0x22C5),
    ("lceil", 0x2308),
    ("rceil", 0x2309),
    ("lfloor", 0x230A),
    ("rfloor", 0x230B),
    ("lang", 0x27E8),
    ("rang", 0x27E9),
    ("loz", 0x25CA),
    ("spades", 0x2660),
    ("clubs", 0x2663),
    ("hearts", 0x2665),
    ("diams", 0x2666),
    ("starf", 0x2605),
    ("star", 0x2606),
    ("check", 0x2713),
    ("cross", 0x2717),
    ("hookleftarrow", 0x21A9),
];

fn entity_char(name: &str) -> Option<char> {
    if let Some(index) = LATIN1.iter().position(|entry| *entry == name) {
        return char::from_u32(0xA0 + index as u32);
    }
    if let Some(index) = GREEK_UPPER
        .iter()
        .position(|entry| !entry.is_empty() && *entry == name)
    {
        return char::from_u32(0x391 + index as u32);
    }
    if let Some(index) = GREEK_LOWER.iter().position(|entry| *entry == name) {
        return char::from_u32(0x3B1 + index as u32);
    }
    OTHER_ENTITIES
        .iter()
        .find(|(entry, _)| *entry == name)
        .and_then(|(_, code)| char::from_u32(*code))
}

fn entity_name(c: char) -> Option<&'static str> {
    let code = u32::from(c);
    match code {
        0xA0..=0xFF => LATIN1.get((code - 0xA0) as usize).copied(),
        0x391..=0x3A9 => GREEK_UPPER
            .get((code - 0x391) as usize)
            .copied()
            .filter(|name| !name.is_empty()),
        0x3B1..=0x3C9 => GREEK_LOWER.get((code - 0x3B1) as usize).copied(),
        _ => OTHER_ENTITIES
            .iter()
            .find(|(_, entry)| *entry == code)
            .map(|(name, _)| *name),
    }
}

fn numeric_char(digits: &str, radix: u32) -> Option<char> {
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return None;
    }
    Some(
        u32::from_str_radix(digits, radix)
            .ok()
            .filter(|code| *code != 0)
            .and_then(char::from_u32)
            .unwrap_or('\u{FFFD}'),
    )
}

pub(super) fn decode_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(rest.get(..start).unwrap_or_default());
        let tail = rest.get(start..).unwrap_or_default();
        let end = tail
            .char_indices()
            .skip(1)
            .take(33)
            .find(|(_, c)| *c == ';' || *c == '&' || c.is_whitespace())
            .filter(|(_, c)| *c == ';')
            .map(|(index, _)| index);
        let decoded = end.and_then(|end| {
            let body = tail.get(1..end)?;
            let c = if let Some(hex) = body.strip_prefix("#x").or_else(|| body.strip_prefix("#X")) {
                numeric_char(hex, 16)
            } else if let Some(decimal) = body.strip_prefix('#') {
                numeric_char(decimal, 10)
            } else {
                entity_char(body)
            }?;
            Some((c, end + 1))
        });
        if let Some((c, used)) = decoded {
            out.push(c);
            rest = tail.get(used..).unwrap_or_default();
        } else {
            out.push('&');
            rest = tail.get(1..).unwrap_or_default();
        }
    }
    out.push_str(rest);
    out
}

pub(super) fn encode_html(text: &str, all: bool, style: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c if all && !c.is_ascii() => match (style, entity_name(c)) {
                ("named", Some(name)) => {
                    let _ = write!(out, "&{name};");
                }
                ("decimal", _) => {
                    let _ = write!(out, "&#{};", u32::from(c));
                }
                _ => {
                    let _ = write!(out, "&#x{:X};", u32::from(c));
                }
            },
            c => out.push(c),
        }
    }
    out
}

fn html_encode(args: &Args) -> Result<Output> {
    Ok(Output::text(encode_html(
        args.str("text")?,
        args.str("scope")? == "non-ascii",
        args.str("style")?,
    )))
}

fn html_decode(args: &Args) -> Result<Output> {
    Ok(Output::text(decode_html(args.str("text")?)))
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Node {
    Text(String),
    Comment(String),
    Doctype(String),
    Open {
        name: String,
        raw: String,
        self_closing: bool,
    },
    Close {
        name: String,
        raw: String,
    },
    Raw {
        open: String,
        name: String,
        body: String,
        close: String,
    },
}

const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];
const INLINE: &[&str] = &[
    "a", "abbr", "b", "bdi", "bdo", "br", "button", "cite", "code", "data", "dfn", "em", "i",
    "img", "input", "kbd", "label", "mark", "q", "s", "samp", "select", "small", "span", "strong",
    "sub", "sup", "time", "u", "var", "wbr", "del", "ins", "svg", "output", "meter", "progress",
];
const RAW: &[&str] = &["script", "style", "pre", "textarea"];

fn find_tag_end(bytes: &[u8], start: usize) -> usize {
    let mut quote: Option<u8> = None;
    let mut index = start;
    while index < bytes.len() {
        let byte = bytes[index];
        match quote {
            Some(q) if byte == q => quote = None,
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b'>' => return index + 1,
            _ => {}
        }
        index += 1;
    }
    bytes.len()
}

fn tag_name(raw: &str) -> String {
    raw.trim_start_matches('<')
        .trim_start_matches('/')
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == ':')
        .collect::<String>()
        .to_ascii_lowercase()
}

fn tokenize_html(html: &str) -> Vec<Node> {
    let bytes = html.as_bytes();
    let mut nodes = Vec::new();
    let mut index = 0;
    let mut text_start = 0;
    let slice = |from: usize, to: usize| html.get(from..to).unwrap_or_default().to_owned();
    while index < bytes.len() {
        if bytes[index] != b'<' {
            index += 1;
            continue;
        }
        let next = bytes.get(index + 1).copied().unwrap_or(b' ');
        let kind = if html
            .get(index..)
            .is_some_and(|rest| rest.starts_with("<!--"))
        {
            1
        } else if next == b'!' || next == b'?' {
            2
        } else if next == b'/' && bytes.get(index + 2).is_some_and(u8::is_ascii_alphabetic) {
            3
        } else if next.is_ascii_alphabetic() {
            4
        } else {
            0
        };
        if kind == 0 {
            index += 1;
            continue;
        }
        if text_start < index {
            nodes.push(Node::Text(slice(text_start, index)));
        }
        let end = match kind {
            1 => html
                .get(index + 4..)
                .and_then(|rest| rest.find("-->"))
                .map_or(bytes.len(), |found| index + 4 + found + 3),
            _ => find_tag_end(bytes, index + 1),
        };
        let raw = slice(index, end);
        match kind {
            1 => nodes.push(Node::Comment(raw)),
            2 => nodes.push(Node::Doctype(raw)),
            3 => nodes.push(Node::Close {
                name: tag_name(&raw),
                raw,
            }),
            _ => {
                let name = tag_name(&raw);
                let self_closing = raw.ends_with("/>") || VOID.contains(&name.as_str());
                if RAW.contains(&name.as_str()) && !raw.ends_with("/>") {
                    let lower = html.get(end..).unwrap_or_default().to_ascii_lowercase();
                    let closing = format!("</{name}");
                    let body_end = lower
                        .find(&closing)
                        .map_or(bytes.len(), |found| end + found);
                    let close_end = if body_end < bytes.len() {
                        find_tag_end(bytes, body_end + 1)
                    } else {
                        body_end
                    };
                    nodes.push(Node::Raw {
                        open: raw,
                        name,
                        body: slice(end, body_end),
                        close: slice(body_end, close_end),
                    });
                    index = close_end;
                    text_start = index;
                    continue;
                }
                nodes.push(Node::Open {
                    name,
                    raw,
                    self_closing,
                });
            }
        }
        index = end;
        text_start = index;
    }
    if text_start < bytes.len() {
        nodes.push(Node::Text(slice(text_start, bytes.len())));
    }
    nodes
}

fn collapse(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for c in text.chars() {
        if c.is_ascii_whitespace() {
            space = true;
        } else {
            if space {
                out.push(' ');
                space = false;
            }
            out.push(c);
        }
    }
    if space {
        out.push(' ');
    }
    out
}

fn clean_tag(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut quote: Option<char> = None;
    let mut space = false;
    for c in raw.chars() {
        match quote {
            Some(q) => {
                out.push(c);
                if c == q {
                    quote = None;
                }
            }
            None if c.is_ascii_whitespace() => space = true,
            None => {
                if space && !matches!(c, '>' | '=') && !out.ends_with('=') {
                    out.push(' ');
                }
                space = false;
                if c == '/'
                    && raw.ends_with("/>")
                    && out.ends_with(|last: char| last != ' ' && last != '<')
                {
                    out.push(' ');
                }
                if c == '"' || c == '\'' {
                    quote = Some(c);
                }
                out.push(c);
            }
        }
    }
    out.replace("  />", " />")
}

fn is_inline(node: &Node) -> bool {
    match node {
        Node::Text(_) => true,
        Node::Open { name, .. } | Node::Close { name, .. } => INLINE.contains(&name.as_str()),
        _ => false,
    }
}

fn indent_unit(args: &Args) -> Result<String> {
    Ok(if args.bool("tabs") {
        "\t".to_owned()
    } else {
        " ".repeat(args.usize("indent")?)
    })
}

fn inline_run(nodes: &[Node], open_index: usize, name: &str) -> Option<(String, usize)> {
    let mut content = String::new();
    for (offset, node) in nodes.iter().enumerate().skip(open_index + 1) {
        match node {
            Node::Close { name: closing, .. } if closing == name => {
                return Some((collapse(&content).trim().to_owned(), offset));
            }
            Node::Text(text) => content.push_str(&collapse(text)),
            Node::Open { raw, .. } | Node::Close { raw, .. } if is_inline(node) => {
                content.push_str(&clean_tag(raw));
            }
            _ => return None,
        }
        if content.len() > 120 {
            return None;
        }
    }
    None
}

fn html_format(args: &Args) -> Result<Output> {
    let unit = indent_unit(args)?;
    let nodes = tokenize_html(args.str("html")?);
    let mut lines: Vec<String> = Vec::new();
    let mut depth = 0usize;
    let mut buffer = String::new();
    let flush = |buffer: &mut String, lines: &mut Vec<String>, depth: usize| {
        let line = buffer.trim();
        if !line.is_empty() {
            lines.push(format!("{}{line}", unit.repeat(depth)));
        }
        buffer.clear();
    };
    let mut index = 0;
    while index < nodes.len() {
        let node = &nodes[index];
        index += 1;
        if is_inline(node) {
            match node {
                Node::Text(text) => buffer.push_str(&collapse(text)),
                Node::Open { raw, .. } | Node::Close { raw, .. } => {
                    buffer.push_str(&clean_tag(raw));
                }
                _ => {}
            }
            continue;
        }
        flush(&mut buffer, &mut lines, depth);
        let pad = unit.repeat(depth);
        match node {
            Node::Comment(text) | Node::Doctype(text) => {
                lines.push(format!("{pad}{}", text.trim()));
            }
            Node::Open {
                raw,
                self_closing,
                name,
            } => {
                if !self_closing {
                    if let Some((content, close_index)) = inline_run(&nodes, index - 1, name) {
                        if let Some(Node::Close { raw: close, .. }) = nodes.get(close_index) {
                            lines.push(format!(
                                "{pad}{}{content}{}",
                                clean_tag(raw),
                                clean_tag(close)
                            ));
                            index = close_index + 1;
                            continue;
                        }
                    }
                }
                lines.push(format!("{pad}{}", clean_tag(raw)));
                if !self_closing {
                    depth += 1;
                }
            }
            Node::Close { raw, .. } => {
                depth = depth.saturating_sub(1);
                lines.push(format!("{}{}", unit.repeat(depth), clean_tag(raw)));
            }
            Node::Raw {
                open,
                name,
                body,
                close,
            } => {
                if name == "pre" || name == "textarea" || body.trim().is_empty() {
                    let body = if body.trim().is_empty() {
                        ""
                    } else {
                        body.as_str()
                    };
                    lines.push(format!("{pad}{}{body}{}", clean_tag(open), close));
                } else {
                    lines.push(format!("{pad}{}", clean_tag(open)));
                    let inner = unit.repeat(depth + 1);
                    let body_lines: Vec<&str> = body
                        .lines()
                        .filter(|line| !line.trim().is_empty())
                        .collect();
                    let common = body_lines
                        .iter()
                        .map(|line| line.len() - line.trim_start().len())
                        .min()
                        .unwrap_or(0);
                    for line in body_lines {
                        lines.push(format!(
                            "{inner}{}",
                            line.get(common..).unwrap_or(line).trim_end()
                        ));
                    }
                    lines.push(format!("{pad}{close}"));
                }
            }
            Node::Text(_) => {}
        }
    }
    flush(&mut buffer, &mut lines, depth);
    let result = lines.join("\n");
    Ok(Output::with(
        result.clone(),
        json!({ "result": result, "lines": lines.len() }),
    ))
}

fn html_minify(args: &Args) -> Result<Output> {
    let source = args.str("html")?;
    let nodes = tokenize_html(source);
    let mut out = String::with_capacity(source.len());
    for (index, node) in nodes.iter().enumerate() {
        match node {
            Node::Text(text) => {
                let collapsed = collapse(text);
                if collapsed.trim().is_empty() {
                    let before = index.checked_sub(1).and_then(|i| nodes.get(i));
                    let after = nodes.get(index + 1);
                    if before.is_some_and(is_inline) && after.is_some_and(is_inline) {
                        out.push(' ');
                    }
                    continue;
                }
                let mut text = collapsed;
                if index == 0 || nodes.get(index - 1).is_some_and(|n| !is_inline(n)) {
                    text = text.trim_start().to_owned();
                }
                if nodes.get(index + 1).is_none_or(|n| !is_inline(n)) {
                    text = text.trim_end().to_owned();
                }
                out.push_str(&text);
            }
            Node::Comment(text) => {
                if args.bool("keep_comments") || text.starts_with("<!--[if") {
                    out.push_str(text);
                }
            }
            Node::Doctype(text) => out.push_str(&collapse(text)),
            Node::Open { raw, .. } | Node::Close { raw, .. } => out.push_str(&clean_tag(raw)),
            Node::Raw {
                open,
                name,
                body,
                close,
            } => {
                out.push_str(&clean_tag(open));
                match name.as_str() {
                    "style" => out.push_str(&minify_css(body, true)),
                    "script" => out.push_str(body.trim()),
                    _ => out.push_str(body),
                }
                out.push_str(close);
            }
        }
    }
    let saved = source.len().saturating_sub(out.len());
    Ok(Output::with(
        out.clone(),
        json!({ "result": out, "original_bytes": source.len(), "minified_bytes": out.len(), "saved_bytes": saved }),
    ))
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    Comment(String),
    Str(String),
    Space,
    Punct(char),
    Word(String),
}

fn tokenize_css(css: &str) -> Vec<Tok> {
    let chars: Vec<char> = css.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let c = chars[index];
        if c == '/' && chars.get(index + 1) == Some(&'*') {
            let mut end = index + 2;
            while end < chars.len() && !(chars[end] == '*' && chars.get(end + 1) == Some(&'/')) {
                end += 1;
            }
            let end = (end + 2).min(chars.len());
            tokens.push(Tok::Comment(chars[index..end].iter().collect()));
            index = end;
        } else if c == '"' || c == '\'' {
            let mut end = index + 1;
            while end < chars.len() && chars[end] != c {
                if chars[end] == '\\' {
                    end += 1;
                }
                end += 1;
            }
            let end = (end + 1).min(chars.len());
            tokens.push(Tok::Str(chars[index..end].iter().collect()));
            index = end;
        } else if c.is_whitespace() {
            while index < chars.len() && chars[index].is_whitespace() {
                index += 1;
            }
            tokens.push(Tok::Space);
        } else if "{};:,>()".contains(c) {
            let is_url = c == '('
                && matches!(tokens.last(), Some(Tok::Word(word)) if word.to_ascii_lowercase().ends_with("url"));
            if is_url {
                let mut look = index + 1;
                while look < chars.len() && chars[look].is_whitespace() {
                    look += 1;
                }
                if look < chars.len() && chars[look] != '"' && chars[look] != '\'' {
                    let mut end = look;
                    while end < chars.len() && chars[end] != ')' {
                        end += 1;
                    }
                    let end = (end + 1).min(chars.len());
                    let inner: String = chars[index..end].iter().collect();
                    tokens.push(Tok::Str(inner.trim().to_owned()));
                    index = end;
                    continue;
                }
            }
            tokens.push(Tok::Punct(c));
            index += 1;
        } else {
            let start = index;
            while index < chars.len()
                && !chars[index].is_whitespace()
                && !"{};:,>()\"'".contains(chars[index])
                && (chars[index] != '/' || chars.get(index + 1) != Some(&'*'))
            {
                index += 1;
            }
            tokens.push(Tok::Word(chars[start..index].iter().collect()));
        }
    }
    tokens
}

fn wants_space(out: &str) -> bool {
    !out.is_empty() && !out.ends_with(['{', '}', ';', ',', '>', '(', ':']) && !out.ends_with("*/")
}

pub(super) fn minify_css(css: &str, keep_license: bool) -> String {
    let tokens = tokenize_css(css);
    let mut out = String::with_capacity(css.len());
    let mut pending_space = false;
    for (index, token) in tokens.iter().enumerate() {
        match token {
            Tok::Space => pending_space = true,
            Tok::Comment(text) => {
                if keep_license && text.starts_with("/*!") {
                    out.push_str(text);
                }
            }
            Tok::Punct(c) => {
                if *c == ':'
                    && pending_space
                    && wants_space(&out)
                    && statement_end(&tokens, index) == Some('{')
                {
                    out.push(' ');
                }
                if *c == '}' && out.ends_with(';') {
                    out.pop();
                }
                if *c == '(' && pending_space && wants_space(&out) {
                    out.push(' ');
                }
                out.push(*c);
                pending_space = false;
            }
            Tok::Str(text) | Tok::Word(text) => {
                if pending_space && wants_space(&out) {
                    out.push(' ');
                }
                out.push_str(text);
                pending_space = false;
            }
        }
    }
    out.trim().to_owned()
}

fn statement_end(tokens: &[Tok], from: usize) -> Option<char> {
    let mut depth = 0i32;
    for token in tokens.iter().skip(from) {
        if let Tok::Punct(c) = token {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                '{' | ';' | '}' if depth <= 0 => return Some(*c),
                _ => {}
            }
        }
    }
    None
}

fn css_format(args: &Args) -> Result<Output> {
    let unit = indent_unit(args)?;
    let tokens = tokenize_css(args.str("css")?);
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    let mut depth = 0usize;
    let mut paren = 0i32;
    let mut pending_space = false;
    let mut colon_done = false;
    let push_line = |line: &mut String, lines: &mut Vec<String>, depth: usize| {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            lines.push(format!("{}{trimmed}", unit.repeat(depth)));
        }
        line.clear();
    };
    for (index, token) in tokens.iter().enumerate() {
        match token {
            Tok::Space => pending_space = !line.is_empty(),
            Tok::Comment(text) => {
                push_line(&mut line, &mut lines, depth);
                lines.push(format!("{}{}", unit.repeat(depth), text.trim()));
                pending_space = false;
            }
            Tok::Punct('{') => {
                let selector = line.trim().to_owned();
                line.clear();
                lines.push(format!(
                    "{}{}{{",
                    unit.repeat(depth),
                    if selector.is_empty() {
                        String::new()
                    } else {
                        format!("{selector} ")
                    }
                ));
                depth += 1;
                pending_space = false;
                colon_done = false;
            }
            Tok::Punct('}') => {
                if !line.trim().is_empty() && !line.trim_end().ends_with(';') {
                    line.push(';');
                }
                push_line(&mut line, &mut lines, depth);
                depth = depth.saturating_sub(1);
                lines.push(format!("{}}}", unit.repeat(depth)));
                if depth == 0 {
                    lines.push(String::new());
                }
                pending_space = false;
                colon_done = false;
            }
            Tok::Punct(';') if paren == 0 => {
                line.push(';');
                push_line(&mut line, &mut lines, depth);
                pending_space = false;
                colon_done = false;
            }
            Tok::Punct(',') if paren == 0 && statement_end(&tokens, index) == Some('{') => {
                line.push(',');
                push_line(&mut line, &mut lines, depth);
                pending_space = false;
            }
            Tok::Punct(',') => {
                line.push_str(", ");
                pending_space = false;
            }
            Tok::Punct(':')
                if paren == 0 && !colon_done && statement_end(&tokens, index) != Some('{') =>
            {
                line = line.trim_end().to_owned();
                line.push_str(": ");
                colon_done = true;
                pending_space = false;
            }
            Tok::Punct(c) => {
                if *c == '(' {
                    paren += 1;
                } else if *c == ')' {
                    paren -= 1;
                }
                if pending_space && !line.ends_with([' ', '(']) && *c != ')' {
                    line.push(' ');
                }
                line.push(*c);
                pending_space = false;
            }
            Tok::Str(text) | Tok::Word(text) => {
                if pending_space && !line.ends_with([' ', '(']) {
                    line.push(' ');
                }
                line.push_str(text);
                pending_space = false;
            }
        }
    }
    push_line(&mut line, &mut lines, depth);
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    let result = lines.join("\n");
    Ok(Output::with(
        result.clone(),
        json!({ "result": result, "lines": lines.len() }),
    ))
}

fn css_minify(args: &Args) -> Result<Output> {
    let source = args.str("css")?;
    let result = minify_css(source, args.bool("keep_license"));
    Ok(Output::with(
        result.clone(),
        json!({
            "result": result,
            "original_bytes": source.len(),
            "minified_bytes": result.len(),
            "saved_bytes": source.len().saturating_sub(result.len()),
        }),
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::{Map, Value};

    use super::*;
    use crate::spec::validate;

    fn run(name: &str, args: Value) -> Output {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map).unwrap()).unwrap()
    }

    #[test]
    fn entities_round_trip() {
        let text = "<a href=\"x\">Café & ‘quotes’ \u{2014} €5 α</a>";
        let encoded = run("html-encode", json!({ "text": text, "scope": "non-ascii" })).text;
        assert_eq!(
            encoded,
            "&lt;a href=&quot;x&quot;&gt;Caf&eacute; &amp; &lsquo;quotes&rsquo; &mdash; &euro;5 &alpha;&lt;/a&gt;"
        );
        assert_eq!(run("html-decode", json!({ "text": encoded })).text, text);
        assert_eq!(
            run(
                "html-decode",
                json!({ "text": "&#233;&#xE9;&copy; AT&T &bogus; &amp" })
            )
            .text,
            "éé© AT&T &bogus; &amp"
        );
        assert_eq!(
            run(
                "html-encode",
                json!({ "text": "é", "scope": "non-ascii", "style": "decimal" })
            )
            .text,
            "&#233;"
        );
    }

    #[test]
    fn formats_html() {
        let html = "<!DOCTYPE html><html><head><title>T</title><style>body{margin:0}</style></head><body><div class=\"a\"><p>Hello <b>world</b>!</p><br><pre>  keep\n   this</pre><!-- note --></div></body></html>";
        let out = run("html-format", json!({ "html": html })).text;
        let expected = "<!DOCTYPE html>\n<html>\n  <head>\n    <title>T</title>\n    <style>\n      body{margin:0}\n    </style>\n  </head>\n  <body>\n    <div class=\"a\">\n      <p>Hello <b>world</b>!</p>\n      <br>\n      <pre>  keep\n   this</pre>\n      <!-- note -->\n    </div>\n  </body>\n</html>";
        assert_eq!(out, expected);
    }

    #[test]
    fn minifies_html() {
        let html = "<div>\n  <!-- gone -->\n  <p class = \"x\"   id='y'>  Hello\n   <em>big</em>   world </p>\n  <pre> a\n  b </pre>\n<style>\n a { color : red ; }\n</style>\n</div>";
        let out = run("html-minify", json!({ "html": html })).text;
        assert_eq!(
            out,
            "<div><p class=\"x\" id='y'>Hello <em>big</em> world</p><pre> a\n  b </pre><style>a{color:red}</style></div>"
        );
    }

    #[test]
    fn minifies_css_safely() {
        let css = "/*! keep */\n/* drop */\na:hover , .b > .c {\n  color : red ;\n  background: url( \"a b.png\" );\n  content: \"x ; y { }\";\n  margin: calc(1px + 2px) auto;\n}\n@media (min-width: 600px) and (max-width:900px) {\n  .d :first-child { width: 10px }\n}\n";
        let out = run("css-minify", json!({ "css": css, "keep_license": true })).text;
        assert_eq!(
            out,
            "/*! keep */a:hover,.b>.c{color:red;background:url(\"a b.png\");content:\"x ; y { }\";margin:calc(1px + 2px) auto}@media (min-width:600px) and (max-width:900px){.d :first-child{width:10px}}"
        );
        let url = run(
            "css-minify",
            json!({ "css": "a { background: url(data:image/png;base64,AA//) }" }),
        )
        .text;
        assert_eq!(url, "a{background:url(data:image/png;base64,AA//)}");
    }

    #[test]
    fn formats_css() {
        let css = "a:hover,.b>.c{color:red;background:url(\"a b.png\")}@media (min-width:600px){.d{width:10px;content:\"a;b\"}}";
        let out = run("css-format", json!({ "css": css })).text;
        let expected = "a:hover,\n.b>.c {\n  color: red;\n  background: url(\"a b.png\");\n}\n\n@media (min-width:600px) {\n  .d {\n    width: 10px;\n    content: \"a;b\";\n  }\n}";
        assert_eq!(out, expected);
    }

    #[test]
    fn numeric_entities_follow_html_rules() {
        assert_eq!(
            run(
                "html-decode",
                json!({ "text": "&#0;|&#x110000;|&#55296;|&#xD800;|&#99999999999;|&#128512;|&#x1f600;" })
            )
            .text,
            "\u{FFFD}|\u{FFFD}|\u{FFFD}|\u{FFFD}|\u{FFFD}|😀|😀"
        );
        assert_eq!(
            run("html-decode", json!({ "text": "&#;&#x;&#xZZ;&#12a;" })).text,
            "&#;&#x;&#xZZ;&#12a;"
        );
        assert_eq!(
            run(
                "html-decode",
                json!({ "text": "&amp;lt; &Omega;&sigmaf;&hellip;" })
            )
            .text,
            "&lt; Ως…"
        );
    }

    #[test]
    fn encodes_every_style() {
        assert_eq!(
            run("html-encode", json!({ "text": "it's <b>" })).text,
            "it&#39;s &lt;b&gt;"
        );
        assert_eq!(
            run(
                "html-encode",
                json!({ "text": "Zoë 😀 ✓", "scope": "non-ascii" })
            )
            .text,
            "Zo&euml; &#x1F600; &check;"
        );
        assert_eq!(
            run(
                "html-encode",
                json!({ "text": "Zoë 😀", "scope": "non-ascii", "style": "decimal" })
            )
            .text,
            "Zo&#235; &#128512;"
        );
        assert_eq!(run("html-encode", json!({ "text": "Zoë" })).text, "Zoë");
    }

    #[test]
    fn html_format_keeps_raw_blocks() {
        assert_eq!(
            run(
                "html-format",
                json!({ "html": "<!-- c --><script>if (a<b) { x(); }</script><p>Zoë</p>" })
            )
            .text,
            "<!-- c -->\n<script>\n  if (a<b) { x(); }\n</script>\n<p>Zoë</p>"
        );
        assert_eq!(
            run(
                "html-format",
                json!({ "html": "<textarea>\n  raw  </textarea>" })
            )
            .text,
            "<textarea>\n  raw  </textarea>"
        );
        assert_eq!(
            run("html-format", json!({ "html": "<p>unclosed <div>x" })).text,
            "<p>\n  unclosed\n  <div>\n    x"
        );
        assert_eq!(
            run(
                "html-format",
                json!({ "html": "<ul><li>a</li></ul>", "indent": 4 })
            )
            .text,
            "<ul>\n    <li>a</li>\n</ul>"
        );
        assert_eq!(
            run(
                "html-format",
                json!({ "html": "<ul><li>a</li></ul>", "tabs": true })
            )
            .text,
            "<ul>\n\t<li>a</li>\n</ul>"
        );
    }

    #[test]
    fn html_minify_edges() {
        assert_eq!(
            run(
                "html-minify",
                json!({ "html": "<p>a\n\n   b</p>\n<pre>\n  x  y\n</pre>" })
            )
            .text,
            "<p>a b</p><pre>\n  x  y\n</pre>"
        );
        assert_eq!(
            run(
                "html-minify",
                json!({ "html": "<!-- a --><p>x</p>", "keep_comments": true })
            )
            .text,
            "<!-- a --><p>x</p>"
        );
        assert_eq!(
            run("html-minify", json!({ "html": "<p>Zoë   😀</p>" })).text,
            "<p>Zoë 😀</p>"
        );
    }

    #[test]
    fn css_edges() {
        assert_eq!(run("css-format", json!({ "css": "a{}" })).text, "a {\n}");
        assert_eq!(
            run("css-format", json!({ "css": "a{color:red}", "tabs": true })).text,
            "a {\n\tcolor: red;\n}"
        );
        assert_eq!(
            run(
                "css-format",
                json!({ "css": "/* keep */a::after{content:\"{;}\"}" })
            )
            .text,
            "/* keep */\na::after {\n  content: \"{;}\";\n}"
        );
        assert_eq!(
            run(
                "css-minify",
                json!({ "css": "@import url(\"x y.css\");  a { content: \"Zoë  😀\" }" })
            )
            .text,
            "@import url(\"x y.css\");a{content:\"Zoë  😀\"}"
        );
        assert_eq!(
            run("css-minify", json!({ "css": "/*! MIT */ a{b:c}" })).text,
            "a{b:c}"
        );
        assert_eq!(run("css-minify", json!({ "css": "/* only */" })).text, "");
    }
}
