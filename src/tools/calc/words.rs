use anyhow::Result;
use serde_json::json;

use super::bad;
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, short};
use crate::{aliases, examples, params};

const ONES: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];

const TENS: [&str; 10] = [
    "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

const SCALES: [&str; 22] = [
    "",
    "thousand",
    "million",
    "billion",
    "trillion",
    "quadrillion",
    "quintillion",
    "sextillion",
    "septillion",
    "octillion",
    "nonillion",
    "decillion",
    "undecillion",
    "duodecillion",
    "tredecillion",
    "quattuordecillion",
    "quindecillion",
    "sexdecillion",
    "septendecillion",
    "octodecillion",
    "novemdecillion",
    "vigintillion",
];

const MAX_DIGITS: usize = 66;

struct Currency {
    code: &'static str,
    major: &'static str,
    majors: &'static str,
    minor: &'static str,
    minors: &'static str,
    digits: u32,
}

const CURRENCIES: &[Currency] = &[
    Currency {
        code: "usd",
        major: "dollar",
        majors: "dollars",
        minor: "cent",
        minors: "cents",
        digits: 2,
    },
    Currency {
        code: "eur",
        major: "euro",
        majors: "euros",
        minor: "cent",
        minors: "cents",
        digits: 2,
    },
    Currency {
        code: "gbp",
        major: "pound",
        majors: "pounds",
        minor: "penny",
        minors: "pence",
        digits: 2,
    },
    Currency {
        code: "inr",
        major: "rupee",
        majors: "rupees",
        minor: "paisa",
        minors: "paise",
        digits: 2,
    },
    Currency {
        code: "cad",
        major: "dollar",
        majors: "dollars",
        minor: "cent",
        minors: "cents",
        digits: 2,
    },
    Currency {
        code: "aud",
        major: "dollar",
        majors: "dollars",
        minor: "cent",
        minors: "cents",
        digits: 2,
    },
    Currency {
        code: "nzd",
        major: "dollar",
        majors: "dollars",
        minor: "cent",
        minors: "cents",
        digits: 2,
    },
    Currency {
        code: "sgd",
        major: "dollar",
        majors: "dollars",
        minor: "cent",
        minors: "cents",
        digits: 2,
    },
    Currency {
        code: "chf",
        major: "franc",
        majors: "francs",
        minor: "centime",
        minors: "centimes",
        digits: 2,
    },
    Currency {
        code: "jpy",
        major: "yen",
        majors: "yen",
        minor: "",
        minors: "",
        digits: 0,
    },
    Currency {
        code: "cny",
        major: "yuan",
        majors: "yuan",
        minor: "fen",
        minors: "fen",
        digits: 2,
    },
    Currency {
        code: "aed",
        major: "dirham",
        majors: "dirhams",
        minor: "fils",
        minors: "fils",
        digits: 2,
    },
    Currency {
        code: "zar",
        major: "rand",
        majors: "rand",
        minor: "cent",
        minors: "cents",
        digits: 2,
    },
    Currency {
        code: "mxn",
        major: "peso",
        majors: "pesos",
        minor: "centavo",
        minors: "centavos",
        digits: 2,
    },
    Currency {
        code: "brl",
        major: "real",
        majors: "reais",
        minor: "centavo",
        minors: "centavos",
        digits: 2,
    },
    Currency {
        code: "pkr",
        major: "rupee",
        majors: "rupees",
        minor: "paisa",
        minors: "paise",
        digits: 2,
    },
    Currency {
        code: "none",
        major: "",
        majors: "",
        minor: "",
        minors: "",
        digits: 2,
    },
];

const CURRENCY_CODES: &[&str] = &[
    "usd", "eur", "gbp", "inr", "cad", "aud", "nzd", "sgd", "chf", "jpy", "cny", "aed", "zar",
    "mxn", "brl", "pkr", "none",
];

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "number-to-words",
            Category::Utilities,
            "Spell out a number in English words, including decimals, negatives, ordinals and numbers up to 66 digits",
            params![
                short("number", "Number such as 1234567.89 or -42; commas are ignored").len(1, 100).pos(),
                choice("system", "Grouping: international (million, billion) or indian (lakh, crore)", &["international", "indian"]).default("international"),
                choice("case", "Letter case", &["lower", "title", "upper", "sentence"]).default("lower"),
                flag("ordinal", "Write an ordinal (twenty-first) instead of a cardinal number"),
                flag("and", "British style: one hundred and twenty-three"),
            ],
            number_to_words,
        )
        .examples(examples![
            example("Decimal number", r##"{"number":"1234567.89"}"##).expect("one million two hundred thirty-four thousand five hundred sixty-seven point eight nine"),
            example("Ordinal", r##"{"number":"21","ordinal":true}"##).expect("twenty-first"),
            example("Indian grouping in title case", r##"{"number":"12345678","system":"indian","case":"title"}"##).expect("One Crore Twenty-Three Lakh"),
        ])
        .aliases(aliases![alias("number-speller", "Write numbers as words")]),
        Tool::new(
            "amount-in-words",
            Category::Utilities,
            "Write a money amount in words for cheques and invoices, in many currencies with international or Indian grouping",
            params![
                short("amount", "Amount such as 1234.50; commas are ignored").len(1, 60).pos(),
                choice("currency", "Currency", CURRENCY_CODES).default("usd"),
                choice("style", "words: ... Dollars and Fifty Cents; cheque: ... and 50/100 dollars", &["words", "cheque"]).default("words"),
                choice("system", "Grouping; auto uses lakh and crore for INR and PKR", &["auto", "international", "indian"]).default("auto"),
                flag("only", "End with \"Only\", as cheques often do"),
            ],
            amount_in_words,
        )
        .examples(examples![
            example("Dollars and cents", r##"{"amount":"1234.50"}"##).expect("One Thousand Two Hundred Thirty-Four Dollars and Fifty Cents"),
            example("Rupees for a cheque", r##"{"amount":"150000","currency":"inr","only":true}"##).expect("One Lakh Fifty Thousand Rupees Only"),
            example("Cheque style in euros", r##"{"amount":"99.99","currency":"eur","style":"cheque"}"##).expect("Ninety-nine and 99/100 euros"),
        ])
        .aliases(aliases![
            alias("check-writer", "Spell out an amount for a cheque"),
            alias("cheque-amount-in-words", "Amount in words for a cheque"),
            alias("currency-to-words", "Money amounts written as words"),
        ]),
    ]
}

fn below_thousand(n: usize, british_and: bool) -> String {
    let hundreds = n / 100;
    let rest = n % 100;
    let mut parts = Vec::new();
    if hundreds > 0 {
        parts.push(format!(
            "{} hundred",
            ONES.get(hundreds).copied().unwrap_or_default()
        ));
    }
    if rest > 0 {
        if hundreds > 0 && british_and {
            parts.push("and".to_owned());
        }
        parts.push(below_hundred(rest));
    }
    parts.join(" ")
}

fn below_hundred(n: usize) -> String {
    if n < 20 {
        return ONES.get(n).copied().unwrap_or_default().to_owned();
    }
    let tens = TENS.get(n / 10).copied().unwrap_or_default();
    if n.is_multiple_of(10) {
        tens.to_owned()
    } else {
        format!("{tens}-{}", ONES.get(n % 10).copied().unwrap_or_default())
    }
}

fn chunk_value(digits: &str) -> usize {
    digits.parse().unwrap_or(0)
}

fn international(digits: &str, british_and: bool) -> String {
    let digits = digits.trim_start_matches('0');
    if digits.is_empty() {
        return "zero".to_owned();
    }
    let chars: Vec<char> = digits.chars().collect();
    let mut groups: Vec<String> = Vec::new();
    let mut end = chars.len();
    while end > 0 {
        let start = end.saturating_sub(3);
        groups.push(chars.get(start..end).unwrap_or_default().iter().collect());
        end = start;
    }
    let mut parts = Vec::new();
    for (index, group) in groups.iter().enumerate().rev() {
        let value = chunk_value(group);
        if value == 0 {
            continue;
        }
        let mut words = below_thousand(value, british_and);
        if index == 0 && british_and && value < 100 && groups.len() > 1 {
            words = format!("and {words}");
        }
        let scale = SCALES.get(index).copied().unwrap_or_default();
        parts.push(if scale.is_empty() {
            words
        } else {
            format!("{words} {scale}")
        });
    }
    parts.join(" ")
}

fn indian(digits: &str, british_and: bool) -> String {
    let digits = digits.trim_start_matches('0');
    if digits.is_empty() {
        return "zero".to_owned();
    }
    let len = digits.len();
    if len > 7 {
        let (high, low) = digits.split_at(len - 7);
        let high_words = indian(high, british_and);
        let low_words = indian_low(low, british_and);
        return if low_words.is_empty() {
            format!("{high_words} crore")
        } else {
            format!("{high_words} crore {low_words}")
        };
    }
    indian_low(digits, british_and)
}

fn indian_low(digits: &str, british_and: bool) -> String {
    let value = chunk_value(digits);
    let lakhs = value / 100_000;
    let thousands = (value / 1000) % 100;
    let rest = value % 1000;
    let mut parts = Vec::new();
    if lakhs > 0 {
        parts.push(format!("{} lakh", below_hundred(lakhs)));
    }
    if thousands > 0 {
        parts.push(format!("{} thousand", below_hundred(thousands)));
    }
    if rest > 0 {
        parts.push(below_thousand(rest, british_and));
    }
    parts.join(" ")
}

fn spell(digits: &str, indian_system: bool, british_and: bool) -> String {
    if indian_system {
        indian(digits, british_and)
    } else {
        international(digits, british_and)
    }
}

fn ordinal(words: &str) -> String {
    let split = words.rfind([' ', '-']).map_or(0, |index| index + 1);
    let (head, last) = words.split_at(split);
    let replaced = match last {
        "one" => "first".to_owned(),
        "two" => "second".to_owned(),
        "three" => "third".to_owned(),
        "five" => "fifth".to_owned(),
        "eight" => "eighth".to_owned(),
        "nine" => "ninth".to_owned(),
        "twelve" => "twelfth".to_owned(),
        other if other.ends_with('y') => format!("{}ieth", other.trim_end_matches('y')),
        other => format!("{other}th"),
    };
    format!("{head}{replaced}")
}

fn apply_case(text: &str, case: &str) -> String {
    match case {
        "upper" => text.to_uppercase(),
        "title" => text
            .split(' ')
            .map(|word| {
                if word == "and" {
                    return word.to_owned();
                }
                word.split('-')
                    .map(capitalize)
                    .collect::<Vec<_>>()
                    .join("-")
            })
            .collect::<Vec<_>>()
            .join(" "),
        "sentence" => capitalize(text),
        _ => text.to_owned(),
    }
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

struct Parsed {
    negative: bool,
    int: String,
    frac: String,
}

fn parse_decimal(raw: &str, name: &str) -> Result<Parsed> {
    let cleaned: String = raw
        .chars()
        .filter(|c| !matches!(c, ',' | '_' | ' '))
        .collect();
    let (negative, body) = match cleaned.strip_prefix('-') {
        Some(rest) => (true, rest.to_owned()),
        None => (
            false,
            cleaned.strip_prefix('+').unwrap_or(&cleaned).to_owned(),
        ),
    };
    let (int, frac) = body.split_once('.').unwrap_or((&body, ""));
    let valid = !(int.is_empty() && frac.is_empty())
        && int.chars().all(|c| c.is_ascii_digit())
        && frac.chars().all(|c| c.is_ascii_digit());
    if !valid {
        return Err(bad(format!(
            "`{name}`: \"{}\" is not a plain decimal number",
            raw.trim()
        )));
    }
    let int = int.trim_start_matches('0');
    let int = if int.is_empty() { "0" } else { int };
    if int.len() > MAX_DIGITS {
        return Err(bad(format!(
            "`{name}` has more than {MAX_DIGITS} digits before the decimal point"
        )));
    }
    if frac.len() > 30 {
        return Err(bad(format!("`{name}` has more than 30 decimal places")));
    }
    Ok(Parsed {
        negative,
        int: int.to_owned(),
        frac: frac.to_owned(),
    })
}

pub(super) fn words_for(raw: &str, indian_system: bool, british_and: bool) -> Result<String> {
    let parsed = parse_decimal(raw, "number")?;
    let mut text = spell(&parsed.int, indian_system, british_and);
    if !parsed.frac.is_empty() {
        let digits: Vec<&str> = parsed
            .frac
            .chars()
            .filter_map(|c| c.to_digit(10).and_then(|d| ONES.get(d as usize).copied()))
            .collect();
        text = format!("{text} point {}", digits.join(" "));
    }
    let is_zero = parsed.int == "0" && parsed.frac.chars().all(|c| c == '0');
    if parsed.negative && !is_zero {
        text = format!("minus {text}");
    }
    Ok(text)
}

fn number_to_words(args: &Args) -> Result<Output> {
    let raw = args.str("number")?;
    let indian_system = args.str("system")? == "indian";
    let british_and = args.bool("and");
    let parsed = parse_decimal(raw, "number")?;
    let mut words = words_for(raw, indian_system, british_and)?;
    if args.bool("ordinal") {
        if !parsed.frac.is_empty() || parsed.negative {
            return Err(bad("ordinals need a whole number that is not negative"));
        }
        words = ordinal(&words);
    }
    let words = apply_case(&words, args.str("case")?);
    Ok(Output::with(
        words.clone(),
        json!({
            "input": raw,
            "words": words,
            "integer_part": parsed.int,
            "fractional_part": parsed.frac,
            "negative": parsed.negative,
        }),
    ))
}

fn amount_in_words(args: &Args) -> Result<Output> {
    let raw = args.str("amount")?;
    let code = args.str("currency")?;
    let currency = CURRENCIES
        .iter()
        .find(|currency| currency.code == code)
        .ok_or_else(|| bad(format!("unknown currency {code}")))?;
    let parsed = parse_decimal(raw, "amount")?;
    if parsed.negative {
        return Err(bad("`amount` must not be negative"));
    }
    let digits = currency.digits as usize;
    if parsed.frac.len() > digits && parsed.frac.chars().skip(digits).any(|c| c != '0') {
        return Err(bad(if digits == 0 {
            format!(
                "`amount` must be a whole number for {}",
                code.to_uppercase()
            )
        } else {
            format!(
                "`amount` has more than {digits} decimal places for {}",
                code.to_uppercase()
            )
        }));
    }
    let minor_digits: String = format!("{:0<digits$}", parsed.frac)
        .chars()
        .take(digits)
        .collect();
    let minor: usize = if digits == 0 {
        0
    } else {
        minor_digits.parse().unwrap_or(0)
    };
    let indian_system = match args.str("system")? {
        "indian" => true,
        "international" => false,
        _ => matches!(code, "inr" | "pkr"),
    };
    let major_words = spell(&parsed.int, indian_system, false);
    let major_unit = if parsed.int == "1" {
        currency.major
    } else {
        currency.majors
    };
    let minor_unit = if minor == 1 {
        currency.minor
    } else {
        currency.minors
    };
    let join_unit = |words: &str, unit: &str| {
        if unit.is_empty() {
            words.to_owned()
        } else {
            format!("{words} {unit}")
        }
    };
    let mut words_style = join_unit(&major_words, major_unit);
    if minor > 0 {
        words_style = format!(
            "{words_style} and {}",
            join_unit(&below_hundred(minor), minor_unit)
        );
    }
    let mut words_style = apply_case(&words_style, "title");
    let fraction = if digits == 0 {
        String::new()
    } else {
        format!(" and {minor_digits}/1{}", "0".repeat(digits))
    };
    let mut cheque = format!("{}{fraction}", capitalize(&major_words));
    if !currency.majors.is_empty() {
        cheque = format!("{cheque} {}", currency.majors);
    }
    if args.bool("only") {
        words_style.push_str(" Only");
        cheque.push_str(" only");
    }
    let numeric = if digits == 0 {
        super::group(&parsed.int)
    } else {
        format!("{}.{minor_digits}", super::group(&parsed.int))
    };
    let text = if args.str("style")? == "cheque" {
        cheque.clone()
    } else {
        words_style.clone()
    };
    Ok(Output::with(
        text,
        json!({
            "amount": numeric,
            "currency": code.to_uppercase(),
            "words": words_style,
            "cheque": cheque,
            "major": parsed.int,
            "minor": minor,
            "system": if indian_system { "indian" } else { "international" },
        }),
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::tools::calc::testing::run_in;

    fn run(name: &str, args: serde_json::Value) -> anyhow::Result<Output> {
        run_in(&tools(), name, args)
    }

    #[test]
    fn spells_numbers() {
        assert_eq!(
            run("number-to-words", json!({ "number": "1,234,567.89" }))
                .unwrap()
                .text,
            "one million two hundred thirty-four thousand five hundred sixty-seven point eight nine"
        );
        assert_eq!(
            run("number-to-words", json!({ "number": "0" }))
                .unwrap()
                .text,
            "zero"
        );
        assert_eq!(
            run("number-to-words", json!({ "number": "-15" }))
                .unwrap()
                .text,
            "minus fifteen"
        );
        assert_eq!(
            run("number-to-words", json!({ "number": "1000000000000" }))
                .unwrap()
                .text,
            "one trillion"
        );
        assert_eq!(
            run("number-to-words", json!({ "number": "123", "and": true }))
                .unwrap()
                .text,
            "one hundred and twenty-three"
        );
        assert_eq!(
            run("number-to-words", json!({ "number": "1005", "and": true }))
                .unwrap()
                .text,
            "one thousand and five"
        );
        assert_eq!(
            run(
                "number-to-words",
                json!({ "number": "21", "ordinal": true })
            )
            .unwrap()
            .text,
            "twenty-first"
        );
        assert_eq!(
            run(
                "number-to-words",
                json!({ "number": "40", "ordinal": true })
            )
            .unwrap()
            .text,
            "fortieth"
        );
        assert_eq!(
            run(
                "number-to-words",
                json!({ "number": "12500000", "system": "indian" })
            )
            .unwrap()
            .text,
            "one crore twenty-five lakh"
        );
        assert!(run("number-to-words", json!({ "number": "1e5" })).is_err());
        let max = "9".repeat(66);
        assert!(
            run("number-to-words", json!({ "number": max }))
                .unwrap()
                .text
                .starts_with("nine hundred ninety-nine vigintillion")
        );
    }

    #[test]
    fn writes_amounts() {
        let out = run("amount-in-words", json!({ "amount": "1234.50" })).unwrap();
        assert_eq!(
            out.text,
            "One Thousand Two Hundred Thirty-Four Dollars and Fifty Cents"
        );
        let out = run(
            "amount-in-words",
            json!({ "amount": "1234.5", "style": "cheque" }),
        )
        .unwrap();
        assert_eq!(
            out.text,
            "One thousand two hundred thirty-four and 50/100 dollars"
        );
        let out = run(
            "amount-in-words",
            json!({ "amount": "150000", "currency": "inr", "only": true }),
        )
        .unwrap();
        assert_eq!(out.text, "One Lakh Fifty Thousand Rupees Only");
        let out = run(
            "amount-in-words",
            json!({ "amount": "1.01", "currency": "gbp" }),
        )
        .unwrap();
        assert_eq!(out.text, "One Pound and One Penny");
        assert!(run("amount-in-words", json!({ "amount": "1.234" })).is_err());
        assert!(run("amount-in-words", json!({ "amount": "-5" })).is_err());
    }

    #[test]
    fn spells_extreme_numbers() {
        let words = |args: serde_json::Value| run("number-to-words", args).unwrap().text;
        let largest = "9".repeat(66);
        let text = words(json!({ "number": largest }));
        assert!(
            text.starts_with(
                "nine hundred ninety-nine vigintillion nine hundred ninety-nine novemdecillion"
            ),
            "{text}"
        );
        assert!(
            text.ends_with("nine hundred ninety-nine thousand nine hundred ninety-nine"),
            "{text}"
        );
        assert_eq!(
            words(json!({ "number": format!("1{}", "0".repeat(65)) })),
            "one hundred vigintillion"
        );
        assert!(
            run(
                "number-to-words",
                json!({ "number": format!("1{}", "0".repeat(66)) })
            )
            .is_err()
        );
        assert_eq!(words(json!({ "number": "1000001" })), "one million one");
        assert_eq!(words(json!({ "number": "1010" })), "one thousand ten");
        assert_eq!(
            words(json!({ "number": "101", "and": true })),
            "one hundred and one"
        );
        assert_eq!(words(json!({ "number": "0.05" })), "zero point zero five");
        assert_eq!(words(json!({ "number": "-0" })), "zero");
        assert_eq!(words(json!({ "number": "00012" })), "twelve");
        assert_eq!(
            words(json!({ "number": "10000000000", "system": "indian" })),
            "one thousand crore"
        );
        assert_eq!(
            words(json!({ "number": "1234567", "case": "upper" })),
            "ONE MILLION TWO HUNDRED THIRTY-FOUR THOUSAND FIVE HUNDRED SIXTY-SEVEN"
        );
        for (number, ordinal) in [
            ("0", "zeroth"),
            ("1", "first"),
            ("2", "second"),
            ("3", "third"),
            ("5", "fifth"),
            ("8", "eighth"),
            ("9", "ninth"),
            ("12", "twelfth"),
            ("20", "twentieth"),
            ("21", "twenty-first"),
            ("100", "one hundredth"),
            ("112", "one hundred twelfth"),
            ("1000000", "one millionth"),
        ] {
            assert_eq!(words(json!({ "number": number, "ordinal": true })), ordinal);
        }
        for bad in ["1e3", "1.2.3", "abc", "--5", "1,2.3.4"] {
            assert!(
                run("number-to-words", json!({ "number": bad })).is_err(),
                "{bad}"
            );
        }
        assert!(
            run(
                "number-to-words",
                json!({ "number": "1.5", "ordinal": true })
            )
            .is_err()
        );
    }

    #[test]
    fn writes_amounts_in_many_currencies() {
        let amount = |args: serde_json::Value| run("amount-in-words", args).unwrap().text;
        assert_eq!(amount(json!({ "amount": "0" })), "Zero Dollars");
        assert_eq!(
            amount(json!({ "amount": "0.01" })),
            "Zero Dollars and One Cent"
        );
        assert_eq!(amount(json!({ "amount": "1" })), "One Dollar");
        assert_eq!(
            amount(json!({ "amount": "1.5", "currency": "gbp" })),
            "One Pound and Fifty Pence"
        );
        assert_eq!(
            amount(json!({ "amount": "100", "currency": "jpy" })),
            "One Hundred Yen"
        );
        assert_eq!(
            amount(json!({ "amount": "2500000", "currency": "inr", "style": "cheque" })),
            "Twenty-five lakh and 00/100 rupees"
        );
        assert_eq!(
            amount(json!({ "amount": "1000000", "currency": "eur", "system": "indian" })),
            "Ten Lakh Euros"
        );
        assert_eq!(
            amount(json!({ "amount": "1", "style": "cheque", "only": true })),
            "One and 00/100 dollars only"
        );
        assert_eq!(
            amount(json!({ "amount": "12.50" })),
            amount(json!({ "amount": "12.5" }))
        );
        let error = run(
            "amount-in-words",
            json!({ "amount": "100.5", "currency": "jpy" }),
        )
        .unwrap_err()
        .to_string();
        assert_eq!(error, "`amount` must be a whole number for JPY");
        assert!(run("amount-in-words", json!({ "amount": "0.005" })).is_err());
    }
}
