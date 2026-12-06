use std::io::{self, Read as _, Write as _};

use anyhow::{Context, Result};
use serde_json::{Value, json};

use super::{RawMode, require_terminal};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, int};
use crate::{aliases, examples, params};

const KEEP: usize = 500;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "keyboard-test",
            Category::Developer,
            "Show every key press with its name, modifiers and the raw bytes the terminal sends, until Esc or Ctrl+C",
            params![int("max_keys", "Stop on its own after this many key presses", 1, 10_000).default("10000")],
            keyboard_test,
        )
        .terminal()
        .aliases(aliases![
            alias("keyboard-tester", "Test which keys and shortcuts reach the terminal"),
            alias("key-codes", "See the escape codes your keys send"),
        ])
        .examples(examples![
            example("Test keys until Esc", r##"{}"##),
            example("Stop after ten keys", r##"{"max_keys":10}"##),
        ]),
    ]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Press {
    pub key: String,
    pub code: String,
    pub modifiers: Vec<&'static str>,
    pub bytes: Vec<u8>,
}

impl Press {
    fn new(
        key: impl Into<String>,
        code: impl Into<String>,
        modifiers: Vec<&'static str>,
        bytes: &[u8],
    ) -> Self {
        Self {
            key: key.into(),
            code: code.into(),
            modifiers,
            bytes: bytes.to_vec(),
        }
    }

    fn quits(&self) -> bool {
        self.bytes == [0x1b] || self.bytes == [0x03]
    }

    fn label(&self) -> String {
        let mut parts: Vec<String> = self
            .modifiers
            .iter()
            .map(|name| {
                let mut chars = name.chars();
                chars.next().map_or_else(String::new, |first| {
                    first.to_ascii_uppercase().to_string() + chars.as_str()
                })
            })
            .collect();
        parts.push(self.key.clone());
        parts.join("+")
    }

    fn to_json(&self) -> Value {
        json!({
            "key": self.key,
            "code": self.code,
            "modifiers": self.modifiers,
            "bytes": hex(&self.bytes),
            "escaped": escaped(&self.bytes),
        })
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn escaped(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.utf8_chunks() {
        for c in chunk.valid().chars() {
            match c {
                '\x1b' => out.push_str("\\e"),
                '\\' => out.push_str("\\\\"),
                c if (c as u32) < 0x20 || c == '\x7f' => {
                    out.push_str(&format!("\\x{:02x}", c as u32));
                }
                c => out.push(c),
            }
        }
        for byte in chunk.invalid() {
            out.push_str(&format!("\\x{byte:02x}"));
        }
    }
    out
}

fn modifier_names(param: u32) -> Vec<&'static str> {
    let bits = param.saturating_sub(1);
    let names = [
        (1, "shift"),
        (2, "alt"),
        (4, "ctrl"),
        (8, "super"),
        (16, "hyper"),
        (32, "meta"),
    ];
    names
        .iter()
        .filter(|(bit, _)| bits & bit != 0)
        .map(|(_, name)| *name)
        .collect()
}

fn letter_key(final_byte: u8) -> Option<&'static str> {
    Some(match final_byte {
        b'A' => "Up",
        b'B' => "Down",
        b'C' => "Right",
        b'D' => "Left",
        b'H' => "Home",
        b'F' => "End",
        b'E' => "Begin",
        b'P' => "F1",
        b'Q' => "F2",
        b'R' => "F3",
        b'S' => "F4",
        _ => return None,
    })
}

fn tilde_key(number: u32) -> Option<&'static str> {
    Some(match number {
        1 | 7 => "Home",
        2 => "Insert",
        3 => "Delete",
        4 | 8 => "End",
        5 => "PageUp",
        6 => "PageDown",
        11 => "F1",
        12 => "F2",
        13 => "F3",
        14 => "F4",
        15 => "F5",
        17 => "F6",
        18 => "F7",
        19 => "F8",
        20 => "F9",
        21 => "F10",
        23 => "F11",
        24 => "F12",
        25 => "F13",
        26 => "F14",
        28 => "F15",
        29 => "F16",
        31 => "F17",
        32 => "F18",
        33 => "F19",
        34 => "F20",
        200 => "PasteStart",
        201 => "PasteEnd",
        _ => return None,
    })
}

fn codepoint_key(value: u32) -> String {
    match value {
        9 => "Tab".to_owned(),
        13 => "Enter".to_owned(),
        27 => "Esc".to_owned(),
        32 => "Space".to_owned(),
        127 => "Backspace".to_owned(),
        other => char::from_u32(other).map_or_else(|| format!("U+{other:04X}"), |c| c.to_string()),
    }
}

fn control_key(byte: u8) -> (String, Vec<&'static str>) {
    match byte {
        0x00 => ("Space".to_owned(), vec!["ctrl"]),
        0x08 => ("Backspace".to_owned(), vec!["ctrl"]),
        0x09 => ("Tab".to_owned(), Vec::new()),
        0x0a | 0x0d => ("Enter".to_owned(), Vec::new()),
        0x1b => ("Esc".to_owned(), Vec::new()),
        0x7f => ("Backspace".to_owned(), Vec::new()),
        0x01..=0x1a => (char::from(byte + b'a' - 1).to_string(), vec!["ctrl"]),
        0x1c => ("\\".to_owned(), vec!["ctrl"]),
        0x1d => ("]".to_owned(), vec!["ctrl"]),
        0x1e => ("^".to_owned(), vec!["ctrl"]),
        _ => ("_".to_owned(), vec!["ctrl"]),
    }
}

fn csi(bytes: &[u8], params: &str, final_byte: u8) -> Press {
    let numbers: Vec<u32> = params
        .split(';')
        .map(|part| {
            part.split(':')
                .next()
                .unwrap_or_default()
                .parse()
                .unwrap_or(0)
        })
        .collect();
    let first = numbers.first().copied().unwrap_or(0);
    let modifiers = modifier_names(numbers.get(1).copied().unwrap_or(1));
    let code = format!("CSI {params}{}", char::from(final_byte));
    match final_byte {
        b'~' => match tilde_key(first) {
            Some(name) => Press::new(name, code, modifiers, bytes),
            None => Press::new(format!("Key {first}"), code, modifiers, bytes),
        },
        b'u' => Press::new(codepoint_key(first), code, modifiers, bytes),
        b'Z' => Press::new("Tab", code, vec!["shift"], bytes),
        b'I' => Press::new("FocusIn", code, Vec::new(), bytes),
        b'O' => Press::new("FocusOut", code, Vec::new(), bytes),
        other => match letter_key(other) {
            Some(name) => Press::new(name, code, modifiers, bytes),
            None => Press::new("Unknown", code, modifiers, bytes),
        },
    }
}

fn utf8_len(first: u8) -> usize {
    match first {
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf7 => 4,
        _ => 1,
    }
}

fn one(input: &[u8]) -> (Press, usize) {
    let Some(&first) = input.first() else {
        return (Press::new("Nothing", "", Vec::new(), &[]), 0);
    };
    if first == 0x1b {
        match input.get(1) {
            None => return (Press::new("Esc", "ESC", Vec::new(), &input[..1]), 1),
            Some(b'[') => {
                let body = &input[2..];
                if let Some(end) = body.iter().position(|byte| (0x40..=0x7e).contains(byte)) {
                    let params = String::from_utf8_lossy(&body[..end]).into_owned();
                    let used = 2 + end + 1;
                    return (csi(&input[..used], &params, body[end]), used);
                }
                return (Press::new("[", "ESC [", vec!["alt"], &input[..2]), 2);
            }
            Some(b'O') if input.len() >= 3 => {
                let used = 3;
                let code = format!("SS3 {}", char::from(input[2]));
                let key = letter_key(input[2]).unwrap_or("Unknown");
                return (Press::new(key, code, Vec::new(), &input[..used]), used);
            }
            Some(_) => {
                let (inner, used) = one(&input[1..]);
                let mut modifiers = vec!["alt"];
                modifiers.extend(inner.modifiers.iter().filter(|name| **name != "alt"));
                let code = format!("ESC {}", inner.code);
                return (
                    Press::new(inner.key, code, modifiers, &input[..=used]),
                    used + 1,
                );
            }
        }
    }
    if first < 0x20 || first == 0x7f {
        let (key, modifiers) = control_key(first);
        return (
            Press::new(key, format!("0x{first:02x}"), modifiers, &input[..1]),
            1,
        );
    }
    let length = utf8_len(first).min(input.len());
    let text = String::from_utf8_lossy(&input[..length]).into_owned();
    let modifiers = if text.len() == 1 && first.is_ascii_uppercase() {
        vec!["shift"]
    } else {
        Vec::new()
    };
    let key = if text == " " {
        "Space".to_owned()
    } else {
        text.clone()
    };
    let code = text
        .chars()
        .next()
        .map_or_else(String::new, |c| format!("U+{:04X}", c as u32));
    (Press::new(key, code, modifiers, &input[..length]), length)
}

pub fn decode(input: &[u8]) -> Vec<Press> {
    let mut presses = Vec::new();
    let mut rest = input;
    while !rest.is_empty() {
        let (press, used) = one(rest);
        if used == 0 {
            break;
        }
        presses.push(press);
        rest = &rest[used..];
    }
    presses
}

fn show(out: &mut impl io::Write, press: &Press) -> io::Result<()> {
    let modifiers = if press.modifiers.is_empty() {
        "none".to_owned()
    } else {
        press.modifiers.join("+")
    };
    write!(
        out,
        "\x1b[1m{:<18}\x1b[0m key {:<10} modifiers {:<14} code {:<14} bytes {}  \x1b[2m{}\x1b[0m\r\n",
        press.label(),
        press.key,
        modifiers,
        press.code,
        hex(&press.bytes),
        escaped(&press.bytes)
    )?;
    out.flush()
}

fn keyboard_test(args: &Args) -> Result<Output> {
    require_terminal("keyboard-test", true)?;
    let limit = args.usize("max_keys")?;
    let mut presses: Vec<Press> = Vec::new();
    let mut count = 0usize;
    {
        let _raw = RawMode::enter(false)?;
        let mut out = io::stdout().lock();
        write!(
            out,
            "Press keys to see what the terminal sends. Esc or Ctrl+C quits.\r\n\r\n"
        )?;
        out.flush()?;
        let mut stdin = io::stdin().lock();
        let mut buffer = [0u8; 256];
        'reading: while count < limit {
            let read = stdin
                .read(&mut buffer)
                .context("failed to read the keyboard")?;
            if read == 0 {
                break;
            }
            for press in decode(&buffer[..read]) {
                if press.quits() {
                    break 'reading;
                }
                show(&mut out, &press)?;
                count += 1;
                presses.push(press);
                if presses.len() > KEEP {
                    presses.remove(0);
                }
                if count >= limit {
                    break 'reading;
                }
            }
        }
    }
    let summary: Vec<String> = presses.iter().map(Press::label).collect();
    let mut text = format!("Captured {count} key presses");
    if !summary.is_empty() {
        text.push_str(": ");
        text.push_str(&summary.join(" "));
    }
    Ok(Output::with(
        text,
        json!({ "count": count, "keys": presses.iter().map(Press::to_json).collect::<Vec<_>>() }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn single(bytes: &[u8]) -> Press {
        let presses = decode(bytes);
        assert_eq!(presses.len(), 1, "{presses:?}");
        presses.into_iter().next().unwrap()
    }

    #[test]
    fn decodes_common_sequences() {
        assert_eq!(single(b"a").key, "a");
        assert_eq!(single(b"A").modifiers, vec!["shift"]);
        assert_eq!(single(b"\x1b[A").key, "Up");
        let ctrl_right = single(b"\x1b[1;5C");
        assert_eq!(
            (ctrl_right.key.as_str(), ctrl_right.modifiers.clone()),
            ("Right", vec!["ctrl"])
        );
        assert_eq!(ctrl_right.label(), "Ctrl+Right");
        assert_eq!(single(b"\x1b[3~").key, "Delete");
        assert_eq!(single(b"\x1b[15;2~").label(), "Shift+F5");
        assert_eq!(single(b"\x1bOP").key, "F1");
        assert_eq!(single(b"\x1b[Z").label(), "Shift+Tab");
        assert_eq!(single(b"\x1bx").label(), "Alt+x");
        assert_eq!(single(b"\x03").label(), "Ctrl+c");
        assert_eq!(single(b"\r").key, "Enter");
        assert_eq!(single(b"\x7f").key, "Backspace");
        assert_eq!(single(b"\x1b[97;5u").label(), "Ctrl+a");
        assert_eq!(single("é".as_bytes()).code, "U+00E9");
        assert!(single(b"\x1b").quits());
        assert!(single(b"\x03").quits());
        assert_eq!(decode(b"ab\x1b[B").len(), 3);
        assert_eq!(escaped(b"\x1b[1;5C"), "\\e[1;5C");
        assert_eq!(hex(b"\x1b[A"), "1b 5b 41");
    }
}
