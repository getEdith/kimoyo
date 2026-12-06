use anyhow::Result;
use serde_json::json;

use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, list, short};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "password-strength",
            Category::Security,
            "Rate a password with zxcvbn: score 0 to 4, estimated guesses, crack times and advice",
            params![
                short("password", "The password to rate; it is never stored or echoed").len(1, 256),
                list("user_inputs", "Words tied to the user, such as their name or email, that make a password weaker")
                    .len(0, 100)
                    .item_len(200)
                    .default("[]"),
            ],
            password_strength,
        )
        .examples(examples![
            example("A common password", r##"{"password":"password"}"##).expect("score: 0/4 (very weak)"),
            example("A long passphrase", r##"{"password":"correct-horse-battery-staple-91!"}"##)
                .expect("score: 4/4 (very strong)"),
            example("Penalize the user's own name", r##"{"password":"zorbquaxle1990","user_inputs":["zorbquaxle"]}"##)
                .expect("crack time"),
        ])
        .aliases(aliases![alias("password-checker", "Check how strong a password is")]),
    ]
}

fn password_strength(args: &Args) -> Result<Output> {
    let password = args.str("password")?;
    let inputs = args.strings("user_inputs");
    let refs: Vec<&str> = inputs.iter().map(String::as_str).collect();
    let entropy = zxcvbn::zxcvbn(password, &refs);
    let score = u8::from(entropy.score());
    let label = ["very weak", "weak", "fair", "strong", "very strong"]
        .get(usize::from(score))
        .copied()
        .unwrap_or("unknown");
    let times = entropy.crack_times();
    let warning = entropy
        .feedback()
        .and_then(zxcvbn::feedback::Feedback::warning)
        .map(|warning| warning.to_string());
    let suggestions: Vec<String> = entropy
        .feedback()
        .map(|feedback| {
            feedback
                .suggestions()
                .iter()
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();
    let online = times.online_throttling_100_per_hour().to_string();
    let offline = times.offline_slow_hashing_1e4_per_second().to_string();
    let fast = times.offline_fast_hashing_1e10_per_second().to_string();
    let mut text = format!(
        "score: {score}/4 ({label})\nguesses: 10^{:.1}\ncrack time: {online} online (throttled), {offline} offline (slow hash), {fast} offline (fast hash)",
        entropy.guesses_log10()
    );
    if let Some(warning) = &warning {
        text.push_str(&format!("\nwarning: {warning}"));
    }
    for suggestion in &suggestions {
        text.push_str(&format!("\nsuggestion: {suggestion}"));
    }
    Ok(Output::with(
        text,
        json!({
            "score": score,
            "label": label,
            "guesses": entropy.guesses(),
            "guesses_log10": (entropy.guesses_log10() * 100.0).round() / 100.0,
            "crack_times": {
                "online_throttled": online,
                "online_unthrottled": times.online_no_throttling_10_per_second().to_string(),
                "offline_slow_hash": offline,
                "offline_fast_hash": fast,
            },
            "warning": warning,
            "suggestions": suggestions,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::spec::validate;

    fn run(value: Value) -> Output {
        let tool = tools().into_iter().next().unwrap();
        let map = value.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map).unwrap()).unwrap()
    }

    #[test]
    fn scores_passwords() {
        let weak = run(json!({ "password": "password" }));
        assert_eq!(weak.data["score"], 0);
        assert!(weak.data["warning"].is_string());
        let strong = run(json!({ "password": "correct-horse-battery-staple-91!" }));
        assert_eq!(strong.data["score"], 4);
        let plain = run(json!({ "password": "zorbquaxle1990" }));
        let personal = run(json!({ "password": "zorbquaxle1990", "user_inputs": ["zorbquaxle"] }));
        assert!(
            personal.data["guesses"].as_u64().unwrap() < plain.data["guesses"].as_u64().unwrap()
        );
        assert!(!weak.text.contains("password\n"));
    }
}
