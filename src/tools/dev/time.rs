use std::fmt::Write as _;
use std::str::FromStr as _;

use anyhow::Result;
use croner::parser::CronParser;
use jiff::civil::{Date, DateTime};
use jiff::tz::{Offset, TimeZone};
use jiff::{Timestamp, ZonedDateTime};
use serde_json::{Value, json};

use super::invalid;
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, int, short};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "timestamp",
            Category::Developer,
            "Convert between Unix time (s, ms, us, ns), ISO 8601, RFC 2822 and HTTP dates in any IANA time zone, with relative time",
            params![
                short("value", "Unix time, ISO 8601, RFC 2822 or HTTP date, YYYY-MM-DD [HH:MM[:SS]], now, or an offset from now like -2h or +3d")
                    .len(1, 100)
                    .default("now")
                    .pos(),
                choice("unit", "Unit of a numeric value; auto picks by size", &["auto", "s", "ms", "us", "ns"]).default("auto"),
                short("zone", "Time zone: an IANA name like Europe/Berlin, UTC, an offset like +05:30, or local").len(1, 64).default("local"),
                short("format", "Extra strftime output, such as %A %d %B %Y %H:%M").len(1, 200).optional(),
            ],
            timestamp,
        )
        .examples(examples![
            example("Unix seconds to dates", r##"{"value":"1700000000","zone":"UTC"}"##).expect("2023-11-14T22:13:20Z"),
            example("Local time in another zone", r##"{"value":"2024-07-04 09:30","zone":"America/New_York"}"##).expect("2024-07-04T13:30:00Z"),
            example("Milliseconds with a custom format", r##"{"value":"1700000000123","zone":"+05:30","format":"%A %d %B %Y %H:%M"}"##).expect("Wednesday 15 November 2023 03:43"),
        ])
        .aliases(aliases![
            alias("timestamp-converter", "Convert timestamps and dates"),
            alias("unix-timestamp", "Unix timestamp to date and back"),
            alias("epoch-converter", "Epoch time to human date and back"),
        ]),
        Tool::new(
            "cron",
            Category::Developer,
            "Explain a cron expression in plain English and list its next run times in a time zone",
            params![
                short("expression", "Cron expression with 5, 6 (seconds first) or 7 (year last) fields, or @daily, @hourly...")
                    .len(1, 200)
                    .pos(),
                int("count", "How many upcoming runs to list", 1, 100).default("5"),
                short("zone", "Time zone the schedule runs in: an IANA name, UTC, an offset, or local").len(1, 64).default("UTC"),
                short("from", "Start listing after this time instead of now (any format `timestamp` accepts)").len(1, 100).optional(),
            ],
            cron,
        )
        .examples(examples![
            example("Weekday mornings", r##"{"expression":"30 9 * * 1-5","zone":"UTC","from":"2026-01-01T00:00:00Z","count":3}"##).expect("Fri 2026-01-02 09:30:00 +00:00"),
            example("Daily across a DST change", r##"{"expression":"30 2 * * *","zone":"America/New_York","from":"2026-03-07","count":3}"##).expect("Sun 2026-03-08 03:00:00 -04:00"),
            example("Shortcut", r##"{"expression":"@hourly","from":"2026-01-01T00:10:00Z","count":2}"##).expect("2026-01-01T01:00:00Z"),
        ])
        .aliases(aliases![
            alias("cron-helper", "Explain cron expressions and preview runs"),
            alias("cron-explainer", "Cron expression in plain English"),
            alias("crontab-guru", "Explain a crontab schedule"),
        ]),
    ]
}

pub(super) fn iso_utc(seconds: i64) -> String {
    Timestamp::from_second(seconds).map_or_else(|_| seconds.to_string(), |ts| ts.to_string())
}

pub(super) fn relative(diff: i64) -> String {
    const UNITS: [(&str, u64); 6] = [
        ("year", 365 * 86_400),
        ("month", 30 * 86_400),
        ("day", 86_400),
        ("hour", 3_600),
        ("minute", 60),
        ("second", 1),
    ];
    if diff == 0 {
        return "now".to_owned();
    }
    let mut rest = diff.unsigned_abs();
    let mut parts = Vec::new();
    for (name, size) in UNITS {
        if rest >= size && parts.len() < 2 {
            let count = rest / size;
            rest %= size;
            parts.push(format!(
                "{count} {name}{}",
                if count == 1 { "" } else { "s" }
            ));
        }
    }
    let span = parts.join(" ");
    if diff > 0 {
        format!("in {span}")
    } else {
        format!("{span} ago")
    }
}

pub(super) fn parse_duration(raw: &str) -> Option<i64> {
    let text = raw.trim().to_ascii_lowercase();
    if text.is_empty() {
        return None;
    }
    if let Ok(seconds) = text.parse::<i64>() {
        return (seconds >= 0).then_some(seconds);
    }
    let mut total: i64 = 0;
    let mut rest = text.as_str();
    while !rest.is_empty() {
        rest = rest.trim_start();
        let digits = rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len());
        if digits == 0 {
            return None;
        }
        let number: i64 = rest.get(..digits)?.parse().ok()?;
        rest = rest.get(digits..)?.trim_start();
        let unit_len = rest
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(rest.len());
        let unit = rest.get(..unit_len)?;
        rest = rest.get(unit_len..)?.trim_start_matches([',', ' ']);
        let size = match unit {
            "s" | "sec" | "secs" | "second" | "seconds" => 1,
            "m" | "min" | "mins" | "minute" | "minutes" => 60,
            "h" | "hr" | "hrs" | "hour" | "hours" => 3_600,
            "d" | "day" | "days" => 86_400,
            "w" | "wk" | "week" | "weeks" => 604_800,
            "y" | "yr" | "year" | "years" => 31_536_000,
            _ => return None,
        };
        total = total.checked_add(number.checked_mul(size)?)?;
    }
    Some(total)
}

pub(super) fn zone(name: &str) -> Result<TimeZone> {
    let trimmed = name.trim();
    match trimmed.to_ascii_lowercase().as_str() {
        "local" | "system" => return Ok(TimeZone::try_system().unwrap_or(TimeZone::UTC)),
        "utc" | "z" | "gmt" | "zulu" => return Ok(TimeZone::UTC),
        _ => {}
    }
    if let Some(offset) = parse_offset(trimmed) {
        return Ok(TimeZone::fixed(offset));
    }
    TimeZone::get(trimmed).map_err(|_| {
        invalid(format!(
            "unknown time zone `{trimmed}`; use an IANA name like America/New_York or Asia/Kolkata, UTC, an offset like +05:30, or local"
        ))
    })
}

fn parse_offset(text: &str) -> Option<Offset> {
    let body = text
        .strip_prefix("UTC")
        .or_else(|| text.strip_prefix("GMT"))
        .unwrap_or(text);
    let (sign, rest) = match body.chars().next()? {
        '+' => (1, body.get(1..)?),
        '-' => (-1, body.get(1..)?),
        _ => return None,
    };
    let (hours, minutes) = match rest.split_once(':') {
        Some((h, m)) => (h, m),
        None if rest.len() == 4 => (rest.get(..2)?, rest.get(2..)?),
        None => (rest, "0"),
    };
    let hours: i32 = hours.parse().ok()?;
    let minutes: i32 = minutes.parse().ok()?;
    if hours > 25 || minutes > 59 {
        return None;
    }
    Offset::from_seconds(sign * (hours * 3600 + minutes * 60)).ok()
}

fn from_number(raw: &str, unit: &str) -> Result<Option<(Timestamp, &'static str)>> {
    let Ok(number) = raw.parse::<i128>() else {
        if unit == "auto" || unit == "s" {
            if let Ok(seconds) = raw.parse::<f64>() {
                if raw.contains('.') && seconds.is_finite() {
                    let nanos = (seconds * 1e9).round() as i128;
                    let ts = Timestamp::from_nanosecond(nanos)
                        .map_err(|_| invalid(format!("{raw} seconds is out of range")))?;
                    return Ok(Some((ts, "s")));
                }
            }
        }
        return Ok(None);
    };
    let unit = match unit {
        "auto" => match number.unsigned_abs() {
            n if n < 100_000_000_000 => "s",
            n if n < 100_000_000_000_000 => "ms",
            n if n < 100_000_000_000_000_000 => "us",
            _ => "ns",
        },
        "s" => "s",
        "ms" => "ms",
        "us" => "us",
        _ => "ns",
    };
    let nanos = match unit {
        "s" => number.checked_mul(1_000_000_000),
        "ms" => number.checked_mul(1_000_000),
        "us" => number.checked_mul(1_000),
        _ => Some(number),
    };
    let ts = nanos
        .and_then(|nanos| Timestamp::from_nanosecond(nanos).ok())
        .ok_or_else(|| invalid(format!("{raw} {unit} is outside the supported range")))?;
    Ok(Some((ts, unit)))
}

pub(super) fn parse_instant(
    raw: &str,
    unit: &str,
    tz: &TimeZone,
) -> Result<(Timestamp, &'static str)> {
    let text = raw.trim();
    if text.eq_ignore_ascii_case("now") {
        return Ok((Timestamp::now(), "now"));
    }
    if let Some(found) = from_number(text, unit)? {
        return Ok(found);
    }
    if let Some((sign, rest)) = text
        .strip_prefix('+')
        .map(|rest| (1, rest))
        .or_else(|| text.strip_prefix('-').map(|rest| (-1, rest)))
    {
        if let Some(seconds) = parse_duration(rest) {
            let ts = Timestamp::now()
                .checked_add(jiff::SignedDuration::from_secs(sign * seconds))
                .map_err(|_| invalid("that offset from now is out of range"))?;
            return Ok((ts, "relative"));
        }
    }
    if let Ok(ts) = Timestamp::from_str(text) {
        return Ok((ts, "iso8601"));
    }
    if let Ok(zdt) = ZonedDateTime::from_str(text) {
        return Ok((zdt.timestamp(), "rfc9557"));
    }
    if let Ok(zdt) = jiff::fmt::rfc2822::parse(text) {
        return Ok((zdt.timestamp(), "rfc2822"));
    }
    if let Ok(dt) = DateTime::from_str(text) {
        let zdt = dt.to_zoned_datetime(tz.clone()).map_err(|error| {
            invalid(format!("{text} does not exist in that time zone: {error}"))
        })?;
        return Ok((zdt.timestamp(), "local datetime"));
    }
    if let Ok(date) = Date::from_str(text) {
        let zdt = date.to_zoned_datetime(tz.clone()).map_err(|error| {
            invalid(format!("{text} does not exist in that time zone: {error}"))
        })?;
        return Ok((zdt.timestamp(), "date"));
    }
    Err(invalid(format!(
        "cannot read `{text}` as a time; use Unix seconds or milliseconds, ISO 8601 (2024-05-01T12:00:00Z), RFC 2822 (Wed, 01 May 2024 12:00:00 +0000), YYYY-MM-DD [HH:MM[:SS]], now, or an offset like -2h"
    )))
}

fn zone_label(tz: &TimeZone, zdt: &ZonedDateTime) -> String {
    tz.iana_name()
        .map_or_else(|| zdt.offset().to_string(), str::to_owned)
}

fn rfc3339(zdt: &ZonedDateTime) -> String {
    zdt.timestamp()
        .display_with_offset(zdt.offset())
        .to_string()
}

fn timestamp(args: &Args) -> Result<Output> {
    let tz = zone(args.str("zone")?)?;
    let (ts, detected) = parse_instant(args.str("value")?, args.str("unit")?, &tz)?;
    let local = ts.to_zoned_datetime(tz.clone());
    let utc = ts.to_zoned_datetime(TimeZone::UTC);
    let printer = jiff::fmt::rfc2822::DateTimePrinter::new();
    let rfc2822 = jiff::fmt::rfc2822::to_string(&local).unwrap_or_default();
    let http = printer.timestamp_to_rfc9110_string(&ts).unwrap_or_default();
    let now = Timestamp::now();
    let diff = ts.as_second() - now.as_second();
    let week = local.iso_week_date();
    let custom = match args.opt_str("format") {
        Some(format) => Some(jiff::fmt::strtime::format(format, &local).map_err(|error| {
            invalid(format!("`format` is not a valid strftime string: {error}"))
        })?),
        None => None,
    };
    let zone_name = zone_label(&tz, &local);
    let data = json!({
        "input": args.str("value")?,
        "detected": detected,
        "unix_seconds": ts.as_second(),
        "unix_milliseconds": ts.as_millisecond(),
        "unix_microseconds": ts.as_microsecond(),
        "unix_nanoseconds": ts.as_nanosecond().to_string(),
        "utc": ts.to_string(),
        "zone": zone_name,
        "local": rfc3339(&local),
        "local_zoned": local.to_string(),
        "offset": local.offset().to_string(),
        "rfc2822": rfc2822,
        "http_date": http,
        "relative": relative(diff),
        "weekday": format!("{:?}", local.weekday()),
        "day_of_year": local.day_of_year(),
        "iso_week": format!("{}-W{:02}", week.year(), week.week()),
        "leap_year": local.in_leap_year(),
        "utc_date": utc.date().to_string(),
        "formatted": custom,
    });
    let mut text = String::new();
    let rows: [(&str, String); 13] = [
        ("Unix seconds", ts.as_second().to_string()),
        ("Unix milliseconds", ts.as_millisecond().to_string()),
        ("Unix microseconds", ts.as_microsecond().to_string()),
        ("Unix nanoseconds", ts.as_nanosecond().to_string()),
        ("UTC (ISO 8601)", ts.to_string()),
        ("Local", format!("{} ({zone_name})", rfc3339(&local))),
        (
            "RFC 2822",
            data["rfc2822"].as_str().unwrap_or_default().to_owned(),
        ),
        (
            "HTTP date",
            data["http_date"].as_str().unwrap_or_default().to_owned(),
        ),
        ("Relative", relative(diff)),
        ("Weekday", format!("{:?}", local.weekday())),
        ("Day of year", local.day_of_year().to_string()),
        ("ISO week", format!("{}-W{:02}", week.year(), week.week())),
        ("Detected input", detected.to_owned()),
    ];
    for (label, value) in rows {
        let _ = writeln!(text, "{label:<18} {value}");
    }
    if let Some(custom) = data["formatted"].as_str() {
        let _ = writeln!(text, "{:<18} {custom}", "Formatted");
    }
    Ok(Output::with(text, data))
}

fn cron(args: &Args) -> Result<Output> {
    let expression = args.str("expression")?.trim();
    let parsed = CronParser::new().parse(expression).map_err(|error| {
        invalid(format!(
            "`expression` is not a valid cron expression: {error}"
        ))
    })?;
    let tz = zone(args.str("zone")?)?;
    let start = match args.opt_str("from") {
        Some(raw) => parse_instant(raw, "auto", &tz)?.0,
        None => Timestamp::now(),
    };
    let start = start.to_zoned_datetime(tz.clone());
    let count = args.usize("count")?;
    let now = Timestamp::now().as_second();
    let runs: Vec<ZonedDateTime> = parsed.iter_after(start.clone()).take(count).collect();
    let description = parsed.describe();
    let zone_name = zone_label(&tz, &start);
    let mut text = format!("{description}\n\nNext {} runs ({zone_name}):\n", runs.len());
    let next: Vec<Value> = runs
        .iter()
        .map(|run| {
            let stamp = run.timestamp();
            let pretty =
                jiff::fmt::strtime::format("%a %Y-%m-%d %H:%M:%S %:z", run).unwrap_or_default();
            let _ = writeln!(text, "  {pretty}  ({})", relative(stamp.as_second() - now));
            json!({
                "local": rfc3339(run),
                "utc": stamp.to_string(),
                "unix": stamp.as_second(),
                "relative": relative(stamp.as_second() - now),
            })
        })
        .collect();
    if runs.is_empty() {
        text.push_str("  (no upcoming runs)\n");
    }
    let fields: Vec<&str> = if expression.starts_with('@') {
        Vec::new()
    } else {
        expression.split_whitespace().collect()
    };
    let names: &[&str] = match fields.len() {
        6 => &[
            "second",
            "minute",
            "hour",
            "day_of_month",
            "month",
            "day_of_week",
        ],
        7 => &[
            "second",
            "minute",
            "hour",
            "day_of_month",
            "month",
            "day_of_week",
            "year",
        ],
        _ => &["minute", "hour", "day_of_month", "month", "day_of_week"],
    };
    let field_map: serde_json::Map<String, Value> = names
        .iter()
        .zip(&fields)
        .map(|(name, value)| ((*name).to_owned(), json!(value)))
        .collect();
    Ok(Output::with(
        text,
        json!({
            "expression": expression,
            "description": description,
            "zone": zone_name,
            "fields": field_map,
            "next": next,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::Map;

    use super::*;
    use crate::spec::validate;

    fn run(name: &str, args: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("3600"), Some(3600));
        assert_eq!(parse_duration("1h30m"), Some(5400));
        assert_eq!(parse_duration("2 days, 3 hours"), Some(183_600));
        assert_eq!(parse_duration("1w"), Some(604_800));
        assert_eq!(parse_duration("5 parsecs"), None);
        assert_eq!(relative(-3_660), "1 hour 1 minute ago");
        assert_eq!(relative(86_400 * 3), "in 3 days");
    }

    #[test]
    fn converts_unix_and_iso() {
        let out = run(
            "timestamp",
            json!({ "value": "1700000000", "zone": "America/New_York" }),
        )
        .unwrap();
        assert_eq!(out.data["utc"], "2023-11-14T22:13:20Z");
        assert_eq!(out.data["local"], "2023-11-14T17:13:20-05:00");
        assert_eq!(out.data["rfc2822"], "Tue, 14 Nov 2023 17:13:20 -0500");
        assert_eq!(out.data["http_date"], "Tue, 14 Nov 2023 22:13:20 GMT");
        assert_eq!(out.data["iso_week"], "2023-W46");
        let out = run(
            "timestamp",
            json!({ "value": "1700000000123", "zone": "UTC" }),
        )
        .unwrap();
        assert_eq!(out.data["detected"], "ms");
        assert_eq!(out.data["unix_milliseconds"], 1_700_000_000_123_i64);
        let out = run(
            "timestamp",
            json!({ "value": "2024-05-01 12:00", "zone": "Asia/Kolkata" }),
        )
        .unwrap();
        assert_eq!(out.data["utc"], "2024-05-01T06:30:00Z");
        let out = run(
            "timestamp",
            json!({ "value": "Wed, 01 May 2024 12:00:00 GMT", "zone": "+05:30" }),
        )
        .unwrap();
        assert_eq!(out.data["unix_seconds"], 1_714_564_800);
        assert_eq!(out.data["local"], "2024-05-01T17:30:00+05:30");
        let out = run(
            "timestamp",
            json!({ "value": "1714564800", "zone": "UTC", "format": "%A %d %B %Y" }),
        )
        .unwrap();
        assert_eq!(out.data["formatted"], "Wednesday 01 May 2024");
        assert!(run("timestamp", json!({ "value": "yesterday-ish" })).is_err());
        assert!(run("timestamp", json!({ "value": "0", "zone": "Mars/Base" })).is_err());
    }

    #[test]
    fn cron_runs_at_fixed_time() {
        let out = run(
            "cron",
            json!({ "expression": "30 9 * * 1-5", "zone": "Europe/Berlin", "from": "2024-03-29T12:00:00Z", "count": 3 }),
        )
        .unwrap();
        let next: Vec<&str> = out.data["next"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["local"].as_str().unwrap())
            .collect();
        assert_eq!(
            next,
            [
                "2024-04-01T09:30:00+02:00",
                "2024-04-02T09:30:00+02:00",
                "2024-04-03T09:30:00+02:00"
            ]
        );
        assert_eq!(out.data["fields"]["day_of_week"], "1-5");
        let out = run(
            "cron",
            json!({ "expression": "@monthly", "from": "2024-01-15T00:00:00Z", "count": 2 }),
        )
        .unwrap();
        assert_eq!(out.data["next"][0]["utc"], "2024-02-01T00:00:00Z");
        assert_eq!(out.data["next"][1]["utc"], "2024-03-01T00:00:00Z");
        let out = run(
            "cron",
            json!({ "expression": "*/15 * * * *", "from": "2024-01-01T10:07:00Z", "count": 2 }),
        )
        .unwrap();
        assert_eq!(out.data["next"][0]["utc"], "2024-01-01T10:15:00Z");
        assert!(run("cron", json!({ "expression": "61 * * * *" })).is_err());
    }

    fn instant(value: &str, zone: &str) -> Value {
        run("timestamp", json!({ "value": value, "zone": zone }))
            .unwrap()
            .data
    }

    fn runs(expression: &str, zone: &str, from: &str, count: u32) -> Vec<String> {
        run(
            "cron",
            json!({ "expression": expression, "zone": zone, "from": from, "count": count }),
        )
        .unwrap()
        .data["next"]
            .as_array()
            .unwrap()
            .iter()
            .map(|run| run["local"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn numeric_precisions_and_signs() {
        let data = instant("1700000000.5", "UTC");
        assert_eq!(data["utc"], "2023-11-14T22:13:20.5Z");
        assert_eq!(data["unix_nanoseconds"], "1700000000500000000");
        assert_eq!(instant("1700000000123456", "UTC")["detected"], "us");
        let data = instant("1700000000123456789", "UTC");
        assert_eq!(data["detected"], "ns");
        assert_eq!(data["utc"], "2023-11-14T22:13:20.123456789Z");
        let data = instant("-1", "UTC");
        assert_eq!(data["utc"], "1969-12-31T23:59:59Z");
        assert_eq!(data["weekday"], "Wednesday");
        let data = run(
            "timestamp",
            json!({ "value": "1700000000", "unit": "ms", "zone": "UTC" }),
        )
        .unwrap()
        .data;
        assert_eq!(data["utc"], "1970-01-20T16:13:20Z");
        for bad in [
            json!({ "value": "99999999999999999999999", "unit": "ns" }),
            json!({ "value": "99999999999999", "unit": "s" }),
            json!({ "value": "1700000000", "format": "%" }),
            json!({ "value": "2024-13-01" }),
        ] {
            let error = run("timestamp", bad.clone()).unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{bad}"
            );
        }
    }

    #[test]
    fn zones_offsets_and_dst() {
        let data = instant("2024-11-03 01:30", "America/New_York");
        assert_eq!(data["local"], "2024-11-03T01:30:00-04:00");
        let data = instant("2024-03-10 02:30", "America/New_York");
        assert_eq!(data["local"], "2024-03-10T03:30:00-04:00");
        assert_eq!(data["utc"], "2024-03-10T07:30:00Z");
        let data = instant("2024-02-29", "Asia/Kolkata");
        assert_eq!(data["utc"], "2024-02-28T18:30:00Z");
        assert_eq!(data["leap_year"], true);
        assert_eq!(data["day_of_year"], 60);
        assert_eq!(
            instant("1700000000", "UTC+0530")["local"],
            "2023-11-15T03:43:20+05:30"
        );
        assert_eq!(
            instant("1700000000", "-08:00")["local"],
            "2023-11-14T14:13:20-08:00"
        );
        assert_eq!(instant("1700000000", "GMT")["zone"], "UTC");
        assert_eq!(
            instant("2024-05-01T12:00:00+05:30[Asia/Kolkata]", "UTC")["utc"],
            "2024-05-01T06:30:00Z"
        );
        assert_eq!(
            instant("2021-01-03T12:00:00Z", "UTC")["iso_week"],
            "2020-W53"
        );
        for zone in ["+26:00", "+05:60", "Mars/Base"] {
            assert!(
                run("timestamp", json!({ "value": "0", "zone": zone })).is_err(),
                "{zone}"
            );
        }
    }

    #[test]
    fn relative_and_durations_at_extremes() {
        assert_eq!(relative(0), "now");
        assert_eq!(relative(1), "in 1 second");
        assert_eq!(relative(-59), "59 seconds ago");
        assert_eq!(relative(i64::MIN), "292471208677 years 6 months ago");
        assert_eq!(relative(i64::MAX), "in 292471208677 years 6 months");
        assert_eq!(parse_duration("9223372036854775807"), Some(i64::MAX));
        assert_eq!(parse_duration("9999999999999999999y"), None);
        assert_eq!(parse_duration("300000000000y"), None);
        assert_eq!(parse_duration("-5"), None);
        assert_eq!(parse_duration("h"), None);
        assert_eq!(parse_duration(""), None);
        assert_eq!(parse_duration("1 Hour, 2 MINS"), Some(3_720));
    }

    #[test]
    fn cron_across_dst_transitions() {
        assert_eq!(
            runs("30 2 * * *", "America/New_York", "2026-03-07", 3),
            [
                "2026-03-07T02:30:00-05:00",
                "2026-03-08T03:00:00-04:00",
                "2026-03-09T02:30:00-04:00"
            ]
        );
        assert_eq!(
            runs("30 1 * * *", "America/New_York", "2026-10-31", 3),
            [
                "2026-10-31T01:30:00-04:00",
                "2026-11-01T01:30:00-04:00",
                "2026-11-02T01:30:00-05:00"
            ]
        );
        assert_eq!(
            runs("0 * * * *", "Europe/London", "2026-03-29T00:30:00Z", 2),
            ["2026-03-29T02:00:00+01:00", "2026-03-29T03:00:00+01:00"]
        );
        assert_eq!(
            runs("0 12 * * *", "+05:30", "2026-01-01T00:00:00Z", 1),
            ["2026-01-01T12:00:00+05:30"]
        );
    }

    #[test]
    fn cron_shapes() {
        assert_eq!(
            runs("0 0 31 * *", "UTC", "2026-01-01T00:00:00Z", 3),
            [
                "2026-01-31T00:00:00+00:00",
                "2026-03-31T00:00:00+00:00",
                "2026-05-31T00:00:00+00:00"
            ]
        );
        assert_eq!(
            runs("0 0 29 2 *", "UTC", "2026-01-01T00:00:00Z", 2),
            ["2028-02-29T00:00:00+00:00", "2032-02-29T00:00:00+00:00"]
        );
        let out = run(
            "cron",
            json!({ "expression": "0 30 9 * * *", "from": "2026-01-01T00:00:00Z", "count": 1 }),
        )
        .unwrap();
        assert_eq!(out.data["fields"]["second"], "0");
        assert_eq!(out.data["fields"]["hour"], "9");
        assert_eq!(out.data["next"][0]["utc"], "2026-01-01T09:30:00Z");
        let out = run(
            "cron",
            json!({ "expression": "0 0 0 1 1 * 2020", "from": "2026-01-01T00:00:00Z" }),
        )
        .unwrap();
        assert!(out.text.contains("(no upcoming runs)"));
        assert_eq!(out.data["fields"]["year"], "2020");
        let out = run(
            "cron",
            json!({ "expression": "0 0 30 2 *", "from": "2026-01-01T00:00:00Z" }),
        )
        .unwrap();
        assert_eq!(out.data["next"], json!([]));
        for bad in ["not cron", "61 * * * *", "* * * * * * * *", "0 0 * * 8"] {
            let error = run("cron", json!({ "expression": bad })).unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{bad}"
            );
        }
    }
}
