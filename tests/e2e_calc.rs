use std::process::{Command, Stdio};

use serde_json::Value;

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

fn kimoyo(args: &[&str]) -> Run {
    let output = Command::new(env!("CARGO_BIN_EXE_kimoyo"))
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    Run {
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

fn ok(args: &[&str]) -> String {
    let run = kimoyo(args);
    assert_eq!(
        run.code, 0,
        "kimoyo {args:?} failed: {}{}",
        run.stdout, run.stderr
    );
    run.stdout
}

fn json(args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    serde_json::from_str(&ok(&all)).unwrap()
}

fn invalid(args: &[&str]) -> String {
    let run = kimoyo(args);
    assert_eq!(
        run.code, 2,
        "kimoyo {args:?} should exit 2: {}{}",
        run.stdout, run.stderr
    );
    run.stderr
}

fn close(value: &Value, expected: f64, tolerance: f64) {
    let actual = value.as_f64().unwrap();
    assert!(
        (actual - expected).abs() <= tolerance,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn converts_units() {
    assert_eq!(
        ok(&["unit-converter", "100", "--from", "C", "--to", "F"]).trim(),
        "100 C = 212 F"
    );
    assert_eq!(
        ok(&["temperature-converter", "-40", "--from", "F", "--to", "C"]).trim(),
        "-40 F = -40 C"
    );
    let data = json(&["bytes-converter", "1", "--from", "GiB", "--to", "MB"]);
    close(&data["result"], 1073.741824, 1e-9);
    assert_eq!(data["quantity"], "data");
    let listing = ok(&["length-converter", "1", "--from", "mi"]);
    assert!(listing.contains("1609.344") && listing.contains("ft"));
    assert!(
        invalid(&["unit-converter", "1", "--from", "kg", "--to", "m"]).contains("cannot convert")
    );
    invalid(&["unit-converter", "-300", "--from", "C", "--to", "K"]);
}

#[test]
fn computes_money() {
    let data = json(&[
        "mortgage-calculator",
        "--price",
        "250000",
        "--down-payment",
        "50000",
        "--rate",
        "6.5",
    ]);
    close(&data["principal_and_interest"], 1264.14, 0.005);
    assert_eq!(data["schedule"].as_array().unwrap().len(), 30);
    let text = ok(&[
        "emi-calculator",
        "--principal",
        "1000000",
        "--rate",
        "10.5",
        "--months",
        "240",
    ]);
    assert!(text.contains("9,983.80"), "{text}");
    let data = json(&[
        "cagr-calculator",
        "--start",
        "10000",
        "--end",
        "19500",
        "--years",
        "3",
    ]);
    close(&data["cagr"], 24.9333, 1e-4);
    let data = json(&[
        "vat-calculator",
        "--amount",
        "120",
        "--rate",
        "20",
        "--mode",
        "remove",
    ]);
    close(&data["net"], 100.0, 1e-9);
    invalid(&["loan-calculator", "--principal", "1000", "--rate", "5"]);
    invalid(&[
        "loan-calculator",
        "--principal",
        "1000",
        "--rate",
        "150",
        "--years",
        "5",
    ]);
    invalid(&[
        "break-even-calculator",
        "--fixed-costs",
        "100",
        "--price",
        "5",
        "--variable-cost",
        "6",
    ]);
}

#[test]
fn evaluates_math() {
    assert_eq!(
        ok(&["scientific-calculator", "2^10 + sqrt(16)"]).trim(),
        "1028"
    );
    assert_eq!(ok(&["calculator", "sin(30)"]).trim(), "0.5");
    assert_eq!(
        ok(&["scientific-calculator", "sin(pi/2)", "--angle", "rad"]).trim(),
        "1"
    );
    invalid(&["scientific-calculator", "1/0"]);
    let data = json(&["factorial-calculator", "30"]);
    assert_eq!(data["value"], "265252859812191058636308480000000");
    let data = json(&["quadratic-solver", "--a", "1", "--b", "2", "--c", "5"]);
    assert_eq!(data["nature"], "two complex roots");
    close(&data["roots"][0]["im"], 2.0, 1e-12);
    invalid(&["quadratic-solver", "--a", "0", "--b", "2", "--c", "5"]);
    assert!(ok(&["fraction-calculator", "1/2 + 3/4"]).contains("1 1/4"));
    assert_eq!(ok(&["roman-numerals", "MMXXVI"]).trim(), "MMXXVI = 2026");
    assert_eq!(ok(&["roman-numerals", "1994"]).trim(), "1994 = MCMXCIV");
    invalid(&["roman-numerals", "IIII"]);
    assert_eq!(
        ok(&["number-to-words", "1,234,567.89"]).trim(),
        "one million two hundred thirty-four thousand five hundred sixty-seven point eight nine"
    );
    assert_eq!(
        ok(&["amount-in-words", "1234.50", "--style", "cheque"]).trim(),
        "One thousand two hundred thirty-four and 50/100 dollars"
    );
    let data = json(&["prime-checker", "360"]);
    assert_eq!(data["factorization"], "2^3 x 3^2 x 5");
}

#[test]
fn handles_dates_and_times() {
    let data = json(&["week-number", "2027-01-01", "--timezone", "UTC"]);
    assert_eq!(data["week_date"], "2026-W53-5");
    let text = ok(&[
        "time-zone-converter",
        "2026-07-01 09:00",
        "--from",
        "America/New_York",
        "--to",
        "Asia/Tokyo, UTC",
    ]);
    assert!(
        text.contains("2026-07-01 22:00") && text.contains("2026-07-01 13:00"),
        "{text}"
    );
    let data = json(&["duration-calculator", "1h 30m + 2:20:00"]);
    assert_eq!(data["hms"], "3:50:00");
    assert_eq!(data["iso"], "PT3H50M");
    let data = json(&[
        "date-difference",
        "--from",
        "2024-02-28",
        "--to",
        "2026-12-06",
        "--timezone",
        "UTC",
    ]);
    assert_eq!(data["total_days"], 1012);
    let data = json(&[
        "working-days",
        "--start",
        "2026-12-01",
        "--end",
        "2026-12-31",
        "--holidays",
        "2026-12-25",
    ]);
    assert_eq!(data["working_days"], 22);
    let world = json(&["world-clock", "--at", "2026-12-06T12:00:00Z"]);
    assert!(world["clocks"].as_array().unwrap().len() > 10);
    assert!(invalid(&["time-zone-converter", "--to", "Mars/Base"]).contains("unknown time zone"));
    invalid(&["date-difference", "--from", "not a date"]);
}

#[test]
fn rolls_and_picks() {
    for _ in 0..10 {
        let data = json(&["dice-roller", "3d6+2"]);
        let total = data["totals"][0].as_i64().unwrap();
        assert!((5..=20).contains(&total));
    }
    let data = json(&[
        "random-number",
        "--min",
        "1",
        "--max",
        "6",
        "--count",
        "6",
        "--unique",
        "--sort",
    ]);
    let numbers: Vec<i64> = data["numbers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_i64().unwrap())
        .collect();
    assert_eq!(numbers, vec![1, 2, 3, 4, 5, 6]);
    let flip = ok(&["coin-flip"]);
    assert!(flip.trim() == "heads" || flip.trim() == "tails");
    invalid(&["dice-roller", "3d1"]);
    invalid(&[
        "random-number",
        "--min",
        "1",
        "--max",
        "3",
        "--count",
        "4",
        "--unique",
    ]);
}

#[test]
fn json_errors_are_objects() {
    let run = kimoyo(&["--json", "scientific-calculator", "2 +"]);
    assert_eq!(run.code, 2);
    let value: Value = serde_json::from_str(&run.stdout).unwrap();
    assert!(value["error"].is_string());
}

#[test]
fn styles_colors_and_css() {
    let text = ok(&["color-tools", "#ff0000"]);
    assert!(
        text.contains("hsl(0 100% 50%)") && text.contains("red"),
        "{text}"
    );
    let text = ok(&["contrast-checker", "#777", "--background", "#fff"]);
    assert!(text.contains("4.48:1"), "{text}");
    let data = json(&["contrast-checker", "#777", "--background", "#fff"]);
    assert_eq!(data["ratio"], 4.48);
    assert_eq!(data["results"]["aa_normal"], false);
    assert!(
        ok(&["palette-generator", "#ff0000", "--scheme", "triadic"])
            .starts_with("#ff0000 #00ff00 #0000ff")
    );
    assert!(
        ok(&["clamp-generator", "--min-size", "16", "--max-size", "24"])
            .starts_with("font-size: clamp(1rem, 0.8239rem + 0.7512vw, 1.5rem);")
    );
    assert!(
        ok(&["css-gradient", "red", "blue"])
            .contains("linear-gradient(90deg, #ff0000 0%, #0000ff 100%)")
    );
    let data = json(&["grid-calculator"]);
    close(&data["column"], 78.0, 1e-9);
    invalid(&["color-tools", "notacolor"]);
}

#[test]
fn calendar_edge_cases() {
    let data = json(&[
        "add-days",
        "2024-02-29",
        "--years",
        "1",
        "--timezone",
        "UTC",
    ]);
    assert_eq!(data["result_date"], "2025-02-28");
    let data = json(&["add-days", "1900-02-28", "--days", "1", "--timezone", "UTC"]);
    assert_eq!(data["result_date"], "1900-03-01");
    let data = json(&["add-days", "2000-02-28", "--days", "1", "--timezone", "UTC"]);
    assert_eq!(data["result_date"], "2000-02-29");
    let data = json(&[
        "add-days",
        "2026-03-08 01:30",
        "--hours",
        "1",
        "--timezone",
        "America/New_York",
    ]);
    assert_eq!(
        data["result"],
        "2026-03-08T03:30:00-04:00[America/New_York]"
    );
    let data = json(&[
        "date-difference",
        "--from",
        "2026-03-08 00:00",
        "--to",
        "2026-03-09 00:00",
        "--timezone",
        "America/New_York",
    ]);
    assert_eq!(data["total_hours"], 23.0);
    let data = json(&[
        "age-calculator",
        "2000-02-29",
        "--at",
        "2027-02-28",
        "--timezone",
        "UTC",
    ]);
    assert_eq!(data["years"], 27);
    assert_eq!(data["birthday_today"], true);
    assert!(
        invalid(&["add-days", "9999-12-30", "--days", "5", "--timezone", "UTC"])
            .contains("out of range")
    );
    assert_eq!(
        ok(&[
            "relative-time",
            "2026-12-01",
            "--now",
            "2026-12-06",
            "--timezone",
            "UTC"
        ])
        .trim(),
        "5 days ago"
    );
}

#[test]
fn calculators_at_their_limits() {
    let text = ok(&[
        "savings-goal",
        "--goal",
        "10000",
        "--current",
        "1000",
        "--monthly",
        "500",
    ]);
    assert!(text.contains("Time to goal:     1 year 6 months"), "{text}");
    let text = ok(&[
        "inflation-calculator",
        "--amount",
        "1000",
        "--rate=-50",
        "--years",
        "10",
    ]);
    assert!(text.contains("Purchasing power gained"), "{text}");
    assert!(
        ok(&["quadratic-solver", "--a", "1", "--b=-3", "--c", "2"]).starts_with("x^2 - 3x + 2 = 0")
    );
    let data = json(&["prime-checker", "9223372036854775807"]);
    assert_eq!(
        data["factorization"],
        "7^2 x 73 x 127 x 337 x 92737 x 649657"
    );
    let data = json(&["factorial-calculator", "20000"]);
    assert_eq!(data["digits"], 77338);
    let data = json(&["ratio-calculator", "--a", "0.0000000001", "--b", "3"]);
    assert_eq!(data["simplified"], "1:30,000,000,000");
    assert_eq!(
        ok(&["unit-converter", "1e18", "--from", "TB", "--to", "bit"]).trim(),
        "1e18 TB = 8e30 b"
    );
    assert_eq!(
        ok(&["torque-converter", "100", "--from", "lb-ft", "--to", "Nm"]).trim(),
        "100 lbf-ft = 135.581794833 Nm"
    );
    let data = json(&["force-converter", "1", "--from", "kgf", "--to", "N"]);
    close(&data["result"], 9.80665, 1e-12);
    assert!(invalid(&["scientific-calculator", "log(0)"]).contains("greater than zero"));
    assert!(invalid(&["amount-in-words", "100.5", "--currency", "jpy"]).contains("whole number"));
    let words = ok(&["number-to-words", &"9".repeat(66)]);
    assert!(
        words.starts_with("nine hundred ninety-nine vigintillion"),
        "{words}"
    );
    invalid(&["number-to-words", &format!("1{}", "0".repeat(66))]);
}
