use serde_json::{Map, Number, Value};

const INDICATORS: &[char] = &[
    '-', '?', ':', ',', '[', ']', '{', '}', '#', '&', '*', '!', '|', '>', '\'', '"', '%', '@', '`',
];

const WORDS: &[&str] = &[
    "y", "n", "yes", "no", "true", "false", "on", "off", "null", "~", "<<", "=",
];

fn retyped(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    if WORDS.contains(&lower.as_str()) {
        return true;
    }
    let unsigned = lower.strip_prefix(['-', '+']).unwrap_or(&lower);
    let mut chars = unsigned.chars();
    match (chars.next(), chars.next()) {
        (Some(first), _) if first.is_ascii_digit() => true,
        (Some('.'), Some(second)) => {
            second.is_ascii_digit() || unsigned.starts_with(".inf") || unsigned.starts_with(".nan")
        }
        _ => false,
    }
}

fn printable(c: char) -> bool {
    !(c.is_control() || matches!(c, '\u{feff}' | '\u{2028}' | '\u{2029}' | '\u{85}'))
}

fn plain_safe(text: &str) -> bool {
    let Some(first) = text.chars().next() else {
        return false;
    };
    !retyped(text)
        && !INDICATORS.contains(&first)
        && !first.is_whitespace()
        && !text.ends_with(char::is_whitespace)
        && !text.ends_with(':')
        && !text.contains(": ")
        && !text.contains(" #")
        && text.chars().all(|c| printable(c) && c != '\t')
}

fn scalar_string(text: &str) -> String {
    if plain_safe(text) {
        text.to_owned()
    } else if text.chars().all(|c| printable(c) && c != '\t') {
        format!("'{}'", text.replace('\'', "''"))
    } else {
        serde_json::to_string(text).unwrap_or_else(|_| format!("'{}'", text.replace('\'', "''")))
    }
}

fn number(value: &Number) -> String {
    let text = value.to_string();
    if !value.is_f64() {
        return text;
    }
    match text.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => {
            let mantissa = if mantissa.contains('.') {
                mantissa.to_owned()
            } else {
                format!("{mantissa}.0")
            };
            let exponent = if exponent.starts_with(['-', '+']) {
                exponent.to_owned()
            } else {
                format!("+{exponent}")
            };
            format!("{mantissa}e{exponent}")
        }
        None if text.contains('.') => text,
        None => format!("{text}.0"),
    }
}

fn block_lines(text: &str) -> Option<(&'static str, Vec<&str>)> {
    if !text.contains('\n')
        || text.starts_with([' ', '\t', '\n'])
        || text.ends_with('\n')
        || !text
            .chars()
            .all(|c| c == '\n' || (printable(c) && c != '\r'))
    {
        return None;
    }
    Some(("|-", text.split('\n').collect()))
}

fn pad(out: &mut String, indent: usize) {
    out.extend(std::iter::repeat_n(' ', indent));
}

fn write_block(out: &mut String, indicator: &str, lines: &[&str], indent: usize) {
    out.push_str(indicator);
    out.push('\n');
    for line in lines {
        if !line.is_empty() {
            pad(out, indent);
            out.push_str(line);
        }
        out.push('\n');
    }
}

fn inline_scalar(value: &Value) -> Option<String> {
    Some(match value {
        Value::Null => "null".to_owned(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number_value) => number(number_value),
        Value::String(text) => scalar_string(text),
        Value::Array(items) if items.is_empty() => "[]".to_owned(),
        Value::Object(map) if map.is_empty() => "{}".to_owned(),
        _ => return None,
    })
}

fn mapping(out: &mut String, map: &Map<String, Value>, indent: usize, inline_first: bool) {
    for (index, (key, value)) in map.iter().enumerate() {
        if index > 0 || !inline_first {
            pad(out, indent);
        }
        out.push_str(&scalar_string(key));
        out.push(':');
        match value {
            Value::Object(child) if !child.is_empty() => {
                out.push('\n');
                mapping(out, child, indent + 2, false);
            }
            Value::Array(items) if !items.is_empty() => {
                out.push('\n');
                sequence(out, items, indent, false);
            }
            Value::String(text) if block_lines(text).is_some() => {
                if let Some((indicator, lines)) = block_lines(text) {
                    out.push(' ');
                    write_block(out, indicator, &lines, indent + 2);
                }
            }
            other => {
                out.push(' ');
                out.push_str(&inline_scalar(other).unwrap_or_default());
                out.push('\n');
            }
        }
    }
}

fn sequence(out: &mut String, items: &[Value], indent: usize, inline_first: bool) {
    for (index, item) in items.iter().enumerate() {
        if index > 0 || !inline_first {
            pad(out, indent);
        }
        out.push_str("- ");
        match item {
            Value::Object(child) if !child.is_empty() => mapping(out, child, indent + 2, true),
            Value::Array(inner) if !inner.is_empty() => sequence(out, inner, indent + 2, true),
            Value::String(text) if block_lines(text).is_some() => {
                if let Some((indicator, lines)) = block_lines(text) {
                    write_block(out, indicator, &lines, indent + 2);
                }
            }
            other => {
                out.push_str(&inline_scalar(other).unwrap_or_default());
                out.push('\n');
            }
        }
    }
}

pub fn to_yaml(value: &Value) -> String {
    let mut out = String::new();
    match value {
        Value::Object(map) if !map.is_empty() => mapping(&mut out, map, 0, false),
        Value::Array(items) if !items.is_empty() => sequence(&mut out, items, 0, false),
        Value::String(text) if block_lines(text).is_some() => {
            if let Some((indicator, lines)) = block_lines(text) {
                write_block(&mut out, indicator, &lines, 2);
            }
        }
        other => out.push_str(&inline_scalar(other).unwrap_or_default()),
    }
    out.trim_end_matches('\n').to_owned()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn quotes_strings_that_yaml_would_retype() {
        let value = json!({
            "joined": "2024-01-03",
            "at": "2024-01-03T10:00:00Z",
            "a": "yes",
            "b": "on",
            "c": "No",
            "d": "123",
            "e": "1:20",
            "f": "0755",
            "g": ".inf",
            "h": "~",
            "i": "null",
            "y": "plain words",
            "k": "it's",
            "l": "",
            "m": "a: b",
            "n": "tab\there",
            "o": "-x",
            "p": "+1",
        });
        let yaml = to_yaml(&value);
        assert_eq!(
            yaml,
            "joined: '2024-01-03'\nat: '2024-01-03T10:00:00Z'\na: 'yes'\nb: 'on'\nc: 'No'\nd: '123'\ne: '1:20'\nf: '0755'\ng: '.inf'\nh: '~'\ni: 'null'\n'y': plain words\nk: it's\nl: ''\nm: 'a: b'\n'n': \"tab\\there\"\no: '-x'\np: '+1'"
        );
        let back: Value = yaml_serde::from_str(&yaml).unwrap();
        assert_eq!(back, value);
    }

    #[test]
    fn writes_nested_blocks_like_libyaml() {
        let value = json!({
            "a": { "b": [1, { "c": "x\ny", "d": [] }, [2, 3]], "e": {} },
            "f": null,
            "g": true,
            "h": 1.5,
            "big": 1e300,
            "text": "line one\nline two\n",
        });
        let yaml = to_yaml(&value);
        assert_eq!(
            yaml,
            "a:\n  b:\n  - 1\n  - c: |-\n      x\n      y\n    d: []\n  - - 2\n    - 3\n  e: {}\nf: null\ng: true\nh: 1.5\nbig: 1.0e+300\ntext: \"line one\\nline two\\n\""
        );
        let back: Value = yaml_serde::from_str(&yaml).unwrap();
        assert_eq!(back, value);
        assert_eq!(to_yaml(&json!([])), "[]");
        assert_eq!(to_yaml(&json!("2024-01-03")), "'2024-01-03'");
    }
}
