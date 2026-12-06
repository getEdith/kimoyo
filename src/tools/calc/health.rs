use anyhow::Result;
use serde_json::{Value, json};

use super::{bad, clean, fixed, money, num, report, table};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, float, int, short};
use crate::{aliases, examples, params};

const KM_PER_MILE: f64 = 1.609_344;
const LITERS_PER_GALLON: f64 = 3.785_411_784;
const LITERS_PER_IMP_GALLON: f64 = 4.546_09;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "bmi-calculator",
            Category::Utilities,
            "Body mass index with the WHO category and the healthy weight range for your height",
            params![
                float("weight", "Body weight in kg (metric) or lb (imperial)", 1.0, 1500.0),
                float("height", "Height in cm (metric) or inches (imperial)", 10.0, 300.0),
                choice("units", "Unit system", &["metric", "imperial"]).default("metric"),
            ],
            bmi,
        )
        .examples(examples![
            example("Metric", r##"{"weight":70,"height":175}"##).expect("BMI:             22.9"),
            example("Imperial", r##"{"weight":180,"height":70,"units":"imperial"}"##).expect("Category:        Overweight"),
        ])
        .aliases(aliases![alias("body-mass-index", "BMI from weight and height")]),
        Tool::new(
            "calorie-calculator",
            Category::Utilities,
            "Daily calories with the Mifflin-St Jeor equation: BMR, maintenance (TDEE) and targets to lose or gain weight",
            params![
                choice("sex", "Sex used by the equation", &["male", "female"]),
                int("age", "Age in years", 15, 100),
                float("weight", "Weight in kg (metric) or lb (imperial)", 20.0, 1000.0),
                float("height", "Height in cm (metric) or inches (imperial)", 30.0, 280.0),
                choice("units", "Unit system", &["metric", "imperial"]).default("metric"),
                choice("activity", "Activity level", &["sedentary", "light", "moderate", "active", "very-active"]).default("sedentary"),
            ],
            calories,
        )
        .examples(examples![
            example("Moderately active woman", r##"{"sex":"female","age":30,"weight":65,"height":168,"activity":"moderate"}"##).expect("Maintenance (TDEE):  2153 kcal/day"),
        ])
        .aliases(aliases![
            alias("tdee-calculator", "Total daily energy expenditure"),
            alias("bmr-calculator", "Basal metabolic rate"),
        ]),
        Tool::new(
            "pace-calculator",
            Category::Utilities,
            "Running pace, finish time or distance from the other two, with speed and race time predictions",
            params![
                float("distance", "Distance (or leave out to solve it)", 0.001, 10_000.0).optional(),
                choice("unit", "Distance unit for distance and pace", &["km", "mi"]).default("km"),
                short("time", "Finish time like 1:45:00, 25:30 or 1h 5m (or leave out to solve it)").len(1, 30).optional(),
                short("pace", "Pace per unit like 5:30 (or leave out to solve it)").len(1, 30).optional(),
            ],
            pace,
        )
        .examples(examples![
            example("Pace for a 50 minute 10K", r##"{"distance":10,"time":"50:00"}"##).expect("Pace:      5:00/km, 8:03/mi"),
            example("Marathon time at 5:00/km", r##"{"distance":42.195,"pace":"5:00"}"##).expect("Time:      3:30:59"),
            example("Distance in miles", r##"{"time":"25:00","pace":"8:00","unit":"mi"}"##).expect("Distance:  3.125 mi"),
        ])
        .aliases(aliases![
            alias("running-pace-calculator", "Pace per km or mile"),
            alias("race-time-predictor", "Predict 5K to marathon times"),
        ]),
        Tool::new(
            "fuel-cost-calculator",
            Category::Utilities,
            "Fuel needed and trip cost from distance, fuel economy and fuel price, split between passengers",
            params![
                float("distance", "Trip distance", 0.01, 10_000_000.0),
                choice("distance_unit", "Distance unit", &["km", "mi"]).default("km"),
                float("economy", "Fuel economy of the vehicle", 0.1, 1000.0),
                choice("economy_unit", "Fuel economy unit", &["L/100km", "km/L", "mpg", "mpg-uk"]).default("L/100km"),
                float("price", "Fuel price per liter or gallon", 0.0, 10_000.0),
                choice("price_unit", "Volume the price is quoted per", &["liter", "gallon", "imp-gallon"]).default("liter"),
                flag("round_trip", "Double the distance for a return trip"),
                int("passengers", "People sharing the cost", 1, 100).default("1"),
            ],
            fuel_cost,
        )
        .examples(examples![
            example("Metric trip split by two", r##"{"distance":500,"economy":6.5,"price":1.8,"passengers":2}"##).expect("Cost per person:  29.25"),
            example("US round trip", r##"{"distance":300,"distance_unit":"mi","economy":30,"economy_unit":"mpg","price":3.5,"price_unit":"gallon","round_trip":true}"##).expect("Total cost:     70.00"),
        ])
        .aliases(aliases![
            alias("trip-cost-calculator", "Fuel cost of a road trip"),
            alias("gas-cost-calculator", "Gas cost for a drive"),
        ]),
        Tool::new(
            "electricity-cost-calculator",
            Category::Utilities,
            "Energy use and running cost of an appliance per day, month and year",
            params![
                float("watts", "Power draw in watts", 0.01, 10_000_000.0),
                float("hours", "Hours used per day", 0.0, 24.0).default("24"),
                float("rate", "Electricity price per kWh", 0.0, 100.0),
                int("quantity", "Number of identical devices", 1, 100_000).default("1"),
            ],
            electricity,
        )
        .examples(examples![
            example("A 150 W monitor for 8 hours a day", r##"{"watts":150,"hours":8,"rate":0.15}"##).expect("438.300 kWh  65.75"),
        ])
        .aliases(aliases![
            alias("power-cost-calculator", "Running cost of a device"),
            alias("energy-cost-calculator", "kWh and cost of electricity use"),
        ]),
    ]
}

fn bmi(args: &Args) -> Result<Output> {
    let weight = args.f64("weight")?;
    let height = args.f64("height")?;
    let imperial = args.str("units")? == "imperial";
    let (kg, meters) = if imperial {
        if !(12.0..=120.0).contains(&height) {
            return Err(bad("`height` in inches must be between 12 and 120"));
        }
        (weight * 0.453_592_37, height * 0.0254)
    } else {
        if !(30.0..=300.0).contains(&height) {
            return Err(bad("`height` in cm must be between 30 and 300"));
        }
        if weight > 700.0 {
            return Err(bad("`weight` in kg must be at most 700"));
        }
        (weight, height / 100.0)
    };
    let value = kg / (meters * meters);
    let category = match value {
        v if v < 16.0 => "Severe thinness",
        v if v < 17.0 => "Moderate thinness",
        v if v < 18.5 => "Mild thinness (underweight)",
        v if v < 25.0 => "Normal weight",
        v if v < 30.0 => "Overweight",
        v if v < 35.0 => "Obese class I",
        v if v < 40.0 => "Obese class II",
        _ => "Obese class III",
    };
    let low = 18.5 * meters * meters;
    let high = 24.9 * meters * meters;
    let (low_shown, high_shown, unit) = if imperial {
        (low / 0.453_592_37, high / 0.453_592_37, "lb")
    } else {
        (low, high, "kg")
    };
    let text = report(&[
        ("BMI", fixed(value, 1)),
        ("Category", category.to_owned()),
        (
            "Healthy weight",
            format!("{} to {} {unit}", fixed(low_shown, 1), fixed(high_shown, 1)),
        ),
        ("BMI prime", fixed(value / 25.0, 2)),
    ]);
    Ok(Output::with(
        text,
        json!({
            "bmi": clean(value),
            "category": category,
            "weight_kg": clean(kg),
            "height_m": clean(meters),
            "healthy_min": clean(low_shown),
            "healthy_max": clean(high_shown),
            "healthy_unit": unit,
            "bmi_prime": clean(value / 25.0),
            "ponderal_index": clean(kg / meters.powi(3)),
        }),
    ))
}

fn calories(args: &Args) -> Result<Output> {
    let male = args.str("sex")? == "male";
    let age = args.int("age")? as f64;
    let imperial = args.str("units")? == "imperial";
    let weight = args.f64("weight")?;
    let height = args.f64("height")?;
    let (kg, cm) = if imperial {
        (weight * 0.453_592_37, height * 2.54)
    } else {
        (weight, height)
    };
    if !(20.0..=500.0).contains(&kg) || !(100.0..=250.0).contains(&cm) {
        return Err(bad(
            "weight must be 20 to 500 kg and height 100 to 250 cm for the equation to apply",
        ));
    }
    let bmr = 10.0 * kg + 6.25 * cm - 5.0 * age + if male { 5.0 } else { -161.0 };
    let activity = args.str("activity")?;
    let factor = match activity {
        "light" => 1.375,
        "moderate" => 1.55,
        "active" => 1.725,
        "very-active" => 1.9,
        _ => 1.2,
    };
    let tdee = bmr * factor;
    let floor = if male { 1500.0 } else { 1200.0 };
    let goals = [
        ("Extreme loss (1 kg/week)", -1000.0),
        ("Weight loss (0.5 kg/week)", -500.0),
        ("Mild loss (0.25 kg/week)", -250.0),
        ("Maintain", 0.0),
        ("Mild gain (0.25 kg/week)", 250.0),
        ("Weight gain (0.5 kg/week)", 500.0),
    ];
    let mut rows = Vec::new();
    let mut targets = Vec::new();
    for (label, delta) in goals {
        let value = tdee + delta;
        let note = if value < floor {
            "below a safe minimum"
        } else {
            ""
        };
        rows.push(vec![
            label.to_owned(),
            format!("{:.0}", value.round()),
            note.to_owned(),
        ]);
        targets.push(
            json!({ "goal": label, "calories": value.round(), "below_safe_minimum": value < floor }),
        );
    }
    let text = format!(
        "{}\n\n{}",
        report(&[
            ("BMR", format!("{:.0} kcal/day", bmr.round())),
            (
                "Maintenance (TDEE)",
                format!("{:.0} kcal/day", tdee.round())
            ),
            ("Activity factor", num(factor)),
        ]),
        table(&["goal", "kcal/day", ""], &rows)
    );
    Ok(Output::with(
        text,
        json!({ "bmr": clean(bmr), "tdee": clean(tdee), "activity": activity, "activity_factor": factor, "weight_kg": clean(kg), "height_cm": clean(cm), "age": age, "targets": targets }),
    ))
}

pub(super) fn parse_clock(text: &str, name: &str) -> Result<f64> {
    let trimmed = text.trim();
    let invalid = || {
        bad(format!(
            "`{name}`: \"{trimmed}\" is not a time like 1:45:00, 25:30 or 1h 5m 30s"
        ))
    };
    if trimmed.contains(':') {
        let parts: Vec<&str> = trimmed.split(':').collect();
        if parts.len() > 3 {
            return Err(invalid());
        }
        let mut total = 0.0;
        for (index, part) in parts.iter().enumerate() {
            let value: f64 = part.trim().parse().map_err(|_| invalid())?;
            let last = index + 1 == parts.len();
            if value < 0.0
                || !value.is_finite()
                || (!last && value.fract() != 0.0)
                || (index > 0 && value >= 60.0)
            {
                return Err(invalid());
            }
            total = total * 60.0 + value;
        }
        return Ok(total);
    }
    let mut total = 0.0;
    let mut number = String::new();
    let mut found = false;
    let mut chars = trimmed.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() || c == '.' {
            number.push(c);
            continue;
        }
        if c.is_whitespace() {
            continue;
        }
        let mut unit = c.to_string();
        while let Some(next) = chars.peek() {
            if next.is_alphabetic() {
                unit.push(*next);
                let _ = chars.next();
            } else {
                break;
            }
        }
        let value: f64 = number.parse().map_err(|_| invalid())?;
        number.clear();
        let factor = match unit.to_lowercase().as_str() {
            "h" | "hr" | "hrs" | "hour" | "hours" => 3600.0,
            "m" | "min" | "mins" | "minute" | "minutes" => 60.0,
            "s" | "sec" | "secs" | "second" | "seconds" => 1.0,
            _ => return Err(invalid()),
        };
        total += value * factor;
        found = true;
    }
    if !number.is_empty() {
        if found {
            return Err(invalid());
        }
        return Err(bad(format!(
            "`{name}`: \"{trimmed}\" needs units or colons, like 25:30 or 25m 30s"
        )));
    }
    if !found {
        return Err(invalid());
    }
    Ok(total)
}

pub(super) fn clock(seconds: f64) -> String {
    let rounded = seconds.round() as i64;
    let hours = rounded / 3600;
    let minutes = (rounded % 3600) / 60;
    let secs = rounded % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    }
}

fn pace(args: &Args) -> Result<Output> {
    let unit = args.str("unit")?;
    let given = ["distance", "time", "pace"]
        .iter()
        .filter(|name| args.has(name))
        .count();
    if given != 2 {
        return Err(bad("give exactly two of `distance`, `time` and `pace`"));
    }
    let distance_opt = args.opt_f64("distance");
    let time_opt = args
        .opt_str("time")
        .map(|text| parse_clock(text, "time"))
        .transpose()?;
    let pace_opt = args
        .opt_str("pace")
        .map(|text| parse_clock(text, "pace"))
        .transpose()?;
    let (distance, seconds, pace_seconds) = match (distance_opt, time_opt, pace_opt) {
        (Some(distance), Some(time), None) => (distance, time, time / distance),
        (Some(distance), None, Some(pace)) => (distance, pace * distance, pace),
        (None, Some(time), Some(pace)) => {
            if pace == 0.0 {
                return Err(bad("`pace` must be greater than zero"));
            }
            (time / pace, time, pace)
        }
        _ => return Err(bad("give exactly two of `distance`, `time` and `pace`")),
    };
    if seconds <= 0.0 || pace_seconds <= 0.0 {
        return Err(bad("time and pace must be greater than zero"));
    }
    let km = if unit == "mi" {
        distance * KM_PER_MILE
    } else {
        distance
    };
    let per_km = seconds / km;
    let per_mile = per_km * KM_PER_MILE;
    let kmh = km / (seconds / 3600.0);
    let mph = kmh / KM_PER_MILE;
    let races = [
        ("1 mile", KM_PER_MILE),
        ("5K", 5.0),
        ("10K", 10.0),
        ("Half marathon", 21.0975),
        ("Marathon", 42.195),
    ];
    let mut rows = Vec::new();
    let mut predictions = Vec::new();
    for (label, race_km) in races {
        let predicted = seconds * (race_km / km).powf(1.06);
        rows.push(vec![
            label.to_owned(),
            clock(predicted),
            format!("{}/km", clock(predicted / race_km)),
        ]);
        predictions.push(json!({ "race": label, "km": race_km, "seconds": predicted.round(), "time": clock(predicted) }));
    }
    let text = format!(
        "{}\n\nRace predictions (Riegel):\n{}",
        report(&[
            ("Distance", format!("{} {unit}", num(distance))),
            ("Time", clock(seconds)),
            (
                "Pace",
                format!("{}/km, {}/mi", clock(per_km), clock(per_mile))
            ),
            (
                "Speed",
                format!("{} km/h, {} mph", fixed(kmh, 2), fixed(mph, 2))
            ),
        ]),
        table(&["race", "time", "pace"], &rows)
    );
    Ok(Output::with(
        text,
        json!({
            "distance": clean(distance),
            "unit": unit,
            "seconds": clean(seconds),
            "time": clock(seconds),
            "pace_per_km": clock(per_km),
            "pace_per_mile": clock(per_mile),
            "pace_seconds_per_km": clean(per_km),
            "pace_seconds_per_mile": clean(per_mile),
            "kmh": clean(kmh),
            "mph": clean(mph),
            "predictions": predictions,
        }),
    ))
}

fn fuel_cost(args: &Args) -> Result<Output> {
    let mut distance = args.f64("distance")?;
    if args.bool("round_trip") {
        distance *= 2.0;
    }
    let distance_unit = args.str("distance_unit")?;
    let km = if distance_unit == "mi" {
        distance * KM_PER_MILE
    } else {
        distance
    };
    let economy = args.f64("economy")?;
    let economy_unit = args.str("economy_unit")?;
    let l_per_100 = super::units::convert(economy, economy_unit, "L/100km", "fuel-economy")?;
    let liters = km * l_per_100 / 100.0;
    let price = args.f64("price")?;
    let price_unit = args.str("price_unit")?;
    let liters_per_price_unit = match price_unit {
        "gallon" => LITERS_PER_GALLON,
        "imp-gallon" => LITERS_PER_IMP_GALLON,
        _ => 1.0,
    };
    let fuel_in_price_units = liters / liters_per_price_unit;
    let cost = fuel_in_price_units * price;
    let passengers = args.int("passengers")? as f64;
    let mut lines = vec![
        ("Distance", format!("{} {distance_unit}", num(distance))),
        (
            "Fuel needed",
            format!(
                "{} L ({} US gal)",
                fixed(liters, 2),
                fixed(liters / LITERS_PER_GALLON, 2)
            ),
        ),
        ("Total cost", money(cost)),
        ("Cost per km", money(cost / km)),
        ("Cost per mile", money(cost / km * KM_PER_MILE)),
    ];
    if passengers > 1.0 {
        lines.push(("Cost per person", money(cost / passengers)));
    }
    Ok(Output::with(
        report(&lines),
        json!({
            "distance": clean(distance),
            "distance_unit": distance_unit,
            "km": clean(km),
            "liters_per100_km": clean(l_per_100),
            "liters": clean(liters),
            "us_gallons": clean(liters / LITERS_PER_GALLON),
            "cost": clean(cost),
            "cost_per_km": clean(cost / km),
            "cost_per_mile": clean(cost / km * KM_PER_MILE),
            "passengers": passengers as u32,
            "cost_per_person": clean(cost / passengers),
        }),
    ))
}

fn electricity(args: &Args) -> Result<Output> {
    let watts = args.f64("watts")?;
    let hours = args.f64("hours")?;
    let rate = args.f64("rate")?;
    let quantity = args.int("quantity")? as f64;
    let kwh_day = watts * hours / 1000.0 * quantity;
    let periods = [
        ("Day", 1.0),
        ("Week", 7.0),
        ("Month (30.44 days)", 30.436_875),
        ("Year (365.25 days)", 365.25),
    ];
    let mut rows = Vec::new();
    let mut data = serde_json::Map::new();
    for (label, days) in periods {
        let kwh = kwh_day * days;
        rows.push(vec![
            label.to_owned(),
            format!("{} kWh", fixed(kwh, 3)),
            money(kwh * rate),
        ]);
        let key = label.split(' ').next().unwrap_or(label).to_lowercase();
        drop(data.insert(key, json!({ "kwh": clean(kwh), "cost": clean(kwh * rate) })));
    }
    let text = table(&["period", "energy", "cost"], &rows);
    Ok(Output::with(
        text,
        json!({ "watts": clean(watts), "hours_per_day": clean(hours), "rate": clean(rate), "quantity": quantity as u32, "periods": Value::Object(data) }),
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
    fn body_metrics() {
        let out = run("bmi-calculator", json!({ "weight": 70, "height": 175 })).unwrap();
        close(&out.data["bmi"], 22.857142857, 1e-8);
        assert_eq!(out.data["category"], "Normal weight");
        let out = run(
            "bmi-calculator",
            json!({ "weight": 150, "height": 65, "units": "imperial" }),
        )
        .unwrap();
        close(&out.data["bmi"], 24.96, 0.01);
        assert!(
            run(
                "bmi-calculator",
                json!({ "weight": 70, "height": 5, "units": "metric" })
            )
            .is_err()
        );
        let out = run("calorie-calculator", json!({ "sex": "male", "age": 30, "weight": 80, "height": 180, "activity": "moderate" })).unwrap();
        close(&out.data["bmr"], 1780.0, 1e-9);
        close(&out.data["tdee"], 2759.0, 1e-9);
        let out = run(
            "bmr-calculator",
            json!({ "sex": "female", "age": 25, "weight": 60, "height": 165 }),
        )
        .unwrap();
        close(&out.data["bmr"], 1345.25, 1e-9);
    }

    #[test]
    fn pace_and_trips() {
        let out = run(
            "pace-calculator",
            json!({ "distance": 10, "time": "50:00" }),
        )
        .unwrap();
        assert_eq!(out.data["pace_per_km"], "5:00");
        close(&out.data["kmh"], 12.0, 1e-9);
        let out = run(
            "pace-calculator",
            json!({ "distance": 42.195, "pace": "5:00" }),
        )
        .unwrap();
        assert_eq!(out.data["time"], "3:30:59");
        let out = run(
            "pace-calculator",
            json!({ "time": "1h", "pace": "6m", "unit": "mi" }),
        )
        .unwrap();
        close(&out.data["distance"], 10.0, 1e-9);
        assert!(run("pace-calculator", json!({ "distance": 5 })).is_err());
        assert!(run("pace-calculator", json!({ "distance": 5, "time": "25" })).is_err());
        assert_eq!(parse_clock("1:02:03", "t").unwrap(), 3723.0);
        assert!(parse_clock("1:75", "t").is_err());
        let out = run(
            "fuel-cost-calculator",
            json!({ "distance": 500, "economy": 8, "price": 1.8 }),
        )
        .unwrap();
        close(&out.data["liters"], 40.0, 1e-9);
        close(&out.data["cost"], 72.0, 1e-9);
        let out = run("fuel-cost-calculator", json!({ "distance": 100, "distance_unit": "mi", "economy": 25, "economy_unit": "mpg", "price": 3.5, "price_unit": "gallon" })).unwrap();
        close(&out.data["cost"], 14.0, 1e-9);
        let out = run(
            "electricity-cost-calculator",
            json!({ "watts": 100, "hours": 10, "rate": 0.2 }),
        )
        .unwrap();
        close(&out.data["periods"]["day"]["kwh"], 1.0, 1e-12);
        close(&out.data["periods"]["day"]["cost"], 0.2, 1e-12);
    }

    #[test]
    fn health_and_trip_edges() {
        let out = run("bmi-calculator", json!({ "weight": 45, "height": 170 })).unwrap();
        assert!(out.text.contains("Severe thinness"), "{}", out.text);
        assert!(run("bmi-calculator", json!({ "weight": 1500, "height": 10 })).is_err());
        let out = run(
            "calorie-calculator",
            json!({ "sex": "male", "age": 25, "weight": 180, "height": 70, "units": "imperial", "activity": "very-active" }),
        )
        .unwrap();
        assert!(
            out.text.contains("BMR:                 1808 kcal/day"),
            "{}",
            out.text
        );
        let out = run("pace-calculator", json!({ "distance": 5, "time": "1h 5m" })).unwrap();
        assert_eq!(out.data["pace_per_km"], "13:00");
        assert_eq!(out.data["pace_per_mile"], "20:55");
        let out = run(
            "pace-calculator",
            json!({ "distance": 42.195, "pace": "5:00" }),
        )
        .unwrap();
        assert_eq!(out.data["time"], "3:30:59");
        assert!(run("pace-calculator", json!({ "distance": 5, "time": "25:61" })).is_err());
        assert!(run("pace-calculator", json!({ "time": "0:00", "pace": "5:00" })).is_err());
        assert!(
            run(
                "pace-calculator",
                json!({ "distance": 10, "time": "50:00", "pace": "5:00" })
            )
            .is_err()
        );
        let out = run(
            "fuel-cost-calculator",
            json!({ "distance": 100, "distance_unit": "mi", "economy": 40, "economy_unit": "mpg-uk", "price": 1.5, "price_unit": "imp-gallon" }),
        )
        .unwrap();
        close(&out.data["cost"], 3.75, 1e-9);
        let out = run(
            "electricity-cost-calculator",
            json!({ "watts": 100, "hours": 0, "rate": 0.2 }),
        )
        .unwrap();
        close(&out.data["periods"]["year"]["cost"], 0.0, 1e-12);
    }
}
