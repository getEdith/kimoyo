use anyhow::{Context, Result};
use serde_json::{Map, Value};

use crate::registry::{Example, Tool};
use crate::spec::Kind;

pub const PLACEHOLDERS: &[(&str, &str)] = &[
    ("image", "photo.png"),
    ("photo", "photo.jpg"),
    ("alpha", "logo.png"),
    ("gif", "animation.gif"),
    ("svg", "icon.svg"),
    ("avif", "photo.avif"),
    ("pdf", "report.pdf"),
    ("pdf2", "appendix.pdf"),
    ("locked_pdf", "locked.pdf"),
    ("wav", "voice.wav"),
    ("wav2", "intro.wav"),
    ("video", "clip.mov"),
    ("broken_video", "cut-off.mp4"),
    ("h264", "clip.mp4"),
    ("hevc", "clip-hevc.mp4"),
    ("srt", "captions.srt"),
    ("csv", "data.csv"),
    ("json", "data.json"),
    ("yaml", "config.yaml"),
    ("xml", "feed.xml"),
    ("toml", "config.toml"),
    ("md", "notes.md"),
    ("html", "page.html"),
    ("rtf", "notes.rtf"),
    ("txt", "notes.txt"),
    ("zip", "archive.zip"),
    ("tar", "archive.tar.gz"),
    ("dir", "project"),
    ("font", "Geist-Regular.ttf"),
    ("docx", "letter.docx"),
    ("pptx", "slides.pptx"),
    ("xlsx", "book.xlsx"),
    ("enc", "secret.enc"),
    ("scan", "signature.png"),
    ("greenscreen", "greenscreen.png"),
    ("qr", "qr.png"),
    ("scan_pdf", "scan.pdf"),
    ("guide_pdf", "guide.pdf"),
    ("form_pdf", "form.pdf"),
    ("beat", "click.wav"),
    ("gz", "notes.txt.gz"),
    ("cert", "server.pem"),
    ("msgpack", "data.msgpack"),
    ("cbor", "data.cbor"),
    ("plist", "data.plist"),
    ("har", "session.har"),
    ("out", "out"),
];

pub fn parse(example: &Example) -> Result<Map<String, Value>> {
    let value: Value = serde_json::from_str(example.args)
        .with_context(|| format!("example \"{}\" is not valid JSON", example.title))?;
    match value {
        Value::Object(map) => Ok(map),
        _ => anyhow::bail!("example \"{}\" must be a JSON object", example.title),
    }
}

pub fn substitute(value: &Value, resolve: &dyn Fn(&str) -> String) -> Value {
    match value {
        Value::String(text) => Value::String(fill(text, resolve)),
        Value::Array(items) => {
            Value::Array(items.iter().map(|item| substitute(item, resolve)).collect())
        }
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, item)| (key.clone(), substitute(item, resolve)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn fill(text: &str, resolve: &dyn Fn(&str) -> String) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        let Some(end) = rest[start..].find('}') else {
            break;
        };
        let name = &rest[start + 1..start + end];
        if PLACEHOLDERS.iter().any(|(key, _)| *key == name) {
            out.push_str(&rest[..start]);
            out.push_str(&resolve(name));
            rest = &rest[start + end + 1..];
        } else {
            out.push_str(&rest[..=start]);
            rest = &rest[start + 1..];
        }
    }
    out.push_str(rest);
    out
}

pub fn sample_name(name: &str) -> String {
    PLACEHOLDERS
        .iter()
        .find(|(key, _)| *key == name)
        .map_or_else(|| name.to_owned(), |(_, file)| (*file).to_owned())
}

pub fn display_args(example: &Example) -> Result<Map<String, Value>> {
    let map = parse(example)?;
    let shown = substitute(&Value::Object(map), &|name| {
        if name == "out" {
            "out".to_owned()
        } else {
            sample_name(name)
        }
    });
    Ok(match shown {
        Value::Object(map) => map,
        _ => Map::new(),
    })
}

fn quote(text: &str) -> String {
    if text.chars().any(char::is_control) {
        let mut out = String::from("$'");
        for c in text.chars() {
            match c {
                '\n' => out.push_str("\\n"),
                '\t' => out.push_str("\\t"),
                '\r' => out.push_str("\\r"),
                '\\' => out.push_str("\\\\"),
                '\'' => out.push_str("\\'"),
                c if c.is_control() => out.push_str(&format!("\\x{:02x}", u32::from(c))),
                c => out.push(c),
            }
        }
        out.push('\'');
        return out;
    }
    let plain = !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:@%+=,".contains(c));
    if plain {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

pub fn cli(tool: &Tool, example: &Example) -> Result<String> {
    let args = display_args(example)?;
    let mut parts = vec!["kimoyo".to_owned(), tool.name.to_owned()];
    let mut flags = Vec::new();
    for param in tool.params {
        let Some(value) = args.get(param.name) else {
            continue;
        };
        let rendered: Vec<String> = match (param.kind, value) {
            (Kind::Bool, Value::Bool(false)) if param.default == Some("true") => {
                flags.push(format!("--{}=false", param.flag_name()));
                continue;
            }
            (Kind::Bool, Value::Bool(true)) if param.default == Some("true") => continue,
            (Kind::Bool, Value::Bool(true)) => {
                flags.push(format!("--{}", param.flag_name()));
                continue;
            }
            (Kind::Bool, _) => continue,
            (Kind::Json, other) => vec![quote(&other.to_string())],
            (_, Value::Array(items)) => items
                .iter()
                .map(|item| {
                    quote(
                        &item
                            .as_str()
                            .map_or_else(|| item.to_string(), str::to_owned),
                    )
                })
                .collect(),
            (_, Value::String(text)) => vec![quote(text)],
            (_, other) => vec![other.to_string()],
        };
        if param.positional {
            parts.extend(rendered);
        } else if param.name == "output" {
            flags.push(format!("-o {}", rendered.join(" ")));
        } else {
            flags.push(format!("--{} {}", param.flag_name(), rendered.join(" ")));
        }
    }
    for (key, value) in &args {
        if tool.param(key).is_none() {
            if let Some(param) = tool.params.iter().find(|param| param.file_key() == *key) {
                flags.push(format!(
                    "--{} {}",
                    param.file_key().replace('_', "-"),
                    quote(value.as_str().unwrap_or_default())
                ));
            }
        }
    }
    parts.extend(flags);
    Ok(parts.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::example;

    #[test]
    fn fills_known_placeholders_only() {
        let resolved = fill("{image} and {nope} to {out}/x.png", &|name| {
            format!("<{name}>")
        });
        assert_eq!(resolved, "<image> and {nope} to <out>/x.png");
    }

    #[test]
    fn quotes_control_characters_for_shells() {
        assert_eq!(quote("a\tb\nc"), "$'a\\tb\\nc'");
        assert_eq!(quote("it's"), "'it'\\''s'");
    }

    #[test]
    fn renders_cli() {
        let tool = crate::registry::find("case").unwrap().tool;
        let line = cli(
            tool,
            &example("Snake", r#"{"text":"Hello World","to":"snake"}"#),
        )
        .unwrap();
        assert_eq!(line, "kimoyo case 'Hello World' --to snake");
    }
}
