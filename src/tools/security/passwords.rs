use anyhow::{Result, anyhow};
use argon2::{
    Algorithm, Argon2, Params, PasswordHash, PasswordHasher as _, PasswordVerifier as _, Version,
};
use serde_json::json;

use super::{invalid, random_bytes};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, int, short};
use crate::{aliases, examples, params};

const BCRYPT_MAX_BYTES: usize = 72;
const MAX_COST: u32 = 16;
const MAX_MEMORY_KIB: u32 = 1024 * 1024;
const MAX_PASSES: u32 = 16;
const MAX_LANES: u32 = 16;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "password-hash",
            Category::Security,
            "Hash a password with Argon2id or bcrypt for storing in a database, or check a password against an existing $argon2 or $2b$ hash",
            params![
                short("password", "The password to hash or check; it is never echoed").len(1, 1024),
                choice("algorithm", "Hash to create: argon2id (recommended) or bcrypt", &["argon2id", "bcrypt"]).default("argon2id"),
                short("verify", "An existing hash to check the password against instead of creating one").len(20, 1000).optional(),
                int("cost", "bcrypt cost; each step doubles the work", 4, 16).default("12"),
                int("memory_mib", "Argon2 memory in MiB", 1, 1024).default("19"),
                int("iterations", "Argon2 passes over memory", 1, 16).default("2"),
                int("parallelism", "Argon2 lanes", 1, 16).default("1"),
            ],
            password_hash,
        )
        .examples(examples![
            example("Argon2id with OWASP settings", r##"{"password":"correct horse battery staple"}"##)
                .expect("$argon2id$v=19$m=19456,t=2,p=1$"),
            example("bcrypt at cost 10", r##"{"password":"hunter2","algorithm":"bcrypt","cost":10}"##)
                .expect("$2b$10$"),
            example(
                "Check a login against a stored bcrypt hash",
                r##"{"password":"hunter2","verify":"$2y$10$t35AQiufcc3xD.V2zY5NleUH/aZYgk35blA/zORB0s1DRoqqAL8YW"}"##
            )
            .expect("MATCH"),
            example(
                "Check against an Argon2id hash",
                r##"{"password":"password","verify":"$argon2id$v=19$m=65536,t=2,p=1$c29tZXNhbHQ$CTFhFdXPJO1aFaMaO6Mm5c8y7cJHAph8ArZWb2GRPPc"}"##
            )
            .expect(r#""matches":true"#),
        ])
        .aliases(aliases![
            alias("bcrypt-generator", "Hash a password with bcrypt").preset(&[("algorithm", "bcrypt")]),
            alias("argon2-hash", "Hash a password with Argon2id").preset(&[("algorithm", "argon2id")]),
            alias("password-verify", "Check a password against a stored hash"),
        ]),
    ]
}

fn bcrypt_cost(hash: &str) -> Result<u32> {
    let mut parts = hash.split('$');
    let (Some(""), Some(version), Some(cost)) = (parts.next(), parts.next(), parts.next()) else {
        return Err(invalid("`verify` is not a bcrypt hash"));
    };
    if !matches!(version, "2a" | "2b" | "2x" | "2y") {
        return Err(invalid(format!(
            "`verify` uses unknown bcrypt version ${version}$"
        )));
    }
    let cost: u32 = cost
        .parse()
        .map_err(|_| invalid("`verify` has an unreadable bcrypt cost"))?;
    if cost > MAX_COST + 2 {
        return Err(invalid(format!(
            "`verify` has bcrypt cost {cost}; costs above {} take too long to check",
            MAX_COST + 2
        )));
    }
    Ok(cost)
}

fn verify(password: &str, hash: &str) -> Result<(bool, &'static str)> {
    let hash = hash.trim();
    if hash.starts_with("$2") {
        let _ = bcrypt_cost(hash)?;
        let matches = bcrypt::verify(password, hash)
            .map_err(|error| invalid(format!("`verify` is not a valid bcrypt hash: {error}")))?;
        return Ok((matches, "bcrypt"));
    }
    if hash.starts_with("$argon2") {
        let parsed = PasswordHash::new(hash)
            .map_err(|error| invalid(format!("`verify` is not a valid Argon2 hash: {error}")))?;
        let params = Params::try_from(&parsed)
            .map_err(|error| invalid(format!("`verify` has bad Argon2 parameters: {error}")))?;
        if params.m_cost() > MAX_MEMORY_KIB
            || params.t_cost() > MAX_PASSES
            || params.p_cost() > MAX_LANES
        {
            return Err(invalid(format!(
                "`verify` asks for m={} KiB, t={}, p={}; the limits are 1 GiB, {MAX_PASSES} passes and {MAX_LANES} lanes",
                params.m_cost(),
                params.t_cost(),
                params.p_cost()
            )));
        }
        let algorithm = parsed.algorithm.as_str();
        let name = match algorithm {
            "argon2id" => "argon2id",
            "argon2i" => "argon2i",
            "argon2d" => "argon2d",
            _ => {
                return Err(invalid(format!(
                    "`verify` names unknown algorithm {algorithm}"
                )));
            }
        };
        return Ok((
            Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok(),
            name,
        ));
    }
    Err(invalid(
        "`verify` must be an Argon2 ($argon2id$...) or bcrypt ($2b$...) hash",
    ))
}

fn password_hash(args: &Args) -> Result<Output> {
    let password = args.str("password")?;
    if let Some(hash) = args.opt_str("verify") {
        let (matches, algorithm) = verify(password, hash)?;
        let text = if matches {
            format!("MATCH: the password matches this {algorithm} hash")
        } else {
            format!("NO MATCH: the password does not match this {algorithm} hash")
        };
        return Ok(Output::with(
            text,
            json!({ "matches": matches, "algorithm": algorithm }),
        ));
    }
    let salt = random_bytes(16)?;
    let (hash, settings) = if args.str("algorithm")? == "bcrypt" {
        if password.len() > BCRYPT_MAX_BYTES {
            return Err(invalid(format!(
                "bcrypt only reads the first {BCRYPT_MAX_BYTES} bytes and this password has {}; use argon2id instead",
                password.len()
            )));
        }
        let cost = args.uint("cost")?;
        let salt: [u8; 16] = salt
            .as_slice()
            .try_into()
            .map_err(|_| anyhow!("bad salt length"))?;
        let parts = bcrypt::hash_with_salt(password, cost, salt)
            .map_err(|error| anyhow!("bcrypt failed: {error}"))?;
        (
            parts.format_for_version(bcrypt::Version::TwoB),
            json!({ "algorithm": "bcrypt", "cost": cost }),
        )
    } else {
        let memory = args.uint("memory_mib")? * 1024;
        let passes = args.uint("iterations")?;
        let lanes = args.uint("parallelism")?;
        let params = Params::new(memory, passes, lanes, None)
            .map_err(|error| invalid(format!("bad Argon2 settings: {error}")))?;
        let hash = Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_with_salt(password.as_bytes(), &salt)
            .map_err(|error| anyhow!("Argon2 failed: {error}"))?;
        (
            hash.to_string(),
            json!({ "algorithm": "argon2id", "memory_kib": memory, "iterations": passes, "parallelism": lanes }),
        )
    };
    let mut data = settings;
    if let Some(map) = data.as_object_mut() {
        drop(map.insert("hash".to_owned(), json!(hash)));
    }
    Ok(Output::with(hash, data))
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::spec::validate;

    fn run(value: Value) -> Result<Output> {
        let tool = tools().into_iter().next().unwrap();
        let map = value.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn hashes_round_trip_and_salts_differ() {
        let first =
            run(json!({ "password": "pässwörd ✓", "memory_mib": 8, "iterations": 1 })).unwrap();
        let second =
            run(json!({ "password": "pässwörd ✓", "memory_mib": 8, "iterations": 1 })).unwrap();
        assert!(first.text.starts_with("$argon2id$v=19$m=8192,t=1,p=1$"));
        assert_ne!(first.text, second.text);
        let checked = run(json!({ "password": "pässwörd ✓", "verify": first.text })).unwrap();
        assert_eq!(checked.data["matches"], true);
        let wrong = run(json!({ "password": "passwörd ✓", "verify": first.text })).unwrap();
        assert_eq!(wrong.data["matches"], false);
        assert!(wrong.text.starts_with("NO MATCH"));
        let bcrypt =
            run(json!({ "password": "s3cret", "algorithm": "bcrypt", "cost": 4 })).unwrap();
        assert!(bcrypt.text.starts_with("$2b$04$"));
        assert_eq!(bcrypt.text.len(), 60);
        let checked = run(json!({ "password": "s3cret", "verify": bcrypt.text })).unwrap();
        assert_eq!(checked.data["matches"], true);
        assert_eq!(checked.data["algorithm"], "bcrypt");
    }

    #[test]
    fn known_hashes_verify() {
        let argon = "$argon2id$v=19$m=65536,t=2,p=1$c29tZXNhbHQ$CTFhFdXPJO1aFaMaO6Mm5c8y7cJHAph8ArZWb2GRPPc";
        assert_eq!(verify("password", argon).unwrap(), (true, "argon2id"));
        assert_eq!(verify("sassword", argon).unwrap(), (false, "argon2id"));
        let argon_i = "$argon2i$v=19$m=65536,t=1,p=1$c29tZXNhbHQAAAAAAAAAAA$+r0d29hqEB0yasKr55ZgICsQGSkl0v0kgwhd+U3wyRo";
        assert_eq!(verify("password", argon_i).unwrap(), (true, "argon2i"));
        let bcrypt = "$2y$10$t35AQiufcc3xD.V2zY5NleUH/aZYgk35blA/zORB0s1DRoqqAL8YW";
        assert_eq!(verify("hunter2", bcrypt).unwrap(), (true, "bcrypt"));
        assert_eq!(verify("hunter3", bcrypt).unwrap(), (false, "bcrypt"));
    }

    #[test]
    fn refuses_abusive_or_broken_hashes() {
        for hash in [
            "$2b$31$t35AQiufcc3xD.V2zY5NleUH/aZYgk35blA/zORB0s1DRoqqAL8YW",
            "$argon2id$v=19$m=4194304,t=2,p=1$c29tZXNhbHQ$CTFhFdXPJO1aFaMaO6Mm5c8y7cJHAph8ArZWb2GRPPc",
            "$argon2id$v=19$m=65536,t=999,p=1$c29tZXNhbHQ$CTFhFdXPJO1aFaMaO6Mm5c8y7cJHAph8ArZWb2GRPPc",
            "$2b$10$tooshort",
            "$argon2id$garbage-garbage-garbage",
            "plainly not a hash at all",
            "$3z$10$t35AQiufcc3xD.V2zY5NleUH/aZYgk35blA/zORB0s1DRoqqAL8YW",
        ] {
            let error = run(json!({ "password": "x", "verify": hash })).unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{hash}: {error:#}"
            );
        }
        let long = "a".repeat(73);
        let error = run(json!({ "password": long, "algorithm": "bcrypt", "cost": 4 })).unwrap_err();
        assert!(error.to_string().contains("first 72 bytes"));
    }
}
