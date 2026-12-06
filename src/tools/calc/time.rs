use std::collections::HashSet;

use anyhow::Result;
use jiff::civil::{Date, DateTime, Time, Weekday};
use jiff::tz::{Offset, TimeZone};
use jiff::{Span, SpanRelativeTo, Timestamp, Unit, ZonedDateTime};
use serde_json::{Value, json};

use super::{bad, clean, num, report, table};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Param, choice, int, short};
use crate::{aliases, examples, params};

const TZ: Param = short("timezone", "IANA time zone such as Europe/London, a city like Tokyo, or an offset like +05:30; defaults to this computer's zone").len(1, 64).optional();
const DATE_HELP: &str = "Date or date-time: 2026-12-06, 2026-12-06 14:30, an RFC 3339 or RFC 9557 timestamp, Dec 6 2026, a Unix timestamp, now, today, tomorrow or yesterday";

const DEFAULT_CLOCKS: &[&str] = &[
    "America/Los_Angeles",
    "America/Denver",
    "America/Chicago",
    "America/New_York",
    "America/Sao_Paulo",
    "UTC",
    "Europe/London",
    "Europe/Paris",
    "Africa/Lagos",
    "Europe/Moscow",
    "Asia/Dubai",
    "Asia/Kolkata",
    "Asia/Singapore",
    "Asia/Shanghai",
    "Asia/Tokyo",
    "Australia/Sydney",
    "Pacific/Auckland",
];

const ZONE_ALIASES: &[(&str, &str)] = &[
    ("est", "America/New_York"),
    ("edt", "America/New_York"),
    ("et", "America/New_York"),
    ("eastern", "America/New_York"),
    ("cst", "America/Chicago"),
    ("cdt", "America/Chicago"),
    ("ct", "America/Chicago"),
    ("central", "America/Chicago"),
    ("mst", "America/Denver"),
    ("mdt", "America/Denver"),
    ("mt", "America/Denver"),
    ("mountain", "America/Denver"),
    ("pst", "America/Los_Angeles"),
    ("pdt", "America/Los_Angeles"),
    ("pt", "America/Los_Angeles"),
    ("pacific", "America/Los_Angeles"),
    ("akst", "America/Anchorage"),
    ("hst", "Pacific/Honolulu"),
    ("bst", "Europe/London"),
    ("cet", "Europe/Paris"),
    ("cest", "Europe/Paris"),
    ("eet", "Europe/Athens"),
    ("ist", "Asia/Kolkata"),
    ("india", "Asia/Kolkata"),
    ("mumbai", "Asia/Kolkata"),
    ("delhi", "Asia/Kolkata"),
    ("new_delhi", "Asia/Kolkata"),
    ("bangalore", "Asia/Kolkata"),
    ("bengaluru", "Asia/Kolkata"),
    ("chennai", "Asia/Kolkata"),
    ("pkt", "Asia/Karachi"),
    ("jst", "Asia/Tokyo"),
    ("kst", "Asia/Seoul"),
    ("sgt", "Asia/Singapore"),
    ("hkt", "Asia/Hong_Kong"),
    ("beijing", "Asia/Shanghai"),
    ("china", "Asia/Shanghai"),
    ("aest", "Australia/Sydney"),
    ("aedt", "Australia/Sydney"),
    ("awst", "Australia/Perth"),
    ("nzst", "Pacific/Auckland"),
    ("nzdt", "Pacific/Auckland"),
    ("nyc", "America/New_York"),
    ("sf", "America/Los_Angeles"),
    ("san_francisco", "America/Los_Angeles"),
    ("seattle", "America/Los_Angeles"),
    ("washington", "America/New_York"),
    ("boston", "America/New_York"),
    ("miami", "America/New_York"),
    ("dallas", "America/Chicago"),
    ("houston", "America/Chicago"),
    ("san_diego", "America/Los_Angeles"),
    ("munich", "Europe/Berlin"),
    ("frankfurt", "Europe/Berlin"),
    ("milan", "Europe/Rome"),
    ("barcelona", "Europe/Madrid"),
    ("geneva", "Europe/Zurich"),
    ("abu_dhabi", "Asia/Dubai"),
    ("osaka", "Asia/Tokyo"),
    ("melbourne", "Australia/Melbourne"),
    ("hyderabad", "Asia/Kolkata"),
];

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "date-difference",
            Category::Utilities,
            "Time between two dates or date-times in years, months and days, plus total days, weeks, hours, minutes and weekdays",
            params![
                short("from", DATE_HELP).len(1, 100),
                short("to", DATE_HELP).len(1, 100).default("now"),
                TZ,
            ],
            date_difference,
        )
        .examples(examples![
            example("From a leap day", r##"{"from":"2024-02-29","to":"2026-12-06","timezone":"UTC"}"##).expect("2 years, 9 months, 7 days"),
            example("Hours in a workday", r##"{"from":"2026-12-06 09:15","to":"2026-12-06 17:45","timezone":"UTC"}"##).expect("8 hours, 30 minutes"),
        ])
        .aliases(aliases![
            alias("days-between-dates", "Number of days between two dates"),
            alias("date-duration", "Years, months and days between dates"),
            alias("time-between-dates", "Exact time between two moments"),
        ]),
        Tool::new(
            "working-days",
            Category::Utilities,
            "Count business days between dates, skipping weekends and holidays, or add a number of working days to a date",
            params![
                short("start", DATE_HELP).len(1, 100).default("today"),
                short("end", "End date, counted inclusively (or give add)").len(1, 100).optional(),
                int("add", "Working days to add to start; negative goes back (or give end)", -100_000, 100_000).optional(),
                short("holidays", "Holiday dates to skip, separated by commas or spaces, e.g. 2026-12-25, 2027-01-01").len(1, 20_000).optional(),
                choice("weekend", "Which days are the weekend", &["sat-sun", "fri-sat", "sun", "sat", "none"]).default("sat-sun"),
            ],
            working_days,
        )
        .examples(examples![
            example("December with a holiday", r##"{"start":"2026-12-01","end":"2026-12-31","holidays":"2026-12-25"}"##).expect("Working days:               22"),
            example("Five working days later", r##"{"start":"2026-12-24","add":5,"holidays":"2026-12-25"}"##).expect("Result:              2027-01-01 (Friday)"),
        ])
        .aliases(aliases![
            alias("business-days-calculator", "Business days between two dates"),
            alias("workday-calculator", "Add working days to a date"),
        ]),
        Tool::new(
            "add-days",
            Category::Utilities,
            "Add or subtract years, months, weeks, days, hours and minutes to a date",
            params![
                short("date", DATE_HELP).len(1, 100).default("today").pos(),
                int("years", "Years to add (negative subtracts)", -1000, 1000).default("0"),
                int("months", "Months to add", -12_000, 12_000).default("0"),
                int("weeks", "Weeks to add", -52_000, 52_000).default("0"),
                int("days", "Days to add", -365_000, 365_000).default("0"),
                int("hours", "Hours to add", -8_760_000, 8_760_000).default("0"),
                int("minutes", "Minutes to add", -525_600_000, 525_600_000).default("0"),
                TZ,
            ],
            add_days,
        )
        .examples(examples![
            example("One month after January 31", r##"{"date":"2024-01-31","months":1,"timezone":"UTC"}"##).expect("Result:               2024-02-29 (Thursday)"),
            example("Across the DST change", r##"{"date":"2026-03-08 01:30","hours":1,"timezone":"America/New_York"}"##).expect("2026-03-08 03:30:00 -04:00"),
        ])
        .aliases(aliases![
            alias("date-calculator", "Add or subtract time from a date"),
            alias("add-subtract-days", "Date after adding or subtracting days"),
            alias("date-add", "Add a period to a date"),
        ]),
        Tool::new(
            "week-number",
            Category::Utilities,
            "ISO 8601 week number and week-numbering year of a date, with the week's dates, day of year and US week number",
            params![short("date", DATE_HELP).len(1, 100).default("today").pos(), TZ],
            week_number,
        )
        .examples(examples![
            example("A 53-week year", r##"{"date":"2026-12-31","timezone":"UTC"}"##).expect("2026-W53-4"),
        ])
        .aliases(aliases![
            alias("iso-week-number", "ISO week of a date"),
            alias("what-week-is-it", "Current week number"),
        ]),
        Tool::new(
            "iso-8601-formatter",
            Category::Utilities,
            "Show a date-time as ISO 8601, RFC 3339, RFC 9557, RFC 2822, HTTP date, week date, ordinal date and Unix time",
            params![short("date", DATE_HELP).len(1, 100).default("now").pos(), TZ],
            iso_formatter,
        )
        .examples(examples![
            example("Every format of a moment", r##"{"date":"2026-12-06T10:30:00Z","timezone":"UTC"}"##).expect("Sun, 06 Dec 2026 10:30:00 +0000"),
        ])
        .aliases(aliases![
            alias("iso-date-formatter", "Format dates as ISO 8601"),
            alias("date-format-converter", "One date in many standard formats"),
        ]),
        Tool::new(
            "relative-time",
            Category::Utilities,
            "Describe a date relative to now (or another moment): 3 days ago, in 2 hours",
            params![
                short("date", DATE_HELP).len(1, 100).pos(),
                short("now", "Reference moment").len(1, 100).default("now"),
                TZ,
            ],
            relative_time,
        )
        .examples(examples![
            example("Days ago", r##"{"date":"2026-12-01","now":"2026-12-06","timezone":"UTC"}"##).expect("5 days ago"),
            example("In the future", r##"{"date":"2026-12-06 15:00","now":"2026-12-06 13:00","timezone":"UTC"}"##).expect("in 2 hours"),
        ])
        .aliases(aliases![alias("time-ago", "How long ago a date was")]),
        Tool::new(
            "countdown-timer",
            Category::Utilities,
            "Time remaining until a date, or elapsed since it, in days, hours, minutes and seconds",
            params![
                short("target", DATE_HELP).len(1, 100).pos(),
                short("from", "Moment to count from").len(1, 100).default("now"),
                TZ,
            ],
            countdown,
        )
        .examples(examples![
            example("Until New Year", r##"{"target":"2027-01-01","from":"2026-12-06 12:00","timezone":"UTC"}"##).expect("25d 12h 00m 00s"),
        ])
        .aliases(aliases![
            alias("days-until", "Days left until a date"),
            alias("days-since", "Days since a date"),
            alias("countdown", "Time until an event"),
        ]),
        Tool::new(
            "timezone-converter",
            Category::Utilities,
            "Convert a date-time from one time zone to others (IANA zones, city names or offsets)",
            params![
                short("time", DATE_HELP).len(1, 100).default("now").pos(),
                short("from", "Zone the time is in; defaults to this computer's zone").len(1, 64).optional(),
                short("to", "Target zones separated by commas, e.g. Asia/Tokyo, Europe/Berlin, UTC").len(1, 2000),
            ],
            timezone_converter,
        )
        .examples(examples![
            example("New York morning in Tokyo and UTC", r##"{"time":"2026-07-01 09:00","from":"America/New_York","to":"Asia/Tokyo, UTC"}"##).expect("Wed 2026-07-01 22:00"),
        ])
        .aliases(aliases![
            alias("tz-converter", "Convert times between zones"),
            alias("time-zone-converter", "Convert a time between time zones"),
            alias("meeting-time-converter", "A meeting time in several zones"),
        ]),
        Tool::new(
            "world-clock",
            Category::Utilities,
            "Current time (or any moment) in major cities or the zones you choose",
            params![
                short("zones", "Zones separated by commas; defaults to major cities").len(1, 2000).optional(),
                short("at", "Moment to show").len(1, 100).default("now"),
            ],
            world_clock,
        )
        .examples(examples![
            example("Two cities at noon UTC", r##"{"zones":"London, Tokyo","at":"2026-12-06T12:00:00Z"}"##).expect("Sun 2026-12-06 21:00"),
        ])
        .aliases(aliases![alias("world-time", "Time around the world")]),
        Tool::new(
            "duration-calculator",
            Category::Utilities,
            "Add and subtract durations like 1h 30m + 2:20:00 - PT15M, multiply or divide them, and show the total in every unit",
            params![short("expression", "Durations joined by + or -: 1h 30m, 2:20:00 (h:mm:ss), 1:30 (h:mm), PT1H30M, 2 days; a term may end in * n or / n").len(1, 2000).pos()],
            duration_calculator,
        )
        .examples(examples![
            example("Add and subtract", r##"{"expression":"1h 30m + 2:20:00 - PT15M"}"##).expect("ISO 8601:  PT3H35M"),
            example("Multiply", r##"{"expression":"45m * 3"}"##).expect("Total:     2:15:00"),
        ])
        .aliases(aliases![
            alias("time-calculator", "Add and subtract hours, minutes and seconds"),
            alias("hours-calculator", "Total hours and minutes"),
            alias("iso-8601-duration", "Convert durations to and from ISO 8601"),
        ]),
        Tool::new(
            "age-calculator",
            Category::Utilities,
            "Exact age in years, months and days, totals in months, weeks and days, and the next birthday",
            params![
                short("birth", "Date of birth, e.g. 1990-05-17").len(1, 100).pos(),
                short("at", "Date to measure the age at").len(1, 100).default("today"),
                TZ,
            ],
            age,
        )
        .examples(examples![
            example("Age on a date", r##"{"birth":"1990-05-17","at":"2026-12-06","timezone":"UTC"}"##).expect("36 years, 6 months, 19 days"),
            example("Born on a leap day", r##"{"birth":"2000-02-29","at":"2027-03-01","timezone":"UTC"}"##).expect("27 years, 0 months, 1 day"),
        ])
        .aliases(aliases![alias("birthday-calculator", "Age and days to the next birthday")]),
    ]
}

fn parse_offset(text: &str) -> Result<Option<Offset>> {
    let body = text
        .strip_prefix("utc")
        .or_else(|| text.strip_prefix("gmt"))
        .unwrap_or(text)
        .trim();
    let Some(sign_char) = body.chars().next().filter(|c| *c == '+' || *c == '-') else {
        return Ok(None);
    };
    let rest = body.get(1..).unwrap_or_default();
    let (hours, minutes) = if let Some((h, m)) = rest.split_once(':') {
        (h, m)
    } else if rest.len() == 4 {
        rest.split_at(2)
    } else {
        (rest, "0")
    };
    let (Ok(hours), Ok(minutes)) = (hours.parse::<i32>(), minutes.parse::<i32>()) else {
        return Ok(None);
    };
    if hours > 18 || minutes >= 60 {
        return Err(bad(format!(
            "offset \"{text}\" is out of range (at most 18 hours)"
        )));
    }
    let sign = if sign_char == '-' { -1 } else { 1 };
    let offset = Offset::from_seconds(sign * (hours * 3600 + minutes * 60))
        .map_err(|error| bad(format!("offset \"{text}\": {error}")))?;
    Ok(Some(offset))
}

pub(super) fn zone(name: Option<&str>) -> Result<TimeZone> {
    let Some(raw) = name.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(TimeZone::system());
    };
    let lower = raw.to_lowercase();
    if matches!(lower.as_str(), "utc" | "z" | "gmt" | "zulu") {
        return Ok(TimeZone::UTC);
    }
    if matches!(lower.as_str(), "local" | "system") {
        return Ok(TimeZone::system());
    }
    if let Some(offset) = parse_offset(&lower)? {
        return Ok(TimeZone::fixed(offset));
    }
    if let Ok(tz) = TimeZone::get(raw) {
        return Ok(tz);
    }
    let wanted = lower.replace(' ', "_");
    if let Some((_, target)) = ZONE_ALIASES.iter().find(|(key, _)| *key == wanted) {
        return TimeZone::get(target).map_err(|error| bad(format!("time zone {target}: {error}")));
    }
    let names: Vec<String> = jiff::tz::db()
        .available()
        .map(|name| name.as_str().to_owned())
        .collect();
    if let Some(name) = names.iter().find(|name| name.to_lowercase() == wanted) {
        return TimeZone::get(name).map_err(|error| bad(format!("time zone {name}: {error}")));
    }
    let suffix: Vec<&String> = names
        .iter()
        .filter(|name| {
            name.to_lowercase()
                .rsplit('/')
                .next()
                .is_some_and(|last| last == wanted)
        })
        .collect();
    match suffix.as_slice() {
        [only] => {
            return TimeZone::get(only).map_err(|error| bad(format!("time zone {only}: {error}")));
        }
        [] => {}
        many => {
            let list: Vec<&str> = many.iter().take(10).map(|name| name.as_str()).collect();
            return Err(bad(format!(
                "\"{raw}\" matches several zones: {}",
                list.join(", ")
            )));
        }
    }
    let close: Vec<&str> = names
        .iter()
        .filter(|name| name.to_lowercase().contains(&wanted))
        .take(8)
        .map(String::as_str)
        .collect();
    if close.is_empty() {
        Err(bad(format!(
            "unknown time zone \"{raw}\"; use an IANA name like America/New_York, a city like Tokyo, or an offset like +05:30"
        )))
    } else {
        Err(bad(format!(
            "unknown time zone \"{raw}\"; did you mean {}",
            close.join(", ")
        )))
    }
}

fn zone_label(zdt: &ZonedDateTime) -> String {
    zdt.time_zone()
        .iana_name()
        .map_or_else(|| format!("UTC{}", zdt.strftime("%:z")), str::to_owned)
}

fn stamp(zdt: &ZonedDateTime) -> String {
    format!(
        "{} {}",
        zdt.strftime("%Y-%m-%d %H:%M:%S %:z"),
        zone_label(zdt)
    )
}

fn weekday_name(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Monday => "Monday",
        Weekday::Tuesday => "Tuesday",
        Weekday::Wednesday => "Wednesday",
        Weekday::Thursday => "Thursday",
        Weekday::Friday => "Friday",
        Weekday::Saturday => "Saturday",
        Weekday::Sunday => "Sunday",
    }
}

fn date_label(date: Date) -> String {
    format!("{date} ({})", weekday_name(date.weekday()))
}

fn now_in(tz: &TimeZone) -> ZonedDateTime {
    Timestamp::now().to_zoned_datetime(tz.clone())
}

pub(super) fn parse_when(
    text: &str,
    tz: &TimeZone,
    now: &ZonedDateTime,
) -> Result<(ZonedDateTime, bool)> {
    let trimmed = text.trim();
    let lower = trimmed.to_lowercase();
    let local_now = now.with_time_zone(tz.clone());
    let day_start = |date: Date| -> Result<ZonedDateTime> {
        date.to_zoned_datetime(tz.clone())
            .map_err(|error| bad(format!("\"{trimmed}\": {error}")))
    };
    match lower.as_str() {
        "now" => return Ok((local_now, true)),
        "today" => return Ok((day_start(local_now.date())?, false)),
        "tomorrow" => {
            let date = local_now
                .date()
                .tomorrow()
                .map_err(|error| bad(error.to_string()))?;
            return Ok((day_start(date)?, false));
        }
        "yesterday" => {
            let date = local_now
                .date()
                .yesterday()
                .map_err(|error| bad(error.to_string()))?;
            return Ok((day_start(date)?, false));
        }
        _ => {}
    }
    let digits = trimmed.strip_prefix('-').unwrap_or(trimmed);
    if digits.len() >= 9 && digits.len() <= 13 && digits.chars().all(|c| c.is_ascii_digit()) {
        let value: i64 = trimmed
            .parse()
            .map_err(|_| bad(format!("\"{trimmed}\" is not a Unix timestamp")))?;
        let ts = if digits.len() >= 12 {
            Timestamp::from_millisecond(value)
        } else {
            Timestamp::from_second(value)
        }
        .map_err(|error| bad(format!("\"{trimmed}\": {error}")))?;
        return Ok((ts.to_zoned_datetime(tz.clone()), true));
    }
    if let Ok(zdt) = trimmed.parse::<ZonedDateTime>() {
        return Ok((zdt, true));
    }
    if let Ok(ts) = trimmed.parse::<Timestamp>() {
        return Ok((ts.to_zoned_datetime(tz.clone()), true));
    }
    let has_time = trimmed.contains(':');
    if let Ok(dt) = trimmed.parse::<DateTime>() {
        let zdt = dt
            .to_zoned_datetime(tz.clone())
            .map_err(|error| bad(format!("\"{trimmed}\": {error}")))?;
        return Ok((zdt, has_time));
    }
    if has_time {
        if let Ok(time) = trimmed.parse::<Time>() {
            let dt = local_now.date().at(
                time.hour(),
                time.minute(),
                time.second(),
                time.subsec_nanosecond(),
            );
            let zdt = dt
                .to_zoned_datetime(tz.clone())
                .map_err(|error| bad(format!("\"{trimmed}\": {error}")))?;
            return Ok((zdt, true));
        }
    }
    let squashed = trimmed
        .replace(',', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for format in [
        "%B %d %Y",
        "%b %d %Y",
        "%d %B %Y",
        "%d %b %Y",
        "%A %B %d %Y",
        "%a %b %d %Y",
    ] {
        if let Ok(date) = Date::strptime(format, &squashed) {
            return Ok((day_start(date)?, false));
        }
    }
    Err(bad(format!(
        "cannot read \"{trimmed}\" as a date; use 2026-12-06, 2026-12-06 14:30, 2026-12-06T14:30:00Z, Dec 6 2026, a Unix timestamp, now or today"
    )))
}

fn span_parts(span: &Span) -> Vec<(i64, &'static str)> {
    vec![
        (i64::from(span.get_years()), "year"),
        (i64::from(span.get_months()), "month"),
        (i64::from(span.get_weeks()), "week"),
        (i64::from(span.get_days()), "day"),
        (i64::from(span.get_hours()), "hour"),
        (span.get_minutes(), "minute"),
        (span.get_seconds(), "second"),
    ]
}

fn plural(value: i64, unit: &str) -> String {
    if value.abs() == 1 {
        format!("{value} {unit}")
    } else {
        format!("{value} {unit}s")
    }
}

fn span_text(span: &Span) -> String {
    let parts: Vec<String> = span_parts(span)
        .into_iter()
        .filter(|(value, _)| *value != 0)
        .map(|(value, unit)| plural(value.abs(), unit))
        .collect();
    if parts.is_empty() {
        "0 seconds".to_owned()
    } else {
        parts.join(", ")
    }
}

fn span_json(span: &Span) -> Value {
    let mut map = serde_json::Map::new();
    for (value, unit) in span_parts(span) {
        drop(map.insert(format!("{unit}s"), Value::from(value.abs())));
    }
    Value::Object(map)
}

fn jerr(_: jiff::Error) -> anyhow::Error {
    bad("the date is out of range; dates must stay between the years -9999 and 9999")
}

fn weekdays_between(start: Date, end: Date) -> Result<i64> {
    let days = i64::from(start.until((Unit::Day, end)).map_err(jerr)?.get_days());
    let full_weeks = days / 7;
    let mut count = full_weeks * 5;
    let mut weekday = start.weekday();
    for _ in 0..(days % 7) {
        if !matches!(weekday, Weekday::Saturday | Weekday::Sunday) {
            count += 1;
        }
        weekday = weekday.next();
    }
    Ok(count)
}

fn ordered(a: ZonedDateTime, b: ZonedDateTime) -> (ZonedDateTime, ZonedDateTime, bool) {
    if a <= b { (a, b, false) } else { (b, a, true) }
}

fn date_difference(args: &Args) -> Result<Output> {
    let tz = zone(args.opt_str("timezone"))?;
    let now = now_in(&tz);
    let (from, from_time) = parse_when(args.str("from")?, &tz, &now)?;
    let (to, to_time) = parse_when(args.str("to")?, &tz, &now)?;
    let to = to.with_time_zone(from.time_zone().clone());
    let (start, end, reversed) = ordered(from.clone(), to.clone());
    let with_time = from_time || to_time;
    let largest = (Unit::Year, &end);
    let span = start.until(largest).map_err(jerr)?;
    let duration = start.duration_until(&end);
    let seconds = duration.as_secs_f64();
    let calendar_days = i64::from(
        start
            .date()
            .until((Unit::Day, end.date()))
            .map_err(jerr)?
            .get_days(),
    );
    let weekdays = weekdays_between(start.date(), end.date())?;
    let total_months = i64::from(start.until((Unit::Month, &end)).map_err(jerr)?.get_months());
    let shown = |zdt: &ZonedDateTime| {
        if with_time {
            stamp(zdt)
        } else {
            date_label(zdt.date())
        }
    };
    let text = report(&[
        ("From", shown(&from)),
        ("To", shown(&to)),
        (
            "Difference",
            format!(
                "{}{}",
                span_text(&span),
                if reversed { " (to is before from)" } else { "" }
            ),
        ),
        (
            "Total days",
            format!(
                "{} ({} weeks {} days)",
                super::group(&calendar_days.to_string()),
                calendar_days / 7,
                calendar_days % 7
            ),
        ),
        ("Total months", total_months.to_string()),
        ("Total hours", num(seconds / 3600.0)),
        ("Total minutes", num(seconds / 60.0)),
        ("Total seconds", num(seconds)),
        ("Weekdays (Mon to Fri)", weekdays.to_string()),
    ]);
    Ok(Output::with(
        text,
        json!({
            "from": from.to_string(),
            "to": to.to_string(),
            "reversed": reversed,
            "span": span_json(&span),
            "iso": span.to_string(),
            "total_days": calendar_days,
            "total_weeks": clean(calendar_days as f64 / 7.0),
            "total_months": total_months,
            "total_hours": clean(seconds / 3600.0),
            "total_minutes": clean(seconds / 60.0),
            "total_seconds": clean(seconds),
            "weekdays": weekdays,
        }),
    ))
}

fn weekend_days(kind: &str) -> Vec<Weekday> {
    match kind {
        "fri-sat" => vec![Weekday::Friday, Weekday::Saturday],
        "sun" => vec![Weekday::Sunday],
        "sat" => vec![Weekday::Saturday],
        "none" => Vec::new(),
        _ => vec![Weekday::Saturday, Weekday::Sunday],
    }
}

fn working_days(args: &Args) -> Result<Output> {
    super::one_of(args, &["end", "add"])?;
    let tz = TimeZone::system();
    let now = now_in(&tz);
    let start = parse_when(args.str("start")?, &tz, &now)?.0.date();
    let weekend = weekend_days(args.str("weekend")?);
    if weekend.len() == 7 {
        return Err(bad("every day is a weekend"));
    }
    let mut holidays = HashSet::new();
    if let Some(list) = args.opt_str("holidays") {
        for item in super::split_items(list) {
            let date: Date = item.parse().map_err(|_| {
                bad(format!(
                    "`holidays`: \"{item}\" is not a date like 2026-12-25"
                ))
            })?;
            let _ = holidays.insert(date);
        }
        if holidays.len() > 1000 {
            return Err(bad("`holidays` may list at most 1000 dates"));
        }
    }
    let is_working = |date: Date| !weekend.contains(&date.weekday()) && !holidays.contains(&date);
    if let Some(add) = args.opt_int("add") {
        let step: i64 = if add < 0 { -1 } else { 1 };
        let mut date = start;
        let mut remaining = add.abs();
        let mut skipped_holidays = 0;
        while remaining > 0 {
            date = date.checked_add(Span::new().days(step)).map_err(jerr)?;
            if is_working(date) {
                remaining -= 1;
            } else if holidays.contains(&date) {
                skipped_holidays += 1;
            }
        }
        let calendar = i64::from(start.until((Unit::Day, date)).map_err(jerr)?.get_days());
        let text = report(&[
            ("Start", date_label(start)),
            ("Working days added", add.to_string()),
            ("Result", date_label(date)),
            ("Calendar days", calendar.to_string()),
            ("Holidays skipped", skipped_holidays.to_string()),
        ]);
        return Ok(Output::with(
            text,
            json!({ "start": start.to_string(), "add": add, "result": date.to_string(), "weekday": weekday_name(date.weekday()), "calendar_days": calendar, "holidays_skipped": skipped_holidays }),
        ));
    }
    let end = parse_when(args.str("end")?, &tz, &now)?.0.date();
    let (first, last) = if start <= end {
        (start, end)
    } else {
        (end, start)
    };
    let span_days = i64::from(first.until((Unit::Day, last)).map_err(jerr)?.get_days());
    if span_days > 36_525 {
        return Err(bad("the range may span at most 100 years"));
    }
    let mut working = 0;
    let mut weekend_count = 0;
    let mut holiday_count = 0;
    let mut date = first;
    loop {
        if weekend.contains(&date.weekday()) {
            weekend_count += 1;
        } else if holidays.contains(&date) {
            holiday_count += 1;
        } else {
            working += 1;
        }
        if date == last {
            break;
        }
        date = date.tomorrow().map_err(jerr)?;
    }
    let total = span_days + 1;
    let text = report(&[
        ("From", date_label(first)),
        ("To", date_label(last)),
        ("Working days", working.to_string()),
        ("Weekend days", weekend_count.to_string()),
        ("Holidays on workdays", holiday_count.to_string()),
        ("Calendar days (inclusive)", total.to_string()),
    ]);
    Ok(Output::with(
        text,
        json!({ "start": first.to_string(), "end": last.to_string(), "working_days": working, "weekend_days": weekend_count, "holidays": holiday_count, "calendar_days": total }),
    ))
}

fn add_days(args: &Args) -> Result<Output> {
    let tz = zone(args.opt_str("timezone"))?;
    let now = now_in(&tz);
    let (start, has_time) = parse_when(args.str("date")?, &tz, &now)?;
    let field = |name: &str| args.int(name);
    let span = Span::new()
        .try_years(field("years")?)
        .and_then(|span| span.try_months(field("months").unwrap_or(0)))
        .and_then(|span| span.try_weeks(field("weeks").unwrap_or(0)))
        .and_then(|span| span.try_days(field("days").unwrap_or(0)))
        .and_then(|span| span.try_hours(field("hours").unwrap_or(0)))
        .and_then(|span| span.try_minutes(field("minutes").unwrap_or(0)))
        .map_err(|error| bad(format!("period out of range: {error}")))?;
    let result = start.checked_add(span).map_err(jerr)?;
    let with_time = has_time || span.get_hours() != 0 || span.get_minutes() != 0;
    let shown = |zdt: &ZonedDateTime| {
        if with_time {
            format!("{} ({})", stamp(zdt), weekday_name(zdt.weekday()))
        } else {
            date_label(zdt.date())
        }
    };
    let days_between = i64::from(
        start
            .date()
            .until((Unit::Day, result.date()))
            .map_err(jerr)?
            .get_days(),
    );
    let change = if span.is_zero() {
        "nothing".to_owned()
    } else {
        span_text(&span)
    };
    let text = report(&[
        ("Start", shown(&start)),
        (
            "Added",
            format!(
                "{}{}",
                if span.is_negative() { "minus " } else { "" },
                change
            ),
        ),
        ("Result", shown(&result)),
        ("Calendar days apart", days_between.to_string()),
    ]);
    Ok(Output::with(
        text,
        json!({
            "start": if with_time { start.to_string() } else { start.date().to_string() },
            "span": span.to_string(),
            "result": if with_time { result.to_string() } else { result.date().to_string() },
            "result_date": result.date().to_string(),
            "weekday": weekday_name(result.weekday()),
            "day_of_year": result.day_of_year(),
            "days_between": days_between,
        }),
    ))
}

fn week_number(args: &Args) -> Result<Output> {
    let tz = zone(args.opt_str("timezone"))?;
    let now = now_in(&tz);
    let date = parse_when(args.str("date")?, &tz, &now)?.0.date();
    let iso = date.iso_week_date();
    let first = iso.first_of_week().map_err(jerr)?.date();
    let last = iso.last_of_week().map_err(jerr)?.date();
    let jan1 = date.first_of_year();
    let us_week =
        (i64::from(date.day_of_year()) - 1 + i64::from(jan1.weekday().to_sunday_zero_offset())) / 7
            + 1;
    let week_date = format!(
        "{}-W{:02}-{}",
        iso.year(),
        iso.week(),
        iso.weekday().to_monday_one_offset()
    );
    let text = report(&[
        ("Date", date_label(date)),
        (
            "ISO week",
            format!(
                "{} (week {} of {})",
                week_date,
                iso.week(),
                iso.weeks_in_year()
            ),
        ),
        ("ISO week-numbering year", iso.year().to_string()),
        (
            "Week runs",
            format!("{} to {}", date_label(first), date_label(last)),
        ),
        (
            "Day of year",
            format!("{} of {}", date.day_of_year(), date.days_in_year()),
        ),
        ("US week (Sunday start)", us_week.to_string()),
    ]);
    Ok(Output::with(
        text,
        json!({
            "date": date.to_string(),
            "iso_year": iso.year(),
            "iso_week": iso.week(),
            "iso_weekday": iso.weekday().to_monday_one_offset(),
            "week_date": week_date,
            "weeks_in_year": iso.weeks_in_year(),
            "week_start": first.to_string(),
            "week_end": last.to_string(),
            "day_of_year": date.day_of_year(),
            "us_week": us_week,
        }),
    ))
}

fn iso_formatter(args: &Args) -> Result<Output> {
    let tz = zone(args.opt_str("timezone"))?;
    let now = now_in(&tz);
    let (zdt, _) = parse_when(args.str("date")?, &tz, &now)?;
    let ts = zdt.timestamp();
    let utc = ts.to_zoned_datetime(TimeZone::UTC);
    let iso = zdt.iso_week_date();
    let fraction = if ts.subsec_nanosecond() == 0 {
        ""
    } else {
        "%.f"
    };
    let rows: Vec<(&str, String)> = vec![
        (
            "ISO 8601 / RFC 3339",
            zdt.strftime(&format!("%Y-%m-%dT%H:%M:%S{fraction}%:z"))
                .to_string(),
        ),
        ("UTC", ts.to_string()),
        ("RFC 9557 (with zone)", zdt.to_string()),
        ("Date", zdt.strftime("%Y-%m-%d").to_string()),
        ("Time", zdt.strftime("%H:%M:%S").to_string()),
        ("Basic format", zdt.strftime("%Y%m%dT%H%M%S%z").to_string()),
        (
            "Week date",
            format!(
                "{}-W{:02}-{}",
                iso.year(),
                iso.week(),
                iso.weekday().to_monday_one_offset()
            ),
        ),
        (
            "Ordinal date",
            format!("{}-{:03}", zdt.year(), zdt.day_of_year()),
        ),
        (
            "RFC 2822 (email)",
            zdt.strftime("%a, %d %b %Y %H:%M:%S %z").to_string(),
        ),
        (
            "HTTP date",
            utc.strftime("%a, %d %b %Y %H:%M:%S GMT").to_string(),
        ),
        (
            "Human",
            zdt.strftime("%A, %d %B %Y at %H:%M:%S").to_string(),
        ),
        ("Unix seconds", ts.as_second().to_string()),
        ("Unix milliseconds", ts.as_millisecond().to_string()),
        ("Time zone", zone_label(&zdt)),
    ];
    let keys = [
        "iso8601",
        "utc",
        "rfc9557",
        "date",
        "time",
        "basic",
        "week_date",
        "ordinal_date",
        "rfc2822",
        "http_date",
        "human",
        "unix_seconds",
        "unix_milliseconds",
        "time_zone",
    ];
    let mut data = serde_json::Map::new();
    for (key, (_, value)) in keys.iter().zip(&rows) {
        drop(data.insert((*key).to_owned(), Value::String(value.clone())));
    }
    Ok(Output::with(report(&rows), Value::Object(data)))
}

fn relative_phrase(seconds: f64) -> (String, i64, &'static str) {
    let abs = seconds.abs();
    let (value, unit) = if abs < 45.0 {
        (abs.round(), "second")
    } else if abs < 45.0 * 60.0 {
        ((abs / 60.0).round(), "minute")
    } else if abs < 22.0 * 3600.0 {
        ((abs / 3600.0).round(), "hour")
    } else if abs < 26.0 * 86_400.0 {
        ((abs / 86_400.0).round(), "day")
    } else if abs < 320.0 * 86_400.0 {
        ((abs / 86_400.0 / 30.436_875).round().max(1.0), "month")
    } else {
        ((abs / 86_400.0 / 365.2425).round().max(1.0), "year")
    };
    let value = value as i64;
    let phrase = if abs < 1.0 {
        "now".to_owned()
    } else if seconds < 0.0 {
        format!("{} ago", plural(value, unit))
    } else {
        format!("in {}", plural(value, unit))
    };
    (phrase, value, unit)
}

fn relative_time(args: &Args) -> Result<Output> {
    let tz = zone(args.opt_str("timezone"))?;
    let now = now_in(&tz);
    let (reference, _) = parse_when(args.str("now")?, &tz, &now)?;
    let (target, _) = parse_when(args.str("date")?, &tz, &now)?;
    let target = target.with_time_zone(reference.time_zone().clone());
    let seconds = reference.duration_until(&target).as_secs_f64();
    let (phrase, value, unit) = relative_phrase(seconds);
    let (start, end, _) = ordered(reference.clone(), target.clone());
    let span = start.until((Unit::Year, &end)).map_err(jerr)?;
    let exact = if seconds.abs() < 1.0 {
        "now".to_owned()
    } else if seconds < 0.0 {
        format!("{} ago", span_text(&span))
    } else {
        format!("in {}", span_text(&span))
    };
    let text = if exact == phrase {
        phrase.clone()
    } else {
        format!("{phrase}\n{exact}")
    };
    Ok(Output::with(
        text,
        json!({
            "relative": phrase,
            "exact": exact,
            "value": if seconds < 0.0 { -value } else { value },
            "unit": unit,
            "seconds": clean(seconds),
            "past": seconds < 0.0,
            "date": target.to_string(),
            "reference": reference.to_string(),
        }),
    ))
}

fn countdown(args: &Args) -> Result<Output> {
    let tz = zone(args.opt_str("timezone"))?;
    let now = now_in(&tz);
    let (from, _) = parse_when(args.str("from")?, &tz, &now)?;
    let (target, _) = parse_when(args.str("target")?, &tz, &now)?;
    let target = target.with_time_zone(from.time_zone().clone());
    let duration = from.duration_until(&target);
    let total = duration.as_secs();
    let past = total < 0;
    let abs = total.unsigned_abs();
    let days = abs / 86_400;
    let hours = (abs % 86_400) / 3600;
    let minutes = (abs % 3600) / 60;
    let seconds = abs % 60;
    let (start, end, _) = ordered(from.clone(), target.clone());
    let span = start.until((Unit::Year, &end)).map_err(jerr)?;
    let clock = format!("{days}d {hours:02}h {minutes:02}m {seconds:02}s");
    let headline = if total == 0 {
        "It is that moment now".to_owned()
    } else if past {
        format!("{clock} since {}", stamp(&target))
    } else {
        format!("{clock} until {}", stamp(&target))
    };
    let text = format!(
        "{headline}\n{}",
        report(&[
            ("Calendar", span_text(&span)),
            ("Total days", num(abs as f64 / 86_400.0)),
            ("Total hours", num(abs as f64 / 3600.0)),
            ("Total minutes", num(abs as f64 / 60.0)),
            ("Total seconds", abs.to_string()),
            ("Weeks", num(abs as f64 / 604_800.0)),
        ])
    );
    Ok(Output::with(
        text,
        json!({
            "target": target.to_string(),
            "from": from.to_string(),
            "past": past,
            "days": days,
            "hours": hours,
            "minutes": minutes,
            "seconds": seconds,
            "total_seconds": abs,
            "total_days": clean(abs as f64 / 86_400.0),
            "calendar": span_json(&span),
        }),
    ))
}

fn zone_list(text: &str) -> Result<Vec<TimeZone>> {
    let names: Vec<&str> = text
        .split([',', ';', '\n'])
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect();
    if names.is_empty() || names.len() > 50 {
        return Err(bad("give 1 to 50 time zones separated by commas"));
    }
    names.into_iter().map(|name| zone(Some(name))).collect()
}

fn clock_table(source: &ZonedDateTime, zones: &[TimeZone]) -> (String, Vec<Value>) {
    let mut rows = Vec::new();
    let mut items = Vec::new();
    for tz in zones {
        let local = source.with_time_zone(tz.clone());
        let day_shift = source
            .date()
            .until((Unit::Day, local.date()))
            .map_or(0, |span| span.get_days());
        let shift = match day_shift {
            0 => String::new(),
            d if d > 0 => format!("+{d} day"),
            d => format!("{d} day"),
        };
        let hour = local.hour();
        let business = (9..17).contains(&hour)
            && !matches!(local.weekday(), Weekday::Saturday | Weekday::Sunday);
        rows.push(vec![
            zone_label(&local),
            local.strftime("%a %Y-%m-%d %H:%M").to_string(),
            local.strftime("%:z").to_string(),
            shift.clone(),
        ]);
        items.push(json!({
            "zone": zone_label(&local),
            "time": local.to_string(),
            "local": local.strftime("%Y-%m-%dT%H:%M:%S").to_string(),
            "weekday": weekday_name(local.weekday()),
            "offset": local.strftime("%:z").to_string(),
            "day_shift": day_shift,
            "business_hours": business,
        }));
    }
    (
        table(&["zone", "local time", "offset", "day"], &rows),
        items,
    )
}

fn timezone_converter(args: &Args) -> Result<Output> {
    let from_tz = zone(args.opt_str("from"))?;
    let now = now_in(&from_tz);
    let (source, _) = parse_when(args.str("time")?, &from_tz, &now)?;
    let zones = zone_list(args.str("to")?)?;
    let (rendered, items) = clock_table(&source, &zones);
    let text = format!("{}\n\n{rendered}", stamp(&source));
    Ok(Output::with(
        text,
        json!({ "source": source.to_string(), "source_zone": zone_label(&source), "utc": source.timestamp().to_string(), "conversions": items }),
    ))
}

fn world_clock(args: &Args) -> Result<Output> {
    let zones = match args.opt_str("zones") {
        Some(list) => zone_list(list)?,
        None => DEFAULT_CLOCKS
            .iter()
            .map(|name| zone(Some(name)))
            .collect::<Result<Vec<_>>>()?,
    };
    let utc = TimeZone::UTC;
    let now = now_in(&utc);
    let (moment, _) = parse_when(args.str("at")?, &TimeZone::system(), &now)?;
    let source = moment.with_time_zone(utc);
    let (rendered, items) = clock_table(&source, &zones);
    let text = format!("UTC {}\n\n{rendered}", source.strftime("%Y-%m-%d %H:%M:%S"));
    Ok(Output::with(
        text,
        json!({ "utc": source.timestamp().to_string(), "clocks": items }),
    ))
}

fn clock_term(text: &str) -> Result<Option<f64>> {
    if !text.contains(':') {
        return Ok(None);
    }
    let parts: Vec<&str> = text.split(':').map(str::trim).collect();
    let invalid = || {
        bad(format!(
            "\"{text}\" is not a time like 1:30 (h:mm) or 2:20:00 (h:mm:ss)"
        ))
    };
    if parts.len() < 2 || parts.len() > 3 {
        return Err(invalid());
    }
    let mut total = 0.0;
    for (index, part) in parts.iter().enumerate() {
        let value: f64 = part.parse().map_err(|_| invalid())?;
        let last = index + 1 == parts.len();
        if !value.is_finite()
            || value < 0.0
            || (!last && value.fract() != 0.0)
            || (index > 0 && value >= 60.0)
        {
            return Err(invalid());
        }
        total = total * 60.0 + value;
    }
    if parts.len() == 2 {
        total *= 60.0;
    }
    Ok(Some(total))
}

pub(super) fn duration_seconds(text: &str) -> Result<f64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(bad("empty duration term"));
    }
    if let Some(seconds) = clock_term(trimmed)? {
        return Ok(seconds);
    }
    if trimmed.parse::<f64>().is_ok() {
        return Err(bad(format!(
            "\"{trimmed}\" needs a unit, like {trimmed}m or {trimmed}h"
        )));
    }
    let span: Span = trimmed.parse().map_err(|error| {
        bad(format!(
            "\"{trimmed}\" is not a duration like 1h 30m, 2:20:00 or PT1H30M ({error})"
        ))
    })?;
    if span.get_years() != 0 || span.get_months() != 0 {
        return Err(bad(format!(
            "\"{trimmed}\": years and months have no fixed length; use days or weeks"
        )));
    }
    let duration = span
        .to_duration(SpanRelativeTo::days_are_24_hours())
        .map_err(|error| bad(format!("\"{trimmed}\": {error}")))?;
    Ok(duration.as_secs_f64())
}

fn term_value(term: &str) -> Result<f64> {
    let mut pieces = term.split(['*', '/', '×']);
    let base = pieces.next().unwrap_or_default();
    let mut value = duration_seconds(base)?;
    let mut rest = term.get(base.len()..).unwrap_or_default();
    while let Some(op) = rest.chars().next() {
        rest = rest.get(op.len_utf8()..).unwrap_or_default();
        let end = rest.find(['*', '/', '×']).unwrap_or(rest.len());
        let factor_text = rest.get(..end).unwrap_or_default().trim();
        rest = rest.get(end..).unwrap_or_default();
        let factor: f64 = factor_text.parse().map_err(|_| {
            bad(format!(
                "\"{factor_text}\" after {op} must be a plain number"
            ))
        })?;
        if !factor.is_finite() || factor.abs() > 1e9 {
            return Err(bad(format!("factor {factor_text} is out of range")));
        }
        if op == '/' {
            if factor == 0.0 {
                return Err(bad("division by zero"));
            }
            value /= factor;
        } else {
            value *= factor;
        }
    }
    Ok(value)
}

pub(super) fn hms(seconds: f64) -> String {
    let negative = seconds < 0.0;
    let millis = (seconds.abs() * 1000.0).round() as u64;
    let whole = millis / 1000;
    let fraction = millis % 1000;
    let hours = whole / 3600;
    let minutes = (whole % 3600) / 60;
    let secs = whole % 60;
    let mut text = format!(
        "{}{hours}:{minutes:02}:{secs:02}",
        if negative { "-" } else { "" }
    );
    if fraction > 0 {
        text.push_str(format!(".{fraction:03}").trim_end_matches('0'));
    }
    text
}

fn friendly(seconds: f64) -> String {
    let negative = seconds < 0.0;
    let total = seconds.abs();
    let whole = total.floor() as u64;
    let fraction = total - whole as f64;
    let days = whole / 86_400;
    let hours = (whole % 86_400) / 3600;
    let minutes = (whole % 3600) / 60;
    let secs = whole % 60;
    let mut parts = Vec::new();
    if days > 0 {
        parts.push(format!("{days}d"));
    }
    if hours > 0 {
        parts.push(format!("{hours}h"));
    }
    if minutes > 0 {
        parts.push(format!("{minutes}m"));
    }
    if secs > 0 || fraction > 1e-9 || parts.is_empty() {
        parts.push(format!("{}s", num(secs as f64 + fraction)));
    }
    format!("{}{}", if negative { "-" } else { "" }, parts.join(" "))
}

fn iso_duration(seconds: f64) -> String {
    let negative = seconds < 0.0;
    let total = seconds.abs();
    let whole = total.floor() as u64;
    let fraction = total - whole as f64;
    let hours = whole / 3600;
    let minutes = (whole % 3600) / 60;
    let secs = whole % 60;
    let mut text = String::from(if negative { "-PT" } else { "PT" });
    if hours > 0 {
        text.push_str(&format!("{hours}H"));
    }
    if minutes > 0 {
        text.push_str(&format!("{minutes}M"));
    }
    if secs > 0 || fraction > 1e-9 || (hours == 0 && minutes == 0) {
        text.push_str(&format!("{}S", num(secs as f64 + fraction)));
    }
    text
}

fn duration_calculator(args: &Args) -> Result<Output> {
    let expression = args.str("expression")?;
    let mut terms: Vec<(f64, String)> = Vec::new();
    let mut sign = 1.0;
    let mut current = String::new();
    let mut leading_sign = false;
    for c in expression.chars() {
        if c == '+' || c == '-' || c == '−' {
            let negative = c != '+';
            if current.trim().is_empty() {
                if !terms.is_empty() || leading_sign {
                    return Err(bad("two operators in a row"));
                }
                leading_sign = true;
                if negative {
                    sign = -1.0;
                }
            } else {
                terms.push((sign, current.trim().to_owned()));
                current.clear();
                sign = if negative { -1.0 } else { 1.0 };
            }
            continue;
        }
        current.push(c);
    }
    if current.trim().is_empty() {
        return Err(bad("the expression ends with an operator or is empty"));
    }
    terms.push((sign, current.trim().to_owned()));
    if terms.len() > 200 {
        return Err(bad("use at most 200 terms"));
    }
    let mut total = 0.0;
    let mut breakdown = Vec::new();
    for (sign, term) in &terms {
        let value = sign * term_value(term)?;
        total += value;
        breakdown.push(json!({ "term": term, "seconds": clean(value) }));
    }
    if total.abs() > 1e13 {
        return Err(bad("the total is too large"));
    }
    let text = report(&[
        ("Total", hms(total)),
        ("Readable", friendly(total)),
        ("ISO 8601", iso_duration(total)),
        ("Seconds", num(total)),
        ("Minutes", num(total / 60.0)),
        ("Hours", num(total / 3600.0)),
        ("Days", num(total / 86_400.0)),
    ]);
    Ok(Output::with(
        text,
        json!({
            "expression": expression,
            "hms": hms(total),
            "readable": friendly(total),
            "iso": iso_duration(total),
            "seconds": clean(total),
            "minutes": clean(total / 60.0),
            "hours": clean(total / 3600.0),
            "days": clean(total / 86_400.0),
            "terms": breakdown,
        }),
    ))
}

fn age(args: &Args) -> Result<Output> {
    let tz = zone(args.opt_str("timezone"))?;
    let now = now_in(&tz);
    let birth = parse_when(args.str("birth")?, &tz, &now)?.0.date();
    let at = parse_when(args.str("at")?, &tz, &now)?.0.date();
    if birth > at {
        return Err(bad(format!("the birth date {birth} is after {at}")));
    }
    let years_span = |count: i64| Span::new().try_years(count).map_err(jerr);
    let anniversary =
        |count: i64| -> Result<Date> { birth.checked_add(years_span(count)?).map_err(jerr) };
    let span = birth.until((Unit::Year, at)).map_err(jerr)?;
    let (years, months, days) = if anniversary(i64::from(span.get_years()) + 1)? <= at {
        (i64::from(span.get_years()) + 1, 0, 0)
    } else {
        (
            i64::from(span.get_years()),
            i64::from(span.get_months()),
            i64::from(span.get_days()),
        )
    };
    let last = anniversary(years)?;
    let total_days = i64::from(birth.until((Unit::Day, at)).map_err(jerr)?.get_days());
    let total_months = years * 12 + months;
    let next = anniversary(years + 1)?;
    let birthday_today = last == at && years > 0;
    let days_to_next = i64::from(at.until((Unit::Day, next)).map_err(jerr)?.get_days());
    let text = report(&[
        (
            "Age",
            format!(
                "{}, {}, {}",
                plural(years, "year"),
                plural(months, "month"),
                plural(days, "day")
            ),
        ),
        ("Born on", date_label(birth)),
        ("Total months", super::group(&total_months.to_string())),
        (
            "Total weeks",
            format!(
                "{} {} {}",
                super::group(&(total_days / 7).to_string()),
                if total_days / 7 == 1 { "week" } else { "weeks" },
                plural(total_days % 7, "day")
            ),
        ),
        ("Total days", super::group(&total_days.to_string())),
        (
            "Total hours (approx.)",
            super::group(&(total_days * 24).to_string()),
        ),
        (
            "Next birthday",
            format!(
                "{} in {}{}",
                date_label(next),
                plural(days_to_next, "day"),
                if birthday_today {
                    " (happy birthday today!)"
                } else {
                    ""
                }
            ),
        ),
        ("Turning", (years + 1).to_string()),
    ]);
    Ok(Output::with(
        text,
        json!({
            "birth": birth.to_string(),
            "at": at.to_string(),
            "years": years,
            "months": months,
            "days": days,
            "born_weekday": weekday_name(birth.weekday()),
            "total_months": total_months,
            "total_weeks": total_days / 7,
            "total_days": total_days,
            "next_birthday": next.to_string(),
            "days_to_next_birthday": days_to_next,
            "birthday_today": birthday_today,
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
    fn iso_weeks_around_new_year() {
        let cases = [
            ("2026-01-01", 2026, 1),
            ("2027-01-01", 2026, 53),
            ("2021-01-03", 2020, 53),
            ("2024-12-30", 2025, 1),
            ("2008-12-29", 2009, 1),
            ("2010-01-03", 2009, 53),
            ("2026-12-06", 2026, 49),
        ];
        for (date, year, week) in cases {
            let out = run("week-number", json!({ "date": date, "timezone": "UTC" })).unwrap();
            assert_eq!(out.data["iso_year"], year, "{date}");
            assert_eq!(out.data["iso_week"], week, "{date}");
        }
        let out = run(
            "week-number",
            json!({ "date": "2026-12-06", "timezone": "UTC" }),
        )
        .unwrap();
        assert_eq!(out.data["week_date"], "2026-W49-7");
        assert_eq!(out.data["week_start"], "2026-11-30");
    }

    #[test]
    fn date_math() {
        let out = run(
            "date-difference",
            json!({ "from": "2024-02-28", "to": "2026-12-06", "timezone": "UTC" }),
        )
        .unwrap();
        assert_eq!(out.data["span"]["years"], 2);
        assert_eq!(out.data["span"]["months"], 9);
        assert_eq!(out.data["span"]["days"], 8);
        assert_eq!(out.data["total_days"], 1012);
        let out = run(
            "add-days",
            json!({ "date": "2026-01-31", "months": 1, "timezone": "UTC" }),
        )
        .unwrap();
        assert_eq!(out.data["result"], "2026-02-28");
        let out = run(
            "add-days",
            json!({ "date": "2026-12-06", "days": -400, "timezone": "UTC" }),
        )
        .unwrap();
        assert_eq!(out.data["result"], "2025-11-01");
        let out = run(
            "working-days",
            json!({ "start": "2026-12-01", "end": "2026-12-31", "holidays": "2026-12-25" }),
        )
        .unwrap();
        assert_eq!(out.data["working_days"], 22);
        let out = run(
            "working-days",
            json!({ "start": "2026-12-24", "add": 2, "holidays": "2026-12-25" }),
        )
        .unwrap();
        assert_eq!(out.data["result"], "2026-12-29");
        let out = run(
            "age-calculator",
            json!({ "birth": "2000-02-29", "at": "2026-12-06", "timezone": "UTC" }),
        )
        .unwrap();
        assert_eq!(out.data["years"], 26);
        assert_eq!(out.data["next_birthday"], "2027-02-28");
        assert_eq!(out.data["total_months"], 321);
        assert!(
            run(
                "age-calculator",
                json!({ "birth": "2030-01-01", "at": "2026-12-06" })
            )
            .is_err()
        );
    }

    #[test]
    fn relative_and_countdown() {
        let out = run("relative-time", json!({ "date": "2026-12-03T12:00:00Z", "now": "2026-12-06T12:00:00Z", "timezone": "UTC" })).unwrap();
        assert_eq!(out.data["relative"], "3 days ago");
        let out = run("relative-time", json!({ "date": "2026-12-06T14:00:00Z", "now": "2026-12-06T12:00:00Z", "timezone": "UTC" })).unwrap();
        assert_eq!(out.data["relative"], "in 2 hours");
        let out = run("countdown-timer", json!({ "target": "2027-01-01T00:00:00Z", "from": "2026-12-06T12:30:15Z", "timezone": "UTC" })).unwrap();
        assert_eq!(out.data["days"], 25);
        assert_eq!(out.data["hours"], 11);
        assert_eq!(out.data["minutes"], 29);
        assert_eq!(out.data["seconds"], 45);
        assert_eq!(out.data["past"], false);
    }

    #[test]
    fn time_zones() {
        let out = run("timezone-converter", json!({ "time": "2026-07-01 09:00", "from": "America/New_York", "to": "Asia/Kolkata, UTC, tokyo, +05:45" })).unwrap();
        let conversions = out.data["conversions"].as_array().unwrap();
        assert_eq!(conversions[0]["local"], "2026-07-01T18:30:00");
        assert_eq!(conversions[1]["local"], "2026-07-01T13:00:00");
        assert_eq!(conversions[2]["zone"], "Asia/Tokyo");
        assert_eq!(conversions[2]["local"], "2026-07-01T22:00:00");
        assert_eq!(conversions[3]["local"], "2026-07-01T18:45:00");
        let out = run("timezone-converter", json!({ "time": "2026-01-15 09:00", "from": "America/New_York", "to": "Europe/London" })).unwrap();
        assert_eq!(out.data["conversions"][0]["local"], "2026-01-15T14:00:00");
        assert!(run("timezone-converter", json!({ "to": "Mars/Olympus" })).is_err());
        let out = run("world-clock", json!({ "at": "2026-12-06T12:00:00Z" })).unwrap();
        assert_eq!(
            out.data["clocks"].as_array().unwrap().len(),
            DEFAULT_CLOCKS.len()
        );
    }

    #[test]
    fn durations() {
        let out = run(
            "duration-calculator",
            json!({ "expression": "1h 30m + 2:20:00" }),
        )
        .unwrap();
        assert_eq!(out.data["hms"], "3:50:00");
        assert_eq!(out.data["iso"], "PT3H50M");
        let out = run(
            "duration-calculator",
            json!({ "expression": "PT1H30M - 45m" }),
        )
        .unwrap();
        assert_eq!(out.data["hms"], "0:45:00");
        let out = run(
            "duration-calculator",
            json!({ "expression": "1:30 * 3 + 2 days" }),
        )
        .unwrap();
        assert_eq!(out.data["hours"], json!(52.5));
        let out = run("time-calculator", json!({ "expression": "-1h + 30m" })).unwrap();
        assert_eq!(out.data["hms"], "-0:30:00");
        for invalid in ["90", "1h +", "1 month", "1:75", "2h / 0"] {
            assert!(
                run("duration-calculator", json!({ "expression": invalid })).is_err(),
                "{invalid}"
            );
        }
        let out = run(
            "iso-8601-formatter",
            json!({ "date": "2026-12-06T14:30:00+05:30" }),
        )
        .unwrap();
        assert_eq!(out.data["utc"], "2026-12-06T09:00:00Z");
        assert_eq!(out.data["unix_seconds"], "1796547600");
    }

    #[test]
    fn leap_years_follow_century_rules() {
        let add = |date: &str, field: &str, amount: i64| {
            let mut args = json!({ "date": date, "timezone": "UTC" });
            args[field] = json!(amount);
            run("add-days", args).unwrap().data["result_date"].clone()
        };
        assert_eq!(add("2024-02-29", "years", 1), "2025-02-28");
        assert_eq!(add("2024-02-29", "years", 4), "2028-02-29");
        assert_eq!(add("1900-02-28", "days", 1), "1900-03-01");
        assert_eq!(add("2000-02-28", "days", 1), "2000-02-29");
        assert_eq!(add("2100-02-28", "days", 1), "2100-03-01");
        assert_eq!(add("2024-03-31", "months", -1), "2024-02-29");
        assert_eq!(add("2023-03-31", "months", -1), "2023-02-28");
        let days = |from: &str, to: &str| {
            run(
                "date-difference",
                json!({ "from": from, "to": to, "timezone": "UTC" }),
            )
            .unwrap()
            .data["total_days"]
                .clone()
        };
        assert_eq!(days("2024-01-01", "2025-01-01"), 366);
        assert_eq!(days("2100-01-01", "2101-01-01"), 365);
        assert_eq!(days("2000-01-01", "2001-01-01"), 366);
        assert_eq!(days("2026-12-06", "2024-02-29"), 1011);
        let out = run(
            "week-number",
            json!({ "date": "2024-12-31", "timezone": "UTC" }),
        )
        .unwrap();
        assert_eq!(out.data["day_of_year"], 366);
        assert_eq!(out.data["week_date"], "2025-W01-2");
        let out = run(
            "week-number",
            json!({ "date": "2020-12-31", "timezone": "UTC" }),
        )
        .unwrap();
        assert_eq!(out.data["week_date"], "2020-W53-4");
    }

    #[test]
    fn leap_day_birthdays() {
        let age = |at: &str| {
            run(
                "age-calculator",
                json!({ "birth": "2000-02-29", "at": at, "timezone": "UTC" }),
            )
            .unwrap()
        };
        let out = age("2027-02-28");
        assert_eq!(out.data["years"], 27);
        assert_eq!(out.data["birthday_today"], true);
        assert_eq!(out.data["next_birthday"], "2028-02-29");
        assert!(
            out.text.contains("27 years, 0 months, 0 days"),
            "{}",
            out.text
        );
        let out = age("2027-03-01");
        assert_eq!(out.data["birthday_today"], false);
        assert!(
            out.text.contains("27 years, 0 months, 1 day\n"),
            "{}",
            out.text
        );
        assert!(out.text.contains("in 365 days"), "{}", out.text);
        let out = age("2028-02-29");
        assert_eq!(out.data["years"], 28);
        assert_eq!(out.data["birthday_today"], true);
        assert!(out.text.contains("happy birthday"), "{}", out.text);
        let out = run(
            "age-calculator",
            json!({ "birth": "2026-12-05", "at": "2026-12-06", "timezone": "UTC" }),
        )
        .unwrap();
        assert!(
            out.text.contains("0 years, 0 months, 1 day"),
            "{}",
            out.text
        );
        assert!(out.text.contains("0 weeks 1 day"), "{}", out.text);
    }

    #[test]
    fn daylight_saving_transitions() {
        let out = run(
            "add-days",
            json!({ "date": "2026-03-08 01:30", "hours": 1, "timezone": "America/New_York" }),
        )
        .unwrap();
        assert_eq!(
            out.data["result"],
            "2026-03-08T03:30:00-04:00[America/New_York]"
        );
        let out = run(
            "add-days",
            json!({ "date": "2026-03-07 12:00", "days": 1, "timezone": "America/New_York" }),
        )
        .unwrap();
        assert_eq!(
            out.data["result"],
            "2026-03-08T12:00:00-04:00[America/New_York]"
        );
        let out = run(
            "add-days",
            json!({ "date": "2026-11-01 00:30", "hours": 2, "timezone": "America/New_York" }),
        )
        .unwrap();
        assert_eq!(
            out.data["result"],
            "2026-11-01T01:30:00-05:00[America/New_York]"
        );
        let out = run(
            "date-difference",
            json!({ "from": "2026-03-08 00:00", "to": "2026-03-09 00:00", "timezone": "America/New_York" }),
        )
        .unwrap();
        assert_eq!(out.data["total_days"], 1);
        assert_eq!(out.data["total_hours"], json!(23.0));
        let out = run(
            "date-difference",
            json!({ "from": "2026-10-25 00:00", "to": "2026-10-26 00:00", "timezone": "Europe/London" }),
        )
        .unwrap();
        assert_eq!(out.data["total_hours"], json!(25.0));
        let convert = |time: &str| {
            run(
                "timezone-converter",
                json!({ "time": time, "from": "America/New_York", "to": "UTC" }),
            )
            .unwrap()
            .data["conversions"][0]["local"]
                .clone()
        };
        assert_eq!(convert("2026-03-08 01:59"), "2026-03-08T06:59:00");
        assert_eq!(convert("2026-03-08 02:30"), "2026-03-08T07:30:00");
        assert_eq!(convert("2026-03-08 03:00"), "2026-03-08T07:00:00");
        assert_eq!(convert("2026-11-01 01:30"), "2026-11-01T05:30:00");
        assert_eq!(convert("2026-11-01 02:00"), "2026-11-01T07:00:00");
        let out = run(
            "timezone-converter",
            json!({ "time": "2026-03-29 00:30", "from": "UTC", "to": "Europe/London, Europe/Berlin, Australia/Lord_Howe" }),
        )
        .unwrap();
        let rows = out.data["conversions"].as_array().unwrap();
        assert_eq!(rows[0]["local"], "2026-03-29T00:30:00");
        assert_eq!(rows[1]["local"], "2026-03-29T01:30:00");
        assert_eq!(rows[2]["local"], "2026-03-29T11:30:00");
        let out = run(
            "timezone-converter",
            json!({ "time": "2026-03-29 01:30", "from": "UTC", "to": "Europe/London" }),
        )
        .unwrap();
        assert_eq!(out.data["conversions"][0]["local"], "2026-03-29T02:30:00");
    }

    #[test]
    fn working_days_across_weekends_and_years() {
        let out = run(
            "working-days",
            json!({ "start": "2026-12-31", "add": 1, "holidays": "2027-01-01" }),
        )
        .unwrap();
        assert_eq!(out.data["result"], "2027-01-04");
        let out = run(
            "working-days",
            json!({ "start": "2027-01-04", "add": -1, "holidays": "2027-01-01" }),
        )
        .unwrap();
        assert_eq!(out.data["result"], "2026-12-31");
        let out = run(
            "working-days",
            json!({ "start": "2026-01-01", "end": "2026-12-31" }),
        )
        .unwrap();
        assert_eq!(out.data["working_days"], 261);
        let out = run(
            "working-days",
            json!({ "start": "2024-01-01", "end": "2024-12-31", "weekend": "none" }),
        )
        .unwrap();
        assert_eq!(out.data["working_days"], 366);
        let out = run(
            "working-days",
            json!({ "start": "2026-12-04", "end": "2026-12-06", "weekend": "fri-sat" }),
        )
        .unwrap();
        assert_eq!(out.data["working_days"], 1);
    }

    #[test]
    fn extreme_dates_are_rejected_cleanly() {
        use crate::tools::calc::testing::is_invalid;
        assert!(is_invalid(run(
            "add-days",
            json!({ "date": "9999-12-30", "days": 5, "timezone": "UTC" })
        )));
        assert!(is_invalid(run(
            "add-days",
            json!({ "date": "-9999-01-02", "years": -1, "timezone": "UTC" })
        )));
        assert!(is_invalid(run(
            "date-difference",
            json!({ "from": "yesterday-ish", "timezone": "UTC" })
        )));
        assert!(is_invalid(run(
            "working-days",
            json!({ "start": "2026-01-01", "end": "2300-01-01" })
        )));
        let out = run(
            "add-days",
            json!({ "date": "2026-01-01", "years": 1000, "months": 12000, "timezone": "UTC" }),
        )
        .unwrap();
        assert_eq!(out.data["result_date"], "4026-01-01");
        let out = run(
            "relative-time",
            json!({ "date": "2026-12-06", "now": "2026-12-06", "timezone": "UTC" }),
        )
        .unwrap();
        assert_eq!(out.text, "now");
        let out = run(
            "relative-time",
            json!({ "date": "1970-01-01", "now": "2026-01-01", "timezone": "UTC" }),
        )
        .unwrap();
        assert_eq!(out.text, "56 years ago");
    }

    #[test]
    fn formats_moments_exactly() {
        let out = run(
            "iso-8601-formatter",
            json!({ "date": "2024-02-29T23:59:59+05:30", "timezone": "UTC" }),
        )
        .unwrap();
        assert_eq!(out.data["utc"], "2024-02-29T18:29:59Z");
        let out = run(
            "iso-8601-formatter",
            json!({ "date": "1000000000", "timezone": "UTC" }),
        )
        .unwrap();
        assert_eq!(out.data["utc"], "2001-09-09T01:46:40Z");
        let out = run(
            "iso-8601-formatter",
            json!({ "date": "1700000000000", "timezone": "UTC" }),
        )
        .unwrap();
        assert_eq!(out.data["utc"], "2023-11-14T22:13:20Z");
        let out = run(
            "duration-calculator",
            json!({ "expression": "23:59:59 + 1s" }),
        )
        .unwrap();
        assert_eq!(out.data["hms"], "24:00:00");
        let out = run(
            "countdown-timer",
            json!({ "target": "2028-02-29", "from": "2028-02-28", "timezone": "UTC" }),
        )
        .unwrap();
        assert_eq!(out.data["days"], 1);
    }
}
