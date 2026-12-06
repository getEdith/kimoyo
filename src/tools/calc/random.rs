use std::collections::HashSet;

use anyhow::Result;
use rand::Rng as _;
use rand::seq::SliceRandom as _;
use serde_json::{Value, json};

use super::{bad, num};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, float, int, short, text};
use crate::{aliases, examples, params};

const LIMIT: f64 = 1e15;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "random-number",
            Category::Utilities,
            "Secure random numbers in a range: integers or decimals, one or many, optionally unique and sorted",
            params![
                float("min", "Smallest possible value", -LIMIT, LIMIT).default("1"),
                float("max", "Largest possible value", -LIMIT, LIMIT).default("100"),
                int("count", "How many numbers", 1, 10_000).default("1"),
                int("decimals", "Decimal places; 0 gives whole numbers", 0, 10).default("0"),
                flag("unique", "No repeated numbers"),
                flag("sort", "Sort the results in ascending order"),
            ],
            random_number,
        )
        .examples(examples![
            example("Six unique lottery numbers", r##"{"min":1,"max":49,"count":6,"unique":true,"sort":true}"##),
            example("A decimal between 0.1 and 0.9", r##"{"min":0.1,"max":0.9,"decimals":3}"##).expect("0."),
        ])
        .aliases(aliases![
            alias("random-number-generator", "Random numbers in a range"),
            alias("lottery-numbers", "Unique random numbers, sorted").preset(&[("unique", "true"), ("sort", "true")]),
        ]),
        Tool::new(
            "dice-roller",
            Category::Utilities,
            "Roll dice in standard notation (3d6+2, 2d20kh1, 4d6kh3, d%) or flip coins",
            params![
                short("notation", "Dice like 3d6+2, 1d20+1d4-1, 4d6kh3 (keep highest), 2d20kl1 (keep lowest), d% or coin").len(1, 200).default("1d6").pos(),
                int("times", "How many times to roll the whole notation (or coins to flip)", 1, 1000).default("1"),
            ],
            dice_roller,
        )
        .examples(examples![
            example("Ability scores", r##"{"notation":"4d6kh3","times":6}"##).expect("(4d6kh3 ["),
            example("Flip coins", r##"{"notation":"coin","times":5}"##).expect("heads: "),
        ])
        .aliases(aliases![
            alias("roll-dice", "Roll dice with standard notation"),
            alias("coin-flip", "Flip one or more coins").preset(&[("notation", "coin")]),
            alias("coin-flipper", "Heads or tails").preset(&[("notation", "coin")]),
        ]),
        Tool::new(
            "random-picker",
            Category::Utilities,
            "Pick random winners from a list or shuffle it, using a secure random source",
            params![
                text("items", "Items, one per line (or separated by commas when on one line)").len(1, 1_000_000).pos(),
                choice("mode", "pick: choose winners without repeats; shuffle: reorder the whole list; teams: split into groups", &["pick", "shuffle", "teams"]).default("pick"),
                int("count", "Winners to pick, or number of teams", 1, 10_000).default("1"),
                flag("keep_duplicates", "Treat repeated entries as separate tickets"),
            ],
            random_picker,
        )
        .examples(examples![
            example("Pick two winners", r##"{"items":"Ada\nLinus\nGrace\nAlan","count":2}"##).expect("2. "),
            example("Split into teams", r##"{"items":"a, b, c, d, e, f","mode":"teams","count":2}"##).expect("Team 2: "),
        ])
        .aliases(aliases![
            alias("random-name-picker", "Draw names at random"),
            alias("raffle-picker", "Draw raffle winners").preset(&[("mode", "pick")]),
            alias("list-randomizer", "Shuffle a list").preset(&[("mode", "shuffle")]),
            alias("team-generator", "Split names into random teams").preset(&[("mode", "teams")]),
        ]),
    ]
}

fn random_number(args: &Args) -> Result<Output> {
    let min = args.f64("min")?;
    let max = args.f64("max")?;
    let count = args.usize("count")?;
    let decimals = args.int("decimals")? as i32;
    if min > max {
        return Err(bad("`min` must not be greater than `max`"));
    }
    let scale = 10f64.powi(decimals);
    let low = (min * scale).ceil();
    let high = (max * scale).floor();
    if low > high {
        return Err(bad(
            "no number with that many decimals fits between `min` and `max`",
        ));
    }
    let span = high - low + 1.0;
    if span > 9e15 {
        return Err(bad(
            "the range is too wide for that many decimals; narrow it or use fewer decimals",
        ));
    }
    let low_i = low as i64;
    let high_i = high as i64;
    let unique = args.bool("unique");
    if unique && (count as f64) > span {
        return Err(bad(format!(
            "only {} distinct values exist in that range, fewer than the {count} unique numbers requested",
            span as u64
        )));
    }
    let mut rng = rand::rng();
    let mut picks: Vec<i64> = Vec::with_capacity(count);
    if unique {
        let mut seen = HashSet::new();
        if span <= 200_000.0 && count as f64 > span / 2.0 {
            let mut all: Vec<i64> = (low_i..=high_i).collect();
            all.shuffle(&mut rng);
            all.truncate(count);
            picks = all;
        } else {
            while picks.len() < count {
                let value = rng.random_range(low_i..=high_i);
                if seen.insert(value) {
                    picks.push(value);
                }
            }
        }
    } else {
        for _ in 0..count {
            picks.push(rng.random_range(low_i..=high_i));
        }
    }
    if args.bool("sort") {
        picks.sort_unstable();
    }
    let values: Vec<f64> = picks.iter().map(|value| *value as f64 / scale).collect();
    let shown: Vec<String> = values
        .iter()
        .map(|value| format!("{value:.prec$}", prec = decimals as usize))
        .collect();
    let data_values: Vec<Value> = values
        .iter()
        .zip(&picks)
        .map(|(value, raw)| {
            if decimals == 0 {
                Value::from(*raw)
            } else {
                Value::from(*value)
            }
        })
        .collect();
    Ok(Output::with(
        shown.join("\n"),
        json!({ "numbers": data_values, "min": min, "max": max, "count": count, "unique": unique, "decimals": decimals }),
    ))
}

#[derive(Debug)]
struct DiceTerm {
    sign: i64,
    count: u32,
    sides: u32,
    keep: Option<(bool, u32)>,
}

enum Term {
    Dice(DiceTerm),
    Flat(i64),
}

fn parse_dice(notation: &str) -> Result<Vec<Term>> {
    let compact: String = notation
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase();
    if compact.is_empty() {
        return Err(bad("the dice notation is empty"));
    }
    let mut terms = Vec::new();
    let mut rest = compact.as_str();
    let mut total_dice: u64 = 0;
    while !rest.is_empty() {
        let (sign, body) = match rest.as_bytes().first() {
            Some(b'+') => (1, rest.get(1..).unwrap_or_default()),
            Some(b'-') => (-1, rest.get(1..).unwrap_or_default()),
            _ if terms.is_empty() => (1, rest),
            _ => return Err(bad(format!("expected + or - before \"{rest}\""))),
        };
        let end = body.find(['+', '-']).unwrap_or(body.len());
        let (token, next) = body.split_at(end);
        rest = next;
        if token.is_empty() {
            return Err(bad(format!("\"{notation}\" has an empty term")));
        }
        if let Some((count_text, die)) = token.split_once('d') {
            let count: u32 = if count_text.is_empty() {
                1
            } else {
                count_text.parse().map_err(|_| {
                    bad(format!(
                        "\"{token}\": the dice count must be a whole number"
                    ))
                })?
            };
            let (sides_text, keep) = if let Some((sides, keep)) = die.split_once("kh") {
                (sides, Some((true, keep)))
            } else if let Some((sides, keep)) = die.split_once("kl") {
                (sides, Some((false, keep)))
            } else if let Some((sides, keep)) = die.split_once('k') {
                (sides, Some((true, keep)))
            } else {
                (die, None)
            };
            let sides: u32 = if sides_text == "%" {
                100
            } else {
                sides_text.parse().map_err(|_| {
                    bad(format!(
                        "\"{token}\": the number of sides must be a whole number"
                    ))
                })?
            };
            let keep = match keep {
                Some((highest, amount)) => {
                    let amount: u32 = if amount.is_empty() {
                        1
                    } else {
                        amount
                            .parse()
                            .map_err(|_| bad(format!("\"{token}\": keep needs a whole number")))?
                    };
                    if amount == 0 || amount > count {
                        return Err(bad(format!(
                            "\"{token}\": keep must be from 1 to the number of dice"
                        )));
                    }
                    Some((highest, amount))
                }
                None => None,
            };
            if !(1..=1000).contains(&count) {
                return Err(bad(format!("\"{token}\": roll 1 to 1000 dice at a time")));
            }
            if !(2..=1_000_000).contains(&sides) {
                return Err(bad(format!("\"{token}\": dice need 2 to 1000000 sides")));
            }
            total_dice += count as u64;
            terms.push(Term::Dice(DiceTerm {
                sign,
                count,
                sides,
                keep,
            }));
        } else {
            let value: i64 = token.parse().map_err(|_| {
                bad(format!(
                    "\"{token}\" is not dice (like 2d6) or a whole number"
                ))
            })?;
            if value.abs() > 1_000_000 {
                return Err(bad(format!(
                    "modifier {value} is out of range (at most 1000000)"
                )));
            }
            terms.push(Term::Flat(sign * value));
        }
    }
    if total_dice > 1000 {
        return Err(bad("roll at most 1000 dice in one notation"));
    }
    Ok(terms)
}

fn dice_roller(args: &Args) -> Result<Output> {
    let notation = args.str("notation")?.trim();
    let times = args.usize("times")?;
    let mut rng = rand::rng();
    let lower = notation.to_lowercase();
    if matches!(lower.as_str(), "coin" | "coins" | "flip") {
        let flips: Vec<&str> = (0..times)
            .map(|_| {
                if rng.random_bool(0.5) {
                    "heads"
                } else {
                    "tails"
                }
            })
            .collect();
        let heads = flips.iter().filter(|flip| **flip == "heads").count();
        let text = if times == 1 {
            flips.first().copied().unwrap_or("heads").to_owned()
        } else {
            format!(
                "{}\nheads: {heads}, tails: {}",
                flips.join(", "),
                times - heads
            )
        };
        return Ok(Output::with(
            text,
            json!({ "notation": "coin", "flips": flips, "heads": heads, "tails": times - heads }),
        ));
    }
    let terms = parse_dice(notation)?;
    let mut rolls_json = Vec::new();
    let mut lines = Vec::new();
    let mut totals = Vec::new();
    let mut min_total: i64 = 0;
    let mut max_total: i64 = 0;
    for term in &terms {
        match term {
            Term::Dice(dice) => {
                let kept = dice.keep.map_or(dice.count, |(_, amount)| amount) as i64;
                let bounds = (kept, kept * dice.sides as i64);
                if dice.sign > 0 {
                    min_total += bounds.0;
                    max_total += bounds.1;
                } else {
                    min_total -= bounds.1;
                    max_total -= bounds.0;
                }
            }
            Term::Flat(value) => {
                min_total += value;
                max_total += value;
            }
        }
    }
    for _ in 0..times {
        let mut total: i64 = 0;
        let mut parts = Vec::new();
        let mut groups = Vec::new();
        for term in &terms {
            match term {
                Term::Dice(dice) => {
                    let rolled: Vec<u32> = (0..dice.count)
                        .map(|_| rng.random_range(1..=dice.sides))
                        .collect();
                    let mut kept_flags = vec![true; rolled.len()];
                    if let Some((highest, amount)) = dice.keep {
                        let mut order: Vec<usize> = (0..rolled.len()).collect();
                        order.sort_by_key(|index| rolled.get(*index).copied().unwrap_or(0));
                        if highest {
                            order.reverse();
                        }
                        kept_flags = vec![false; rolled.len()];
                        for index in order.into_iter().take(amount as usize) {
                            if let Some(flag) = kept_flags.get_mut(index) {
                                *flag = true;
                            }
                        }
                    }
                    let sum: i64 = rolled
                        .iter()
                        .zip(&kept_flags)
                        .filter(|(_, kept)| **kept)
                        .map(|(value, _)| *value as i64)
                        .sum();
                    total += dice.sign * sum;
                    let shown: Vec<String> = rolled
                        .iter()
                        .zip(&kept_flags)
                        .map(|(value, kept)| {
                            if *kept {
                                value.to_string()
                            } else {
                                format!("~{value}")
                            }
                        })
                        .collect();
                    let label = format!(
                        "{}{}d{}{}",
                        if dice.sign < 0 { "-" } else { "" },
                        dice.count,
                        dice.sides,
                        dice.keep
                            .map_or_else(String::new, |(highest, amount)| format!(
                                "{}{amount}",
                                if highest { "kh" } else { "kl" }
                            ))
                    );
                    parts.push(format!("{label} [{}]", shown.join(", ")));
                    groups.push(json!({ "dice": label, "rolls": rolled, "kept": kept_flags, "sum": dice.sign * sum }));
                }
                Term::Flat(value) => {
                    total += value;
                    parts.push(if *value < 0 {
                        value.to_string()
                    } else {
                        format!("+{value}")
                    });
                    groups.push(json!({ "modifier": value }));
                }
            }
        }
        lines.push(format!("{total}  ({})", parts.join(" ")));
        totals.push(total);
        rolls_json.push(json!({ "total": total, "groups": groups }));
    }
    let mut text = lines.join("\n");
    if times > 1 {
        let sum: i64 = totals.iter().sum();
        text.push_str(&format!(
            "\nsum of totals: {sum}, average: {}",
            num(sum as f64 / times as f64)
        ));
    }
    Ok(Output::with(
        text,
        json!({ "notation": notation, "rolls": rolls_json, "totals": totals, "min": min_total, "max": max_total }),
    ))
}

fn random_picker(args: &Args) -> Result<Output> {
    let raw = args.str("items")?;
    let separated: Vec<&str> = if raw.contains('\n') {
        raw.lines().collect()
    } else {
        raw.split(',').collect()
    };
    let mut items: Vec<String> = separated
        .iter()
        .map(|item| item.trim().to_owned())
        .filter(|item| !item.is_empty())
        .collect();
    if !args.bool("keep_duplicates") {
        let mut seen = HashSet::new();
        items.retain(|item| seen.insert(item.clone()));
    }
    if items.is_empty() {
        return Err(bad("`items` has no entries"));
    }
    let count = args.usize("count")?;
    let mode = args.str("mode")?;
    let mut rng = rand::rng();
    items.shuffle(&mut rng);
    match mode {
        "shuffle" => Ok(Output::with(
            items.join("\n"),
            json!({ "mode": mode, "items": items }),
        )),
        "teams" => {
            if count < 2 || count > items.len() {
                return Err(bad(format!(
                    "`count` must be from 2 to {} teams for {} items",
                    items.len().max(2),
                    items.len()
                )));
            }
            let mut teams: Vec<Vec<String>> = vec![Vec::new(); count];
            for (index, item) in items.into_iter().enumerate() {
                if let Some(team) = teams.get_mut(index % count) {
                    team.push(item);
                }
            }
            let text = teams
                .iter()
                .enumerate()
                .map(|(index, team)| format!("Team {}: {}", index + 1, team.join(", ")))
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Output::with(text, json!({ "mode": mode, "teams": teams })))
        }
        _ => {
            if count > items.len() {
                return Err(bad(format!(
                    "cannot pick {count} winners from {} items",
                    items.len()
                )));
            }
            items.truncate(count);
            let text = items
                .iter()
                .enumerate()
                .map(|(index, item)| {
                    if count == 1 {
                        item.clone()
                    } else {
                        format!("{}. {item}", index + 1)
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Output::with(text, json!({ "mode": mode, "picked": items })))
        }
    }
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
    fn random_numbers_respect_bounds() {
        let out = run(
            "random-number",
            json!({ "min": 1, "max": 10, "count": 10, "unique": true, "sort": true }),
        )
        .unwrap();
        let numbers: Vec<i64> = out.data["numbers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap())
            .collect();
        assert_eq!(numbers, (1..=10).collect::<Vec<_>>());
        assert!(
            run(
                "random-number",
                json!({ "min": 1, "max": 5, "count": 6, "unique": true })
            )
            .is_err()
        );
        assert!(run("random-number", json!({ "min": 5, "max": 1 })).is_err());
        let out = run(
            "random-number",
            json!({ "min": 0, "max": 1, "decimals": 3, "count": 50 }),
        )
        .unwrap();
        for value in out.data["numbers"].as_array().unwrap() {
            let value = value.as_f64().unwrap();
            assert!((0.0..=1.0).contains(&value));
        }
    }

    #[test]
    fn rolls_dice() {
        for _ in 0..50 {
            let out = run("dice-roller", json!({ "notation": "3d6+2" })).unwrap();
            let total = out.data["totals"][0].as_i64().unwrap();
            assert!((5..=20).contains(&total));
            let out = run("dice-roller", json!({ "notation": "4d6kh3" })).unwrap();
            let total = out.data["totals"][0].as_i64().unwrap();
            assert!((3..=18).contains(&total));
        }
        let out = run("dice-roller", json!({ "notation": "2d20kl1 - 1d4 + 3" })).unwrap();
        assert_eq!(out.data["min"], 0);
        assert_eq!(out.data["max"], 22);
        let out = run("coin-flip", json!({ "times": 20 })).unwrap();
        assert_eq!(
            out.data["heads"].as_u64().unwrap() + out.data["tails"].as_u64().unwrap(),
            20
        );
        for invalid in ["3d", "d1", "0d6", "2d6+x", "5d6kh9", "1001d6"] {
            assert!(
                run("dice-roller", json!({ "notation": invalid })).is_err(),
                "{invalid}"
            );
        }
    }

    #[test]
    fn picks_and_shuffles() {
        let out = run(
            "random-picker",
            json!({ "items": "a\nb\nc\nd", "count": 2 }),
        )
        .unwrap();
        assert_eq!(out.data["picked"].as_array().unwrap().len(), 2);
        let out = run("list-randomizer", json!({ "items": "a, b, c, a" })).unwrap();
        let mut items: Vec<String> = out.data["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        items.sort();
        assert_eq!(items, ["a", "b", "c"]);
        let out = run(
            "team-generator",
            json!({ "items": "a\nb\nc\nd\ne", "count": 2 }),
        )
        .unwrap();
        assert_eq!(out.data["teams"].as_array().unwrap().len(), 2);
        assert!(run("random-picker", json!({ "items": "a\nb", "count": 3 })).is_err());
    }

    #[test]
    fn random_extremes_keep_their_shape() {
        let out = run(
            "random-number",
            json!({ "min": -1e15, "max": 1e15, "count": 10000, "unique": true }),
        )
        .unwrap();
        let numbers = out.data["numbers"].as_array().unwrap();
        assert_eq!(numbers.len(), 10000);
        let distinct: std::collections::HashSet<i64> =
            numbers.iter().map(|v| v.as_i64().unwrap()).collect();
        assert_eq!(distinct.len(), 10000);
        assert!(distinct.iter().all(|v| v.abs() <= 1_000_000_000_000_000));
        let out = run("random-number", json!({ "min": 7, "max": 7, "count": 3 })).unwrap();
        assert_eq!(out.data["numbers"], json!([7, 7, 7]));
        assert!(
            run(
                "random-number",
                json!({ "min": -1e15, "max": 1e15, "count": 10, "decimals": 10, "unique": true })
            )
            .is_err()
        );
        for _ in 0..20 {
            let out = run("dice-roller", json!({ "notation": "d%" })).unwrap();
            let total = out.data["totals"][0].as_i64().unwrap();
            assert!((1..=100).contains(&total));
        }
        let out = run(
            "random-picker",
            json!({ "items": "a\nb\nc\nd\ne", "mode": "teams", "count": 2 }),
        )
        .unwrap();
        let sizes: Vec<usize> = out.data["teams"]
            .as_array()
            .unwrap()
            .iter()
            .map(|team| team.as_array().unwrap().len())
            .collect();
        assert_eq!(sizes.iter().sum::<usize>(), 5);
        assert!(sizes.iter().max().unwrap() - sizes.iter().min().unwrap() <= 1);
        let out = run(
            "random-picker",
            json!({ "items": "x\nx\nx", "count": 3, "keep_duplicates": true }),
        )
        .unwrap();
        assert_eq!(out.data["picked"], json!(["x", "x", "x"]));
        assert!(run("random-picker", json!({ "items": "x\nx\nx", "count": 2 })).is_err());
    }
}
