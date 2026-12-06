use std::fs;
use std::time::SystemTime;

use anyhow::{Context, Result};
use data_encoding::HEXUPPER;
use pkcs8::DecodePublicKey as _;
use rsa::traits::PublicKeyParts as _;
use serde_json::{Value, json};
use sha2::Digest as _;
use x509_cert::Certificate;
use x509_cert::der::asn1::ObjectIdentifier;
use x509_cert::der::oid::db::DB;
use x509_cert::der::{Decode as _, DecodePem as _, Encode as _};
use x509_cert::ext::pkix::name::GeneralName;
use x509_cert::ext::pkix::{BasicConstraints, ExtendedKeyUsage, KeyUsage, SubjectAltName};
use x509_cert::ext::{Extension, Extensions};
use x509_cert::request::{CertReq, ExtensionReq};
use x509_cert::spki::SubjectPublicKeyInfoOwned;

use super::unsupported;
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, file};
use crate::{aliases, examples, params};

const MAX_BYTES: u64 = 4 * 1024 * 1024;
const EXTENSION_REQUEST: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.14");
const RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.1");
const EC: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.2.1");
const ED25519: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.3.101.112");
const ED448: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.3.101.113");

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "certificate-inspector",
            Category::Security,
            "Decode X.509 certificates, chains and certificate signing requests (PEM or DER): subject, issuer, validity, names, key, extensions and fingerprints",
            params![file("input", "Certificate, chain or CSR file in PEM or DER form").pos()],
            certificate_inspector,
        )
        .examples(examples![
            example("Inspect a server certificate", r##"{"input":"{cert}"}"##)
                .expect("DNS:www.kimoyo.test"),
        ])
        .aliases(aliases![
            alias("x509-decoder", "Decode an X.509 certificate"),
            alias("ssl-certificate-decoder", "Read the details of an SSL or TLS certificate"),
            alias("csr-decoder", "Decode a certificate signing request"),
        ]),
    ]
}

fn oid_name(oid: &ObjectIdentifier) -> String {
    DB.by_oid(oid)
        .map_or_else(|| oid.to_string(), str::to_owned)
}

fn fingerprint(digest: &[u8]) -> String {
    HEXUPPER
        .encode(digest)
        .as_bytes()
        .chunks(2)
        .map(|pair| String::from_utf8_lossy(pair).into_owned())
        .collect::<Vec<_>>()
        .join(":")
}

fn key_info(spki: &SubjectPublicKeyInfoOwned) -> Value {
    let algorithm = spki.algorithm.oid;
    if algorithm == RSA {
        let bits = spki
            .to_der()
            .ok()
            .and_then(|der| rsa::PublicKey::from_public_key_der(&der).ok())
            .map(|key| key.size() * 8);
        return json!({ "algorithm": "RSA", "bits": bits });
    }
    if algorithm == EC {
        let curve = spki
            .algorithm
            .parameters
            .as_ref()
            .and_then(|any| any.decode_as::<ObjectIdentifier>().ok())
            .map(|oid| oid_name(&oid));
        let bits = match curve.as_deref() {
            Some("secp256r1" | "prime256v1") => Some(256),
            Some("secp384r1") => Some(384),
            Some("secp521r1") => Some(521),
            _ => None,
        };
        return json!({ "algorithm": "EC", "curve": curve, "bits": bits });
    }
    if algorithm == ED25519 {
        return json!({ "algorithm": "Ed25519", "bits": 256 });
    }
    if algorithm == ED448 {
        return json!({ "algorithm": "Ed448", "bits": 456 });
    }
    json!({ "algorithm": oid_name(&algorithm), "bits": Value::Null })
}

fn key_text(key: &Value) -> String {
    let algorithm = key["algorithm"].as_str().unwrap_or("unknown");
    match (key["curve"].as_str(), key["bits"].as_u64()) {
        (Some(curve), _) => format!("{algorithm} {curve}"),
        (None, Some(bits)) => format!("{algorithm} {bits} bits"),
        (None, None) => algorithm.to_owned(),
    }
}

fn general_name(name: &GeneralName) -> String {
    match name {
        GeneralName::DnsName(value) => format!("DNS:{value}"),
        GeneralName::Rfc822Name(value) => format!("email:{value}"),
        GeneralName::UniformResourceIdentifier(value) => format!("URI:{value}"),
        GeneralName::IpAddress(value) => {
            let bytes = value.as_bytes();
            let address = <[u8; 4]>::try_from(bytes)
                .map(|octets| std::net::IpAddr::from(octets).to_string())
                .or_else(|_| {
                    <[u8; 16]>::try_from(bytes)
                        .map(|octets| std::net::IpAddr::from(octets).to_string())
                })
                .unwrap_or_else(|_| HEXUPPER.encode(bytes));
            format!("IP:{address}")
        }
        GeneralName::DirectoryName(value) => format!("DirName:{value}"),
        GeneralName::RegisteredId(value) => format!("RID:{value}"),
        GeneralName::OtherName(value) => format!("othername:{}", value.type_id),
        GeneralName::EdiPartyName(_) => "EdiPartyName".to_owned(),
    }
}

fn extensions_json(extensions: &[Extension]) -> (Value, Vec<String>) {
    let mut names = Vec::new();
    let mut usage = Vec::new();
    let mut extended = Vec::new();
    let mut ca = Value::Null;
    let mut path_len = Value::Null;
    let mut listed = Vec::new();
    for extension in extensions {
        let bytes = extension.extn_value.as_bytes();
        listed.push(json!({
            "name": oid_name(&extension.extn_id),
            "oid": extension.extn_id.to_string(),
            "critical": extension.critical,
        }));
        if extension.extn_id == x509_cert::der::oid::db::rfc5280::ID_CE_SUBJECT_ALT_NAME {
            if let Ok(san) = SubjectAltName::from_der(bytes) {
                names.extend(san.0.iter().map(general_name));
            }
        } else if extension.extn_id == x509_cert::der::oid::db::rfc5280::ID_CE_KEY_USAGE {
            if let Ok(flags) = KeyUsage::from_der(bytes) {
                usage.extend(flags.0.into_iter().map(|flag| format!("{flag:?}")));
            }
        } else if extension.extn_id == x509_cert::der::oid::db::rfc5280::ID_CE_EXT_KEY_USAGE {
            if let Ok(purposes) = ExtendedKeyUsage::from_der(bytes) {
                extended.extend(purposes.0.iter().map(oid_name));
            }
        } else if extension.extn_id == x509_cert::der::oid::db::rfc5280::ID_CE_BASIC_CONSTRAINTS {
            if let Ok(constraints) = BasicConstraints::from_der(bytes) {
                ca = json!(constraints.ca);
                path_len = json!(constraints.path_len_constraint);
            }
        }
    }
    let mut lines = Vec::new();
    if !names.is_empty() {
        lines.push(format!("names:       {}", names.join(", ")));
    }
    if !usage.is_empty() {
        lines.push(format!("key usage:   {}", usage.join(", ")));
    }
    if !extended.is_empty() {
        lines.push(format!("ext usage:   {}", extended.join(", ")));
    }
    if let Some(is_ca) = ca.as_bool() {
        lines.push(format!("CA:          {}", if is_ca { "yes" } else { "no" }));
    }
    (
        json!({
            "subject_alt_names": names,
            "key_usage": usage,
            "extended_key_usage": extended,
            "ca": ca,
            "path_len": path_len,
            "extensions": listed,
        }),
        lines,
    )
}

fn merge(target: &mut Value, extra: Value) {
    if let (Some(target), Value::Object(extra)) = (target.as_object_mut(), extra) {
        for (key, value) in extra {
            drop(target.insert(key, value));
        }
    }
}

fn describe_certificate(cert: &Certificate, now: SystemTime) -> Result<(Value, Vec<String>)> {
    let der = cert
        .to_der()
        .context("failed to re-encode the certificate")?;
    let tbs = cert.tbs_certificate();
    let validity = tbs.validity();
    let not_before = validity.not_before.to_system_time();
    let not_after = validity.not_after.to_system_time();
    let expired = now > not_after;
    let pending = now < not_before;
    let days_left = match not_after.duration_since(now) {
        Ok(left) => (left.as_secs() / 86_400) as i64,
        Err(past) => -((past.duration().as_secs() / 86_400) as i64),
    };
    let subject = tbs.subject().to_string();
    let issuer = tbs.issuer().to_string();
    let key = key_info(tbs.subject_public_key_info());
    let sha256 = fingerprint(&sha2::Sha256::digest(&der));
    let sha1 = fingerprint(&sha1::Sha1::digest(&der));
    let status = if expired {
        "EXPIRED"
    } else if pending {
        "not yet valid"
    } else {
        "valid"
    };
    let mut lines = vec![
        format!("subject:     {subject}"),
        format!("issuer:      {issuer}"),
        format!(
            "valid:       {} to {} ({status}, {days_left} days left)",
            validity.not_before, validity.not_after
        ),
        format!("key:         {}", key_text(&key)),
        format!("signature:   {}", oid_name(&cert.signature_algorithm().oid)),
        format!(
            "serial:      {}",
            HEXUPPER.encode(tbs.serial_number().as_bytes())
        ),
    ];
    let (extensions, extension_lines) =
        extensions_json(tbs.extensions().map_or(&[][..], Vec::as_slice));
    lines.extend(extension_lines);
    lines.push(format!("sha256:      {sha256}"));
    let mut data = json!({
        "kind": "certificate",
        "subject": subject,
        "issuer": issuer,
        "self_signed": tbs.subject() == tbs.issuer(),
        "version": format!("{:?}", tbs.version()),
        "serial": HEXUPPER.encode(tbs.serial_number().as_bytes()),
        "not_before": validity.not_before.to_string(),
        "not_after": validity.not_after.to_string(),
        "expired": expired,
        "not_yet_valid": pending,
        "days_left": days_left,
        "public_key": key,
        "signature_algorithm": oid_name(&cert.signature_algorithm().oid),
        "sha256_fingerprint": sha256,
        "sha1_fingerprint": sha1,
    });
    merge(&mut data, extensions);
    Ok((data, lines))
}

fn describe_request(request: &CertReq) -> (Value, Vec<String>) {
    let subject = request.info.subject.to_string();
    let key = key_info(&request.info.public_key);
    let mut requested: Extensions = Vec::new();
    for attribute in request.info.attributes.iter() {
        if attribute.oid != EXTENSION_REQUEST {
            continue;
        }
        for value in attribute.values.iter() {
            if let Ok(found) = value.decode_as::<ExtensionReq>() {
                requested.extend(found.0);
            }
        }
    }
    let mut lines = vec![
        format!("subject:     {subject}"),
        format!("key:         {}", key_text(&key)),
        format!("signature:   {}", oid_name(&request.algorithm.oid)),
    ];
    let (extensions, extension_lines) = extensions_json(&requested);
    lines.extend(extension_lines);
    let mut data = json!({
        "kind": "certificate signing request",
        "subject": subject,
        "public_key": key,
        "signature_algorithm": oid_name(&request.algorithm.oid),
    });
    merge(&mut data, extensions);
    (data, lines)
}

enum Parsed {
    Certificates(Vec<Certificate>),
    Request(Box<CertReq>),
}

fn parse(bytes: &[u8]) -> Result<Parsed> {
    let text = std::str::from_utf8(bytes).ok();
    if let Some(text) = text.filter(|text| text.contains("-----BEGIN ")) {
        if text.contains("-----BEGIN CERTIFICATE-----") {
            let start = text.find("-----BEGIN CERTIFICATE-----").unwrap_or(0);
            let chain = Certificate::load_pem_chain(text.get(start..).unwrap_or(text).as_bytes())
                .map_err(|error| {
                unsupported(format!("the PEM certificate is malformed: {error}"))
            })?;
            if chain.is_empty() {
                return Err(unsupported("the file holds no certificates"));
            }
            return Ok(Parsed::Certificates(chain));
        }
        if let Some(start) = text
            .find("-----BEGIN CERTIFICATE REQUEST-----")
            .or_else(|| text.find("-----BEGIN NEW CERTIFICATE REQUEST-----"))
        {
            let pem = text
                .get(start..)
                .unwrap_or(text)
                .replace("NEW CERTIFICATE", "CERTIFICATE");
            let request = CertReq::from_pem(pem.as_bytes())
                .map_err(|error| unsupported(format!("the PEM request is malformed: {error}")))?;
            return Ok(Parsed::Request(Box::new(request)));
        }
        return Err(unsupported(
            "the PEM file holds no CERTIFICATE or CERTIFICATE REQUEST block (private keys are not inspected)",
        ));
    }
    if let Ok(cert) = Certificate::from_der(bytes) {
        return Ok(Parsed::Certificates(vec![cert]));
    }
    if let Ok(request) = CertReq::from_der(bytes) {
        return Ok(Parsed::Request(Box::new(request)));
    }
    Err(unsupported(
        "not an X.509 certificate or certificate signing request in PEM or DER form",
    ))
}

fn certificate_inspector(args: &Args) -> Result<Output> {
    let path = args.path("input")?;
    let size = fs::metadata(&path)
        .with_context(|| format!("failed to read {}", path.display()))?
        .len();
    if size > MAX_BYTES {
        return Err(unsupported(format!(
            "{} is {size} bytes; certificates and requests are far smaller than 4 MiB",
            path.display()
        )));
    }
    let bytes = fs::read(&path).with_context(|| format!("failed to read {}", path.display()))?;
    match parse(&bytes)? {
        Parsed::Request(request) => {
            let (data, lines) = describe_request(&request);
            Ok(Output::with(
                format!("certificate signing request\n{}", lines.join("\n")),
                data,
            ))
        }
        Parsed::Certificates(chain) => {
            let now = SystemTime::now();
            let mut items = Vec::with_capacity(chain.len());
            let mut blocks = Vec::with_capacity(chain.len());
            for (index, cert) in chain.iter().enumerate() {
                let (data, lines) = describe_certificate(cert, now)?;
                let heading = if chain.len() == 1 {
                    "certificate".to_owned()
                } else {
                    format!("certificate {} of {}", index + 1, chain.len())
                };
                blocks.push(format!("{heading}\n{}", lines.join("\n")));
                items.push(data);
            }
            Ok(Output::with(
                blocks.join("\n\n"),
                json!({ "count": items.len(), "certificates": items }),
            ))
        }
    }
}

#[cfg(test)]
pub mod tests {
    use serde_json::Value;

    use super::*;
    use crate::spec::validate;

    pub const SERVER_PEM: &str = "-----BEGIN CERTIFICATE-----
MIIB/zCCAaSgAwIBAgIUfT3rLxczlhVdr56UktngWW4WQOEwCgYIKoZIzj0EAwIw
OTELMAkGA1UEBhMCSU4xFDASBgNVBAoMC0tpbW95byBUZXN0MRQwEgYDVQQDDAtr
aW1veW8udGVzdDAgFw0yNjEyMDYxMTM3NDhaGA8yMTI2MTExMjExMzc0OFowOTEL
MAkGA1UEBhMCSU4xFDASBgNVBAoMC0tpbW95byBUZXN0MRQwEgYDVQQDDAtraW1v
eW8udGVzdDBZMBMGByqGSM49AgEGCCqGSM49AwEHA0IABJipjHw5sR1bvsFAllzj
6LHnase1nQfsC9I5amO6rEUvnxrNC0ZZMGBEoYnjFTUhI1UqOUS3KvKtQk5AlL+5
f0ujgYcwgYQwHQYDVR0OBBYEFHpX1XVFZkuyrW6BkDETWSh2PdtoMA8GA1UdEwEB
/wQFMAMBAf8wLQYDVR0RBCYwJIILa2ltb3lvLnRlc3SCD3d3dy5raW1veW8udGVz
dIcEfwAAATATBgNVHSUEDDAKBggrBgEFBQcDATAOBgNVHQ8BAf8EBAMCB4AwCgYI
KoZIzj0EAwIDSQAwRgIhAOWgthqKWt4ab5K31V3zPmX1g9jK+r9319qTXRnUsSq5
AiEAzq7qmYFPUavZ17MzeD8qbliZGlktx9zpcJOe2NPuEkU=
-----END CERTIFICATE-----
";

    const EXPIRED_RSA_PEM: &str = "-----BEGIN CERTIFICATE-----
MIIC7DCCAdSgAwIBAgIUSR1sXhg3Ccsn/BHERJBvkV6WMyowDQYJKoZIhvcNAQEL
BQAwFjEUMBIGA1UEAwwLb2xkLmV4YW1wbGUwHhcNMjAwMTAxMDAwMDAwWhcNMjEw
MTAxMDAwMDAwWjAWMRQwEgYDVQQDDAtvbGQuZXhhbXBsZTCCASIwDQYJKoZIhvcN
AQEBBQADggEPADCCAQoCggEBALhQbJPaAU2vAViQFQd/GkrDShJhI50pUiuWEisF
/drBprb6ZBep9LtWIb7FdKy1gMR0jRsbAWm6giR+86D76Tf+GGUbi46T4uCuER3R
T3TiidOhLryLb76n3vJwCLgSRrXHQKRKQv/Lo7z2P6sOXfxhHVy4KfHDFOHE43zN
blvHEImsdhSkO4Y4rtBSSoSCwcIyTvkdwTdCbrYUFotsitZIdWmsAHIin8i1GgWw
WLv32rxpuFelM/BhCoH3xfOyVyg+m3LaKyThvdmG+FZVMKHA5yVtKvanKdRve5qI
q4IITjtAXtUarrHKv3mwN6dswqc9UTEahKvjEK2Ownr83Y8CAwEAAaMyMDAwHQYD
VR0OBBYEFJ2M4z3poay+ikwuaGAzBlsbrv7iMA8GA1UdEwEB/wQFMAMBAf8wDQYJ
KoZIhvcNAQELBQADggEBAFZy0RJ7oX9NR9wQk39I4EPSaZqIcfO41Lpr5p3noqn7
8DqfowRZzK9huInYA5YtNp5GxhgYkLF2g3uWkvOyvKspAibSEUD1zVo3IIY7Bm/J
Fky1imPzmMHYbEYm//d2hlj/E/jsRHHPCbkK3C97MWOaapd/k4G487Mn7b3R+lyO
G+GM4FrCtSuR9S8jAiJiEpF3D0jvykg2uGD3fkNnL9q7ZtpTmwtjZtvcR0BHjuEP
nbbPRudnHJBvXzmPwOtH1VvDF87wP/qP/pmNjKXD1M4zXl6R8NtNA5H0LNeFc2Vp
ZDgEO2KtjqhIQZ9/iscqSsDlOUde8nHE3wPxBo+BgaU=
-----END CERTIFICATE-----
";

    const REQUEST_PEM: &str = "-----BEGIN CERTIFICATE REQUEST-----
MIIBGDCBvwIBADAwMRgwFgYDVQQDDA9hcGkua2ltb3lvLnRlc3QxFDASBgNVBAoM
C0tpbW95byBUZXN0MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEmKmMfDmxHVu+
wUCWXOPosedqx7WdB+wL0jlqY7qsRS+fGs0LRlkwYEShieMVNSEjVSo5RLcq8q1C
TkCUv7l/S6AtMCsGCSqGSIb3DQEJDjEeMBwwGgYDVR0RBBMwEYIPYXBpLmtpbW95
by50ZXN0MAoGCCqGSM49BAMCA0gAMEUCIGM/QyoYujRyZGkqZcsE7YOx75F2GWXy
a81mtjYoK28GAiEAwMfrSFQIWa5y17vp5uF65curhXKZ7g4YAX3bqhFAtLs=
-----END CERTIFICATE REQUEST-----
";

    fn inspect(bytes: &[u8]) -> Result<Output> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("input.pem");
        fs::write(&path, bytes).unwrap();
        let tool = tools().into_iter().next().unwrap();
        let map = json!({ "input": path.display().to_string() })
            .as_object()
            .cloned()
            .unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn reads_an_ec_server_certificate() {
        let output = inspect(SERVER_PEM.as_bytes()).unwrap();
        assert_eq!(output.data["count"], 1);
        assert!(output.data.get("subject").is_none());
        let data: &Value = &output.data["certificates"][0];
        assert_eq!(data["kind"], "certificate");
        assert_eq!(data["subject"], "CN=kimoyo.test,O=Kimoyo Test,C=IN");
        assert_eq!(data["self_signed"], true);
        assert_eq!(data["serial"], "7D3DEB2F173396155DAF9E9492D9E0596E1640E1");
        assert_eq!(data["expired"], false);
        assert_eq!(data["public_key"]["algorithm"], "EC");
        assert_eq!(data["public_key"]["bits"], 256);
        assert_eq!(
            data["subject_alt_names"],
            json!(["DNS:kimoyo.test", "DNS:www.kimoyo.test", "IP:127.0.0.1"])
        );
        assert_eq!(data["key_usage"], json!(["DigitalSignature"]));
        assert_eq!(data["ca"], true);
        assert_eq!(
            data["sha256_fingerprint"],
            "DB:AD:76:E9:19:D6:EC:F1:9B:C8:4A:2D:72:EC:48:33:91:DA:2C:C5:1E:51:17:2F:56:AE:70:2F:5F:E3:E8:27"
        );
        assert!(output.text.contains("signature:   ecdsa-with-SHA256"));
    }

    #[test]
    fn reads_der_chains_expired_and_requests() {
        let pem = x509_cert::der::pem::decode_vec(EXPIRED_RSA_PEM.as_bytes())
            .unwrap()
            .1;
        let output = inspect(&pem).unwrap();
        let first = &output.data["certificates"][0];
        assert_eq!(first["expired"], true);
        assert!(first["days_left"].as_i64().unwrap() < -1000);
        assert_eq!(first["public_key"]["bits"], 2048);
        assert!(output.text.contains("EXPIRED"));
        let chain = format!("leaf\n{SERVER_PEM}\n{EXPIRED_RSA_PEM}");
        let output = inspect(chain.as_bytes()).unwrap();
        assert_eq!(output.data["count"], 2);
        assert_eq!(output.data["certificates"][1]["subject"], "CN=old.example");
        assert!(output.text.contains("certificate 2 of 2"));
        let output = inspect(REQUEST_PEM.as_bytes()).unwrap();
        assert_eq!(output.data["kind"], "certificate signing request");
        assert_eq!(output.data["subject"], "O=Kimoyo Test,CN=api.kimoyo.test");
        assert_eq!(
            output.data["subject_alt_names"],
            json!(["DNS:api.kimoyo.test"])
        );
    }

    #[test]
    fn rejects_garbage_keys_and_truncation() {
        for bad in [
            &b"hello"[..],
            b"-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----\n",
            &SERVER_PEM.as_bytes()[..300],
            b"",
        ] {
            let error = inspect(bad).unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Unsupported>().is_some(),
                "{error:#}"
            );
        }
    }
}
