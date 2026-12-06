use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use data_encoding::BASE64URL_NOPAD;
use ed25519_dalek::SigningKey;
use pkcs8::{EncodePrivateKey, EncodePublicKey, LineEnding};
use rsa::pkcs1::EncodeRsaPrivateKey as _;
use serde_json::{Value, json};
use ssh_key::private::{EcdsaKeypair, Ed25519Keypair, KeypairData, RsaKeypair};
use ssh_key::{HashAlg, PrivateKey};

use super::{invalid, random_bytes};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, out, short};
use crate::{aliases, examples, params};

const TYPES: &[&str] = &["ed25519", "ecdsa-p256", "rsa-2048", "rsa-3072", "rsa-4096"];

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "key-pair-generator",
            Category::Security,
            "Generate Ed25519, ECDSA P-256 or RSA key pairs as OpenSSH, PEM (PKCS#8 and SPKI) or JWK; private keys are written with owner-only permissions",
            params![
                choice("type", "Key algorithm and size", TYPES).default("ed25519"),
                choice("format", "Key file format", &["openssh", "pem", "jwk"]).default("openssh"),
                short("comment", "Comment stored in OpenSSH keys, such as an email address").len(1, 200).optional(),
                flag("print_private", "Print both keys instead of writing files (the private key is shown on screen)"),
                out("Private key file, or a folder; the public key goes next to it with .pub"),
            ],
            key_pair_generator,
        )
        .writes()
        .examples(examples![
            example("SSH key pair for a laptop", r##"{"comment":"ada@example.com","output":"{out}/id_ed25519"}"##)
                .expect("ssh-ed25519 AAAA"),
            example("ECDSA P-256 as PEM, printed", r##"{"type":"ecdsa-p256","format":"pem","print_private":true}"##)
                .expect("-----BEGIN PUBLIC KEY-----"),
            example("RSA key as JWK", r##"{"type":"rsa-2048","format":"jwk","print_private":true}"##)
                .expect(r#""kty": "RSA""#),
        ])
        .aliases(aliases![
            alias("ssh-key-generator", "Generate an SSH key pair in OpenSSH format").preset(&[("format", "openssh")]),
            alias("rsa-key-generator", "Generate an RSA key pair as PEM").preset(&[("type", "rsa-3072"), ("format", "pem")]),
            alias("ed25519-key-generator", "Generate an Ed25519 key pair").preset(&[("type", "ed25519")]),
        ]),
    ]
}

enum Secret {
    Ed25519(SigningKey),
    P256(p256::SecretKey),
    Rsa(Box<rsa::PrivateKey>),
}

fn generate(kind: &str) -> Result<Secret> {
    Ok(match kind {
        "ed25519" => {
            let bytes: [u8; 32] = random_bytes(32)?
                .try_into()
                .map_err(|_| anyhow!("random generator returned the wrong length"))?;
            Secret::Ed25519(SigningKey::from_bytes(&bytes))
        }
        "ecdsa-p256" => {
            let mut found = None;
            for _ in 0..64 {
                if let Ok(key) = p256::SecretKey::from_slice(&random_bytes(32)?) {
                    found = Some(key);
                    break;
                }
            }
            Secret::P256(found.context("could not draw a valid P-256 scalar")?)
        }
        other => {
            let bits = match other {
                "rsa-2048" => 2048,
                "rsa-3072" => 3072,
                "rsa-4096" => 4096,
                _ => return Err(invalid(format!("unknown key type `{other}`"))),
            };
            let key = rsa::PrivateKey::new(&mut getrandom::SysRng, bits)
                .map_err(|error| anyhow!("RSA key generation failed: {error}"))?;
            Secret::Rsa(Box::new(key))
        }
    })
}

fn ssh_private(secret: &Secret, comment: &str) -> Result<PrivateKey> {
    let data = match secret {
        Secret::Ed25519(key) => KeypairData::from(Ed25519Keypair::from(key)),
        Secret::P256(key) => KeypairData::from(EcdsaKeypair::NistP256 {
            public: key.public_key().into(),
            private: key.clone().into(),
        }),
        Secret::Rsa(key) => KeypairData::from(
            RsaKeypair::try_from(key.as_ref())
                .map_err(|error| anyhow!("RSA key conversion failed: {error}"))?,
        ),
    };
    PrivateKey::new(data, comment).map_err(|error| anyhow!("OpenSSH key encoding failed: {error}"))
}

fn pem(secret: &Secret) -> Result<(String, String)> {
    let failed = |error: &dyn std::fmt::Display| anyhow!("PEM encoding failed: {error}");
    Ok(match secret {
        Secret::Ed25519(key) => (
            key.to_pkcs8_pem(LineEnding::LF)
                .map_err(|e| failed(&e))?
                .to_string(),
            key.verifying_key()
                .to_public_key_pem(LineEnding::LF)
                .map_err(|e| failed(&e))?,
        ),
        Secret::P256(key) => (
            key.to_pkcs8_pem(LineEnding::LF)
                .map_err(|e| failed(&e))?
                .to_string(),
            key.public_key()
                .to_public_key_pem(LineEnding::LF)
                .map_err(|e| failed(&e))?,
        ),
        Secret::Rsa(key) => (
            key.to_pkcs8_pem(LineEnding::LF)
                .map_err(|e| failed(&e))?
                .to_string(),
            key.to_public_key()
                .to_public_key_pem(LineEnding::LF)
                .map_err(|e| failed(&e))?,
        ),
    })
}

fn b64(bytes: &[u8]) -> String {
    BASE64URL_NOPAD.encode(bytes)
}

fn jwk(secret: &Secret, kid: &str) -> Result<(Value, Value)> {
    Ok(match secret {
        Secret::Ed25519(key) => {
            let x = b64(key.verifying_key().as_bytes());
            (
                json!({ "kty": "OKP", "crv": "Ed25519", "x": x, "d": b64(&key.to_bytes()), "kid": kid }),
                json!({ "kty": "OKP", "crv": "Ed25519", "x": x, "kid": kid }),
            )
        }
        Secret::P256(key) => {
            let point = p256::Sec1Point::from(key.public_key());
            let x = b64(point.x().context("P-256 point has no x coordinate")?);
            let y = b64(point.y().context("P-256 point has no y coordinate")?);
            (
                json!({ "kty": "EC", "crv": "P-256", "x": x, "y": y, "d": b64(&key.to_bytes()), "kid": kid }),
                json!({ "kty": "EC", "crv": "P-256", "x": x, "y": y, "kid": kid }),
            )
        }
        Secret::Rsa(key) => {
            let der = key
                .to_pkcs1_der()
                .map_err(|error| anyhow!("RSA encoding failed: {error}"))?;
            let parts = rsa::pkcs1::RsaPrivateKeyRef::try_from(der.as_bytes())
                .map_err(|error| anyhow!("RSA decoding failed: {error}"))?;
            let n = b64(parts.modulus.as_bytes());
            let e = b64(parts.public_exponent.as_bytes());
            (
                json!({
                    "kty": "RSA",
                    "n": n,
                    "e": e,
                    "d": b64(parts.private_exponent.as_bytes()),
                    "p": b64(parts.prime1.as_bytes()),
                    "q": b64(parts.prime2.as_bytes()),
                    "dp": b64(parts.exponent1.as_bytes()),
                    "dq": b64(parts.exponent2.as_bytes()),
                    "qi": b64(parts.coefficient.as_bytes()),
                    "kid": kid,
                }),
                json!({ "kty": "RSA", "n": n, "e": e, "kid": kid }),
            )
        }
    })
}

fn public_sibling(private: &Path, format: &str) -> PathBuf {
    let text = private.display().to_string();
    match (format, private.extension()) {
        ("openssh", _) | (_, None) => PathBuf::from(format!("{text}.pub")),
        (_, Some(ext)) => private.with_extension(format!("pub.{}", ext.to_string_lossy())),
    }
}

fn key_paths(args: &Args, base: &str, format: &str) -> Result<(PathBuf, PathBuf)> {
    let suffix = match format {
        "pem" => ".pem",
        "jwk" => ".jwk.json",
        _ => "",
    };
    let raw = args.opt_str("output");
    let folder = match args.opt_path("output") {
        Some(path) if path.is_dir() || raw.is_some_and(|text| text.ends_with('/')) => path,
        Some(path) => {
            let public = public_sibling(&path, format);
            for existing in [&path, &public] {
                if existing.exists() {
                    return Err(invalid(format!(
                        "refusing to overwrite {}; pick another output path",
                        existing.display()
                    )));
                }
            }
            return Ok((path, public));
        }
        None => PathBuf::new(),
    };
    for index in 1..10_000 {
        let name = if index == 1 {
            format!("{base}{suffix}")
        } else {
            format!("{base}-{index}{suffix}")
        };
        let private = folder.join(name);
        let public = public_sibling(&private, format);
        if !private.exists() && !public.exists() {
            return Ok((private, public));
        }
    }
    Err(anyhow!("could not find a free file name for the key"))
}

fn create(path: &Path, private: bool) -> Result<fs::File> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let mut options = OpenOptions::new();
    let _ = options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        let _ = options.mode(if private { 0o600 } else { 0o644 });
    }
    #[cfg(not(unix))]
    let _ = private;
    options.open(path).map_err(|error| {
        if error.kind() == io::ErrorKind::AlreadyExists {
            invalid(format!("refusing to overwrite {}", path.display()))
        } else {
            anyhow!("failed to create {}: {error}", path.display())
        }
    })
}

fn write_key(path: &Path, text: &str, private: bool) -> Result<()> {
    let mut file = create(path, private)?;
    file.write_all(text.as_bytes())
        .and_then(|()| file.sync_all())
        .with_context(|| format!("failed to write {}", path.display()))
}

fn key_pair_generator(args: &Args) -> Result<Output> {
    let kind = args.str("type")?;
    let format = args.str("format")?;
    let comment = args.opt_str("comment").unwrap_or("");
    let secret = generate(kind)?;
    let ssh = ssh_private(&secret, comment)?;
    let fingerprint = ssh.fingerprint(HashAlg::Sha256).to_string();
    let (private_text, public_text, public_value) = match format {
        "openssh" => {
            let private = ssh
                .to_openssh(ssh_key::LineEnding::LF)
                .map_err(|error| anyhow!("OpenSSH encoding failed: {error}"))?
                .to_string();
            let public = ssh
                .public_key()
                .to_openssh()
                .map_err(|error| anyhow!("OpenSSH encoding failed: {error}"))?;
            let value = Value::String(public.clone());
            (private, format!("{public}\n"), value)
        }
        "pem" => {
            let (private, public) = pem(&secret)?;
            let value = Value::String(public.clone());
            (private, public, value)
        }
        _ => {
            let kid = fingerprint.trim_start_matches("SHA256:").to_owned();
            let (private, public) = jwk(&secret, &kid)?;
            (
                format!("{}\n", serde_json::to_string_pretty(&private)?),
                format!("{}\n", serde_json::to_string_pretty(&public)?),
                public,
            )
        }
    };
    let details = json!({
        "type": kind,
        "format": format,
        "fingerprint": fingerprint,
        "public_key": public_value,
    });
    if args.bool("print_private") {
        let mut data = details;
        if let Some(map) = data.as_object_mut() {
            drop(map.insert(
                "private_key".to_owned(),
                if format == "jwk" {
                    serde_json::from_str(&private_text)?
                } else {
                    Value::String(private_text.clone())
                },
            ));
        }
        return Ok(Output::with(
            format!("{private_text}\n{public_text}{fingerprint}"),
            data,
        ));
    }
    let base = match kind {
        "ed25519" => "id_ed25519",
        "ecdsa-p256" => "id_ecdsa",
        _ => "id_rsa",
    };
    let (private_path, public_path) = key_paths(args, base, format)?;
    write_key(&private_path, &private_text, true)?;
    write_key(&public_path, &public_text, false)?;
    let mut output = Output::written(
        &[private_path.clone(), public_path],
        json!({ "type": kind, "format": format, "fingerprint": fingerprint }),
    );
    if let Some(map) = output.data.as_object_mut() {
        drop(map.insert("public_key".to_owned(), public_value.clone()));
        drop(map.insert(
            "private_key_path".to_owned(),
            Value::String(private_path.display().to_string()),
        ));
    }
    if let Value::String(text) = public_value {
        output.text.push_str(&format!("\n{}", text.trim_end()));
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use pkcs8::{DecodePrivateKey as _, DecodePublicKey as _};

    use super::*;
    use crate::spec::validate;

    fn run(value: Value) -> Result<Output> {
        let tool = tools().into_iter().next().unwrap();
        let map = value.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn writes_openssh_keys_with_private_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let folder = format!("{}/", dir.path().display());
        let output = run(json!({ "comment": "me@example.com", "output": folder })).unwrap();
        let private = dir.path().join("id_ed25519");
        let public = dir.path().join("id_ed25519.pub");
        let parsed = PrivateKey::from_openssh(fs::read_to_string(&private).unwrap()).unwrap();
        assert_eq!(parsed.comment().as_str_lossy(), "me@example.com");
        let public_text = fs::read_to_string(&public).unwrap();
        assert!(public_text.starts_with("ssh-ed25519 AAAA"));
        assert!(public_text.trim_end().ends_with("me@example.com"));
        assert_eq!(
            output.data["fingerprint"].as_str().unwrap(),
            parsed.fingerprint(HashAlg::Sha256).to_string()
        );
        assert!(!output.text.contains("PRIVATE KEY"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(
                fs::metadata(&private).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        run(json!({ "output": folder })).unwrap();
        assert!(dir.path().join("id_ed25519-2").exists());
        let explicit = dir.path().join("id_ed25519");
        let error = run(json!({ "output": explicit.display().to_string() })).unwrap_err();
        assert!(error.to_string().contains("refusing to overwrite"));
    }

    #[test]
    fn pem_and_jwk_round_trip() {
        let output =
            run(json!({ "type": "ecdsa-p256", "format": "pem", "print_private": true })).unwrap();
        let private = output.data["private_key"].as_str().unwrap();
        let public = output.data["public_key"].as_str().unwrap();
        let secret = p256::SecretKey::from_pkcs8_pem(private).unwrap();
        assert_eq!(
            p256::PublicKey::from_public_key_pem(public).unwrap(),
            secret.public_key()
        );
        let output =
            run(json!({ "type": "ed25519", "format": "pem", "print_private": true })).unwrap();
        let signing =
            SigningKey::from_pkcs8_pem(output.data["private_key"].as_str().unwrap()).unwrap();
        let verifying = ed25519_dalek::VerifyingKey::from_public_key_pem(
            output.data["public_key"].as_str().unwrap(),
        )
        .unwrap();
        assert_eq!(signing.verifying_key(), verifying);
        let output =
            run(json!({ "type": "ed25519", "format": "jwk", "print_private": true })).unwrap();
        let jwk = &output.data["private_key"];
        assert_eq!(jwk["crv"], "Ed25519");
        assert_eq!(
            BASE64URL_NOPAD
                .decode(jwk["d"].as_str().unwrap().as_bytes())
                .unwrap()
                .len(),
            32
        );
        assert!(output.data["public_key"].get("d").is_none());
    }

    #[test]
    fn rsa_keys() {
        let output =
            run(json!({ "type": "rsa-2048", "format": "jwk", "print_private": true })).unwrap();
        let jwk = &output.data["private_key"];
        assert_eq!(jwk["e"], "AQAB");
        assert_eq!(
            BASE64URL_NOPAD
                .decode(jwk["n"].as_str().unwrap().as_bytes())
                .unwrap()
                .len(),
            256
        );
        let output =
            run(json!({ "type": "rsa-2048", "format": "pem", "print_private": true })).unwrap();
        let key =
            rsa::PrivateKey::from_pkcs8_pem(output.data["private_key"].as_str().unwrap()).unwrap();
        assert_eq!(rsa::traits::PublicKeyParts::size(&key), 256);
        let output = run(json!({ "type": "rsa-2048", "print_private": true })).unwrap();
        assert!(
            output.data["public_key"]
                .as_str()
                .unwrap()
                .starts_with("ssh-rsa AAAA")
        );
    }
}
