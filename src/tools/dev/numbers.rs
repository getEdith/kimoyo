use std::fmt::Write as _;

use anyhow::Result;
use num_bigint::{BigInt, Sign};
use serde_json::{Map, Value, json};

use super::invalid;
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, flag, int, short};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "number-base",
            Category::Developer,
            "Convert whole numbers of any size between bases 2 to 36 (binary, octal, decimal, hex, base36...)",
            params![
                short("number", "Number to convert; 0x, 0o and 0b prefixes are detected; _ and spaces are ignored")
                    .len(1, 2000)
                    .pos(),
                int("from", "Base of the input (2 to 36); detected from the prefix, else 10", 2, 36).optional(),
                int("to", "Target base (2 to 36); leave out to see the common bases", 2, 36).optional(),
                flag("uppercase", "Use uppercase letters for digits above 9"),
            ],
            number_base,
        )
        .examples(examples![
            example("Hex to every common base", r##"{"number":"0xFF"}"##).expect("Binary   11111111\nOctal    377\nDecimal  255"),
            example("Big decimal to uppercase hex", r##"{"number":"123456789012345678901234567890","to":16,"uppercase":true}"##).expect("18EE90FF6C373E0EE4E3F0AD2"),
            example("Base 36 to decimal", r##"{"number":"zz","from":36,"to":10}"##).expect("1295"),
        ])
        .aliases(aliases![
            alias("number-base-converter", "Convert numbers between bases"),
            alias("base-converter", "Binary, octal, decimal and hex conversion"),
            alias("hex-to-decimal", "Hexadecimal to decimal").preset(&[("from", "16"), ("to", "10")]),
            alias("decimal-to-hex", "Decimal to hexadecimal").preset(&[("from", "10"), ("to", "16")]),
            alias("decimal-to-binary", "Decimal to binary").preset(&[("from", "10"), ("to", "2")]),
            alias("binary-to-decimal", "Binary to decimal").preset(&[("from", "2"), ("to", "10")]),
        ]),
        Tool::new(
            "chmod",
            Category::Developer,
            "Translate Unix permissions between octal (755), symbolic (u=rwx,g=rx,o=rx) and ls form (rwxr-xr-x), or apply a umask",
            params![
                short("mode", "755, 0644, 4755, rwxr-xr-x, -rw-r--r--, u=rwx,g=rx,o=, a+x or go-w")
                    .len(1, 64)
                    .pos(),
                short("base", "Starting permissions for relative changes like a+x (octal)").len(1, 4).default("000"),
                flag("umask", "Treat `mode` as a umask and show the resulting file and folder permissions"),
            ],
            chmod,
        )
        .examples(examples![
            example("Octal to symbolic", r##"{"mode":"755"}"##).expect("Symbolic: u=rwx,g=rx,o=rx"),
            example("Apply a relative change", r##"{"mode":"a+x","base":"644"}"##).expect("Octal:    0755"),
            example("Read a umask", r##"{"mode":"022","umask":true}"##).expect("New files:   644 rw-r--r--"),
        ])
        .aliases(aliases![
            alias("chmod-calculator", "Unix file permission calculator"),
            alias("umask-calculator", "Default permissions from a umask").preset(&[("umask", "true")]),
        ]),
    ]
}

fn detect(raw: &str, from: Option<u32>) -> Result<(BigInt, u32)> {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '_')
        .collect();
    let (negative, body) = match cleaned.strip_prefix('-') {
        Some(rest) => (true, rest.to_owned()),
        None => (false, cleaned.trim_start_matches('+').to_owned()),
    };
    let lower = body.to_ascii_lowercase();
    let (digits, base) = match from {
        Some(16) => (lower.trim_start_matches("0x").to_owned(), 16),
        Some(8) => (lower.trim_start_matches("0o").to_owned(), 8),
        Some(2) => (lower.trim_start_matches("0b").to_owned(), 2),
        Some(base) => (lower.clone(), base),
        None => {
            if let Some(rest) = lower.strip_prefix("0x") {
                (rest.to_owned(), 16)
            } else if let Some(rest) = lower.strip_prefix("0o") {
                (rest.to_owned(), 8)
            } else if let Some(rest) = lower.strip_prefix("0b") {
                (rest.to_owned(), 2)
            } else {
                (lower.clone(), 10)
            }
        }
    };
    if digits.is_empty() {
        return Err(invalid("`number` has no digits"));
    }
    if let Some(bad) = digits.chars().find(|c| !c.is_digit(base)) {
        return Err(invalid(format!("`{bad}` is not a digit in base {base}")));
    }
    let value = BigInt::parse_bytes(digits.as_bytes(), base)
        .ok_or_else(|| invalid(format!("`{raw}` is not a base-{base} number")))?;
    Ok((if negative { -value } else { value }, base))
}

fn render(value: &BigInt, base: u32, upper: bool) -> String {
    let text = value.to_str_radix(base);
    if upper { text.to_uppercase() } else { text }
}

fn number_base(args: &Args) -> Result<Output> {
    let from = args.opt_int("from").map(|base| base as u32);
    let (value, base) = detect(args.str("number")?, from)?;
    let upper = args.bool("uppercase");
    let bits = value.bits();
    if let Some(to) = args.opt_int("to") {
        let result = render(&value, to as u32, upper);
        return Ok(Output::with(
            result.clone(),
            json!({ "result": result, "from": base, "to": to, "decimal": value.to_string(), "bits": bits }),
        ));
    }
    let mut data = Map::new();
    let mut text = String::new();
    for (label, key, target) in [
        ("Binary", "binary", 2),
        ("Octal", "octal", 8),
        ("Decimal", "decimal", 10),
        ("Hex", "hex", 16),
        ("Base36", "base36", 36),
    ] {
        let rendered = render(&value, target, upper);
        let _ = writeln!(text, "{label:<8} {rendered}");
        drop(data.insert(key.to_owned(), Value::String(rendered)));
    }
    let _ = writeln!(text, "{:<8} {bits}", "Bits");
    drop(data.insert("from".to_owned(), json!(base)));
    drop(data.insert("bits".to_owned(), json!(bits)));
    drop(data.insert("negative".to_owned(), json!(value.sign() == Sign::Minus)));
    Ok(Output::with(text, Value::Object(data)))
}

const CLASSES: [(char, &str, u32); 3] = [('u', "owner", 6), ('g', "group", 3), ('o', "others", 0)];

fn parse_octal(text: &str) -> Option<u32> {
    let digits = text.trim_start_matches("0o");
    if digits.is_empty() || digits.len() > 4 || !digits.chars().all(|c| ('0'..='7').contains(&c)) {
        return None;
    }
    u32::from_str_radix(digits, 8).ok()
}

fn parse_ls(text: &str) -> Option<u32> {
    let chars: Vec<char> = text.chars().collect();
    let body = match chars.len() {
        9 => chars.as_slice(),
        10 | 11 => chars.get(1..10)?,
        _ => return None,
    };
    let mut mode = 0;
    for (index, triple) in body.chunks(3).enumerate() {
        let shift = 6 - 3 * index as u32;
        let [r, w, x] = triple else { return None };
        match r {
            'r' => mode |= 4 << shift,
            '-' => {}
            _ => return None,
        }
        match w {
            'w' => mode |= 2 << shift,
            '-' => {}
            _ => return None,
        }
        let special = [0o4000, 0o2000, 0o1000][index];
        let letter = ['s', 's', 't'][index];
        match x {
            'x' => mode |= 1 << shift,
            '-' => {}
            c if *c == letter => mode |= (1 << shift) | special,
            c if *c == letter.to_ascii_uppercase() => mode |= special,
            _ => return None,
        }
    }
    Some(mode)
}

fn apply_symbolic(expression: &str, base: u32) -> Result<u32> {
    let mut mode = base;
    for clause in expression.split(',') {
        let op_at = clause
            .find(['+', '-', '='])
            .ok_or_else(|| invalid(format!("`{clause}` needs +, - or =")))?;
        let (who, rest) = clause.split_at(op_at);
        let mut chars = rest.chars();
        let op = chars.next().unwrap_or('=');
        let perms: String = chars.collect();
        let who = if who.is_empty() || who.contains('a') {
            "ugo".to_owned()
        } else {
            who.to_owned()
        };
        if let Some(bad) = who.chars().find(|c| !"ugo".contains(*c)) {
            return Err(invalid(format!("`{bad}` is not u, g, o or a")));
        }
        for (class, _, shift) in CLASSES {
            if !who.contains(class) {
                continue;
            }
            let mut bits = 0;
            let mut special = 0;
            for p in perms.chars() {
                match p {
                    'r' => bits |= 4,
                    'w' => bits |= 2,
                    'x' => bits |= 1,
                    'X' => {
                        if mode & 0o111 != 0 {
                            bits |= 1;
                        }
                    }
                    's' => {
                        special |= match class {
                            'u' => 0o4000,
                            'g' => 0o2000,
                            _ => 0,
                        };
                    }
                    't' => {
                        if class == 'o' {
                            special |= 0o1000;
                        }
                    }
                    other => {
                        return Err(invalid(format!("`{other}` is not one of r, w, x, X, s, t")));
                    }
                }
            }
            let mask = (7 << shift)
                | match class {
                    'u' => 0o4000,
                    'g' => 0o2000,
                    _ => 0o1000,
                };
            let value = (bits << shift) | special;
            mode = match op {
                '+' => mode | value,
                '-' => mode & !value,
                _ => (mode & !mask) | value,
            };
        }
    }
    Ok(mode)
}

fn ls_string(mode: u32) -> String {
    let mut out = String::new();
    for (index, (_, _, shift)) in CLASSES.iter().enumerate() {
        let bits = (mode >> shift) & 7;
        out.push(if bits & 4 != 0 { 'r' } else { '-' });
        out.push(if bits & 2 != 0 { 'w' } else { '-' });
        let special = [0o4000, 0o2000, 0o1000][index] & mode != 0;
        let letter = ['s', 's', 't'][index];
        out.push(match (bits & 1 != 0, special) {
            (true, true) => letter,
            (false, true) => letter.to_ascii_uppercase(),
            (true, false) => 'x',
            (false, false) => '-',
        });
    }
    out
}

fn symbolic_string(mode: u32) -> String {
    CLASSES
        .iter()
        .enumerate()
        .map(|(index, (class, _, shift))| {
            let bits = (mode >> shift) & 7;
            let mut perms = String::new();
            if bits & 4 != 0 {
                perms.push('r');
            }
            if bits & 2 != 0 {
                perms.push('w');
            }
            if bits & 1 != 0 {
                perms.push('x');
            }
            if [0o4000, 0o2000, 0o1000][index] & mode != 0 {
                perms.push(if index == 2 { 't' } else { 's' });
            }
            format!("{class}={perms}")
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn describe_mode(mode: u32) -> Value {
    let classes: Map<String, Value> = CLASSES
        .iter()
        .map(|(_, name, shift)| {
            let bits = (mode >> shift) & 7;
            (
                (*name).to_owned(),
                json!({ "read": bits & 4 != 0, "write": bits & 2 != 0, "execute": bits & 1 != 0, "octal": bits }),
            )
        })
        .collect();
    json!({
        "octal": format!("{:04o}", mode),
        "short": format!("{:o}", mode & 0o777),
        "symbolic": symbolic_string(mode),
        "ls": ls_string(mode),
        "setuid": mode & 0o4000 != 0,
        "setgid": mode & 0o2000 != 0,
        "sticky": mode & 0o1000 != 0,
        "classes": classes,
        "command": format!("chmod {:o} <file>", mode),
    })
}

fn mode_text(mode: u32) -> String {
    let mut text = format!(
        "Octal:    {:04o}\nSymbolic: {}\nls:       {}\n",
        mode,
        symbolic_string(mode),
        ls_string(mode)
    );
    for (_, name, shift) in CLASSES {
        let bits = (mode >> shift) & 7;
        let mut can = Vec::new();
        if bits & 4 != 0 {
            can.push("read");
        }
        if bits & 2 != 0 {
            can.push("write");
        }
        if bits & 1 != 0 {
            can.push("execute");
        }
        let _ = writeln!(
            text,
            "{name:<9} {}",
            if can.is_empty() {
                "nothing".to_owned()
            } else {
                can.join(", ")
            }
        );
    }
    for (bit, label) in [(0o4000, "setuid"), (0o2000, "setgid"), (0o1000, "sticky")] {
        if mode & bit != 0 {
            let _ = writeln!(text, "{label} is set");
        }
    }
    let _ = write!(text, "Command:  chmod {mode:o} <file>");
    text
}

fn chmod(args: &Args) -> Result<Output> {
    let raw = args.str("mode")?.trim();
    if args.bool("umask") {
        let mask = parse_octal(raw)
            .filter(|mask| *mask <= 0o777)
            .ok_or_else(|| invalid("a umask is three octal digits, such as 022 or 077"))?;
        let file = 0o666 & !mask;
        let folder = 0o777 & !mask;
        let text = format!(
            "umask {mask:03o}\nNew files:   {file:03o} {}\nNew folders: {folder:03o} {}",
            ls_string(file),
            ls_string(folder)
        );
        return Ok(Output::with(
            text,
            json!({ "umask": format!("{mask:03o}"), "file": describe_mode(file), "folder": describe_mode(folder) }),
        ));
    }
    let base = parse_octal(args.str("base")?)
        .ok_or_else(|| invalid("`base` must be octal, such as 644"))?;
    let mode = if let Some(mode) = parse_octal(raw) {
        mode
    } else if let Some(mode) = parse_ls(raw) {
        mode
    } else if raw.contains(['+', '-', '=']) && !raw.starts_with('-') {
        apply_symbolic(raw, base)?
    } else {
        return Err(invalid(format!(
            "`{raw}` is not an octal mode (755), an ls string (rwxr-xr-x) or a symbolic mode (u=rwx,go=rx)"
        )));
    };
    Ok(Output::with(mode_text(mode), describe_mode(mode)))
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
    fn converts_bases() {
        let out = run("number-base", json!({ "number": "0xFF" })).unwrap();
        assert_eq!(out.data["decimal"], "255");
        assert_eq!(out.data["binary"], "11111111");
        assert_eq!(out.data["base36"], "73");
        let big = "123456789012345678901234567890";
        let out = run(
            "number-base",
            json!({ "number": big, "to": 16, "uppercase": true }),
        )
        .unwrap();
        assert_eq!(out.text, "18EE90FF6C373E0EE4E3F0AD2");
        let out = run(
            "number-base",
            json!({ "number": "18ee90ff6c373e0ee4e3f0ad2", "from": 16, "to": 10 }),
        )
        .unwrap();
        assert_eq!(out.text, big);
        assert_eq!(
            run(
                "number-base",
                json!({ "number": "-1010", "from": 2, "to": 10 })
            )
            .unwrap()
            .text,
            "-10"
        );
        assert_eq!(
            run(
                "number-base",
                json!({ "number": "zz", "from": 36, "to": 10 })
            )
            .unwrap()
            .text,
            "1295"
        );
        assert!(run("number-base", json!({ "number": "129", "from": 8 })).is_err());
    }

    #[test]
    fn chmod_forms() {
        let out = run("chmod", json!({ "mode": "755" })).unwrap();
        assert_eq!(out.data["symbolic"], "u=rwx,g=rx,o=rx");
        assert_eq!(out.data["ls"], "rwxr-xr-x");
        let out = run("chmod", json!({ "mode": "-rw-r--r--" })).unwrap();
        assert_eq!(out.data["octal"], "0644");
        let out = run("chmod", json!({ "mode": "rwsr-xr-t" })).unwrap();
        assert_eq!(out.data["octal"], "5755");
        let out = run("chmod", json!({ "mode": "u=rwx,g=rx,o=" })).unwrap();
        assert_eq!(out.data["octal"], "0750");
        let out = run("chmod", json!({ "mode": "a+x", "base": "644" })).unwrap();
        assert_eq!(out.data["octal"], "0755");
        let out = run("chmod", json!({ "mode": "go-w", "base": "777" })).unwrap();
        assert_eq!(out.data["short"], "755");
        let out = run("chmod", json!({ "mode": "4755" })).unwrap();
        assert_eq!(out.data["ls"], "rwsr-xr-x");
        let out = run("chmod", json!({ "mode": "022", "umask": true })).unwrap();
        assert_eq!(out.data["file"]["short"], "644");
        assert_eq!(out.data["folder"]["short"], "755");
        assert!(run("chmod", json!({ "mode": "999" })).is_err());
    }

    #[test]
    fn huge_and_signed_numbers() {
        let big = "9".repeat(2000);
        let out = run("number-base", json!({ "number": big, "to": 16 })).unwrap();
        let back = run(
            "number-base",
            json!({ "number": out.text, "from": 16, "to": 10 }),
        )
        .unwrap();
        assert_eq!(back.text, "9".repeat(2000));
        assert_eq!(out.data["bits"], 6644);
        let out = run(
            "number-base",
            json!({ "number": "18446744073709551616", "to": 16 }),
        )
        .unwrap();
        assert_eq!(out.text, "10000000000000000");
        let out = run(
            "number-base",
            json!({ "number": "340282366920938463463374607431768211455", "to": 2 }),
        )
        .unwrap();
        assert_eq!(out.text, "1".repeat(128));
        let out = run("number-base", json!({ "number": "-0x80" })).unwrap();
        assert_eq!(out.data["decimal"], "-128");
        assert_eq!(out.data["negative"], true);
        let out = run("number-base", json!({ "number": "-0" })).unwrap();
        assert_eq!(out.data["decimal"], "0");
        assert_eq!(out.data["negative"], false);
        let out = run("number-base", json!({ "number": "1_000 000" })).unwrap();
        assert_eq!(out.data["hex"], "f4240");
        let out = run("number-base", json!({ "number": "0o777", "to": 2 })).unwrap();
        assert_eq!(out.text, "111111111");
        let out = run(
            "number-base",
            json!({ "number": "0B1010", "to": 36, "uppercase": true }),
        )
        .unwrap();
        assert_eq!(out.text, "A");
        for bad in [
            json!({ "number": "0x" }),
            json!({ "number": "-" }),
            json!({ "number": "12", "from": 2 }),
            json!({ "number": "1.5" }),
            json!({ "number": "١٢٣" }),
        ] {
            let error = run("number-base", bad.clone()).unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{bad}"
            );
        }
    }

    #[test]
    fn chmod_special_bits_and_umask() {
        let out = run("chmod", json!({ "mode": "7777" })).unwrap();
        assert_eq!(out.data["symbolic"], "u=rwxs,g=rwxs,o=rwxt");
        assert_eq!(out.data["ls"], "rwsrwsrwt");
        let out = run("chmod", json!({ "mode": "0" })).unwrap();
        assert_eq!(out.data["ls"], "---------");
        assert_eq!(out.data["symbolic"], "u=,g=,o=");
        let out = run("chmod", json!({ "mode": "u+s,g+s,+t", "base": "755" })).unwrap();
        assert_eq!(out.data["octal"], "7755");
        assert_eq!(out.data["ls"], "rwsr-sr-t");
        let out = run("chmod", json!({ "mode": "rw-r-----" })).unwrap();
        assert_eq!(out.data["short"], "640");
        let out = run("chmod", json!({ "mode": "077", "umask": true })).unwrap();
        assert_eq!(
            out.text,
            "umask 077\nNew files:   600 rw-------\nNew folders: 700 rwx------"
        );
        let out = run("chmod", json!({ "mode": "000", "umask": true })).unwrap();
        assert_eq!(out.data["file"]["short"], "666");
        for bad in [
            json!({ "mode": "1000", "umask": true }),
            json!({ "mode": "rwxrwxrwxx" }),
            json!({ "mode": "u=q" }),
            json!({ "mode": "a+x", "base": "9" }),
            json!({ "mode": "77777" }),
        ] {
            let error = run("chmod", bad.clone()).unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{bad}"
            );
        }
    }
}
