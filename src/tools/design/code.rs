use std::fmt::Write as _;

use anyhow::Result;
use serde_json::json;

use super::render::{self, Face, GRAPHIC, Metrics, esc, num};
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, int, out, short, text};
use crate::{aliases, examples, params};

const LANGUAGES: &[&str] = &[
    "auto",
    "plain",
    "rust",
    "javascript",
    "typescript",
    "python",
    "go",
    "c",
    "cpp",
    "java",
    "kotlin",
    "swift",
    "ruby",
    "php",
    "shell",
    "sql",
    "json",
    "yaml",
    "toml",
    "html",
    "css",
];

pub fn tools() -> Vec<Tool> {
    vec![Tool::new(
        "code-to-image",
        Category::Design,
        "Turn source code into a shareable image with a window frame, syntax colors and the bundled mono font",
        params![
            text("code", "Source code").len(1, 50_000).pos(),
            choice("language", "Language for syntax colors", LANGUAGES).default("auto"),
            choice("theme", "Editor theme", &["dark", "light"]).default("dark"),
            short("title", "Window title, such as a file name").len(1, 80).optional(),
            flag("line_numbers", "Show line numbers"),
            flag("no_window", "Leave out the window frame and title bar"),
            short("background", "Backdrop color (transparent allowed)").len(1, 40).default("#6366f1"),
            short("background2", "Second backdrop color for a gradient").len(1, 40).default("#ec4899"),
            int("padding", "Backdrop padding in pixels", 0, 256).default("56"),
            int("font_size", "Font size in pixels", 8, 48).default("15"),
            int("wrap", "Wrap lines longer than this many characters", 20, 400).default("100"),
            int("scale", "Pixel density of PNG, JPG and WebP output", 1, 4).default("2"),
            choice("format", "Image format (defaults to the output extension, else png)", GRAPHIC).optional(),
            out("Output image file"),
        ],
        code_to_image,
    )
         .examples(examples![
             example("Rust snippet in a window", r##"{"code":"fn main() {\n    println!(\"hello\");\n}","language":"rust","title":"main.rs","output":"{out}/code.png"}"##).expect("lines: 3"),
             example("Light SVG with line numbers from a file", r##"{"code_file":"{toml}","theme":"light","no_window":true,"line_numbers":true,"format":"svg","output":"{out}/config.svg"}"##).expect("format: svg"),
         ])
    .writes()
    .aliases(aliases![
        alias("code-screenshot", "Make a pretty screenshot of code"),
        alias("carbon-image", "Carbon-style code image"),
    ])]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plain,
    Comment,
    Keyword,
    Str,
    Number,
    Function,
    Type,
}

struct Palette {
    window: &'static str,
    bar: &'static str,
    border: &'static str,
    title: &'static str,
    gutter: &'static str,
    plain: &'static str,
    comment: &'static str,
    keyword: &'static str,
    string: &'static str,
    number: &'static str,
    function: &'static str,
    kind: &'static str,
}

const DARK: Palette = Palette {
    window: "#1e1e2e",
    bar: "#181825",
    border: "#313244",
    title: "#a6adc8",
    gutter: "#585b70",
    plain: "#cdd6f4",
    comment: "#7f849c",
    keyword: "#cba6f7",
    string: "#a6e3a1",
    number: "#fab387",
    function: "#89b4fa",
    kind: "#f9e2af",
};

const LIGHT: Palette = Palette {
    window: "#ffffff",
    bar: "#f6f8fa",
    border: "#d0d7de",
    title: "#57606a",
    gutter: "#8c959f",
    plain: "#24292f",
    comment: "#6e7781",
    keyword: "#cf222e",
    string: "#0a3069",
    number: "#0550ae",
    function: "#8250df",
    kind: "#953800",
};

impl Palette {
    fn color(&self, kind: Kind) -> &'static str {
        match kind {
            Kind::Plain => self.plain,
            Kind::Comment => self.comment,
            Kind::Keyword => self.keyword,
            Kind::Str => self.string,
            Kind::Number => self.number,
            Kind::Function => self.function,
            Kind::Type => self.kind,
        }
    }
}

pub fn detect(code: &str) -> &'static str {
    let trimmed = code.trim_start();
    let has = |needle: &str| code.contains(needle);
    if (trimmed.starts_with('{') || trimmed.starts_with('['))
        && serde_json::from_str::<serde_json::Value>(code).is_ok()
    {
        "json"
    } else if trimmed.starts_with("#!") && (has("bash") || has("/sh")) {
        "shell"
    } else if trimmed.starts_with("<!")
        || trimmed.starts_with("<html")
        || (trimmed.starts_with('<') && has("</"))
    {
        "html"
    } else if has("fn ") && (has("let ") || has("->") || has("::") || has("!(") || has("fn main")) {
        "rust"
    } else if has("package main") || (has("func ") && has(":=")) {
        "go"
    } else if has("#include") {
        if has("std::") || has("class ") {
            "cpp"
        } else {
            "c"
        }
    } else if has("def ") && has(":") && !has(";")
        || has("import ") && !has(";") && !has("from '") && !has("{")
    {
        "python"
    } else if has("public class") || has("System.out") {
        "java"
    } else if has("interface ") && has(": ") || has(": string") || has(": number") {
        "typescript"
    } else if has("function") || has("const ") || has("=>") || has("console.") {
        "javascript"
    } else if has("<?php") {
        "php"
    } else {
        let upper = code.to_uppercase();
        if upper.contains("SELECT ") && upper.contains(" FROM ") || upper.contains("CREATE TABLE") {
            "sql"
        } else if trimmed.starts_with('[') && has(" = ") {
            "toml"
        } else if code.lines().any(|line| line.trim_start().starts_with("- ")) && has(": ") {
            "yaml"
        } else if has("{") && has(":") && has(";") && !has("(") {
            "css"
        } else if trimmed.starts_with("$ ") || has("echo ") || has("sudo ") {
            "shell"
        } else {
            "plain"
        }
    }
}

fn keywords(language: &str) -> &'static [&'static str] {
    match language {
        "rust" => &[
            "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
            "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod",
            "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super",
            "trait", "true", "type", "unsafe", "use", "where", "while",
        ],
        "javascript" | "typescript" => &[
            "async",
            "await",
            "break",
            "case",
            "catch",
            "class",
            "const",
            "continue",
            "default",
            "delete",
            "do",
            "else",
            "export",
            "extends",
            "false",
            "finally",
            "for",
            "from",
            "function",
            "if",
            "import",
            "in",
            "instanceof",
            "interface",
            "let",
            "new",
            "null",
            "of",
            "return",
            "static",
            "super",
            "switch",
            "this",
            "throw",
            "true",
            "try",
            "type",
            "typeof",
            "undefined",
            "var",
            "void",
            "while",
            "yield",
            "enum",
            "implements",
            "private",
            "public",
            "readonly",
        ],
        "python" => &[
            "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del",
            "elif", "else", "except", "False", "finally", "for", "from", "global", "if", "import",
            "in", "is", "lambda", "None", "nonlocal", "not", "or", "pass", "raise", "return",
            "True", "try", "while", "with", "yield", "self",
        ],
        "go" => &[
            "break",
            "case",
            "chan",
            "const",
            "continue",
            "default",
            "defer",
            "else",
            "fallthrough",
            "for",
            "func",
            "go",
            "goto",
            "if",
            "import",
            "interface",
            "map",
            "package",
            "range",
            "return",
            "select",
            "struct",
            "switch",
            "type",
            "var",
            "nil",
            "true",
            "false",
        ],
        "c" | "cpp" | "java" | "kotlin" | "swift" | "php" => &[
            "auto",
            "break",
            "case",
            "catch",
            "char",
            "class",
            "const",
            "continue",
            "default",
            "delete",
            "do",
            "double",
            "else",
            "enum",
            "extends",
            "extern",
            "false",
            "final",
            "float",
            "for",
            "fun",
            "func",
            "function",
            "if",
            "implements",
            "import",
            "include",
            "int",
            "interface",
            "let",
            "long",
            "namespace",
            "new",
            "null",
            "nullptr",
            "override",
            "package",
            "private",
            "protected",
            "public",
            "return",
            "self",
            "short",
            "signed",
            "sizeof",
            "static",
            "struct",
            "switch",
            "template",
            "this",
            "throw",
            "true",
            "try",
            "typedef",
            "union",
            "unsigned",
            "using",
            "val",
            "var",
            "virtual",
            "void",
            "volatile",
            "while",
            "echo",
        ],
        "ruby" => &[
            "begin", "class", "def", "do", "else", "elsif", "end", "ensure", "false", "if", "in",
            "module", "next", "nil", "require", "rescue", "return", "self", "then", "true",
            "unless", "until", "when", "while", "yield",
        ],
        "shell" => &[
            "case", "do", "done", "echo", "elif", "else", "esac", "exit", "export", "fi", "for",
            "function", "if", "in", "local", "read", "return", "then", "until", "while", "sudo",
            "cd",
        ],
        "sql" => &[
            "select", "from", "where", "and", "or", "not", "insert", "into", "values", "update",
            "set", "delete", "create", "table", "drop", "alter", "join", "left", "right", "inner",
            "outer", "on", "group", "by", "order", "having", "limit", "as", "distinct", "null",
            "is", "in", "primary", "key", "index", "union", "case", "when", "then", "else", "end",
            "count", "sum", "avg", "min", "max", "asc", "desc",
        ],
        "json" | "yaml" | "toml" => &["true", "false", "null", "yes", "no"],
        _ => &[],
    }
}

fn comment_starts(language: &str) -> (&'static [&'static str], bool) {
    match language {
        "python" | "ruby" | "shell" | "yaml" | "toml" => (&["#"], false),
        "sql" => (&["--"], true),
        "php" => (&["//", "#"], true),
        "css" => (&[], true),
        "json" | "plain" | "html" => (&[], false),
        _ => (&["//"], true),
    }
}

pub fn tokenize(code: &str, language: &str) -> Vec<(Kind, String)> {
    let chars: Vec<char> = code.chars().collect();
    let words = keywords(language);
    let case_insensitive = language == "sql";
    let (line_comments, block_comments) = comment_starts(language);
    let mut tokens: Vec<(Kind, String)> = Vec::new();
    let mut push = |kind: Kind, text: String| {
        if let Some(last) = tokens.last_mut().filter(|last| last.0 == kind) {
            last.1.push_str(&text);
        } else {
            tokens.push((kind, text));
        }
    };
    let starts_with = |index: usize, pattern: &str| {
        pattern
            .chars()
            .enumerate()
            .all(|(offset, c)| chars.get(index + offset) == Some(&c))
    };
    let mut index = 0;
    while index < chars.len() {
        let c = chars[index];
        if language == "plain" {
            push(Kind::Plain, c.to_string());
            index += 1;
            continue;
        }
        if line_comments.iter().any(|start| starts_with(index, start)) {
            let end = chars[index..]
                .iter()
                .position(|c| *c == '\n')
                .map_or(chars.len(), |offset| index + offset);
            push(Kind::Comment, chars[index..end].iter().collect());
            index = end;
            continue;
        }
        if (block_comments && starts_with(index, "/*"))
            || (language == "html" && starts_with(index, "<!--"))
        {
            let close = if language == "html" { "-->" } else { "*/" };
            let mut end = index + 2;
            while end < chars.len() && !starts_with(end, close) {
                end += 1;
            }
            end = (end + close.len()).min(chars.len());
            push(Kind::Comment, chars[index..end].iter().collect());
            index = end;
            continue;
        }
        if c == '"' || c == '\'' || c == '`' {
            if c == '\''
                && language == "rust"
                && chars.get(index + 2) != Some(&'\'')
                && chars.get(index + 1) != Some(&'\\')
            {
                push(Kind::Plain, c.to_string());
                index += 1;
                continue;
            }
            let mut end = index + 1;
            while end < chars.len() && chars[end] != c {
                if chars[end] == '\\' {
                    end += 1;
                }
                if chars.get(end) == Some(&'\n') && c != '`' && language != "python" {
                    break;
                }
                end += 1;
            }
            end = (end + 1).min(chars.len());
            push(Kind::Str, chars[index..end].iter().collect());
            index = end;
            continue;
        }
        if c.is_ascii_digit()
            && (index == 0 || !chars[index - 1].is_alphanumeric() && chars[index - 1] != '_')
        {
            let mut end = index;
            while end < chars.len()
                && (chars[end].is_ascii_alphanumeric() || chars[end] == '.' || chars[end] == '_')
            {
                end += 1;
            }
            push(Kind::Number, chars[index..end].iter().collect());
            index = end;
            continue;
        }
        if c.is_alphabetic() || c == '_' || (c == '$' && language != "shell") {
            let mut end = index + 1;
            while end < chars.len()
                && (chars[end].is_alphanumeric()
                    || chars[end] == '_'
                    || (language == "css" && chars[end] == '-'))
            {
                end += 1;
            }
            let word: String = chars[index..end].iter().collect();
            let next = chars[end..]
                .iter()
                .find(|c| !c.is_whitespace() || **c == '\n');
            let is_keyword = if case_insensitive {
                words.contains(&word.to_lowercase().as_str())
            } else {
                words.contains(&word.as_str())
            };
            let previous = index.checked_sub(1).and_then(|before| chars.get(before));
            let kind = if is_keyword || (language == "html" && matches!(previous, Some('<' | '/')))
            {
                Kind::Keyword
            } else if next == Some(&'(') || next == Some(&'!') && language == "rust" {
                Kind::Function
            } else if word.chars().next().is_some_and(char::is_uppercase) && language != "sql" {
                Kind::Type
            } else if language == "json" && next == Some(&':') {
                Kind::Function
            } else {
                Kind::Plain
            };
            push(kind, word);
            index = end;
            continue;
        }
        push(Kind::Plain, c.to_string());
        index += 1;
    }
    tokens
}

fn lines_of(tokens: &[(Kind, String)], wrap: usize) -> Vec<Vec<(Kind, String)>> {
    let mut lines: Vec<Vec<(Kind, String)>> = vec![Vec::new()];
    let mut column = 0;
    for (kind, text) in tokens {
        for c in text.chars() {
            if c == '\n' {
                lines.push(Vec::new());
                column = 0;
                continue;
            }
            if column >= wrap {
                lines.push(Vec::new());
                column = 0;
            }
            if let Some(line) = lines.last_mut() {
                match line.last_mut() {
                    Some(last) if last.0 == *kind => last.1.push(c),
                    _ => line.push((*kind, c.to_string())),
                }
            }
            column += 1;
        }
    }
    while lines.len() > 1 && lines.last().is_some_and(Vec::is_empty) {
        drop(lines.pop());
    }
    lines
}

fn code_to_image(args: &Args) -> Result<Output> {
    let raw = args
        .str("code")?
        .replace("\r\n", "\n")
        .replace('\t', "    ");
    let code = raw.trim_end();
    let mut language = args.str("language")?;
    if language == "auto" {
        language = detect(code);
    }
    let palette = if args.str("theme")? == "light" {
        &LIGHT
    } else {
        &DARK
    };
    let tokens = tokenize(code, language);
    let lines = lines_of(&tokens, args.usize("wrap")?);
    if lines.len() > 1_000 {
        return Err(render::invalid(format!(
            "{} lines is too many; the limit is 1000",
            lines.len()
        )));
    }
    let size = args.int("font_size")? as f64;
    let mono = Metrics::new(Face::Mono)?;
    let advance = mono.width("0", size);
    let line_height = (size * 1.6).round();
    let longest = lines
        .iter()
        .map(|line| {
            line.iter()
                .map(|(_, text)| text.chars().count())
                .sum::<usize>()
        })
        .max()
        .unwrap_or(0);
    let numbers = args.bool("line_numbers");
    let digits = lines.len().to_string().len();
    let gutter = if numbers {
        advance * (digits as f64 + 2.0)
    } else {
        0.0
    };
    let window = !args.bool("no_window");
    let bar = if window { (size * 2.6).round() } else { 0.0 };
    let inner_pad = (size * 1.6).round();
    let content_w = (longest.max(20) as f64 * advance).ceil();
    let window_w = (gutter + content_w + inner_pad * 2.0)
        .max(size * 22.0)
        .ceil();
    let window_h =
        bar + inner_pad * 2.0 + line_height * lines.len() as f64 - (line_height - size * 1.2);
    let padding = args.int("padding")? as f64;
    let width = (window_w + padding * 2.0).ceil() as u32;
    let height = (window_h + padding * 2.0).ceil() as u32;
    let bg = render::color(args, "background")?;
    let bg2 = render::color(args, "background2")?;
    let radius = (size * 0.75).round();
    let mut svg = render::svg_open(width, height);
    let _ = write!(
        svg,
        "<defs><linearGradient id=\"bg\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"><stop offset=\"0\" stop-color=\"{}\"/><stop offset=\"1\" stop-color=\"{}\"/></linearGradient>\
<filter id=\"shadow\" x=\"-20%\" y=\"-20%\" width=\"140%\" height=\"150%\"><feDropShadow dx=\"0\" dy=\"{}\" stdDeviation=\"{}\" flood-color=\"#000\" flood-opacity=\"0.35\"/></filter>\
<clipPath id=\"win\"><rect x=\"{p}\" y=\"{p}\" width=\"{}\" height=\"{}\" rx=\"{}\"/></clipPath></defs>",
        bg.css(),
        bg2.css(),
        num(size * 0.8),
        num(size * 1.2),
        num(window_w),
        num(window_h),
        num(radius),
        p = num(padding),
    );
    if bg.a > 0 || bg2.a > 0 {
        let _ = write!(
            svg,
            "<rect width=\"{width}\" height=\"{height}\" fill=\"url(#bg)\"/>"
        );
    }
    let shadow = if padding >= 8.0 {
        " filter=\"url(#shadow)\""
    } else {
        ""
    };
    let _ = write!(
        svg,
        "<rect x=\"{p}\" y=\"{p}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1\"{shadow}/>",
        num(window_w),
        num(window_h),
        num(radius),
        palette.window,
        palette.border,
        p = num(padding),
    );
    if window {
        let _ = write!(
            svg,
            "<g clip-path=\"url(#win)\"><rect x=\"{p}\" y=\"{p}\" width=\"{}\" height=\"{}\" fill=\"{}\"/></g>",
            num(window_w),
            num(bar),
            palette.bar,
            p = num(padding),
        );
        let dot = size * 0.42;
        for (index, color) in ["#ff5f57", "#febc2e", "#28c840"].iter().enumerate() {
            let _ = write!(
                svg,
                "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{color}\"/>",
                num(padding + inner_pad * 0.8 + dot + index as f64 * dot * 3.2),
                num(padding + bar / 2.0),
                num(dot)
            );
        }
        if let Some(title) = args.opt_str("title") {
            let title_size = size * 0.9;
            let (title_size, fitted) =
                Metrics::new(Face::Sans)?.fit(title, window_w - size * 12.0, 1, title_size, 8.0);
            if let Some(line) = fitted.first() {
                let _ = write!(
                    svg,
                    "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\" {} fill=\"{}\">{}</text>",
                    num(padding + window_w / 2.0),
                    num(padding + bar / 2.0 + title_size * 0.35),
                    Face::Sans.attrs(title_size),
                    palette.title,
                    esc(line)
                );
            }
        }
    }
    let text_x = padding + inner_pad + gutter;
    let first = padding + bar + inner_pad + size * 0.95;
    for (index, line) in lines.iter().enumerate() {
        let y = first + index as f64 * line_height;
        if numbers {
            let _ = write!(
                svg,
                "<text x=\"{}\" y=\"{}\" text-anchor=\"end\" {} fill=\"{}\">{}</text>",
                num(text_x - advance * 1.5),
                num(y),
                Face::Mono.attrs(size),
                palette.gutter,
                index + 1
            );
        }
        if line.is_empty() {
            continue;
        }
        let _ = write!(
            svg,
            "<text x=\"{}\" y=\"{}\" {} xml:space=\"preserve\">",
            num(text_x),
            num(y),
            Face::Mono.attrs(size)
        );
        for (kind, text) in line {
            let _ = write!(
                svg,
                "<tspan fill=\"{}\">{}</tspan>",
                palette.color(*kind),
                esc(text)
            );
        }
        svg.push_str("</text>");
    }
    svg.push_str("</svg>");
    let format = render::format(args, GRAPHIC, "png");
    let scale = args.uint("scale")?;
    let path = output::target(args, None, "code", "", &format);
    let (out_w, out_h) = if format == "svg" {
        (width, height)
    } else {
        (width * scale, height * scale)
    };
    render::save_graphic(&path, &svg, out_w, out_h, &format)?;
    Ok(Output::written(
        &[path],
        json!({ "language": language, "lines": lines.len(), "width": out_w, "height": out_h, "format": format }),
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::{Map, Value};

    use super::*;
    use crate::spec::validate;

    fn run(name: &str, args: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn detects_languages() {
        assert_eq!(detect("fn main() {\n    let x = 1;\n}"), "rust");
        assert_eq!(detect("def hello(name):\n    return name"), "python");
        assert_eq!(detect("{\"a\": [1, 2]}"), "json");
        assert_eq!(detect("const add = (a, b) => a + b;"), "javascript");
        assert_eq!(detect("SELECT id FROM users WHERE id = 1"), "sql");
    }

    #[test]
    fn tokenizes_rust() {
        let tokens = tokenize("let s = \"hi\"; // note\nfoo(42)", "rust");
        assert!(tokens.contains(&(Kind::Keyword, "let".to_owned())));
        assert!(tokens.contains(&(Kind::Str, "\"hi\"".to_owned())));
        assert!(tokens.contains(&(Kind::Comment, "// note".to_owned())));
        assert!(tokens.contains(&(Kind::Function, "foo".to_owned())));
        assert!(tokens.contains(&(Kind::Number, "42".to_owned())));
    }

    #[test]
    fn renders_code() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("code.png");
        let output = run(
            "code-to-image",
            json!({ "code": "fn main() {\n    println!(\"hello\");\n}\n", "title": "main.rs", "line_numbers": true, "output": out.to_string_lossy() }),
        )
        .unwrap();
        assert_eq!(output.data["language"], "rust");
        assert_eq!(output.data["lines"], 3);
        let image = image::open(&out).unwrap();
        assert_eq!(image.width(), output.data["width"].as_u64().unwrap() as u32);
        assert_eq!(image.width() % 2, 0);
    }
}
