use std::fmt::Write as _;

use anyhow::Result;
use heck::ToTitleCase as _;
use serde_json::json;
use unicode_general_category::{GeneralCategory, get_general_category};
use unicode_segmentation::UnicodeSegmentation as _;

use super::invalid;
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, short, text};
use crate::{aliases, examples, params};

const DIRECTIONS: &[&str] = &["auto", "encode", "decode"];

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "text-codes",
            Category::Developer,
            "Convert text to binary, octal, decimal (ASCII) or hex codes and back",
            params![
                text("text", "Text to encode, or codes to decode").pos().len(1, 1_000_000),
                choice("format", "Number format of each code", &["binary", "octal", "decimal", "hex"]).default("binary"),
                choice("direction", "encode text, decode codes, or auto-detect", DIRECTIONS).default("auto"),
                choice("unit", "Encode UTF-8 bytes or Unicode code points", &["bytes", "codepoints"]).default("bytes"),
                short("separator", "Between codes when encoding").len(0, 10).default(" "),
            ],
            text_codes,
        )
        .examples(examples![
            example("Text to binary", r##"{"text":"Hi"}"##).expect("01001000 01101001"),
            example("Hex bytes back to text", r##"{"text":"C3 A9","format":"hex","direction":"decode"}"##).expect("é"),
            example("Decimal code points", r##"{"text":"Hé","format":"decimal","unit":"codepoints"}"##).expect("72 233"),
        ])
        .aliases(aliases![
            alias("binary-converter", "Text to binary and back").preset(&[("format", "binary")]),
            alias("text-to-binary", "Text to binary").preset(&[("format", "binary"), ("direction", "encode")]),
            alias("binary-to-text", "Binary to text").preset(&[("format", "binary"), ("direction", "decode")]),
            alias("ascii-converter", "Text to ASCII codes and back").preset(&[("format", "decimal"), ("unit", "codepoints")]),
            alias("text-to-ascii", "Text to decimal ASCII codes").preset(&[("format", "decimal"), ("unit", "codepoints"), ("direction", "encode")]),
            alias("octal-converter", "Text to octal and back").preset(&[("format", "octal")]),
        ]),
        Tool::new(
            "unicode-escape",
            Category::Developer,
            "Escape text as \\u sequences (JS, ES6, Python, Rust, CSS, HTML) or decode any of those escapes",
            params![
                text("text", "Text to escape, or escapes to decode").pos().len(1, 1_000_000),
                choice("direction", "escape, unescape, or auto-detect", &["auto", "escape", "unescape"]).default("auto"),
                choice("style", "Escape syntax", &["js", "es6", "python", "rust", "css", "html-hex", "html-dec"]).default("js"),
                choice("scope", "Which characters to escape", &["non-ascii", "all"]).default("non-ascii"),
            ],
            unicode_escape,
        )
        .examples(examples![
            example("Escape for JavaScript", r##"{"text":"é😀"}"##).expect("\\u00E9\\uD83D\\uDE00"),
            example("Rust escapes", r##"{"text":"Zoë 👍","style":"rust"}"##).expect("Zo\\u{EB} \\u{1F44D}"),
            example("Decode mixed escapes", r##"{"text":"\\u00e9\\u{1F44D} &#x41;&#66;"}"##).expect("é👍 AB"),
        ])
        .aliases(aliases![
            alias("unicode-converter", "Text to \\u escapes and back"),
            alias("unicode-unescape", "Decode \\u escapes").preset(&[("direction", "unescape")]),
        ]),
        Tool::new(
            "code-points",
            Category::Developer,
            "List the Unicode code points of text (U+1F600, 0x41 or 65), or build text from code points",
            params![
                text("text", "Text, or code points separated by spaces or commas").pos().len(1, 1_000_000),
                choice("direction", "encode text, decode code points, or auto-detect", DIRECTIONS).default("auto"),
                choice("format", "Notation for code points", &["unicode", "hex", "decimal"]).default("unicode"),
            ],
            code_points,
        )
        .examples(examples![
            example("List code points", r##"{"text":"A😀"}"##).expect("U+0041 U+1F600"),
            example("Hex notation", r##"{"text":"Zoë","format":"hex"}"##).expect("0x5A 0x6F 0xEB"),
            example("Build text from decimals", r##"{"text":"72, 105","format":"decimal"}"##).expect("Hi"),
        ])
        .aliases(aliases![alias("code-point-converter", "Code points to text and back")]),
        Tool::new(
            "unicode-inspect",
            Category::Developer,
            "Show every character's code point, name, category, UTF-8 bytes and UTF-16 units",
            params![text("text", "Text to inspect").pos().len(1, 10_000)],
            unicode_inspect,
        )
        .examples(examples![
            example("Inspect an emoji and an accent", r##"{"text":"é😀"}"##).expect("GRINNING FACE"),
            example("Find invisible characters", r##"{"text":"a\u200bb"}"##).expect("ZERO WIDTH SPACE"),
        ])
        .aliases(aliases![
            alias("unicode-inspector", "Inspect characters in text"),
            alias("character-info", "Name and code point of characters"),
        ]),
        Tool::new(
            "ascii-table",
            Category::Developer,
            "ASCII table with decimal, hex, octal, binary, character and control-code names",
            params![
                choice("range", "Which characters", &["all", "printable", "control", "extended"]).default("all"),
                short("query", "Only rows whose character, code or name contains this").len(1, 50).optional(),
            ],
            ascii_table,
        )
        .examples(examples![
            example("Printable characters", r##"{"range":"printable"}"##).expect("Tilde"),
            example("Search by name", r##"{"query":"escape"}"##).expect("Escape"),
            example("Control codes only", r##"{"range":"control"}"##).expect("\"count\":33"),
        ])
        .aliases(aliases![alias("ascii-chart", "ASCII character chart")]),
    ]
}

fn radix(format: &str) -> u32 {
    match format {
        "binary" => 2,
        "octal" => 8,
        "hex" => 16,
        _ => 10,
    }
}

fn looks_encoded(text: &str, base: u32) -> bool {
    let mut any = false;
    for c in text.chars() {
        if c.is_whitespace() || c == ',' {
            continue;
        }
        if !c.is_digit(base) {
            return false;
        }
        any = true;
    }
    any
}

fn tokens(text: &str, base: u32) -> Vec<String> {
    let parts: Vec<String> = text
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|part| !part.is_empty())
        .map(|part| {
            part.trim_start_matches("0b")
                .trim_start_matches("0o")
                .trim_start_matches("0x")
                .to_owned()
        })
        .collect();
    if base == 2 && parts.len() == 1 {
        if let Some(only) = parts
            .first()
            .filter(|only| only.len() > 8 && only.len() % 8 == 0)
        {
            return only
                .as_bytes()
                .chunks(8)
                .map(|chunk| String::from_utf8_lossy(chunk).into_owned())
                .collect();
        }
    }
    parts
}

fn text_codes(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let format = args.str("format")?;
    let base = radix(format);
    let codepoints = args.str("unit")? == "codepoints";
    let decode = match args.str("direction")? {
        "encode" => false,
        "decode" => true,
        _ => looks_encoded(text, base),
    };
    if decode {
        let mut values = Vec::new();
        for token in tokens(text, base) {
            let value = u32::from_str_radix(&token, base)
                .map_err(|_| invalid(format!("`{token}` is not a {format} number")))?;
            values.push(value);
        }
        let all_bytes = values.iter().all(|value| *value <= 255);
        let result = if codepoints || !all_bytes {
            values
                .iter()
                .map(|value| {
                    char::from_u32(*value)
                        .ok_or_else(|| invalid(format!("{value} is not a Unicode code point")))
                })
                .collect::<Result<String>>()?
        } else {
            let bytes: Vec<u8> = values.iter().map(|value| *value as u8).collect();
            String::from_utf8_lossy(&bytes).into_owned()
        };
        return Ok(Output::with(
            result.clone(),
            json!({ "direction": "decode", "result": result, "count": values.len() }),
        ));
    }
    let width = match base {
        2 => 8,
        8 => 3,
        16 => 2,
        _ => 0,
    };
    let values: Vec<u32> = if codepoints {
        text.chars().map(u32::from).collect()
    } else {
        text.bytes().map(u32::from).collect()
    };
    let codes: Vec<String> = values
        .iter()
        .map(|value| {
            let digits = match base {
                2 => format!("{value:b}"),
                8 => format!("{value:o}"),
                16 => format!("{value:02X}"),
                _ => value.to_string(),
            };
            if digits.len() < width {
                format!("{}{digits}", "0".repeat(width - digits.len()))
            } else {
                digits
            }
        })
        .collect();
    let result = codes.join(args.str("separator")?);
    Ok(Output::with(
        result.clone(),
        json!({ "direction": "encode", "result": result, "count": codes.len() }),
    ))
}

fn escape_char(c: char, style: &str) -> String {
    let code = u32::from(c);
    match style {
        "es6" | "rust" => format!("\\u{{{code:X}}}"),
        "python" if code > 0xFFFF => format!("\\U{code:08X}"),
        "python" => format!("\\u{code:04X}"),
        "css" => format!("\\{code:X} "),
        "html-hex" => format!("&#x{code:X};"),
        "html-dec" => format!("&#{code};"),
        _ => {
            let mut units = [0u16; 2];
            c.encode_utf16(&mut units)
                .iter()
                .fold(String::new(), |mut out, unit| {
                    let _ = write!(out, "\\u{unit:04X}");
                    out
                })
        }
    }
}

fn read_hex(chars: &[char], start: usize, max: usize) -> (Option<u32>, usize) {
    let digits: String = chars
        .iter()
        .skip(start)
        .take(max)
        .take_while(|c| c.is_ascii_hexdigit())
        .collect();
    (u32::from_str_radix(&digits, 16).ok(), digits.len())
}

pub(super) fn unescape(text: &str, css: bool) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    let mut pending_high: Option<u32> = None;
    while index < chars.len() {
        let c = chars[index];
        let next = chars.get(index + 1).copied();
        let mut push_code = |code: u32, out: &mut String| {
            if (0xD800..0xDC00).contains(&code) {
                pending_high = Some(code);
                return;
            }
            if (0xDC00..0xE000).contains(&code) {
                if let Some(high) = pending_high.take() {
                    let combined = 0x10000 + ((high - 0xD800) << 10) + (code - 0xDC00);
                    out.push(char::from_u32(combined).unwrap_or('\u{FFFD}'));
                    return;
                }
            }
            if pending_high.take().is_some() {
                out.push('\u{FFFD}');
            }
            out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
        };
        if c == '\\' {
            match next {
                Some('u') if chars.get(index + 2) == Some(&'{') => {
                    let (code, len) = read_hex(&chars, index + 3, 6);
                    if let (Some(code), Some('}')) = (code, chars.get(index + 3 + len)) {
                        push_code(code, &mut out);
                        index += 4 + len;
                        continue;
                    }
                }
                Some('u') => {
                    let (code, len) = read_hex(&chars, index + 2, 4);
                    if let (Some(code), 4) = (code, len) {
                        push_code(code, &mut out);
                        index += 6;
                        continue;
                    }
                }
                Some('U') => {
                    let (code, len) = read_hex(&chars, index + 2, 8);
                    if let (Some(code), 8) = (code, len) {
                        push_code(code, &mut out);
                        index += 10;
                        continue;
                    }
                }
                Some('x') => {
                    let (code, len) = read_hex(&chars, index + 2, 2);
                    if let (Some(code), 2) = (code, len) {
                        push_code(code, &mut out);
                        index += 4;
                        continue;
                    }
                }
                Some(hex) if css && hex.is_ascii_hexdigit() => {
                    let (code, len) = read_hex(&chars, index + 1, 6);
                    if let Some(code) = code {
                        push_code(code, &mut out);
                        index += 1 + len;
                        if chars.get(index).is_some_and(|c| *c == ' ') {
                            index += 1;
                        }
                        continue;
                    }
                }
                Some(simple @ ('n' | 't' | 'r' | '0' | '\\' | '"' | '\'' | '/' | 'b' | 'f'))
                    if !css =>
                {
                    let decoded = match simple {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        '0' => '\0',
                        'b' => '\u{8}',
                        'f' => '\u{c}',
                        other => other,
                    };
                    push_code(u32::from(decoded), &mut out);
                    index += 2;
                    continue;
                }
                _ => {}
            }
        }
        if c == '&' && next == Some('#') {
            let hex = matches!(chars.get(index + 2), Some('x' | 'X'));
            let start = index + if hex { 3 } else { 2 };
            let digits: String = chars
                .iter()
                .skip(start)
                .take(8)
                .take_while(|c| {
                    if hex {
                        c.is_ascii_hexdigit()
                    } else {
                        c.is_ascii_digit()
                    }
                })
                .collect();
            if !digits.is_empty() && chars.get(start + digits.len()) == Some(&';') {
                if let Ok(code) = u32::from_str_radix(&digits, if hex { 16 } else { 10 }) {
                    push_code(code, &mut out);
                    index = start + digits.len() + 1;
                    continue;
                }
            }
        }
        if pending_high.take().is_some() {
            out.push('\u{FFFD}');
        }
        out.push(c);
        index += 1;
    }
    if pending_high.is_some() {
        out.push('\u{FFFD}');
    }
    out
}

fn unicode_escape(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let style = args.str("style")?;
    let unescape_mode = match args.str("direction")? {
        "escape" => false,
        "unescape" => true,
        _ => ["\\u", "\\U", "\\x", "&#"]
            .iter()
            .any(|marker| text.contains(marker)),
    };
    let result = if unescape_mode {
        unescape(text, style == "css")
    } else {
        let all = args.str("scope")? == "all";
        text.chars()
            .map(|c| {
                if all || !c.is_ascii() {
                    escape_char(c, style)
                } else {
                    c.to_string()
                }
            })
            .collect()
    };
    Ok(Output::with(
        result.clone(),
        json!({ "direction": if unescape_mode { "unescape" } else { "escape" }, "result": result }),
    ))
}

fn parse_code_point(token: &str, format: &str) -> Result<char> {
    let lower = token.to_ascii_lowercase();
    let (digits, base) = if let Some(rest) = lower.strip_prefix("u+") {
        (rest, 16)
    } else if let Some(rest) = lower
        .strip_prefix("0x")
        .or_else(|| lower.strip_prefix("\\u"))
    {
        (rest.trim_matches(|c| c == '{' || c == '}'), 16)
    } else if format == "decimal" {
        (lower.as_str(), 10)
    } else if format == "hex" || lower.chars().any(|c| c.is_ascii_alphabetic()) {
        (lower.as_str(), 16)
    } else {
        (lower.as_str(), 10)
    };
    let value = u32::from_str_radix(digits, base)
        .map_err(|_| invalid(format!("`{token}` is not a code point")))?;
    char::from_u32(value)
        .ok_or_else(|| invalid(format!("`{token}` is not a valid Unicode scalar value")))
}

fn prefixed_code_point(piece: &str) -> bool {
    let lower = piece.to_ascii_lowercase();
    ["u+", "0x", "\\u"].iter().any(|prefix| {
        lower.strip_prefix(prefix).is_some_and(|rest| {
            let digits = rest.trim_matches(['{', '}']);
            !digits.is_empty() && digits.chars().all(|c| c.is_ascii_hexdigit())
        })
    })
}

fn code_points(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let format = args.str("format")?;
    let pieces: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|piece| !piece.is_empty())
        .collect();
    let decode = match args.str("direction")? {
        "encode" => false,
        "decode" => true,
        _ => {
            !pieces.is_empty()
                && (pieces.iter().all(|piece| prefixed_code_point(piece))
                    || pieces
                        .iter()
                        .all(|piece| parse_code_point(piece, format).is_ok()))
                && pieces.iter().any(|piece| {
                    let lower = piece.to_ascii_lowercase();
                    lower.starts_with("u+")
                        || lower.starts_with("0x")
                        || lower.starts_with("\\u")
                        || piece.len() > 1
                })
        }
    };
    if decode {
        let result: String = pieces
            .iter()
            .map(|piece| parse_code_point(piece, format))
            .collect::<Result<String>>()?;
        return Ok(Output::with(
            result.clone(),
            json!({ "direction": "decode", "result": result }),
        ));
    }
    let codes: Vec<String> = text
        .chars()
        .map(|c| {
            let code = u32::from(c);
            match format {
                "hex" => format!("0x{code:X}"),
                "decimal" => code.to_string(),
                _ => format!("U+{code:04X}"),
            }
        })
        .collect();
    let result = codes.join(" ");
    Ok(Output::with(
        result.clone(),
        json!({ "direction": "encode", "result": result, "code_points": codes }),
    ))
}

const CONTROL_NAMES: [(&str, &str); 33] = [
    ("NUL", "Null"),
    ("SOH", "Start of Heading"),
    ("STX", "Start of Text"),
    ("ETX", "End of Text"),
    ("EOT", "End of Transmission"),
    ("ENQ", "Enquiry"),
    ("ACK", "Acknowledge"),
    ("BEL", "Bell"),
    ("BS", "Backspace"),
    ("HT", "Horizontal Tab"),
    ("LF", "Line Feed"),
    ("VT", "Vertical Tab"),
    ("FF", "Form Feed"),
    ("CR", "Carriage Return"),
    ("SO", "Shift Out"),
    ("SI", "Shift In"),
    ("DLE", "Data Link Escape"),
    ("DC1", "Device Control 1 (XON)"),
    ("DC2", "Device Control 2"),
    ("DC3", "Device Control 3 (XOFF)"),
    ("DC4", "Device Control 4"),
    ("NAK", "Negative Acknowledge"),
    ("SYN", "Synchronous Idle"),
    ("ETB", "End of Transmission Block"),
    ("CAN", "Cancel"),
    ("EM", "End of Medium"),
    ("SUB", "Substitute"),
    ("ESC", "Escape"),
    ("FS", "File Separator"),
    ("GS", "Group Separator"),
    ("RS", "Record Separator"),
    ("US", "Unit Separator"),
    ("DEL", "Delete"),
];

fn control_name(code: u32) -> Option<(&'static str, &'static str)> {
    match code {
        0..=31 => CONTROL_NAMES.get(code as usize).copied(),
        127 => CONTROL_NAMES.get(32).copied(),
        _ => None,
    }
}

fn category_code(category: GeneralCategory) -> &'static str {
    match category {
        GeneralCategory::UppercaseLetter => "Lu",
        GeneralCategory::LowercaseLetter => "Ll",
        GeneralCategory::TitlecaseLetter => "Lt",
        GeneralCategory::ModifierLetter => "Lm",
        GeneralCategory::OtherLetter => "Lo",
        GeneralCategory::NonspacingMark => "Mn",
        GeneralCategory::SpacingMark => "Mc",
        GeneralCategory::EnclosingMark => "Me",
        GeneralCategory::DecimalNumber => "Nd",
        GeneralCategory::LetterNumber => "Nl",
        GeneralCategory::OtherNumber => "No",
        GeneralCategory::ConnectorPunctuation => "Pc",
        GeneralCategory::DashPunctuation => "Pd",
        GeneralCategory::OpenPunctuation => "Ps",
        GeneralCategory::ClosePunctuation => "Pe",
        GeneralCategory::InitialPunctuation => "Pi",
        GeneralCategory::FinalPunctuation => "Pf",
        GeneralCategory::OtherPunctuation => "Po",
        GeneralCategory::MathSymbol => "Sm",
        GeneralCategory::CurrencySymbol => "Sc",
        GeneralCategory::ModifierSymbol => "Sk",
        GeneralCategory::OtherSymbol => "So",
        GeneralCategory::SpaceSeparator => "Zs",
        GeneralCategory::LineSeparator => "Zl",
        GeneralCategory::ParagraphSeparator => "Zp",
        GeneralCategory::Control => "Cc",
        GeneralCategory::Format => "Cf",
        GeneralCategory::Surrogate => "Cs",
        GeneralCategory::PrivateUse => "Co",
        _ => "Cn",
    }
}

fn char_name(c: char) -> String {
    if let Some(name) = unicode_names2::name(c) {
        return name.to_string();
    }
    let code = u32::from(c);
    if let Some((_, name)) = control_name(code) {
        return format!("<control> {}", name.to_uppercase());
    }
    match code {
        0x80..=0x9F => "<control>".to_owned(),
        0xE000..=0xF8FF | 0xF0000..=0x10FFFF => "<private use>".to_owned(),
        _ => "<unnamed>".to_owned(),
    }
}

fn unicode_inspect(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let mut rows = Vec::new();
    let mut out = String::new();
    for (index, c) in text.chars().enumerate() {
        let code = u32::from(c);
        let category = get_general_category(c);
        let mut buffer = [0u8; 4];
        let utf8: Vec<String> = c
            .encode_utf8(&mut buffer)
            .bytes()
            .map(|byte| format!("{byte:02X}"))
            .collect();
        let mut units = [0u16; 2];
        let utf16: Vec<String> = c
            .encode_utf16(&mut units)
            .iter()
            .map(|unit| format!("{unit:04X}"))
            .collect();
        let name = char_name(c);
        let shown = if c.is_control() || c.is_whitespace() {
            format!("{c:?}")
        } else {
            c.to_string()
        };
        let _ = writeln!(
            out,
            "{shown:<6} U+{code:04X}  {:<2}  UTF-8 {:<11}  UTF-16 {:<9}  {name}",
            category_code(category),
            utf8.join(" "),
            utf16.join(" ")
        );
        rows.push(json!({
            "index": index,
            "char": c.to_string(),
            "code_point": format!("U+{code:04X}"),
            "decimal": code,
            "name": name,
            "category": category_code(category),
            "category_name": format!("{category:?}").to_title_case(),
            "utf8": utf8.join(" "),
            "utf16": utf16.join(" "),
            "html": format!("&#x{code:X};"),
            "escape": escape_char(c, "js"),
        }));
    }
    let graphemes = text.graphemes(true).count();
    let count = |number: usize, noun: &str| {
        format!("{number} {noun}{}", if number == 1 { "" } else { "s" })
    };
    let summary = [
        count(rows.len(), "character"),
        count(graphemes, "grapheme"),
        count(text.len(), "UTF-8 byte"),
        count(text.encode_utf16().count(), "UTF-16 unit"),
    ]
    .join(", ");
    out.push_str(&summary);
    Ok(Output::with(
        out,
        json!({
            "characters": rows.len(),
            "graphemes": graphemes,
            "utf8_bytes": text.len(),
            "utf16_units": text.encode_utf16().count(),
            "chars": rows,
        }),
    ))
}

fn ascii_table(args: &Args) -> Result<Output> {
    let codes: Vec<u32> = match args.str("range")? {
        "printable" => (32..=126).collect(),
        "control" => (0..=31).chain(std::iter::once(127)).collect(),
        "extended" => (128..=255).collect(),
        _ => (0..=127).collect(),
    };
    let query = args.opt_str("query").map(str::to_lowercase);
    let mut rows = Vec::new();
    let mut out = format!(
        "{:>3}  {:>4}  {:>4}  {:>8}  {:<5}  {}\n",
        "Dec", "Hex", "Oct", "Bin", "Char", "Name"
    );
    for code in codes {
        let c = char::from_u32(code).unwrap_or('\u{FFFD}');
        let (symbol, name) = match control_name(code) {
            Some((abbr, name)) => (abbr.to_owned(), name.to_owned()),
            None if (128..=159).contains(&code) => (String::new(), "C1 control".to_owned()),
            None => (
                if code == 32 {
                    "SP".to_owned()
                } else {
                    c.to_string()
                },
                unicode_names2::name(c)
                    .map_or_else(String::new, |name| name.to_string().to_title_case()),
            ),
        };
        if let Some(query) = &query {
            let haystack = format!("{code} {code:x} {symbol} {name}").to_lowercase();
            if !haystack.contains(query.as_str()) && symbol != *query {
                continue;
            }
        }
        let _ = writeln!(
            out,
            "{code:>3}  0x{code:02X}  {code:>4o}  {code:08b}  {symbol:<5}  {name}"
        );
        rows.push(json!({
            "decimal": code,
            "hex": format!("{code:02X}"),
            "octal": format!("{code:o}"),
            "binary": format!("{code:08b}"),
            "char": symbol,
            "name": name,
        }));
    }
    if rows.is_empty() {
        return Err(invalid("no character matches `query`"));
    }
    Ok(Output::with(
        out,
        json!({ "count": rows.len(), "rows": rows }),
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
    fn converts_text_codes() {
        assert_eq!(
            run("text-codes", json!({ "text": "Hi" })).unwrap().text,
            "01001000 01101001"
        );
        assert_eq!(
            run("text-codes", json!({ "text": "01001000 01101001" }))
                .unwrap()
                .text,
            "Hi"
        );
        assert_eq!(
            run("text-codes", json!({ "text": "0100100001101001" }))
                .unwrap()
                .text,
            "Hi"
        );
        assert_eq!(
            run("text-codes", json!({ "text": "é", "format": "hex" }))
                .unwrap()
                .text,
            "C3 A9"
        );
        assert_eq!(
            run(
                "text-codes",
                json!({ "text": "C3 A9", "format": "hex", "direction": "decode" })
            )
            .unwrap()
            .text,
            "é"
        );
        assert_eq!(
            run(
                "text-codes",
                json!({ "text": "Hé", "format": "decimal", "unit": "codepoints" })
            )
            .unwrap()
            .text,
            "72 233"
        );
        assert_eq!(
            run(
                "text-codes",
                json!({ "text": "110 151", "format": "octal" })
            )
            .unwrap()
            .text,
            "Hi"
        );
        assert!(
            run(
                "text-codes",
                json!({ "text": "2", "format": "binary", "direction": "decode" })
            )
            .is_err()
        );
    }

    #[test]
    fn escapes_unicode() {
        assert_eq!(
            run("unicode-escape", json!({ "text": "é😀" }))
                .unwrap()
                .text,
            "\\u00E9\\uD83D\\uDE00"
        );
        assert_eq!(
            run("unicode-escape", json!({ "text": "é😀", "style": "es6" }))
                .unwrap()
                .text,
            "\\u{E9}\\u{1F600}"
        );
        assert_eq!(
            run("unicode-escape", json!({ "text": "😀", "style": "python" }))
                .unwrap()
                .text,
            "\\U0001F600"
        );
        assert_eq!(
            run(
                "unicode-escape",
                json!({ "text": "\\u00e9\\uD83D\\uDE00 \\u{1F44D}\\n&#x41;&#66;" })
            )
            .unwrap()
            .text,
            "é😀 👍\nAB"
        );
        assert_eq!(
            run(
                "unicode-escape",
                json!({ "text": "\\E9 t", "style": "css", "direction": "unescape" })
            )
            .unwrap()
            .text,
            "ét"
        );
    }

    #[test]
    fn converts_code_points() {
        assert_eq!(
            run("code-points", json!({ "text": "A😀" })).unwrap().text,
            "U+0041 U+1F600"
        );
        assert_eq!(
            run("code-points", json!({ "text": "U+0041 U+1F600" }))
                .unwrap()
                .text,
            "A😀"
        );
        assert_eq!(
            run(
                "code-points",
                json!({ "text": "72, 105", "format": "decimal" })
            )
            .unwrap()
            .text,
            "Hi"
        );
        assert_eq!(
            run("code-points", json!({ "text": "0x48 0x69" }))
                .unwrap()
                .text,
            "Hi"
        );
    }

    #[test]
    fn inspects_characters() {
        let out = run("unicode-inspect", json!({ "text": "a€😀\n" })).unwrap();
        assert_eq!(out.data["chars"][1]["name"], "EURO SIGN");
        assert_eq!(out.data["chars"][1]["utf8"], "E2 82 AC");
        assert_eq!(out.data["chars"][1]["category"], "Sc");
        assert_eq!(out.data["chars"][2]["utf16"], "D83D DE00");
        assert_eq!(out.data["chars"][2]["name"], "GRINNING FACE");
        assert_eq!(out.data["chars"][3]["name"], "<control> LINE FEED");
        assert_eq!(out.data["utf16_units"], 5);
    }

    #[test]
    fn ascii_rows() {
        let out = run("ascii-table", json!({})).unwrap();
        assert_eq!(out.data["count"], 128);
        assert_eq!(out.data["rows"][65]["binary"], "01000001");
        let out = run("ascii-table", json!({ "query": "escape" })).unwrap();
        let codes: Vec<u64> = out.data["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["decimal"].as_u64().unwrap())
            .collect();
        assert_eq!(codes, [16, 27]);
    }

    #[test]
    fn text_codes_handle_emoji_and_separators() {
        assert_eq!(
            run("text-codes", json!({ "text": "😀" })).unwrap().text,
            "11110000 10011111 10011000 10000000"
        );
        assert_eq!(
            run(
                "text-codes",
                json!({ "text": "11110000 10011111 10011000 10000000" })
            )
            .unwrap()
            .text,
            "😀"
        );
        assert_eq!(
            run(
                "text-codes",
                json!({ "text": "😀", "format": "hex", "unit": "codepoints" })
            )
            .unwrap()
            .text,
            "1F600"
        );
        assert_eq!(
            run(
                "text-codes",
                json!({ "text": "Hi", "format": "decimal", "separator": "," })
            )
            .unwrap()
            .text,
            "72,105"
        );
        assert_eq!(
            run(
                "text-codes",
                json!({ "text": "72,105", "format": "decimal" })
            )
            .unwrap()
            .text,
            "Hi"
        );
        assert_eq!(
            run(
                "text-codes",
                json!({ "text": "a", "format": "octal", "separator": "" })
            )
            .unwrap()
            .text,
            "141"
        );
        let error = run(
            "text-codes",
            json!({ "text": "99999999999", "format": "decimal", "direction": "decode" }),
        )
        .unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
        let error = run(
            "text-codes",
            json!({ "text": "1114112", "format": "decimal", "direction": "decode" }),
        )
        .unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
    }

    #[test]
    fn escape_styles_and_scopes() {
        assert_eq!(
            run("unicode-escape", json!({ "text": "A", "scope": "all" }))
                .unwrap()
                .text,
            "\\u0041"
        );
        assert_eq!(
            run(
                "unicode-escape",
                json!({ "text": "é", "style": "html-dec" })
            )
            .unwrap()
            .text,
            "&#233;"
        );
        assert_eq!(
            run("unicode-escape", json!({ "text": "é!", "style": "css" }))
                .unwrap()
                .text,
            "\\E9 !"
        );
        assert_eq!(
            run(
                "unicode-escape",
                json!({ "text": "Zoë 👍", "style": "rust" })
            )
            .unwrap()
            .text,
            "Zo\\u{EB} \\u{1F44D}"
        );
        assert_eq!(
            run(
                "unicode-escape",
                json!({ "text": "\\uD800x", "direction": "unescape" })
            )
            .unwrap()
            .text,
            "\u{FFFD}x"
        );
        assert_eq!(
            run("unicode-escape", json!({ "text": "plain ascii" }))
                .unwrap()
                .text,
            "plain ascii"
        );
    }

    #[test]
    fn code_points_reject_invalid_scalars() {
        for bad in ["U+D800", "U+110000", "0xDFFF"] {
            let error = run("code-points", json!({ "text": bad })).unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{bad}"
            );
        }
        assert_eq!(
            run("code-points", json!({ "text": "U+1F600, 0x41 \\u{E9}" }))
                .unwrap()
                .text,
            "😀Aé"
        );
        assert_eq!(
            run("code-points", json!({ "text": "Zoë", "format": "decimal" }))
                .unwrap()
                .text,
            "90 111 235"
        );
        assert_eq!(
            run(
                "code-points",
                json!({ "text": "U+0041", "direction": "encode" })
            )
            .unwrap()
            .text,
            "U+0055 U+002B U+0030 U+0030 U+0034 U+0031"
        );
    }

    #[test]
    fn inspects_graphemes_and_counts() {
        let out = run("unicode-inspect", json!({ "text": "e\u{301}" })).unwrap();
        assert_eq!(out.data["characters"], 2);
        assert_eq!(out.data["graphemes"], 1);
        assert_eq!(out.data["chars"][1]["name"], "COMBINING ACUTE ACCENT");
        assert_eq!(out.data["chars"][1]["category"], "Mn");
        assert!(
            out.text
                .ends_with("2 characters, 1 grapheme, 3 UTF-8 bytes, 2 UTF-16 units")
        );
        let out = run("unicode-inspect", json!({ "text": "👩‍💻" })).unwrap();
        assert_eq!(out.data["characters"], 3);
        assert_eq!(out.data["graphemes"], 1);
        assert_eq!(out.data["utf8_bytes"], 11);
        assert_eq!(out.data["chars"][1]["name"], "ZERO WIDTH JOINER");
        let out = run("ascii-table", json!({ "range": "printable" })).unwrap();
        assert_eq!(out.data["count"], 95);
        assert_eq!(out.data["rows"][0]["decimal"], 32);
        let out = run("ascii-table", json!({ "range": "extended" })).unwrap();
        assert_eq!(out.data["count"], 128);
        assert_eq!(out.data["rows"][0]["decimal"], 128);
        let out = run("ascii-table", json!({ "range": "control" })).unwrap();
        assert_eq!(out.data["count"], 33);
        assert_eq!(out.data["rows"][32]["decimal"], 127);
        assert!(run("ascii-table", json!({ "query": "no such thing" })).is_err());
    }
}
