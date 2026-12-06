use anyhow::Result;
use data_encoding::{BASE64, BASE64URL_NOPAD, HEXLOWER};
use diceware_wordlists::{EFF_LONG_WORDLIST, EFF_SHORT_WORDLIST_1};
use rand::Rng as _;
use rand::seq::SliceRandom as _;
use serde_json::json;

use super::{invalid, random_bytes};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, int, short};
use crate::{aliases, examples, params};

const LOWER: &str = "abcdefghijklmnopqrstuvwxyz";
const UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS: &str = "0123456789";
const SYMBOLS: &str = "!@#$%^&*()-_=+[]{};:,.<>/?~";
const AMBIGUOUS: &str = "Il1|O0o`'\"";

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "password-generator",
            Category::Security,
            "Generate strong random passwords from chosen character sets, with their entropy",
            params![
                int("length", "Characters per password", 4, 1024).default("20"),
                int("count", "How many passwords to generate", 1, 1000).default("1"),
                flag("no_lowercase", "Leave out lowercase letters"),
                flag("no_uppercase", "Leave out uppercase letters"),
                flag("no_digits", "Leave out digits"),
                flag("no_symbols", "Leave out symbols"),
                flag(
                    "exclude_ambiguous",
                    "Leave out look-alike characters such as I, l, 1, O and 0"
                ),
                short("symbols", "Custom symbol set to use instead of the default")
                    .len(1, 100)
                    .optional(),
                short("exclude", "Extra characters never to use")
                    .len(1, 200)
                    .optional(),
            ],
            password_generator,
        )
        .examples(examples![
            example("Three long passwords", r##"{"length":24,"count":3}"##).expect(r#""strength":"very strong""#),
            example("Easy to read aloud", r##"{"length":12,"no_symbols":true,"exclude_ambiguous":true}"##)
                .expect(r#""pool_size":56"#),
            example("Only some symbols allowed", r##"{"length":16,"symbols":"!#$","no_digits":true}"##)
                .expect(r#""pool_size":55"#),
        ])
        .aliases(aliases![
            alias("random-password", "Generate a random password"),
            alias(
                "strong-password-generator",
                "Generate a long random password"
            ),
        ]),
        Tool::new(
            "passphrase-generator",
            Category::Security,
            "Generate Diceware passphrases from the EFF large or short word list",
            params![
                int("words", "Words per passphrase", 3, 32).default("6"),
                int("count", "How many passphrases to generate", 1, 100).default("1"),
                choice(
                    "wordlist",
                    "EFF list: large (7776 words) or short (1296 words)",
                    &["large", "short"]
                )
                .default("large"),
                short("separator", "Text between words")
                    .len(0, 5)
                    .default("-"),
                choice(
                    "capitalize",
                    "Capitalization",
                    &["none", "first", "all", "random"]
                )
                .default("none"),
                int("digits", "Random digits added as one more group", 0, 10).default("0"),
            ],
            passphrase_generator,
        )
        .examples(examples![
            example("Five-word Diceware passphrase", r##"{"words":5}"##).expect(r#""wordlist_size":7776"#),
            example(
                "Short words, capitalized, with digits",
                r##"{"words":4,"wordlist":"short","separator":" ","capitalize":"first","digits":2}"##
            )
            .expect(r#""wordlist_size":1296"#),
        ])
        .aliases(aliases![alias(
            "diceware",
            "Generate a Diceware passphrase"
        )]),
        Tool::new(
            "pin-generator",
            Category::Security,
            "Generate random numeric PINs, optionally avoiding repeated and sequential digits",
            params![
                int("length", "Digits per PIN", 3, 32).default("6"),
                int("count", "How many PINs to generate", 1, 1000).default("1"),
                flag(
                    "avoid_weak",
                    "Reject PINs made of one repeated digit or a straight sequence such as 1234"
                ),
            ],
            pin_generator,
        )
        .examples(examples![
            example("Five 6-digit PINs without easy patterns", r##"{"length":6,"count":5,"avoid_weak":true}"##)
                .expect(r#""entropy_bits":19.9"#),
        ]),
        Tool::new(
            "secret-generator",
            Category::Security,
            "Generate cryptographically random secrets and API keys as hex, Base64 or Base64URL",
            params![
                int("bytes", "Random bytes per secret", 1, 1024).default("32"),
                choice(
                    "encoding",
                    "Output encoding",
                    &["hex", "base64", "base64url"]
                )
                .default("hex"),
                int("count", "How many secrets to generate", 1, 100).default("1"),
            ],
            secret_generator,
        )
        .examples(examples![
            example("256-bit hex secret", r##"{"bytes":32}"##).expect(r#""entropy_bits":256"#),
            example("Two URL-safe API keys", r##"{"bytes":24,"encoding":"base64url","count":2}"##)
                .expect(r#""encoding":"base64url""#),
        ])
        .aliases(aliases![
            alias("random-hex", "Generate random hex strings").preset(&[("encoding", "hex")]),
            alias("random-base64", "Generate random Base64 strings")
                .preset(&[("encoding", "base64")]),
            alias("api-key-generator", "Generate a random API key")
                .preset(&[("encoding", "base64url")]),
        ]),
    ]
}

fn pool(args: &Args) -> Result<(Vec<Vec<char>>, Vec<char>)> {
    let symbols = args.opt_str("symbols").unwrap_or(SYMBOLS);
    let mut excluded: Vec<char> = args.opt_str("exclude").unwrap_or("").chars().collect();
    if args.bool("exclude_ambiguous") {
        excluded.extend(AMBIGUOUS.chars());
    }
    let sets = [
        (!args.bool("no_lowercase"), LOWER),
        (!args.bool("no_uppercase"), UPPER),
        (!args.bool("no_digits"), DIGITS),
        (!args.bool("no_symbols"), symbols),
    ];
    let mut groups = Vec::new();
    let mut all = Vec::new();
    for (enabled, chars) in sets {
        if !enabled {
            continue;
        }
        let mut group: Vec<char> = chars.chars().filter(|c| !excluded.contains(c)).collect();
        group.retain(|c| !all.contains(c));
        group.dedup();
        if group.is_empty() {
            continue;
        }
        all.extend(group.iter().copied());
        groups.push(group);
    }
    if all.is_empty() {
        return Err(invalid(
            "no characters left to choose from; enable at least one character set",
        ));
    }
    Ok((groups, all))
}

pub fn entropy_bits(length: usize, pool: usize) -> f64 {
    length as f64 * (pool as f64).log2()
}

fn pick(rng: &mut impl rand::Rng, from: &[char]) -> char {
    from.get(rng.random_range(0..from.len()))
        .copied()
        .unwrap_or('x')
}

fn password_generator(args: &Args) -> Result<Output> {
    let length = args.usize("length")?;
    let count = args.usize("count")?;
    let (groups, all) = pool(args)?;
    let mut rng = rand::rng();
    let mut passwords = Vec::with_capacity(count);
    for _ in 0..count {
        let mut chars: Vec<char> = Vec::with_capacity(length);
        if length >= groups.len() {
            for group in &groups {
                chars.push(pick(&mut rng, group));
            }
        }
        while chars.len() < length {
            chars.push(pick(&mut rng, &all));
        }
        chars.shuffle(&mut rng);
        passwords.push(chars.into_iter().collect::<String>());
    }
    let bits = entropy_bits(length, all.len());
    Ok(Output::with(
        passwords.join("\n"),
        json!({
            "passwords": passwords,
            "length": length,
            "pool_size": all.len(),
            "entropy_bits": (bits * 10.0).round() / 10.0,
            "strength": strength_label(bits),
        }),
    ))
}

pub fn strength_label(bits: f64) -> &'static str {
    match bits {
        b if b < 40.0 => "weak",
        b if b < 60.0 => "fair",
        b if b < 80.0 => "strong",
        _ => "very strong",
    }
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

fn passphrase_generator(args: &Args) -> Result<Output> {
    let words = args.usize("words")?;
    let count = args.usize("count")?;
    let separator = args.str("separator")?;
    let mode = args.str("capitalize")?;
    let digits = args.usize("digits")?;
    let list: &[&str] = if args.str("wordlist")? == "short" {
        &EFF_SHORT_WORDLIST_1
    } else {
        &EFF_LONG_WORDLIST
    };
    let mut rng = rand::rng();
    let mut phrases = Vec::with_capacity(count);
    for _ in 0..count {
        let mut parts: Vec<String> = (0..words)
            .map(|_| {
                let word = list
                    .get(rng.random_range(0..list.len()))
                    .copied()
                    .unwrap_or("word");
                match mode {
                    "first" => capitalize(word),
                    "all" => word.to_uppercase(),
                    "random" if rng.random_bool(0.5) => capitalize(word),
                    _ => word.to_owned(),
                }
            })
            .collect();
        if digits > 0 {
            parts.push(
                (0..digits)
                    .map(|_| char::from(b'0' + rng.random_range(0..10u8)))
                    .collect(),
            );
        }
        phrases.push(parts.join(separator));
    }
    let mut bits = entropy_bits(words, list.len()) + entropy_bits(digits, 10);
    if mode == "random" {
        bits += words as f64;
    }
    Ok(Output::with(
        phrases.join("\n"),
        json!({
            "passphrases": phrases,
            "words": words,
            "wordlist_size": list.len(),
            "entropy_bits": (bits * 10.0).round() / 10.0,
            "strength": strength_label(bits),
        }),
    ))
}

fn weak_pin(pin: &[u8]) -> bool {
    let same = pin.windows(2).all(|pair| pair.first() == pair.last());
    let steps: Vec<i16> = pin
        .windows(2)
        .map(|pair| {
            i16::from(pair.last().copied().unwrap_or(0))
                - i16::from(pair.first().copied().unwrap_or(0))
        })
        .collect();
    let rising = steps.iter().all(|step| *step == 1 || *step == -9);
    let falling = steps.iter().all(|step| *step == -1 || *step == 9);
    same || rising || falling
}

fn pin_generator(args: &Args) -> Result<Output> {
    let length = args.usize("length")?;
    let count = args.usize("count")?;
    let avoid = args.bool("avoid_weak");
    let mut rng = rand::rng();
    let mut pins = Vec::with_capacity(count);
    while pins.len() < count {
        let digits: Vec<u8> = (0..length).map(|_| rng.random_range(0..10u8)).collect();
        if avoid && weak_pin(&digits) {
            continue;
        }
        pins.push(
            digits
                .iter()
                .map(|digit| char::from(b'0' + digit))
                .collect::<String>(),
        );
    }
    let bits = entropy_bits(length, 10);
    Ok(Output::with(
        pins.join("\n"),
        json!({ "pins": pins, "length": length, "entropy_bits": (bits * 10.0).round() / 10.0 }),
    ))
}

fn secret_generator(args: &Args) -> Result<Output> {
    let bytes = args.usize("bytes")?;
    let count = args.usize("count")?;
    let encoding = args.str("encoding")?;
    let mut secrets = Vec::with_capacity(count);
    for _ in 0..count {
        let raw = random_bytes(bytes)?;
        secrets.push(match encoding {
            "base64" => BASE64.encode(&raw),
            "base64url" => BASE64URL_NOPAD.encode(&raw),
            _ => HEXLOWER.encode(&raw),
        });
    }
    Ok(Output::with(
        secrets.join("\n"),
        json!({ "secrets": secrets, "bytes": bytes, "encoding": encoding, "entropy_bits": bytes * 8 }),
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::spec::validate;

    fn run(name: &str, value: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map = value.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn passwords_respect_options() {
        let output = run(
            "password-generator",
            json!({ "length": 64, "count": 20, "no_symbols": true, "exclude_ambiguous": true }),
        )
        .unwrap();
        let list = output.data["passwords"].as_array().unwrap();
        assert_eq!(list.len(), 20);
        for item in list {
            let text = item.as_str().unwrap();
            assert_eq!(text.chars().count(), 64);
            assert!(text.chars().all(|c| c.is_ascii_alphanumeric()));
            assert!(!text.contains(['I', 'l', '1', 'O', '0', 'o']));
            assert!(text.chars().any(|c| c.is_ascii_digit()));
            assert!(text.chars().any(|c| c.is_ascii_uppercase()));
        }
        assert_eq!(output.data["pool_size"], 56);
        let only_digits = run(
            "password-generator",
            json!({ "length": 8, "no_lowercase": true, "no_uppercase": true, "no_symbols": true }),
        )
        .unwrap();
        assert_eq!(only_digits.data["entropy_bits"], 26.6);
        assert!(
            run(
                "password-generator",
                json!({ "no_lowercase": true, "no_uppercase": true, "no_symbols": true, "no_digits": true }),
            )
            .is_err()
        );
        assert!(run("password-generator", json!({ "length": 3 })).is_err());
        assert!(run("password-generator", json!({ "length": 1025 })).is_err());
    }

    #[test]
    fn passphrases_use_the_eff_list() {
        assert_eq!(EFF_LONG_WORDLIST.len(), 7776);
        assert_eq!(EFF_SHORT_WORDLIST_1.len(), 1296);
        assert_eq!(EFF_LONG_WORDLIST.first(), Some(&"abacus"));
        let output = run(
            "passphrase-generator",
            json!({ "words": 5, "separator": " ", "capitalize": "all", "digits": 2 }),
        )
        .unwrap();
        let parts: Vec<&str> = output.text.split(' ').collect();
        assert_eq!(parts.len(), 6);
        assert!(parts[5].chars().all(|c| c.is_ascii_digit()) && parts[5].len() == 2);
        assert_eq!(output.data["entropy_bits"], 71.3);
    }

    #[test]
    fn pins_and_secrets() {
        assert!(weak_pin(&[1, 2, 3, 4]) && weak_pin(&[7, 7, 7]) && weak_pin(&[9, 0, 1]));
        assert!(!weak_pin(&[1, 3, 2, 4]));
        let pins = run(
            "pin-generator",
            json!({ "length": 4, "count": 50, "avoid_weak": true }),
        )
        .unwrap();
        for pin in pins.data["pins"].as_array().unwrap() {
            assert_eq!(pin.as_str().unwrap().len(), 4);
        }
        let secret = run("secret-generator", json!({ "bytes": 16 })).unwrap();
        assert_eq!(secret.text.len(), 32);
        let secret = run(
            "secret-generator",
            json!({ "bytes": 32, "encoding": "base64url" }),
        )
        .unwrap();
        assert_eq!(secret.text.len(), 43);
    }
}
