use std::io::{self, BufRead as _, IsTerminal as _, Write as _};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;
use serde_json::json;

use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Invalid, flag, int, short};
use crate::{aliases, examples, params};

const MAX_SECONDS: u64 = 24 * 60 * 60;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "timer",
            Category::Utilities,
            "Count down a duration in the terminal and ring the bell when it ends",
            params![
                short(
                    "duration",
                    "How long, such as 90, 90s, 25m, 1h30m or 01:30:00"
                )
                .len(1, 32)
                .pos(),
                short("label", "What the timer is for, shown while it runs")
                    .len(1, 80)
                    .optional(),
                flag("quiet", "Do not ring the terminal bell at the end"),
            ],
            timer,
        )
        .terminal()
        .aliases(aliases![alias(
            "countdown-clock",
            "Count down in the terminal"
        )])
        .examples(examples![
            example("Five minute timer", r##"{"duration":"5m","label":"Tea"}"##),
            example(
                "Ninety seconds without the bell",
                r##"{"duration":"90s","quiet":true}"##
            ),
        ]),
        Tool::new(
            "stopwatch",
            Category::Utilities,
            "A terminal stopwatch: press Enter for a lap, type q and Enter to stop",
            params![
                int(
                    "max_minutes",
                    "Stop on its own after this many minutes",
                    1,
                    1440
                )
                .default("1440")
            ],
            stopwatch,
        )
        .terminal()
        .aliases(aliases![alias("lap-timer", "Time laps in the terminal")])
        .examples(examples![example("Start a stopwatch", r##"{}"##)]),
        Tool::new(
            "pomodoro-timer",
            Category::Utilities,
            "Run focus and break rounds (25/5 with a long break by default) in the terminal",
            params![
                int("focus", "Focus minutes per round", 1, 180).default("25"),
                int("short_break", "Short break minutes", 1, 60).default("5"),
                int(
                    "long_break",
                    "Long break minutes, after every fourth round",
                    1,
                    120
                )
                .default("15"),
                int("rounds", "Focus rounds to run", 1, 16).default("4"),
                flag("quiet", "Do not ring the terminal bell between phases"),
            ],
            pomodoro,
        )
        .terminal()
        .aliases(aliases![alias("pomodoro", "Focus and break rounds")])
        .examples(examples![
            example("Classic four rounds", r##"{}"##),
            example(
                "Two 50 minute rounds",
                r##"{"focus":50,"short_break":10,"rounds":2}"##
            ),
        ]),
    ]
}

fn invalid(message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Invalid(message.into()))
}

pub fn parse_duration(raw: &str) -> Result<Duration> {
    let text = raw.trim().to_ascii_lowercase();
    let seconds = if text.contains(':') {
        let parts: Vec<&str> = text.split(':').collect();
        if parts.len() > 3
            || parts
                .iter()
                .any(|part| part.is_empty() || !part.chars().all(|c| c.is_ascii_digit()))
        {
            return Err(invalid(format!(
                "`{raw}` is not a duration like 25:00 or 01:30:00"
            )));
        }
        parts.iter().try_fold(0u64, |total, part| {
            part.parse::<u64>()
                .ok()
                .and_then(|value| {
                    total
                        .checked_mul(60)
                        .and_then(|total| total.checked_add(value))
                })
                .ok_or_else(|| invalid(format!("`{raw}` is too long")))
        })?
    } else if text.chars().all(|c| c.is_ascii_digit()) {
        text.parse::<u64>()
            .map_err(|_| invalid(format!("`{raw}` is too long")))?
    } else {
        let mut total = 0u64;
        let mut number = String::new();
        for c in text.chars() {
            if c.is_ascii_digit() {
                number.push(c);
                continue;
            }
            let unit = match c {
                'h' => 3600,
                'm' => 60,
                's' => 1,
                ' ' => continue,
                _ => {
                    return Err(invalid(format!(
                        "`{raw}` is not a duration like 90s, 25m or 1h30m"
                    )));
                }
            };
            let value: u64 = number.parse().map_err(|_| {
                invalid(format!("`{raw}` is not a duration like 90s, 25m or 1h30m"))
            })?;
            total = value
                .checked_mul(unit)
                .and_then(|part| total.checked_add(part))
                .ok_or_else(|| invalid(format!("`{raw}` is too long")))?;
            number.clear();
        }
        if !number.is_empty() {
            return Err(invalid(format!(
                "`{raw}` needs a unit after {number}: h, m or s"
            )));
        }
        total
    };
    if seconds == 0 || seconds > MAX_SECONDS {
        return Err(invalid(format!(
            "`{raw}` must be between 1 second and 24 hours"
        )));
    }
    Ok(Duration::from_secs(seconds))
}

pub fn clock(duration: Duration) -> String {
    let total = duration.as_secs();
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

fn require_terminal() -> Result<()> {
    if io::stderr().is_terminal() {
        Ok(())
    } else {
        Err(invalid("this tool is interactive and needs a terminal"))
    }
}

fn status(line: &str) {
    let mut stderr = io::stderr().lock();
    drop(write!(stderr, "\r\x1b[2K{line}"));
    drop(stderr.flush());
}

fn bell(quiet: bool) {
    if !quiet {
        let mut stderr = io::stderr().lock();
        drop(write!(stderr, "\x07"));
        drop(stderr.flush());
    }
}

fn count_down(length: Duration, label: &str) {
    let started = Instant::now();
    loop {
        let elapsed = started.elapsed();
        if elapsed >= length {
            break;
        }
        let left = length.saturating_sub(elapsed) + Duration::from_millis(999);
        status(&format!("{label}  {} left", clock(left)));
        thread::sleep(Duration::from_millis(200));
    }
    status("");
}

fn timer(args: &Args) -> Result<Output> {
    let length = parse_duration(args.str("duration")?)?;
    require_terminal()?;
    let label = args.opt_str("label").unwrap_or("Timer");
    count_down(length, label);
    bell(args.bool("quiet"));
    Ok(Output::with(
        format!("{label} finished after {}", clock(length)),
        json!({ "label": label, "seconds": length.as_secs() }),
    ))
}

fn stopwatch(args: &Args) -> Result<Output> {
    require_terminal()?;
    let limit = Duration::from_secs(args.uint("max_minutes")? as u64 * 60);
    let started = Instant::now();
    let done = Arc::new(AtomicBool::new(false));
    let ticker = {
        let done = Arc::clone(&done);
        thread::spawn(move || {
            while !done.load(Ordering::Relaxed) && started.elapsed() < limit {
                let elapsed = started.elapsed();
                status(&format!(
                    "{}.{}  Enter for a lap, q and Enter to stop",
                    clock(elapsed),
                    elapsed.subsec_millis() / 100
                ));
                thread::sleep(Duration::from_millis(100));
            }
        })
    };
    let mut laps: Vec<f64> = Vec::new();
    let mut last = Duration::ZERO;
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else {
            break;
        };
        let now = started.elapsed();
        if line.trim().eq_ignore_ascii_case("q") || now >= limit {
            break;
        }
        let lap = now.saturating_sub(last);
        last = now;
        laps.push(lap.as_secs_f64());
        let mut stderr = io::stderr().lock();
        drop(writeln!(
            stderr,
            "\r\x1b[2Klap {}: {:.1}s  (total {})",
            laps.len(),
            lap.as_secs_f64(),
            clock(now)
        ));
    }
    done.store(true, Ordering::Relaxed);
    drop(ticker.join());
    status("");
    let total = started.elapsed().min(limit);
    let mut text = format!("Stopped at {}", clock(total));
    for (index, lap) in laps.iter().enumerate() {
        text.push_str(&format!("\nlap {}: {lap:.1}s", index + 1));
    }
    Ok(Output::with(
        text,
        json!({ "seconds": (total.as_secs_f64() * 10.0).round() / 10.0, "laps": laps }),
    ))
}

fn pomodoro(args: &Args) -> Result<Output> {
    require_terminal()?;
    let minutes =
        |key: &str| -> Result<Duration> { Ok(Duration::from_secs(args.uint(key)? as u64 * 60)) };
    let (focus, short_break, long_break) = (
        minutes("focus")?,
        minutes("short_break")?,
        minutes("long_break")?,
    );
    let rounds = args.uint("rounds")?;
    let quiet = args.bool("quiet");
    for round in 1..=rounds {
        count_down(focus, &format!("Focus {round}/{rounds}"));
        bell(quiet);
        if round == rounds {
            break;
        }
        if round % 4 == 0 {
            count_down(long_break, "Long break");
        } else {
            count_down(short_break, "Break");
        }
        bell(quiet);
    }
    Ok(Output::with(
        format!("Finished {rounds} focus rounds of {}", clock(focus)),
        json!({ "rounds": rounds, "focus_minutes": focus.as_secs() / 60 }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_durations() {
        assert_eq!(parse_duration("90").unwrap().as_secs(), 90);
        assert_eq!(parse_duration("90s").unwrap().as_secs(), 90);
        assert_eq!(parse_duration("25m").unwrap().as_secs(), 1500);
        assert_eq!(parse_duration("1h30m").unwrap().as_secs(), 5400);
        assert_eq!(parse_duration("1h 30m 5s").unwrap().as_secs(), 5405);
        assert_eq!(parse_duration("01:30:00").unwrap().as_secs(), 5400);
        assert_eq!(parse_duration("25:00").unwrap().as_secs(), 1500);
        for bad in ["0", "x", "5q", "1h30", "25h", "::", "1:2:3:4"] {
            assert!(parse_duration(bad).is_err(), "{bad} should be rejected");
        }
    }

    #[test]
    fn formats_clock() {
        assert_eq!(clock(Duration::from_secs(65)), "01:05");
        assert_eq!(clock(Duration::from_secs(3725)), "1:02:05");
    }
}
