use std::fs;
use std::str::FromStr as _;

use anyhow::{Context, Result};
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use jsonwebtoken::jwk::{Jwk, JwkSet};
use jsonwebtoken::{Algorithm, AlgorithmFamily, DecodingKey, EncodingKey, Header};
use serde_json::{Map, Value, json};

use super::time::{iso_utc, parse_duration, relative};
use super::{invalid, unsupported};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, file, flag, int, json_value, short, text};
use crate::{aliases, examples, params};

const ALGORITHMS: &[&str] = &[
    "HS256", "HS384", "HS512", "RS256", "RS384", "RS512", "PS256", "PS384", "PS512", "ES256",
    "ES384", "EdDSA",
];

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "jwt-decode",
            Category::Developer,
            "Decode a JSON Web Token: header, claims, issued/expiry times and status, with optional signature verification",
            params![
                text("token", "The JWT, with or without a `Bearer ` prefix").pos().len(5, 100_000),
                short("secret", "HMAC secret to verify HS256/384/512 signatures").len(1, 4096).optional(),
                flag("secret_base64", "The secret is base64 encoded"),
                file("key", "Public key to verify RS/PS/ES/EdDSA signatures: PEM, JWK or JWKS (matched by kid)").optional(),
                int("leeway", "Clock skew allowed when checking exp and nbf, in seconds", 0, 86_400).default("0"),
            ],
            jwt_decode,
        )
        .examples(examples![
            example("Inspect a token", r##"{"token":"Bearer eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9.eyJzdWIiOiI0MiIsImV4cCI6MTcwMDAwMDAwMH0.YtAGwVmbSqO-1-OVgVzcvxNO6mor7H6OMBKx8jSP9ZM"}"##).expect("Status: expired"),
            example("Verify an HMAC signature", r##"{"token":"eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9.eyJzdWIiOiI0MiIsImV4cCI6MTcwMDAwMDAwMH0.YtAGwVmbSqO-1-OVgVzcvxNO6mor7H6OMBKx8jSP9ZM","secret":"s3cret"}"##).expect("Signature: valid"),
            example("Allow clock skew", r##"{"token":"eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9.eyJzdWIiOiI0MiIsImV4cCI6MTcwMDAwMDAwMH0.YtAGwVmbSqO-1-OVgVzcvxNO6mor7H6OMBKx8jSP9ZM","leeway":3600}"##).expect("exp: 2023-11-14T22:13:20Z"),
        ])
        .aliases(aliases![
            alias("jwt-decoder", "Decode and inspect a JWT"),
            alias("jwt-inspect", "Inspect JWT header, claims and expiry"),
            alias("jwt-verify", "Verify a JWT signature with a secret or public key"),
        ]),
        Tool::new(
            "jwt-sign",
            Category::Developer,
            "Create a signed JSON Web Token with HS256/384/512, RS256/384/512, PS256/384/512, ES256/384 or EdDSA",
            params![
                json_value("claims", "Claims as a JSON object").default("{}"),
                choice("algorithm", "Signing algorithm", ALGORITHMS).default("HS256"),
                short("secret", "HMAC secret for HS algorithms").len(1, 4096).optional(),
                flag("secret_base64", "The secret is base64 encoded"),
                file("key", "PKCS#8 or PKCS#1 PEM private key for RS, PS, ES and EdDSA").optional(),
                short("expires_in", "Set exp this far ahead, such as 3600, 15m, 1h30m, 7d or 2w").len(1, 32).optional(),
                short("not_before", "Set nbf this far ahead, such as 0, 30s or 5m").len(1, 32).optional(),
                short("issuer", "iss claim").len(1, 512).optional(),
                short("subject", "sub claim").len(1, 512).optional(),
                short("audience", "aud claim").len(1, 512).optional(),
                short("key_id", "kid header").len(1, 256).optional(),
                flag("jti", "Add a random UUID as the jti claim"),
                flag("no_iat", "Do not add the iat claim"),
            ],
            jwt_sign,
        )
        .examples(examples![
            example("HS256 with fixed claims", r##"{"claims":{"sub":"1234567890","name":"Zoë","admin":true},"secret":"your-256-bit-secret","no_iat":true}"##).expect("eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIiwibmFtZSI6Ilpvw6siLCJhZG1pbiI6dHJ1ZX0.A4OwIuqSGYtzBPfRNFWWEPzHBYRF_MqOf5Xrp0SBQ9E"),
            example("Expiring session token", r##"{"claims":{"role":"editor"},"secret":"s3cret","subject":"user-42","issuer":"kimoyo","expires_in":"1h30m","key_id":"main"}"##).expect("\"kid\":\"main\""),
            example("HS512 with a base64 secret and jti", r##"{"algorithm":"HS512","secret":"c2VjcmV0LWtleQ==","secret_base64":true,"jti":true}"##).expect("\"alg\":\"HS512\""),
        ])
        .aliases(aliases![
            alias("jwt-generator", "Generate a signed JWT"),
            alias("jwt-encode", "Encode claims into a signed JWT"),
        ]),
    ]
}

fn decode_part(part: &str, label: &str) -> Result<Vec<u8>> {
    let trimmed = part.trim_end_matches('=');
    URL_SAFE_NO_PAD
        .decode(trimmed)
        .map_err(|error| invalid(format!("the JWT {label} is not valid base64url: {error}")))
}

fn now_unix() -> i64 {
    jiff::Timestamp::now().as_second()
}

fn time_claim(value: &Value, now: i64) -> Option<Value> {
    let seconds = value
        .as_i64()
        .or_else(|| value.as_f64().map(|v| v as i64))?;
    Some(json!({
        "unix": seconds,
        "utc": iso_utc(seconds),
        "relative": relative(seconds.saturating_sub(now)),
    }))
}

fn load_jwk(raw: &str, kid: Option<&str>) -> Result<Jwk> {
    if let Ok(set) = serde_json::from_str::<JwkSet>(raw) {
        if let Some(kid) = kid {
            return set
                .find(kid)
                .cloned()
                .ok_or_else(|| invalid(format!("the JWKS has no key with kid `{kid}`")));
        }
        return match set.keys.as_slice() {
            [only] => Ok(only.clone()),
            _ => Err(invalid(
                "the token has no kid and the JWKS holds several keys; cannot pick one",
            )),
        };
    }
    serde_json::from_str::<Jwk>(raw)
        .map_err(|error| invalid(format!("`key` is not a valid JWK or JWKS: {error}")))
}

fn decoding_key(
    args: &Args,
    algorithm: Algorithm,
    kid: Option<&str>,
) -> Result<Option<DecodingKey>> {
    let family = algorithm.family();
    if let Some(secret) = args.opt_str("secret") {
        if family != AlgorithmFamily::Hmac {
            return Err(invalid(format!(
                "the token is signed with {algorithm:?}; verify it with `key`, not `secret`"
            )));
        }
        let bytes = secret_bytes(secret, args.bool("secret_base64"))?;
        return Ok(Some(DecodingKey::from_secret(&bytes)?));
    }
    let Some(path) = args.opt_str("key") else {
        return Ok(None);
    };
    if family == AlgorithmFamily::Hmac {
        return Err(invalid(format!(
            "the token is signed with {algorithm:?}; verify it with `secret`, not `key`"
        )));
    }
    let raw = fs::read_to_string(path).with_context(|| format!("failed to read {path}"))?;
    if raw.trim_start().starts_with('{') {
        let jwk = load_jwk(&raw, kid)?;
        return DecodingKey::from_jwk(&jwk)
            .map(Some)
            .map_err(|error| invalid(format!("`key` JWK cannot be used: {error}")));
    }
    let bytes = raw.as_bytes();
    let key = match family {
        AlgorithmFamily::Rsa => DecodingKey::from_rsa_pem(bytes),
        AlgorithmFamily::Ec => DecodingKey::from_ec_pem(bytes),
        AlgorithmFamily::Ed => DecodingKey::from_ed_pem(bytes),
        AlgorithmFamily::Hmac => return Ok(None),
    };
    key.map(Some).map_err(|error| {
        invalid(format!(
            "`key` is not a {family:?} public key in PEM form: {error}"
        ))
    })
}

fn secret_bytes(secret: &str, base64: bool) -> Result<Vec<u8>> {
    if base64 {
        STANDARD
            .decode(secret.trim())
            .or_else(|_| URL_SAFE_NO_PAD.decode(secret.trim().trim_end_matches('=')))
            .map_err(|error| invalid(format!("`secret` is not valid base64: {error}")))
    } else {
        Ok(secret.as_bytes().to_vec())
    }
}

fn jwt_decode(args: &Args) -> Result<Output> {
    let raw = args.str("token")?.trim();
    let token = raw
        .strip_prefix("Bearer ")
        .or_else(|| raw.strip_prefix("bearer "))
        .unwrap_or(raw)
        .trim();
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() == 5 {
        return Err(unsupported(
            "this is an encrypted JWE (five parts); its claims cannot be read without the decryption key",
        ));
    }
    let [header_b64, payload_b64, signature] = parts.as_slice() else {
        return Err(invalid(format!(
            "a JWT has three dot-separated parts, this has {}",
            parts.len()
        )));
    };
    let header: Value = serde_json::from_slice(&decode_part(header_b64, "header")?)
        .map_err(|error| invalid(format!("the JWT header is not JSON: {error}")))?;
    let payload_bytes = decode_part(payload_b64, "payload")?;
    let payload: Value = serde_json::from_slice(&payload_bytes)
        .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&payload_bytes).into_owned()));
    let alg = header.get("alg").and_then(Value::as_str).unwrap_or("none");
    let kid = header.get("kid").and_then(Value::as_str);
    let now = now_unix();
    let leeway = args.int("leeway")?;
    let mut times = Map::new();
    for claim in ["iat", "nbf", "exp", "auth_time"] {
        if let Some(info) = payload.get(claim).and_then(|value| time_claim(value, now)) {
            drop(times.insert(claim.to_owned(), info));
        }
    }
    let exp = payload.get("exp").and_then(Value::as_i64);
    let nbf = payload.get("nbf").and_then(Value::as_i64);
    let status = match (exp, nbf) {
        (Some(exp), _) if now > exp.saturating_add(leeway) => "expired",
        (_, Some(nbf)) if now.saturating_add(leeway) < nbf => "not yet valid",
        (None, _) => "no expiry",
        _ => "active",
    };
    let verification = if args.has("secret") || args.has("key") {
        if alg == "none" {
            return Err(invalid(
                "the token is unsigned (alg none); there is nothing to verify",
            ));
        }
        let algorithm = Algorithm::from_str(alg)
            .map_err(|_| unsupported(format!("unsupported signing algorithm `{alg}`")))?;
        match decoding_key(args, algorithm, kid)? {
            Some(key) => {
                let message = format!("{header_b64}.{payload_b64}");
                let used = if args.has("secret") { "secret" } else { "key" };
                match jsonwebtoken::crypto::verify(signature, message.as_bytes(), &key, algorithm) {
                    Ok(true) => Value::Bool(true),
                    Ok(false) => {
                        return Err(invalid(format!(
                            "the {alg} signature does not verify with this {used}; the token was signed with a different {used} or has been altered"
                        )));
                    }
                    Err(error) => {
                        return Err(invalid(format!(
                            "the {alg} signature could not be verified with this {used}: {error}"
                        )));
                    }
                }
            }
            None => Value::Null,
        }
    } else {
        Value::Null
    };
    let signature_text = match verification {
        Value::Bool(true) => "valid".to_owned(),
        _ => "not verified (pass `secret` or `key`)".to_owned(),
    };
    let mut text = format!(
        "Header:\n{}\n\nPayload:\n{}\n\nAlgorithm: {alg}\nStatus: {status}\nSignature: {signature_text}",
        serde_json::to_string_pretty(&header)?,
        serde_json::to_string_pretty(&payload)?
    );
    for (claim, info) in &times {
        text.push_str(&format!(
            "\n{claim}: {} ({})",
            info["utc"].as_str().unwrap_or_default(),
            info["relative"].as_str().unwrap_or_default()
        ));
    }
    let expires_in = exp.map(|exp| exp.saturating_sub(now));
    Ok(Output::with(
        text,
        json!({
            "header": header,
            "payload": payload,
            "algorithm": alg,
            "status": status,
            "expires_in_seconds": expires_in,
            "times": times,
            "signature": signature,
            "verified": verification,
        }),
    ))
}

fn encoding_key(args: &Args, algorithm: Algorithm) -> Result<EncodingKey> {
    let family = algorithm.family();
    match (family, args.opt_str("secret"), args.opt_str("key")) {
        (_, Some(_), Some(_)) => Err(invalid("pass either `secret` or `key`, not both")),
        (AlgorithmFamily::Hmac, Some(secret), None) => {
            let bytes = secret_bytes(secret, args.bool("secret_base64"))?;
            Ok(EncodingKey::from_secret(&bytes)?)
        }
        (AlgorithmFamily::Hmac, None, _) => Err(invalid(format!("{algorithm:?} needs `secret`"))),
        (_, _, None) => Err(invalid(format!(
            "{algorithm:?} needs `key`, a PEM private key file"
        ))),
        (_, None, Some(path)) => {
            let pem = fs::read(path).with_context(|| format!("failed to read {path}"))?;
            let key = match family {
                AlgorithmFamily::Rsa => EncodingKey::from_rsa_pem(&pem),
                AlgorithmFamily::Ec => EncodingKey::from_ec_pem(&pem),
                _ => EncodingKey::from_ed_pem(&pem),
            };
            key.map_err(|error| {
                invalid(format!(
                    "`key` is not a {family:?} private key in PEM form: {error}"
                ))
            })
        }
    }
}

fn jwt_sign(args: &Args) -> Result<Output> {
    let mut claims = match args.json("claims")? {
        Value::Object(map) => map.clone(),
        _ => return Err(invalid("`claims` must be a JSON object")),
    };
    let algorithm = Algorithm::from_str(args.str("algorithm")?)
        .map_err(|_| invalid("unsupported `algorithm`"))?;
    let key = encoding_key(args, algorithm)?;
    let now = now_unix();
    if !args.bool("no_iat") && !claims.contains_key("iat") {
        drop(claims.insert("iat".to_owned(), json!(now)));
    }
    for (param, claim) in [("expires_in", "exp"), ("not_before", "nbf")] {
        if let Some(raw) = args.opt_str(param) {
            let seconds = parse_duration(raw).ok_or_else(|| {
                invalid(format!(
                    "`{param}` must be a duration such as 3600, 90s, 15m, 1h30m, 7d or 2w"
                ))
            })?;
            drop(claims.insert(claim.to_owned(), json!(now.saturating_add(seconds))));
        }
    }
    for (param, claim) in [("issuer", "iss"), ("subject", "sub"), ("audience", "aud")] {
        if let Some(value) = args.opt_str(param) {
            drop(claims.insert(claim.to_owned(), json!(value)));
        }
    }
    if args.bool("jti") {
        drop(claims.insert("jti".to_owned(), json!(uuid::Uuid::new_v4().to_string())));
    }
    let mut header = Header::new(algorithm);
    header.kid = args.opt_str("key_id").map(str::to_owned);
    let claims = Value::Object(claims);
    let token = jsonwebtoken::encode(&header, &claims, &key)
        .map_err(|error| invalid(format!("signing failed: {error}")))?;
    Ok(Output::with(
        token.clone(),
        json!({
            "token": token,
            "algorithm": args.str("algorithm")?,
            "header": serde_json::to_value(&header)?,
            "claims": claims,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::Map;

    use super::*;
    use crate::spec::validate;
    use crate::tools::dev::testkeys::key;

    fn run(name: &str, args: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn decodes_known_token() {
        let token = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIiwibmFtZSI6IkpvaG4gRG9lIiwiaWF0IjoxNTE2MjM5MDIyfQ.SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c";
        let out = run(
            "jwt-decode",
            json!({ "token": format!("Bearer {token}"), "secret": "your-256-bit-secret" }),
        )
        .unwrap();
        assert_eq!(out.data["payload"]["name"], "John Doe");
        assert_eq!(out.data["verified"], true);
        assert_eq!(out.data["status"], "no expiry");
        assert_eq!(out.data["times"]["iat"]["utc"], "2018-01-18T01:30:22Z");
        let error = run("jwt-decode", json!({ "token": token, "secret": "wrong" })).unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
        assert_eq!(
            error.to_string(),
            "the HS256 signature does not verify with this secret; the token was signed with a different secret or has been altered"
        );
        assert!(run("jwt-decode", json!({ "token": "abc.def" })).is_err());
    }

    #[test]
    fn signs_and_verifies_every_algorithm() {
        let cases = [
            ("HS256", None, None),
            ("HS384", None, None),
            ("HS512", None, None),
            ("RS256", Some("rsa.pem"), Some("rsa.pub.pem")),
            ("RS384", Some("rsa.pem"), Some("rsa.pub.pem")),
            ("RS512", Some("rsa.pem"), Some("rsa.pub.pem")),
            ("PS256", Some("rsa.pem"), Some("rsa.pub.pem")),
            ("PS512", Some("rsa.pem"), Some("rsa.pub.pem")),
            ("ES256", Some("ec256.pem"), Some("ec256.pub.pem")),
            ("EdDSA", Some("ed.pem"), Some("ed.pub.pem")),
        ];
        for (alg, private, public) in cases {
            let mut sign = json!({ "claims": { "role": "admin" }, "algorithm": alg, "expires_in": "1h", "subject": "u1" });
            let mut verify = json!({});
            if let (Some(private), Some(public)) = (private, public) {
                sign["key"] = json!(key(private));
                verify["key"] = json!(key(public));
            } else {
                sign["secret"] = json!("s3cret");
                verify["secret"] = json!("s3cret");
            }
            let token = run("jwt-sign", sign).unwrap().text;
            verify["token"] = json!(token);
            let out = run("jwt-decode", verify.clone()).unwrap();
            assert_eq!(out.data["verified"], true, "{alg}");
            assert_eq!(out.data["header"]["alg"], alg);
            assert_eq!(out.data["payload"]["sub"], "u1");
            assert_eq!(out.data["status"], "active");
            let tampered = token.replacen(".ey", ".eyJ4Ijox", 1);
            verify["token"] = json!(tampered);
            let error = run("jwt-decode", verify).unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{alg} tampered"
            );
        }
    }

    #[test]
    fn rejects_wrong_key_kind() {
        let token = run("jwt-sign", json!({ "secret": "a" })).unwrap().text;
        let error = run(
            "jwt-decode",
            json!({ "token": token, "key": key("rsa.pub.pem") }),
        )
        .unwrap_err();
        assert!(error.to_string().contains("secret"));
        assert!(run("jwt-sign", json!({ "algorithm": "RS256", "secret": "a" })).is_err());
    }

    #[test]
    fn reports_expired() {
        let token = run(
            "jwt-sign",
            json!({ "secret": "k", "claims": { "exp": 1000, "iat": 900 } }),
        )
        .unwrap()
        .text;
        let out = run("jwt-decode", json!({ "token": token })).unwrap();
        assert_eq!(out.data["status"], "expired");
        assert_eq!(out.data["verified"], Value::Null);
    }

    fn sign(claims: Value) -> String {
        run(
            "jwt-sign",
            json!({ "secret": "k", "claims": claims, "no_iat": true }),
        )
        .unwrap()
        .text
    }

    fn unsigned(header: &str, payload: &str) -> String {
        format!(
            "{}.{}.",
            URL_SAFE_NO_PAD.encode(header),
            URL_SAFE_NO_PAD.encode(payload)
        )
    }

    #[test]
    fn time_claim_statuses() {
        let now = now_unix();
        let status = |claims: Value, leeway: i64| {
            run(
                "jwt-decode",
                json!({ "token": sign(claims), "leeway": leeway, "secret": "k" }),
            )
            .unwrap()
            .data
        };
        assert_eq!(
            status(json!({ "exp": 1_700_000_000 }), 86_400)["status"],
            "expired"
        );
        assert_eq!(
            status(
                json!({ "nbf": 4_102_444_800_i64, "exp": 4_102_444_900_i64 }),
                0
            )["status"],
            "not yet valid"
        );
        assert_eq!(status(json!({ "exp": now - 30 }), 0)["status"], "expired");
        assert_eq!(status(json!({ "exp": now - 30 }), 120)["status"], "active");
        assert_eq!(
            status(json!({ "nbf": now + 30, "exp": now + 600 }), 120)["status"],
            "active"
        );
        assert_eq!(status(json!({ "nbf": now - 10 }), 0)["status"], "no expiry");
        let data = status(json!({ "exp": 2_000_000_000, "iat": 1_000_000_000 }), 0);
        assert_eq!(data["times"]["exp"]["utc"], "2033-05-18T03:33:20Z");
        assert_eq!(data["times"]["iat"]["utc"], "2001-09-09T01:46:40Z");
        assert_eq!(data["verified"], true);
    }

    #[test]
    fn extreme_time_claims_do_not_overflow() {
        for exp in [i64::MIN, i64::MAX, -1, 0] {
            let data = run(
                "jwt-decode",
                json!({ "token": sign(json!({ "exp": exp })) }),
            )
            .unwrap()
            .data;
            let expected = if exp == i64::MAX { "active" } else { "expired" };
            assert_eq!(data["status"], expected, "{exp}");
        }
        let data = run(
            "jwt-decode",
            json!({ "token": sign(json!({ "exp": 1.7e9, "nbf": "soon" })) }),
        )
        .unwrap()
        .data;
        assert_eq!(data["times"]["exp"]["unix"], 1_700_000_000);
        assert!(data["times"].get("nbf").is_none());
        let data = run(
            "jwt-decode",
            json!({ "token": sign(json!({ "iat": 1e300 })), "leeway": 86_400 }),
        )
        .unwrap()
        .data;
        assert_eq!(data["times"]["iat"]["unix"], i64::MAX);
    }

    #[test]
    fn malformed_and_unsigned_tokens() {
        let error = run("jwt-decode", json!({ "token": "a.b.c.d.e" })).unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Unsupported>().is_some());
        let odd = unsigned(r#"{"alg":"XY999"}"#, "{}");
        let error = run("jwt-decode", json!({ "token": odd, "secret": "x" })).unwrap_err();
        assert!(
            error.downcast_ref::<crate::spec::Unsupported>().is_some(),
            "{error}"
        );
        for bad in ["a.b.c.d", "abcde", "!!!.e30.x", "e30.e30"] {
            let error = run("jwt-decode", json!({ "token": bad })).unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{bad}"
            );
        }
        let token = unsigned(r#"{"alg":"none"}"#, r#"{"sub":"Zoë"}"#);
        let out = run("jwt-decode", json!({ "token": format!("bearer {token}") })).unwrap();
        assert_eq!(out.data["algorithm"], "none");
        assert_eq!(out.data["payload"]["sub"], "Zoë");
        assert!(
            out.text
                .contains("Signature: not verified (pass `secret` or `key`)")
        );
        let error = run("jwt-decode", json!({ "token": token, "secret": "x" })).unwrap_err();
        assert!(error.to_string().contains("unsigned"));
        let raw = unsigned(r#"{"alg":"HS256"}"#, "not json");
        let out = run("jwt-decode", json!({ "token": raw })).unwrap();
        assert_eq!(out.data["payload"], "not json");
        let padded = format!(
            "{}=.{}==.sig",
            URL_SAFE_NO_PAD.encode(r#"{"alg":"HS256"}"#),
            URL_SAFE_NO_PAD.encode("{}")
        );
        assert!(run("jwt-decode", json!({ "token": padded })).is_ok());
    }

    #[test]
    fn sign_options() {
        let out = run(
            "jwt-sign",
            json!({ "secret": "k", "expires_in": "1h30m", "not_before": "30s", "issuer": "kimoyo", "audience": "api", "jti": true, "key_id": "k1" }),
        )
        .unwrap();
        let claims = &out.data["claims"];
        let iat = claims["iat"].as_i64().unwrap();
        assert_eq!(claims["exp"].as_i64().unwrap() - iat, 5_400);
        assert_eq!(claims["nbf"].as_i64().unwrap() - iat, 30);
        assert_eq!(claims["iss"], "kimoyo");
        assert_eq!(claims["aud"], "api");
        assert_eq!(claims["jti"].as_str().unwrap().len(), 36);
        assert_eq!(out.data["header"]["kid"], "k1");
        let out = run("jwt-sign", json!({ "secret": "k", "claims": { "iat": 5 } })).unwrap();
        assert_eq!(out.data["claims"]["iat"], 5);
        let base64 = run(
            "jwt-sign",
            json!({ "secret": "c2VjcmV0", "secret_base64": true, "no_iat": true }),
        )
        .unwrap()
        .text;
        let plain = run("jwt-sign", json!({ "secret": "secret", "no_iat": true }))
            .unwrap()
            .text;
        assert_eq!(base64, plain);
        for bad in [
            json!({ "secret": "k", "claims": [1] }),
            json!({ "secret": "k", "expires_in": "soon" }),
            json!({ "secret": "!!", "secret_base64": true }),
            json!({ "algorithm": "HS256" }),
            json!({ "algorithm": "ES256" }),
            json!({ "secret": "k", "key": key("rsa.pem") }),
        ] {
            let error = run("jwt-sign", bad.clone()).unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{bad}"
            );
        }
    }

    #[test]
    fn failed_verification_is_an_invalid_argument() {
        let hs = run("jwt-sign", json!({ "secret": "right", "no_iat": true }))
            .unwrap()
            .text;
        let error = run("jwt-decode", json!({ "token": hs, "secret": "wrong" })).unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
        let error = run(
            "jwt-decode",
            json!({ "token": hs, "secret": "!!", "secret_base64": true }),
        )
        .unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
        let mut parts: Vec<&str> = hs.split('.').collect();
        parts[2] = "not-a-signature";
        let error = run(
            "jwt-decode",
            json!({ "token": parts.join("."), "secret": "right" }),
        )
        .unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
        let rs = run(
            "jwt-sign",
            json!({ "algorithm": "RS256", "key": key("rsa.pem") }),
        )
        .unwrap()
        .text;
        for wrong in ["ec256.pub.pem", "ed.pub.pem", "rsa.pem"] {
            let error = run("jwt-decode", json!({ "token": rs, "key": key(wrong) })).unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{wrong}"
            );
        }
        let error = run("jwt-decode", json!({ "token": rs, "secret": "x" })).unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
        let out = run("jwt-decode", json!({ "token": rs })).unwrap();
        assert_eq!(out.data["verified"], Value::Null);
        let out = run(
            "jwt-decode",
            json!({ "token": rs, "key": key("rsa.pub.pem") }),
        )
        .unwrap();
        assert_eq!(out.data["verified"], true);
        assert!(out.text.contains("Signature: valid"));
    }
}
