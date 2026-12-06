use std::collections::{BTreeMap, HashMap};

use anyhow::Result;
use num_bigint::{BigInt, BigUint};
use num_integer::Integer as _;
use num_rational::BigRational;
use num_traits::{One as _, Pow as _, Signed as _, ToPrimitive as _, Zero as _};
use serde_json::{Value, json};

use super::expr::{Expr, Op, parse};
use super::{bad, clean, num, parse_number, parse_numbers, pct, report, split_items};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, float, int, short, text};
use crate::{aliases, examples, params};

const BIG: f64 = 1e15;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "percentage-calculator",
            Category::Utilities,
            "Work out X% of Y, X as a percent of Y, Y increased or decreased by X%, or the whole when X is P% of it",
            params![
                choice("mode", "of: X% of Y; what-percent: X is what % of Y; increase/decrease: Y changed by X%; whole: X is Y% of what", &["of", "what-percent", "increase", "decrease", "whole"]).default("of"),
                float("x", "First number (the percent for of/increase/decrease, the part for what-percent/whole)", -BIG, BIG),
                float("y", "Second number (the base, or the percent for whole)", -BIG, BIG),
            ],
            percentage,
        )
        .examples(examples![
            example("15% of 80", r##"{"x":15,"y":80}"##).expect("15% of 80 = 12"),
            example("What percent", r##"{"mode":"what-percent","x":30,"y":120}"##).expect("30 is 25% of 120"),
            example("Increase by 10%", r##"{"mode":"increase","x":10,"y":250}"##).expect("250 increased by 10% = 275"),
        ])
        .aliases(aliases![
            alias("percent-calculator", "Percentages of numbers"),
            alias("percent-of", "What is X% of Y").preset(&[("mode", "of")]),
            alias("what-percent", "X is what percent of Y").preset(&[("mode", "what-percent")]),
            alias("percentage-increase", "Increase a number by a percent").preset(&[("mode", "increase")]),
            alias("percentage-decrease", "Decrease a number by a percent").preset(&[("mode", "decrease")]),
        ]),
        Tool::new(
            "percentage-change",
            Category::Utilities,
            "Percent change and percent difference between an old and a new value",
            params![
                float("from", "Old value", -BIG, BIG),
                float("to", "New value", -BIG, BIG),
            ],
            percentage_change,
        )
        .examples(examples![
            example("From 80 to 100", r##"{"from":80,"to":100}"##).expect("Percent change:      25%"),
        ])
        .aliases(aliases![
            alias("percent-change", "Percent increase or decrease from one value to another"),
            alias("percentage-difference", "Percent difference between two values"),
        ]),
        Tool::new(
            "ratio-calculator",
            Category::Utilities,
            "Simplify a ratio A:B and scale it to a new A or B",
            params![
                float("a", "First term", 0.0, BIG),
                float("b", "Second term", 0.0, BIG),
                float("scale_a", "Scale so the first term becomes this, and solve the second", 0.0, BIG).optional(),
                float("scale_b", "Scale so the second term becomes this, and solve the first", 0.0, BIG).optional(),
            ],
            ratio,
        )
        .examples(examples![
            example("Simplify and scale", r##"{"a":1920,"b":1080,"scale_a":1280}"##).expect("Scaled:      1280:720"),
        ])
        .aliases(aliases![alias("ratio-simplifier", "Reduce a ratio to lowest terms")]),
        Tool::new(
            "proportion-calculator",
            Category::Utilities,
            "Solve A/B = C/X for X (the rule of three)",
            params![
                float("a", "A in A/B = C/X", -BIG, BIG),
                float("b", "B in A/B = C/X", -BIG, BIG),
                float("c", "C in A/B = C/X", -BIG, BIG),
            ],
            proportion,
        )
        .examples(examples![
            example("Rule of three", r##"{"a":3,"b":4,"c":9}"##).expect("X = 4 * 9 / 3 = 12"),
        ])
        .aliases(aliases![alias("rule-of-three", "Solve a direct proportion")]),
        Tool::new(
            "average-calculator",
            Category::Utilities,
            "Mean, median, mode, range, sum, standard deviation, variance, geometric and harmonic mean of a list of numbers",
            params![text("values", "Numbers separated by commas, spaces or new lines").len(1, 1_000_000).pos()],
            average,
        )
        .examples(examples![
            example("Statistics of a list", r##"{"values":"4, 8, 15, 16, 23, 42"}"##).expect("Median:                 15.5"),
        ])
        .aliases(aliases![
            alias("mean-median-mode", "Mean, median and mode of numbers"),
        ]),
        Tool::new(
            "weighted-average",
            Category::Utilities,
            "Weighted mean of values, for grades, prices or portfolio returns",
            params![
                short("values", "Values separated by commas or spaces").len(1, 20_000).pos(),
                short("weights", "Weights in the same order, as many as values").len(1, 20_000),
            ],
            weighted_average,
        )
        .examples(examples![
            example("Weighted grades", r##"{"values":"90 80 70","weights":"0.5 0.3 0.2"}"##).expect("Weighted average:       83"),
        ])
        .aliases(aliases![alias("weighted-average-calculator", "Weighted mean of values")]),
        Tool::new(
            "prime-checker",
            Category::Utilities,
            "Check whether a number is prime, factorize it, count divisors and find the next and previous primes",
            params![int("number", "Whole number to check", 0, i64::MAX).pos()],
            prime_checker,
        )
        .examples(examples![
            example("A prime", r##"{"number":97}"##).expect("97 is prime"),
            example("Factorize", r##"{"number":360}"##).expect("2^3 x 3^2 x 5"),
        ])
        .aliases(aliases![
            alias("prime-factorization", "Break a number into prime factors"),
            alias("next-prime", "Next and previous prime numbers"),
        ]),
        Tool::new(
            "gcd-lcm",
            Category::Utilities,
            "Greatest common divisor and least common multiple of whole numbers",
            params![short("numbers", "Two or more whole numbers separated by commas or spaces").len(1, 5_000).pos()],
            gcd_lcm,
        )
        .examples(examples![
            example("Three numbers", r##"{"numbers":"12, 18, 30"}"##).expect("LCM:        180"),
        ])
        .aliases(aliases![
            alias("gcd-calculator", "Greatest common divisor (HCF)"),
            alias("lcm-calculator", "Least common multiple"),
            alias("hcf-calculator", "Highest common factor"),
        ]),
        Tool::new(
            "factorial-calculator",
            Category::Utilities,
            "Exact factorial n! for n up to 20000, with digit count and trailing zeros",
            params![int("n", "Whole number", 0, 20_000).pos()],
            factorial_calculator,
        )
        .examples(examples![
            example("20 factorial", r##"{"n":20}"##).expect("20! = 2432902008176640000"),
            example("Digits of 1000!", r##"{"n":1000}"##).expect("digits: 2568"),
        ])
        .aliases(aliases![alias("factorial", "Exact factorial of a number")]),
        Tool::new(
            "exponent-calculator",
            Category::Utilities,
            "Raise a base to a power, exactly for whole numbers (big integers) and in floating point otherwise",
            params![
                float("base", "Base", -BIG, BIG),
                float("exponent", "Exponent", -1e6, 1e6),
            ],
            exponent,
        )
        .examples(examples![
            example("Exact big integer", r##"{"base":2,"exponent":64}"##).expect("2^64 = 18446744073709551616"),
            example("Decimal growth", r##"{"base":1.05,"exponent":10}"##).expect("1.05^10 = 1.62889462678"),
        ])
        .aliases(aliases![
            alias("power-calculator", "Base to the power of an exponent"),
            alias("exponents", "Calculate powers"),
        ]),
        Tool::new(
            "logarithm-calculator",
            Category::Utilities,
            "Logarithm of a number in any base, plus ln, log10 and log2",
            params![
                float("value", "Positive number to take the logarithm of", 0.0, 1e300).pos(),
                float("base", "Logarithm base (positive, not 1)", 0.0, 1e300).default("10"),
            ],
            logarithm,
        )
        .examples(examples![
            example("Base 2", r##"{"value":1024,"base":2}"##).expect("log_2(1024):  10"),
            example("Common logarithm", r##"{"value":1000}"##).expect("log_10(1000):  3"),
        ])
        .aliases(aliases![alias("log-calculator", "Logarithm in any base")]),
        Tool::new(
            "modulo-calculator",
            Category::Utilities,
            "Remainder and modulo of a division, with truncated, floored and Euclidean conventions",
            params![
                int("a", "Dividend", -1_000_000_000_000_000_000, 1_000_000_000_000_000_000),
                int("b", "Divisor (not zero)", -1_000_000_000_000_000_000, 1_000_000_000_000_000_000),
            ],
            modulo,
        )
        .examples(examples![
            example("Negative dividend", r##"{"a":-7,"b":3}"##).expect("-7 = 3 x -3 + 2"),
        ])
        .aliases(aliases![alias("mod-calculator", "A mod B")]),
        Tool::new(
            "quadratic-solver",
            Category::Utilities,
            "Solve ax^2 + bx + c = 0 with real or complex roots, discriminant and vertex",
            params![
                float("a", "Coefficient of x^2 (not zero)", -1e12, 1e12),
                float("b", "Coefficient of x", -1e12, 1e12),
                float("c", "Constant term", -1e12, 1e12),
            ],
            quadratic,
        )
        .examples(examples![
            example("Two real roots", r##"{"a":1,"b":-3,"c":2}"##).expect("x1 = 2"),
            example("Complex roots", r##"{"a":1,"b":2,"c":5}"##).expect("two complex roots"),
        ])
        .aliases(aliases![alias("quadratic-equation-solver", "Roots of a quadratic equation")]),
        Tool::new(
            "fraction-calculator",
            Category::Utilities,
            "Exact fraction arithmetic: add, subtract, multiply, divide and raise fractions, with the simplified fraction, mixed number and repeating decimal",
            params![short("expression", "Expression such as 1/2 + 3/4 * (2/3)^2; decimals like 0.25 are exact").len(1, 2_000).pos()],
            fraction,
        )
        .examples(examples![
            example("Add fractions", r##"{"expression":"1/2 + 3/4"}"##).expect("Mixed number:  1 1/4"),
            example("Decimals stay exact", r##"{"expression":"0.75 * 2/3"}"##).expect("Result:        1/2"),
        ])
        .aliases(aliases![
            alias("fraction-simplifier", "Reduce a fraction to lowest terms"),
            alias("decimal-to-fraction", "Turn a decimal into an exact fraction"),
        ]),
        Tool::new(
            "roman-numerals",
            Category::Utilities,
            "Convert numbers 1 to 3999 to Roman numerals and Roman numerals back to numbers",
            params![short("input", "A number like 2026 or a numeral like MMXXVI").len(1, 20).pos()],
            roman_numerals,
        )
        .examples(examples![
            example("Number to numeral", r##"{"input":"1994"}"##).expect("1994 = MCMXCIV"),
            example("Numeral to number", r##"{"input":"MMXXVI"}"##).expect("MMXXVI = 2026"),
        ])
        .aliases(aliases![
            alias("roman-numeral-converter", "Numbers to and from Roman numerals"),
            alias("roman-to-number", "Read a Roman numeral"),
            alias("number-to-roman", "Write a number as a Roman numeral"),
        ]),
    ]
}

fn percentage(args: &Args) -> Result<Output> {
    let mode = args.str("mode")?;
    let x = args.f64("x")?;
    let y = args.f64("y")?;
    let (result, sentence, formula) = match mode {
        "of" => {
            let result = x / 100.0 * y;
            (
                result,
                format!("{}% of {} = {}", num(x), num(y), num(result)),
                "x / 100 * y",
            )
        }
        "what-percent" => {
            if y == 0.0 {
                return Err(bad("`y` must not be zero: nothing is a percent of 0"));
            }
            let result = x / y * 100.0;
            (
                result,
                format!("{} is {}% of {}", num(x), num(result), num(y)),
                "x / y * 100",
            )
        }
        "increase" => {
            let result = y * (1.0 + x / 100.0);
            (
                result,
                format!("{} increased by {}% = {}", num(y), num(x), num(result)),
                "y * (1 + x / 100)",
            )
        }
        "decrease" => {
            let result = y * (1.0 - x / 100.0);
            (
                result,
                format!("{} decreased by {}% = {}", num(y), num(x), num(result)),
                "y * (1 - x / 100)",
            )
        }
        _ => {
            if y == 0.0 {
                return Err(bad("`y` (the percent) must not be zero"));
            }
            let result = x / (y / 100.0);
            (
                result,
                format!("{} is {}% of {}", num(x), num(y), num(result)),
                "x / (y / 100)",
            )
        }
    };
    Ok(Output::with(
        sentence.clone(),
        json!({ "mode": mode, "x": clean(x), "y": clean(y), "result": clean(result), "formula": formula, "sentence": sentence }),
    ))
}

fn percentage_change(args: &Args) -> Result<Output> {
    let from = args.f64("from")?;
    let to = args.f64("to")?;
    if from == 0.0 {
        return Err(bad(
            "`from` must not be zero: a change from 0 has no percentage",
        ));
    }
    let change = to - from;
    let percent = change / from.abs() * 100.0;
    let mean = f64::midpoint(from.abs(), to.abs());
    let difference = if mean == 0.0 {
        0.0
    } else {
        change.abs() / mean * 100.0
    };
    let direction = if change > 0.0 {
        "increase"
    } else if change < 0.0 {
        "decrease"
    } else {
        "no change"
    };
    let text = report(&[
        ("Change", format!("{} ({direction})", num(change))),
        ("Percent change", pct(percent)),
        ("Percent difference", pct(difference)),
        ("Multiplier", format!("{}x", num(to / from))),
    ]);
    Ok(Output::with(
        text,
        json!({
            "from": clean(from),
            "to": clean(to),
            "change": clean(change),
            "percent_change": clean(percent),
            "percent_difference": clean(difference),
            "multiplier": clean(to / from),
            "direction": direction,
        }),
    ))
}

fn integer_ratio(a: f64, b: f64) -> Option<(u128, u128)> {
    let mut scale = 1.0;
    for _ in 0..9 {
        let sa = a * scale;
        let sb = b * scale;
        if (sa - sa.round()).abs() < 1e-9 && (sb - sb.round()).abs() < 1e-9 {
            break;
        }
        scale *= 10.0;
    }
    let ia = (a * scale).round() as u128;
    let ib = (b * scale).round() as u128;
    if ia == 0 || ib == 0 {
        return None;
    }
    let divisor = ia.gcd(&ib).max(1);
    Some((ia / divisor, ib / divisor))
}

fn ratio(args: &Args) -> Result<Output> {
    let a = args.f64("a")?;
    let b = args.f64("b")?;
    if a == 0.0 || b == 0.0 {
        return Err(bad("both terms of the ratio must be greater than zero"));
    }
    if args.has("scale_a") && args.has("scale_b") {
        return Err(bad("give `scale_a` or `scale_b`, not both"));
    }
    let (sa, sb) = integer_ratio(a, b).map_or_else(
        || {
            let smaller = a.min(b);
            (num(a / smaller), num(b / smaller))
        },
        |(sa, sb)| (sa.to_string(), sb.to_string()),
    );
    let mut rows = vec![
        ("Simplified", format!("{sa}:{sb}")),
        ("As 1:n", format!("1:{}", num(b / a))),
        ("As n:1", format!("{}:1", num(a / b))),
        ("A / B", num(a / b)),
        (
            "Shares",
            format!(
                "{} / {}",
                pct(a / (a + b) * 100.0),
                pct(b / (a + b) * 100.0)
            ),
        ),
    ];
    let mut scaled = Value::Null;
    if let Some(target) = args.opt_f64("scale_a") {
        let other = target * b / a;
        rows.push(("Scaled", format!("{}:{}", num(target), num(other))));
        scaled = json!({ "a": clean(target), "b": clean(other) });
    }
    if let Some(target) = args.opt_f64("scale_b") {
        let other = target * a / b;
        rows.push(("Scaled", format!("{}:{}", num(other), num(target))));
        scaled = json!({ "a": clean(other), "b": clean(target) });
    }
    Ok(Output::with(
        report(&rows),
        json!({
            "a": clean(a),
            "b": clean(b),
            "simplified": format!("{sa}:{sb}"),
            "simplified_a": sa,
            "simplified_b": sb,
            "quotient": clean(a / b),
            "share_a": clean(a / (a + b) * 100.0),
            "share_b": clean(b / (a + b) * 100.0),
            "scaled": scaled,
        }),
    ))
}

fn proportion(args: &Args) -> Result<Output> {
    let a = args.f64("a")?;
    let b = args.f64("b")?;
    let c = args.f64("c")?;
    if a == 0.0 {
        return Err(bad("`a` must not be zero"));
    }
    let x = b * c / a;
    let text = format!(
        "{}/{} = {}/X  =>  X = {} * {} / {} = {}",
        num(a),
        num(b),
        num(c),
        num(b),
        num(c),
        num(a),
        num(x)
    );
    Ok(Output::with(
        text,
        json!({ "a": clean(a), "b": clean(b), "c": clean(c), "x": clean(x), "formula": "x = b * c / a" }),
    ))
}

fn median(sorted: &[f64]) -> f64 {
    let n = sorted.len();
    if n == 0 {
        return 0.0;
    }
    let mid = n / 2;
    if n % 2 == 1 {
        sorted.get(mid).copied().unwrap_or_default()
    } else {
        f64::midpoint(
            sorted.get(mid - 1).copied().unwrap_or_default(),
            sorted.get(mid).copied().unwrap_or_default(),
        )
    }
}

fn average(args: &Args) -> Result<Output> {
    let values = parse_numbers(args.str("values")?, "values", 1, 100_000)?;
    let n = values.len() as f64;
    let sum: f64 = values.iter().sum();
    let mean = sum / n;
    let mut sorted = values.clone();
    sorted.sort_by(f64::total_cmp);
    let min = sorted.first().copied().unwrap_or_default();
    let max = sorted.last().copied().unwrap_or_default();
    let med = median(&sorted);
    let mut counts: HashMap<u64, (f64, usize)> = HashMap::new();
    for value in &values {
        counts.entry(value.to_bits()).or_insert((*value, 0)).1 += 1;
    }
    let top = counts.values().map(|(_, count)| *count).max().unwrap_or(0);
    let mut modes: Vec<f64> = if top > 1 {
        counts
            .values()
            .filter(|(_, count)| *count == top)
            .map(|(value, _)| *value)
            .collect()
    } else {
        Vec::new()
    };
    modes.sort_by(f64::total_cmp);
    let squares: f64 = values.iter().map(|value| (value - mean).powi(2)).sum();
    let population_variance = squares / n;
    let sample_variance = if values.len() > 1 {
        Some(squares / (n - 1.0))
    } else {
        None
    };
    let geometric = if values.iter().all(|value| *value > 0.0) {
        Some((values.iter().map(|value| value.ln()).sum::<f64>() / n).exp())
    } else {
        None
    };
    let harmonic = if values.iter().all(|value| *value > 0.0) {
        Some(n / values.iter().map(|value| 1.0 / value).sum::<f64>())
    } else {
        None
    };
    let lower: Vec<f64> = sorted.iter().take(sorted.len() / 2).copied().collect();
    let upper: Vec<f64> = sorted
        .iter()
        .skip(sorted.len().div_ceil(2))
        .copied()
        .collect();
    let (q1, q3) = if sorted.len() >= 4 {
        (Some(median(&lower)), Some(median(&upper)))
    } else {
        (None, None)
    };
    let opt = |value: Option<f64>| value.map_or_else(|| "n/a".to_owned(), num);
    let text = report(&[
        ("Count", values.len().to_string()),
        ("Sum", num(sum)),
        ("Mean", num(mean)),
        ("Median", num(med)),
        (
            "Mode",
            if modes.is_empty() {
                "none (no value repeats)".to_owned()
            } else {
                modes
                    .iter()
                    .map(|value| num(*value))
                    .collect::<Vec<_>>()
                    .join(", ")
            },
        ),
        ("Min", num(min)),
        ("Max", num(max)),
        ("Range", num(max - min)),
        ("Q1 / Q3", format!("{} / {}", opt(q1), opt(q3))),
        ("Std dev (population)", num(population_variance.sqrt())),
        ("Std dev (sample)", opt(sample_variance.map(f64::sqrt))),
        ("Variance (population)", num(population_variance)),
        ("Variance (sample)", opt(sample_variance)),
        ("Geometric mean", opt(geometric)),
        ("Harmonic mean", opt(harmonic)),
    ]);
    let optional = |value: Option<f64>| value.map_or(Value::Null, clean);
    Ok(Output::with(
        text,
        json!({
            "count": values.len(),
            "sum": clean(sum),
            "mean": clean(mean),
            "median": clean(med),
            "modes": modes.iter().map(|value| clean(*value)).collect::<Vec<_>>(),
            "min": clean(min),
            "max": clean(max),
            "range": clean(max - min),
            "q1": optional(q1),
            "q3": optional(q3),
            "population_std_dev": clean(population_variance.sqrt()),
            "sample_std_dev": optional(sample_variance.map(f64::sqrt)),
            "population_variance": clean(population_variance),
            "sample_variance": optional(sample_variance),
            "geometric_mean": optional(geometric),
            "harmonic_mean": optional(harmonic),
        }),
    ))
}

fn weighted_average(args: &Args) -> Result<Output> {
    let values = parse_numbers(args.str("values")?, "values", 1, 2_000)?;
    let weights = parse_numbers(args.str("weights")?, "weights", 1, 2_000)?;
    if values.len() != weights.len() {
        return Err(bad(format!(
            "got {} values but {} weights; give one weight per value",
            values.len(),
            weights.len()
        )));
    }
    if weights.iter().any(|weight| *weight < 0.0) {
        return Err(bad("weights must not be negative"));
    }
    let total_weight: f64 = weights.iter().sum();
    if total_weight == 0.0 {
        return Err(bad("weights must not all be zero"));
    }
    let weighted_sum: f64 = values
        .iter()
        .zip(&weights)
        .map(|(value, weight)| value * weight)
        .sum();
    let result = weighted_sum / total_weight;
    let plain = values.iter().sum::<f64>() / values.len() as f64;
    let text = report(&[
        ("Weighted average", num(result)),
        ("Sum of value x weight", num(weighted_sum)),
        ("Total weight", num(total_weight)),
        ("Unweighted mean", num(plain)),
    ]);
    Ok(Output::with(
        text,
        json!({
            "weighted_average": clean(result),
            "weighted_sum": clean(weighted_sum),
            "total_weight": clean(total_weight),
            "unweighted_mean": clean(plain),
            "items": values.iter().zip(&weights).map(|(value, weight)| json!({ "value": clean(*value), "weight": clean(*weight), "share": clean(weight / total_weight * 100.0) })).collect::<Vec<_>>(),
        }),
    ))
}

fn factor_text(factors: &BTreeMap<u64, usize>) -> String {
    factors
        .iter()
        .map(|(prime, power)| {
            if *power == 1 {
                prime.to_string()
            } else {
                format!("{prime}^{power}")
            }
        })
        .collect::<Vec<_>>()
        .join(" x ")
}

fn prime_checker(args: &Args) -> Result<Output> {
    let n = u64::try_from(args.int("number")?).map_err(|_| bad("`number` must not be negative"))?;
    let prime = num_prime::nt_funcs::is_prime64(n);
    let factors = if n >= 2 {
        num_prime::nt_funcs::factorize64(n)
    } else {
        BTreeMap::new()
    };
    let divisors: u128 = if n == 0 {
        0
    } else {
        factors.values().map(|power| *power as u128 + 1).product()
    };
    let divisor_sum: Option<u128> = if n == 0 {
        None
    } else {
        factors.iter().try_fold(1u128, |acc, (prime, power)| {
            let p = *prime as u128;
            let mut term: u128 = 1;
            let mut pk: u128 = 1;
            for _ in 0..*power {
                pk = pk.checked_mul(p)?;
                term = term.checked_add(pk)?;
            }
            acc.checked_mul(term)
        })
    };
    let next = num_prime::nt_funcs::next_prime(&n, None);
    let previous = if n <= 2 {
        None
    } else {
        num_prime::nt_funcs::prev_prime(&n, None)
    };
    let factorization = if n < 2 {
        format!("{n} has no prime factors")
    } else {
        factor_text(&factors)
    };
    let verdict = if prime {
        format!("{n} is prime")
    } else if n < 2 {
        format!("{n} is neither prime nor composite")
    } else {
        format!("{n} is not prime")
    };
    let text = report(&[
        ("Result", verdict.clone()),
        ("Factorization", factorization.clone()),
        (
            "Divisors",
            if n == 0 {
                "infinitely many".to_owned()
            } else {
                divisors.to_string()
            },
        ),
        (
            "Next prime",
            next.map_or_else(|| "beyond 64-bit range".to_owned(), |p| p.to_string()),
        ),
        (
            "Previous prime",
            previous.map_or_else(|| "none".to_owned(), |p| p.to_string()),
        ),
    ]);
    Ok(Output::with(
        text,
        json!({
            "number": n,
            "is_prime": prime,
            "verdict": verdict,
            "factors": factors.iter().map(|(prime, power)| json!({ "prime": prime, "power": power })).collect::<Vec<_>>(),
            "factorization": factorization,
            "divisor_count": if n == 0 { Value::Null } else { Value::from(divisors as u64) },
            "divisor_sum": divisor_sum.map_or(Value::Null, |sum| Value::String(sum.to_string())),
            "next_prime": next,
            "previous_prime": previous,
        }),
    ))
}

fn gcd_lcm(args: &Args) -> Result<Output> {
    let items = split_items(args.str("numbers")?);
    if items.len() < 2 || items.len() > 100 {
        return Err(bad(format!(
            "give 2 to 100 whole numbers, got {}",
            items.len()
        )));
    }
    let numbers = items
        .iter()
        .map(|item| {
            item.replace('_', "")
                .parse::<BigInt>()
                .map_err(|_| bad(format!("`numbers`: \"{item}\" is not a whole number")))
                .and_then(|value| {
                    if value.to_string().len() > 40 {
                        Err(bad(format!(
                            "`numbers`: \"{item}\" is longer than 40 digits"
                        )))
                    } else {
                        Ok(value.abs().to_biguint().unwrap_or_default())
                    }
                })
        })
        .collect::<Result<Vec<BigUint>>>()?;
    let gcd = numbers
        .iter()
        .fold(BigUint::zero(), |acc, value| acc.gcd(value));
    let lcm = if numbers.iter().any(BigUint::is_zero) {
        BigUint::zero()
    } else {
        numbers
            .iter()
            .fold(BigUint::one(), |acc, value| acc.lcm(value))
    };
    let shown: Vec<String> = numbers.iter().map(ToString::to_string).collect();
    let coprime = gcd.is_one();
    let text = report(&[
        ("Numbers", shown.join(", ")),
        ("GCD (HCF)", gcd.to_string()),
        ("LCM", lcm.to_string()),
        (
            "Coprime",
            if coprime {
                "yes".to_owned()
            } else {
                "no".to_owned()
            },
        ),
    ]);
    Ok(Output::with(
        text,
        json!({ "numbers": shown, "gcd": gcd.to_string(), "lcm": lcm.to_string(), "coprime": coprime }),
    ))
}

fn factorial_calculator(args: &Args) -> Result<Output> {
    let n = args.int("n")?;
    let mut value = BigUint::one();
    for k in 2..=n.max(1) as u64 {
        value *= k;
    }
    let digits = value.to_string();
    let trailing = digits.len() - digits.trim_end_matches('0').len();
    let scientific = if digits.len() > 15 {
        format!(
            "{}.{}e{}",
            digits.get(..1).unwrap_or_default(),
            digits.get(1..10).unwrap_or_default(),
            digits.len() - 1
        )
    } else {
        digits.clone()
    };
    let text = format!(
        "{n}! = {digits}\n\ndigits: {}\ntrailing zeros: {trailing}\nscientific: {scientific}",
        digits.len()
    );
    Ok(Output::with(
        text,
        json!({ "n": n, "value": digits, "digits": digits.len(), "trailing_zeros": trailing, "scientific": scientific }),
    ))
}

fn exponent(args: &Args) -> Result<Output> {
    let base = args.f64("base")?;
    let power = args.f64("exponent")?;
    if base == 0.0 && power < 0.0 {
        return Err(bad(
            "0 raised to a negative power is undefined (division by zero)",
        ));
    }
    if base < 0.0 && power.fract() != 0.0 {
        return Err(bad(
            "a negative base raised to a fractional power is not a real number",
        ));
    }
    let estimated_digits = if base == 0.0 {
        1.0
    } else {
        power * base.abs().log10()
    };
    if base.fract() == 0.0 && power.fract() == 0.0 && power >= 0.0 && estimated_digits <= 100_000.0
    {
        let exact = BigInt::from(base as i64).pow(power as u32);
        let digits = exact.to_string();
        let text = format!("{}^{} = {digits}", num(base), num(power));
        let approx = exact.to_f64().unwrap_or(f64::INFINITY);
        return Ok(Output::with(
            text,
            json!({
                "base": clean(base),
                "exponent": clean(power),
                "exact": true,
                "value": digits,
                "digits": digits.trim_start_matches('-').len(),
                "approximate": if approx.is_finite() { clean(approx) } else { Value::Null },
            }),
        ));
    }
    let result = base.powf(power);
    if !result.is_finite() {
        return Err(bad(format!(
            "{}^{} is too large for floating point; about 10^{}",
            num(base),
            num(power),
            num(estimated_digits.floor())
        )));
    }
    let text = format!("{}^{} = {}", num(base), num(power), num(result));
    Ok(Output::with(
        text,
        json!({ "base": clean(base), "exponent": clean(power), "exact": false, "value": num(result), "approximate": clean(result) }),
    ))
}

fn logarithm(args: &Args) -> Result<Output> {
    let value = args.f64("value")?;
    let base = args.f64("base")?;
    if value <= 0.0 {
        return Err(bad("`value` must be greater than zero"));
    }
    if base <= 0.0 || base == 1.0 {
        return Err(bad("`base` must be positive and not 1"));
    }
    let result = value.ln() / base.ln();
    let text = report(&[
        (&format!("log_{}({})", num(base), num(value)), num(result)),
        ("ln", num(value.ln())),
        ("log10", num(value.log10())),
        ("log2", num(value.log2())),
    ]);
    Ok(Output::with(
        text,
        json!({
            "value": clean(value),
            "base": clean(base),
            "result": clean(result),
            "ln": clean(value.ln()),
            "log10": clean(value.log10()),
            "log2": clean(value.log2()),
            "check": clean(base.powf(result)),
        }),
    ))
}

fn modulo(args: &Args) -> Result<Output> {
    let a = args.int("a")?;
    let b = args.int("b")?;
    if b == 0 {
        return Err(bad("`b` must not be zero"));
    }
    let truncated = a % b;
    let floored = ((a % b) + b) % b;
    let euclid = a.rem_euclid(b);
    let quotient = a.div_euclid(b);
    let text = report(&[
        (
            "Remainder (truncated, like C/JavaScript a % b)",
            truncated.to_string(),
        ),
        ("Modulo (floored, like Python a % b)", floored.to_string()),
        ("Euclidean modulo", euclid.to_string()),
        ("Integer quotient (Euclidean)", quotient.to_string()),
        ("Check", format!("{a} = {b} x {quotient} + {euclid}")),
    ]);
    Ok(Output::with(
        text,
        json!({ "a": a, "b": b, "remainder": truncated, "floored": floored, "euclidean": euclid, "quotient": quotient, "truncated_quotient": a / b }),
    ))
}

fn complex_text(re: f64, im: f64) -> String {
    let sign = if im < 0.0 { "-" } else { "+" };
    format!("{} {sign} {}i", num(re), num(im.abs()))
}

fn equation_text(a: f64, b: f64, c: f64) -> String {
    let mut out = String::new();
    for (coefficient, power) in [(a, "x^2"), (b, "x"), (c, "")] {
        if coefficient == 0.0 {
            continue;
        }
        let size = coefficient.abs();
        let shown = if size == 1.0 && !power.is_empty() {
            String::new()
        } else {
            num(size)
        };
        let sign = if coefficient < 0.0 { "-" } else { "+" };
        if out.is_empty() {
            if coefficient < 0.0 {
                out.push('-');
            }
        } else {
            out.push_str(&format!(" {sign} "));
        }
        out.push_str(&shown);
        out.push_str(power);
    }
    format!("{out} = 0")
}

fn quadratic(args: &Args) -> Result<Output> {
    let a = args.f64("a")?;
    let b = args.f64("b")?;
    let c = args.f64("c")?;
    if a == 0.0 {
        return Err(bad(
            "`a` must not be zero; with a = 0 the equation is linear (x = -c / b)",
        ));
    }
    let discriminant = b * b - 4.0 * a * c;
    let h = -b / (2.0 * a);
    let k = c - b * b / (4.0 * a);
    let (kind, roots, shown) = if discriminant > 0.0 {
        let sqrt = discriminant.sqrt();
        let q = -0.5 * (b + b.signum() * sqrt);
        let (x1, x2) = if b == 0.0 {
            let r = (-c / a).sqrt();
            (r, -r)
        } else {
            (q / a, c / q)
        };
        let (x1, x2) = if x1 >= x2 { (x1, x2) } else { (x2, x1) };
        (
            "two real roots",
            json!([{ "re": clean(x1), "im": 0.0 }, { "re": clean(x2), "im": 0.0 }]),
            vec![format!("x1 = {}", num(x1)), format!("x2 = {}", num(x2))],
        )
    } else if discriminant == 0.0 {
        (
            "one repeated real root",
            json!([{ "re": clean(h), "im": 0.0 }]),
            vec![format!("x = {}", num(h))],
        )
    } else {
        let im = (-discriminant).sqrt() / (2.0 * a).abs();
        (
            "two complex roots",
            json!([{ "re": clean(h), "im": clean(im) }, { "re": clean(h), "im": clean(-im) }]),
            vec![
                format!("x1 = {}", complex_text(h, im)),
                format!("x2 = {}", complex_text(h, -im)),
            ],
        )
    };
    let text = format!(
        "{}\n{}\n{}",
        equation_text(a, b, c),
        shown.join("\n"),
        report(&[
            ("Discriminant", num(discriminant)),
            ("Nature", kind.to_owned()),
            ("Vertex", format!("({}, {})", num(h), num(k))),
            ("Axis of symmetry", format!("x = {}", num(h))),
            (
                "Opens",
                if a > 0.0 {
                    "upward".to_owned()
                } else {
                    "downward".to_owned()
                }
            ),
            ("Sum of roots", num(-b / a)),
            ("Product of roots", num(c / a)),
        ])
    );
    Ok(Output::with(
        text,
        json!({
            "a": clean(a),
            "b": clean(b),
            "c": clean(c),
            "discriminant": clean(discriminant),
            "nature": kind,
            "roots": roots,
            "vertex": { "x": clean(h), "y": clean(k) },
            "axis_of_symmetry": clean(h),
            "opens_upward": a > 0.0,
            "y_intercept": clean(c),
            "sum_of_roots": clean(-b / a),
            "product_of_roots": clean(c / a),
        }),
    ))
}

fn rational_literal(raw: &str) -> Result<BigRational> {
    let (mantissa, exp) = match raw.split_once(['e', 'E']) {
        Some((m, e)) => (
            m,
            e.parse::<i32>()
                .map_err(|_| bad(format!("\"{raw}\" is not a valid number")))?,
        ),
        None => (raw, 0),
    };
    if exp.abs() > 1000 {
        return Err(bad(format!("\"{raw}\" has too large an exponent")));
    }
    let (int, frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = format!("{int}{frac}");
    let numerator: BigInt = if digits.is_empty() {
        BigInt::zero()
    } else {
        digits
            .parse()
            .map_err(|_| bad(format!("\"{raw}\" is not a valid number")))?
    };
    let scale = exp - frac.len() as i32;
    let ten = BigInt::from(10);
    Ok(if scale >= 0 {
        BigRational::from_integer(numerator * ten.pow(scale as u32))
    } else {
        BigRational::new(numerator, ten.pow((-scale) as u32))
    })
}

fn eval_rational(expr: &Expr) -> Result<BigRational> {
    match expr {
        Expr::Num(raw) => rational_literal(raw),
        Expr::Neg(inner) => Ok(-eval_rational(inner)?),
        Expr::Bin(op, left, right) => {
            let a = eval_rational(left)?;
            let b = eval_rational(right)?;
            match op {
                Op::Add => Ok(a + b),
                Op::Sub => Ok(a - b),
                Op::Mul => Ok(a * b),
                Op::Div => {
                    if b.is_zero() {
                        Err(bad("division by zero"))
                    } else {
                        Ok(a / b)
                    }
                }
                Op::Rem => Err(bad("% is not supported in fraction arithmetic")),
                Op::Pow => {
                    if !b.is_integer() {
                        return Err(bad("fraction exponents must be whole numbers"));
                    }
                    let power = b
                        .to_integer()
                        .to_i32()
                        .filter(|p| p.abs() <= 1000)
                        .ok_or_else(|| bad("fraction exponents must be between -1000 and 1000"))?;
                    if power < 0 && a.is_zero() {
                        return Err(bad("0 raised to a negative power is undefined"));
                    }
                    Ok(a.pow(power))
                }
            }
        }
        Expr::Var(name) => Err(bad(format!("fractions take numbers only, not \"{name}\""))),
        Expr::Fact(_) => Err(bad("! is not supported in fraction arithmetic")),
        Expr::Call(name, _) => Err(bad(format!(
            "{name}() is not supported in fraction arithmetic; use scientific-calculator"
        ))),
    }
}

fn repeating_decimal(value: &BigRational, max_digits: usize) -> (String, bool) {
    let negative = value.is_negative();
    let numer = value.numer().abs();
    let denom = value.denom().clone();
    let (int, mut rem) = numer.div_rem(&denom);
    let mut digits = String::new();
    let mut seen: HashMap<BigInt, usize> = HashMap::new();
    let mut repeat_at = None;
    let ten = BigInt::from(10);
    while !rem.is_zero() && digits.len() < max_digits {
        if let Some(position) = seen.get(&rem) {
            repeat_at = Some(*position);
            break;
        }
        let _ = seen.insert(rem.clone(), digits.len());
        rem *= &ten;
        let (digit, next) = rem.div_rem(&denom);
        digits.push_str(&digit.to_string());
        rem = next;
    }
    let sign = if negative { "-" } else { "" };
    let truncated = !rem.is_zero() && repeat_at.is_none();
    let text = match repeat_at {
        Some(position) => format!(
            "{sign}{int}.{}({})",
            &digits[..position],
            &digits[position..]
        ),
        None if digits.is_empty() => format!("{sign}{int}"),
        None => format!("{sign}{int}.{digits}{}", if truncated { "..." } else { "" }),
    };
    (text, repeat_at.is_some())
}

fn fraction(args: &Args) -> Result<Output> {
    let input = args.str("expression")?;
    let value = eval_rational(&parse(input)?)?;
    let numer = value.numer().clone();
    let denom = value.denom().clone();
    if numer.to_string().len() > 2000 || denom.to_string().len() > 2000 {
        return Err(bad("the result has more than 2000 digits"));
    }
    let simplified = if denom.is_one() {
        numer.to_string()
    } else {
        format!("{numer}/{denom}")
    };
    let (whole, rest) = numer.abs().div_rem(&denom);
    let mixed = if denom.is_one() || whole.is_zero() {
        simplified.clone()
    } else {
        format!(
            "{}{whole} {rest}/{denom}",
            if numer.is_negative() { "-" } else { "" }
        )
    };
    let (decimal, repeating) = repeating_decimal(&value, 60);
    let approx = value.to_f64().unwrap_or(f64::NAN);
    let text = report(&[
        ("Result", simplified.clone()),
        ("Mixed number", mixed.clone()),
        ("Decimal", decimal.clone()),
        (
            "Percent",
            if approx.is_finite() {
                pct(approx * 100.0)
            } else {
                "n/a".to_owned()
            },
        ),
    ]);
    Ok(Output::with(
        text,
        json!({
            "expression": input,
            "fraction": simplified,
            "numerator": numer.to_string(),
            "denominator": denom.to_string(),
            "mixed": mixed,
            "decimal": decimal,
            "repeating": repeating,
            "approximate": if approx.is_finite() { clean(approx) } else { Value::Null },
        }),
    ))
}

const ROMAN: &[(u32, &str)] = &[
    (1000, "M"),
    (900, "CM"),
    (500, "D"),
    (400, "CD"),
    (100, "C"),
    (90, "XC"),
    (50, "L"),
    (40, "XL"),
    (10, "X"),
    (9, "IX"),
    (5, "V"),
    (4, "IV"),
    (1, "I"),
];

pub(super) fn to_roman(mut n: u32) -> String {
    let mut out = String::new();
    for (value, symbol) in ROMAN {
        while n >= *value {
            out.push_str(symbol);
            n -= value;
        }
    }
    out
}

pub(super) fn from_roman(text: &str) -> Result<u32> {
    let upper = text.trim().to_uppercase();
    let value_of = |c: char| match c {
        'I' => Some(1),
        'V' => Some(5),
        'X' => Some(10),
        'L' => Some(50),
        'C' => Some(100),
        'D' => Some(500),
        'M' => Some(1000),
        _ => None,
    };
    let values = upper
        .chars()
        .map(|c| {
            value_of(c).ok_or_else(|| {
                bad(format!(
                    "'{c}' is not a Roman numeral letter (I, V, X, L, C, D, M)"
                ))
            })
        })
        .collect::<Result<Vec<u32>>>()?;
    let mut total = 0;
    for (index, value) in values.iter().enumerate() {
        if values.get(index + 1).is_some_and(|next| next > value) {
            total -= *value as i64;
        } else {
            total += *value as i64;
        }
    }
    let total = u32::try_from(total)
        .ok()
        .filter(|n| (1..=3999).contains(n))
        .ok_or_else(|| bad(format!("\"{text}\" is not a valid Roman numeral")))?;
    if to_roman(total) != upper {
        return Err(bad(format!(
            "\"{text}\" is not a valid Roman numeral; the standard form of {total} is {}",
            to_roman(total)
        )));
    }
    Ok(total)
}

fn roman_numerals(args: &Args) -> Result<Output> {
    let input = args.str("input")?.trim();
    let cleaned: String = input.chars().filter(|c| *c != ',' && *c != '_').collect();
    if cleaned.chars().all(|c| c.is_ascii_digit()) && !cleaned.is_empty() {
        let n: u32 = cleaned
            .parse()
            .map_err(|_| bad("number must be from 1 to 3999"))?;
        if !(1..=3999).contains(&n) {
            return Err(bad(format!("Roman numerals cover 1 to 3999, got {n}")));
        }
        let roman = to_roman(n);
        return Ok(Output::with(
            format!("{n} = {roman}"),
            json!({ "direction": "to-roman", "number": n, "roman": roman }),
        ));
    }
    if parse_number(&cleaned, "input").is_ok() {
        return Err(bad("Roman numerals cover whole numbers from 1 to 3999"));
    }
    let n = from_roman(input)?;
    let roman = input.to_uppercase();
    Ok(Output::with(
        format!("{roman} = {n}"),
        json!({ "direction": "from-roman", "number": n, "roman": roman }),
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::tools::calc::testing::{close, run_in};

    fn run(name: &str, args: serde_json::Value) -> anyhow::Result<Output> {
        run_in(&tools(), name, args)
    }

    #[test]
    fn percentages() {
        let out = run("percentage-calculator", json!({ "x": 15, "y": 200 })).unwrap();
        close(&out.data["result"], 30.0, 1e-12);
        let out = run("what-percent", json!({ "x": 30, "y": 200 })).unwrap();
        close(&out.data["result"], 15.0, 1e-12);
        let out = run("percentage-change", json!({ "from": 80, "to": 100 })).unwrap();
        close(&out.data["percent_change"], 25.0, 1e-12);
        close(&out.data["percent_difference"], 22.2222222222, 1e-8);
        assert!(run("percentage-change", json!({ "from": 0, "to": 1 })).is_err());
    }

    #[test]
    fn ratios_and_stats() {
        let out = run(
            "ratio-calculator",
            json!({ "a": 1920, "b": 1080, "scale_a": 1280 }),
        )
        .unwrap();
        assert_eq!(out.data["simplified"], "16:9");
        close(&out.data["scaled"]["b"], 720.0, 1e-9);
        let out = run("ratio-calculator", json!({ "a": 1.5, "b": 2.25 })).unwrap();
        assert_eq!(out.data["simplified"], "2:3");
        let out = run("proportion-calculator", json!({ "a": 3, "b": 4, "c": 6 })).unwrap();
        close(&out.data["x"], 8.0, 1e-12);
        let out = run(
            "average-calculator",
            json!({ "values": "2, 4, 4, 4, 5, 5, 7, 9" }),
        )
        .unwrap();
        close(&out.data["mean"], 5.0, 1e-12);
        close(&out.data["population_std_dev"], 2.0, 1e-12);
        close(&out.data["median"], 4.5, 1e-12);
        assert_eq!(out.data["modes"], json!([4.0]));
        let out = run(
            "weighted-average",
            json!({ "values": "90 80", "weights": "3 1" }),
        )
        .unwrap();
        close(&out.data["weighted_average"], 87.5, 1e-12);
    }

    #[test]
    fn number_theory() {
        let out = run("prime-checker", json!({ "number": 97 })).unwrap();
        assert_eq!(out.data["is_prime"], true);
        assert_eq!(out.data["next_prime"], 101);
        assert_eq!(out.data["previous_prime"], 89);
        let out = run("prime-checker", json!({ "number": 360 })).unwrap();
        assert_eq!(out.data["factorization"], "2^3 x 3^2 x 5");
        assert_eq!(out.data["divisor_count"], 24);
        let out = run("prime-checker", json!({ "number": 1 })).unwrap();
        assert_eq!(out.data["is_prime"], false);
        let out = run("gcd-lcm", json!({ "numbers": "12, 18, 24" })).unwrap();
        assert_eq!(out.data["gcd"], "6");
        assert_eq!(out.data["lcm"], "72");
        let out = run("factorial-calculator", json!({ "n": 30 })).unwrap();
        assert_eq!(out.data["value"], "265252859812191058636308480000000");
        assert_eq!(out.data["trailing_zeros"], 7);
        let out = run("factorial-calculator", json!({ "n": 0 })).unwrap();
        assert_eq!(out.data["value"], "1");
        let out = run("exponent-calculator", json!({ "base": 2, "exponent": 100 })).unwrap();
        assert_eq!(out.data["value"], "1267650600228229401496703205376");
        let out = run("exponent-calculator", json!({ "base": 2, "exponent": -2 })).unwrap();
        close(&out.data["approximate"], 0.25, 1e-15);
        assert!(
            run(
                "exponent-calculator",
                json!({ "base": -8, "exponent": 0.5 })
            )
            .is_err()
        );
        let out = run("logarithm-calculator", json!({ "value": 8, "base": 2 })).unwrap();
        close(&out.data["result"], 3.0, 1e-12);
        let out = run("modulo-calculator", json!({ "a": -7, "b": 3 })).unwrap();
        assert_eq!(out.data["remainder"], -1);
        assert_eq!(out.data["floored"], 2);
        assert!(run("modulo-calculator", json!({ "a": 1, "b": 0 })).is_err());
    }

    #[test]
    fn solves_quadratics() {
        let out = run("quadratic-solver", json!({ "a": 1, "b": -3, "c": 2 })).unwrap();
        assert_eq!(
            out.data["roots"],
            json!([{ "re": 2.0, "im": 0.0 }, { "re": 1.0, "im": 0.0 }])
        );
        let out = run("quadratic-solver", json!({ "a": 1, "b": 2, "c": 5 })).unwrap();
        assert_eq!(out.data["nature"], "two complex roots");
        assert_eq!(
            out.data["roots"],
            json!([{ "re": -1.0, "im": 2.0 }, { "re": -1.0, "im": -2.0 }])
        );
        assert!(out.text.contains("x1 = -1 + 2i"));
        let out = run("quadratic-solver", json!({ "a": 1, "b": -2, "c": 1 })).unwrap();
        assert_eq!(out.data["roots"], json!([{ "re": 1.0, "im": 0.0 }]));
        assert!(run("quadratic-solver", json!({ "a": 0, "b": 1, "c": 1 })).is_err());
    }

    #[test]
    fn fractions() {
        let out = run("fraction-calculator", json!({ "expression": "1/2 + 3/4" })).unwrap();
        assert_eq!(out.data["fraction"], "5/4");
        assert_eq!(out.data["mixed"], "1 1/4");
        assert_eq!(out.data["decimal"], "1.25");
        let out = run("fraction-calculator", json!({ "expression": "1/3 - 1/2" })).unwrap();
        assert_eq!(out.data["fraction"], "-1/6");
        assert_eq!(out.data["decimal"], "-0.1(6)");
        let out = run("decimal-to-fraction", json!({ "expression": "0.375" })).unwrap();
        assert_eq!(out.data["fraction"], "3/8");
        let out = run("fraction-calculator", json!({ "expression": "(2/3)^-2" })).unwrap();
        assert_eq!(out.data["fraction"], "9/4");
        assert!(run("fraction-calculator", json!({ "expression": "1/0" })).is_err());
    }

    #[test]
    fn roman_round_trip() {
        for n in 1..=3999 {
            assert_eq!(from_roman(&to_roman(n)).unwrap(), n);
        }
        assert_eq!(to_roman(1994), "MCMXCIV");
        assert_eq!(to_roman(2026), "MMXXVI");
        let out = run("roman-numerals", json!({ "input": "mmxxvi" })).unwrap();
        assert_eq!(out.data["number"], 2026);
        assert!(run("roman-numerals", json!({ "input": "IIII" })).is_err());
        assert!(run("roman-numerals", json!({ "input": "4000" })).is_err());
        assert!(run("roman-numerals", json!({ "input": "ABC" })).is_err());
    }

    #[test]
    fn roman_numeral_edges() {
        let roman = |input: &str| run("roman-numerals", json!({ "input": input }));
        for (number, numeral) in [
            ("1", "I"),
            ("4", "IV"),
            ("9", "IX"),
            ("14", "XIV"),
            ("40", "XL"),
            ("49", "XLIX"),
            ("90", "XC"),
            ("400", "CD"),
            ("944", "CMXLIV"),
            ("3888", "MMMDCCCLXXXVIII"),
            ("3999", "MMMCMXCIX"),
        ] {
            assert_eq!(roman(number).unwrap().text, format!("{number} = {numeral}"));
            assert_eq!(
                roman(&numeral.to_lowercase()).unwrap().text,
                format!("{numeral} = {number}")
            );
        }
        for bad in [
            "0", "4000", "-1", "MMMM", "IC", "IIII", "VV", "IL", "XM", "MCMC", "ABC",
        ] {
            assert!(crate::tools::calc::testing::is_invalid(roman(bad)), "{bad}");
        }
        for n in 1..=3999 {
            assert_eq!(from_roman(&to_roman(n)).unwrap(), n);
        }
    }

    #[test]
    fn number_theory_extremes() {
        let out = run("prime-checker", json!({ "number": i64::MAX })).unwrap();
        assert_eq!(out.data["is_prime"], false);
        assert_eq!(
            out.data["factorization"],
            "7^2 x 73 x 127 x 337 x 92737 x 649657"
        );
        let out = run(
            "prime-checker",
            json!({ "number": 9_223_372_036_854_775_783_i64 }),
        )
        .unwrap();
        assert_eq!(out.data["is_prime"], true);
        assert_eq!(out.data["next_prime"], 9_223_372_036_854_775_837_u64);
        let out = run("prime-checker", json!({ "number": 1_000_000_007 })).unwrap();
        assert_eq!(out.data["previous_prime"], 999_999_937);
        let out = run("prime-checker", json!({ "number": 1 })).unwrap();
        assert_eq!(out.data["verdict"], "1 is neither prime nor composite");
        assert_eq!(out.data["previous_prime"], Value::Null);
        let out = run("prime-checker", json!({ "number": 2 })).unwrap();
        assert_eq!(out.data["next_prime"], 3);
        let out = run("factorial-calculator", json!({ "n": 0 })).unwrap();
        assert_eq!(out.data["value"], "1");
        let out = run("factorial-calculator", json!({ "n": 100 })).unwrap();
        assert_eq!(out.data["digits"], 158);
        assert_eq!(out.data["trailing_zeros"], 24);
        assert_eq!(out.data["scientific"], "9.332621544e157");
        let out = run("factorial-calculator", json!({ "n": 20000 })).unwrap();
        assert_eq!(out.data["digits"], 77338);
        assert_eq!(out.data["trailing_zeros"], 4999);
        let out = run(
            "gcd-lcm",
            json!({ "numbers": "123456789012345678901234567890 987654321098765432109876543210" }),
        )
        .unwrap();
        assert_eq!(out.data["gcd"], "9000000000900000000090");
        assert_eq!(out.data["lcm"], "13548070124980948012498094801236261410");
        let out = run("gcd-lcm", json!({ "numbers": "0, 0" })).unwrap();
        assert_eq!(out.data["gcd"], "0");
        assert_eq!(out.data["lcm"], "0");
        let out = run("gcd-lcm", json!({ "numbers": "-12 18" })).unwrap();
        assert_eq!(out.data["gcd"], "6");
        assert!(run("gcd-lcm", json!({ "numbers": "7" })).is_err());
        assert!(
            run(
                "gcd-lcm",
                json!({ "numbers": format!("1 {}", "9".repeat(41)) })
            )
            .is_err()
        );
    }

    #[test]
    fn powers_logs_and_modulo() {
        let out = run("exponent-calculator", json!({ "base": -3, "exponent": 3 })).unwrap();
        assert_eq!(out.data["value"], "-27");
        let out = run("exponent-calculator", json!({ "base": 0, "exponent": 0 })).unwrap();
        assert_eq!(out.data["value"], "1");
        let out = run("exponent-calculator", json!({ "base": 2, "exponent": -2 })).unwrap();
        assert_eq!(out.data["value"], "0.25");
        let out = run(
            "exponent-calculator",
            json!({ "base": 10, "exponent": 100000 }),
        )
        .unwrap();
        assert_eq!(out.data["digits"], 100001);
        let out = run(
            "exponent-calculator",
            json!({ "base": 1, "exponent": 1_000_000 }),
        )
        .unwrap();
        assert_eq!(out.data["value"], "1");
        assert!(run("exponent-calculator", json!({ "base": 0, "exponent": -1 })).is_err());
        assert!(
            run(
                "exponent-calculator",
                json!({ "base": -8, "exponent": 0.5 })
            )
            .is_err()
        );
        let error = run(
            "exponent-calculator",
            json!({ "base": 1.5, "exponent": 1_000_000 }),
        )
        .unwrap_err()
        .to_string();
        assert!(error.ends_with("about 10^176,091"), "{error}");
        let out = run("logarithm-calculator", json!({ "value": 8, "base": 0.5 })).unwrap();
        close(&out.data["result"], -3.0, 1e-12);
        let out = run(
            "logarithm-calculator",
            json!({ "value": 1e300, "base": 1e-300 }),
        )
        .unwrap();
        close(&out.data["result"], -1.0, 1e-12);
        assert!(run("logarithm-calculator", json!({ "value": 0, "base": 10 })).is_err());
        assert!(run("logarithm-calculator", json!({ "value": 5, "base": 1 })).is_err());
        let out = run(
            "modulo-calculator",
            json!({ "a": -1_000_000_000_000_000_000_i64, "b": 7 }),
        )
        .unwrap();
        assert_eq!(out.data["remainder"], -1);
        assert_eq!(out.data["euclidean"], 6);
        assert_eq!(out.data["quotient"], -142_857_142_857_142_858_i64);
        let out = run("modulo-calculator", json!({ "a": 7, "b": -3 })).unwrap();
        assert_eq!(out.data["remainder"], 1);
        assert_eq!(out.data["floored"], -2);
        assert_eq!(out.data["euclidean"], 1);
        assert!(run("modulo-calculator", json!({ "a": 7, "b": 0 })).is_err());
    }

    #[test]
    fn quadratic_text_and_precision() {
        let out = run("quadratic-solver", json!({ "a": 1, "b": -3, "c": 2 })).unwrap();
        assert!(
            out.text.starts_with("x^2 - 3x + 2 = 0\nx1 = 2\nx2 = 1\n"),
            "{}",
            out.text
        );
        let out = run("quadratic-solver", json!({ "a": -2, "b": 0, "c": 8 })).unwrap();
        assert!(
            out.text.starts_with("-2x^2 + 8 = 0\nx1 = 2\nx2 = -2\n"),
            "{}",
            out.text
        );
        let out = run("quadratic-solver", json!({ "a": 1, "b": 2, "c": 1 })).unwrap();
        assert_eq!(out.data["nature"], "one repeated real root");
        assert!(
            out.text.starts_with("x^2 + 2x + 1 = 0\nx = -1\n"),
            "{}",
            out.text
        );
        let out = run("quadratic-solver", json!({ "a": 1, "b": 1e12, "c": 1 })).unwrap();
        close(&out.data["roots"][0]["re"], -1e-12, 1e-24);
        close(&out.data["roots"][1]["re"], -1e12, 1.0);
        let out = run("quadratic-solver", json!({ "a": 1, "b": 0, "c": 4 })).unwrap();
        assert!(
            out.text.contains("x1 = 0 + 2i\nx2 = 0 - 2i"),
            "{}",
            out.text
        );
    }

    #[test]
    fn exact_fractions_and_ratios() {
        let out = run(
            "fraction-calculator",
            json!({ "expression": "1/3 + 1/3 + 1/3" }),
        )
        .unwrap();
        assert_eq!(out.data["fraction"], "1");
        let out = run("fraction-calculator", json!({ "expression": "1/7" })).unwrap();
        assert_eq!(out.data["decimal"], "0.(142857)");
        let out = run(
            "fraction-calculator",
            json!({ "expression": "-3/4 / (1/2)" }),
        )
        .unwrap();
        assert_eq!(out.data["mixed"], "-1 1/2");
        let out = run("fraction-calculator", json!({ "expression": "2^-3" })).unwrap();
        assert_eq!(out.data["fraction"], "1/8");
        assert!(run("fraction-calculator", json!({ "expression": "1/0" })).is_err());
        assert!(run("fraction-calculator", json!({ "expression": "(1/3)^1001" })).is_err());
        let out = run("ratio-calculator", json!({ "a": 2.5, "b": 7.5 })).unwrap();
        assert_eq!(out.data["simplified"], "1:3");
        let out = run("ratio-calculator", json!({ "a": 1e-10, "b": 3 })).unwrap();
        assert_eq!(out.data["simplified"], "1:30,000,000,000");
        let out = run("ratio-calculator", json!({ "a": 1e15, "b": 1 })).unwrap();
        assert_eq!(out.data["simplified"], "1000000000000000:1");
        let out = run("average-calculator", json!({ "values": "5 5 3 1" })).unwrap();
        close(&out.data["median"], 4.0, 1e-12);
        assert_eq!(out.data["modes"], json!([5.0]));
        close(&out.data["sample_variance"], 11.0 / 3.0, 1e-9);
        let out = run("average-calculator", json!({ "values": "-1e15 1e15" })).unwrap();
        close(&out.data["mean"], 0.0, 1e-9);
    }
}
