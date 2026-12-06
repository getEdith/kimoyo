use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::sync::Arc;

use anyhow::{Context, Result, anyhow};
use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
use lopdf::{Document, EncryptionState, EncryptionVersion, Object, Permissions, dictionary};
use rand::RngCore;
use serde_json::json;

use super::common::{invalid, open_bytes, open_raw, pdf_target, to_bytes};
use super::render::open_pdf_bytes;
use crate::output::{self, Output};
use crate::spec::Args;

fn permissions(args: &Args) -> Permissions {
    let mut permissions = Permissions::all();
    if args.bool("no_print") {
        permissions.remove(Permissions::PRINTABLE | Permissions::PRINTABLE_IN_HIGH_QUALITY);
    }
    if args.bool("no_copy") {
        permissions.remove(Permissions::COPYABLE);
    }
    if args.bool("no_modify") {
        permissions.remove(Permissions::MODIFIABLE | Permissions::ASSEMBLABLE);
    }
    if args.bool("no_annotate") {
        permissions.remove(Permissions::ANNOTABLE | Permissions::FILLABLE);
    }
    permissions
}

fn random_password() -> String {
    let mut bytes = [0u8; 12];
    rand::rng().fill_bytes(&mut bytes);
    bytes.iter().fold(String::new(), |mut acc, b| {
        let _ = write!(acc, "{b:02x}");
        acc
    })
}

fn encrypt(
    doc: &mut Document,
    user: &str,
    owner: &str,
    permissions: Permissions,
) -> Result<Vec<u8>> {
    drop(doc.prune_objects());
    doc.compress();
    let fresh = doc;
    let mut key = [0u8; 32];
    rand::rng().fill_bytes(&mut key);
    let filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
    let state = EncryptionState::try_from(EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
        file_encryption_key: &key,
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: owner,
        user_password: user,
        permissions,
    })
    .map_err(|error| anyhow!("failed to set up encryption: {error}"))?;
    if fresh.trailer.get(b"ID").is_err() {
        let mut id = [0u8; 16];
        rand::rng().fill_bytes(&mut id);
        let id = Object::String(id.to_vec(), lopdf::StringFormat::Hexadecimal);
        fresh.trailer.set("ID", vec![id.clone(), id]);
    }
    "1.7".clone_into(&mut fresh.version);
    if let Ok(catalog) = fresh.catalog_mut() {
        catalog.set(
            "Extensions",
            dictionary! {
                "ADBE" => dictionary! {
                    "BaseVersion" => Object::Name(b"1.7".to_vec()),
                    "ExtensionLevel" => 8,
                },
            },
        );
    }
    fresh
        .encrypt(&state)
        .map_err(|error| anyhow!("failed to encrypt the PDF: {error}"))?;
    let mut bytes = Vec::new();
    fresh
        .save_to(&mut bytes)
        .context("failed to write the encrypted PDF")?;
    verify(&bytes, user, owner)?;
    Ok(bytes)
}

fn verify(bytes: &[u8], user: &str, owner: &str) -> Result<()> {
    for password in [user, owner] {
        let doc = lopdf::Document::load_mem_with_options(
            bytes,
            lopdf::LoadOptions::with_password(password),
        )
        .map_err(|error| anyhow!("the encrypted PDF did not reopen: {error}"))?;
        if doc.get_pages().is_empty() || doc.encryption_state.is_none() {
            return Err(anyhow!("the encrypted PDF did not reopen correctly"));
        }
        let pdf = open_pdf_bytes(bytes.to_vec(), Some(password), "the encrypted PDF")
            .map_err(|_| anyhow!("the encrypted PDF could not be rendered after encryption"))?;
        if pdf.pages().len() != doc.get_pages().len() {
            return Err(anyhow!("the encrypted PDF lost pages"));
        }
    }
    Ok(())
}

fn read(args: &Args) -> Result<Vec<u8>> {
    let input = args.path("input")?;
    fs::read(&input).with_context(|| format!("failed to read {}", input.display()))
}

pub fn protect(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let user = args.opt_str("user_password");
    let owner = args.opt_str("owner_password");
    let permissions = permissions(args);
    let restricted = permissions != Permissions::all();
    if user.is_none() && owner.is_none() && !restricted {
        return Err(invalid(
            "pass `user_password` (needed to open the file), restrictions like `no_copy`, or both",
        ));
    }
    let bytes = read(args)?;
    let mut doc = open_bytes(
        &bytes,
        args.opt_str("password"),
        &input.display().to_string(),
    )?;
    let generated = owner.is_none() && restricted;
    let owner_password = owner.map_or_else(
        || {
            if generated {
                random_password()
            } else {
                user.unwrap_or_default().to_owned()
            }
        },
        str::to_owned,
    );
    let user_password = user.unwrap_or_default();
    if !user_password.is_empty() && user_password == owner_password && restricted {
        return Err(invalid(
            "restrictions need an owner password that differs from the user password",
        ));
    }
    let encrypted = encrypt(&mut doc, user_password, &owner_password, permissions)?;
    let path = pdf_target(args, &input, "protected");
    output::write(&path, &encrypted)?;
    let mut data = json!({
        "encryption": "AES-256",
        "needs_password_to_open": !user_password.is_empty(),
        "print": permissions.contains(Permissions::PRINTABLE),
        "copy": permissions.contains(Permissions::COPYABLE),
        "modify": permissions.contains(Permissions::MODIFIABLE),
        "annotate": permissions.contains(Permissions::ANNOTABLE),
    });
    if generated {
        data["generated_owner_password"] = json!(owner_password);
    }
    Ok(Output::written(&[path], data))
}

pub fn unlock(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let bytes = read(args)?;
    let password = args.str("password")?;
    let check = open_raw(&bytes, Some(password), &input.display().to_string())?;
    if !check.trailer.has(b"Encrypt") && check.encryption_state.is_none() {
        return Err(invalid(format!(
            "{} is not password protected",
            input.display()
        )));
    }
    let mut doc = open_bytes(&bytes, Some(password), &input.display().to_string())?;
    let path = pdf_target(args, &input, "unlocked");
    let out = to_bytes(&mut doc)?;
    output::write(&path, &out)?;
    Ok(Output::written(
        &[path],
        json!({ "pages": doc.get_pages().len(), "encrypted": false }),
    ))
}

pub fn change_password(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let bytes = read(args)?;
    let label = input.display().to_string();
    let current = args.str("password")?;
    let raw = open_raw(&bytes, Some(current), &label)?;
    if !raw.trailer.has(b"Encrypt") && raw.encryption_state.is_none() {
        return Err(invalid(format!(
            "{label} is not password protected; use pdf-protect"
        )));
    }
    let old = raw
        .encryption_state
        .as_ref()
        .map_or_else(Permissions::all, |state| {
            state.permissions() & Permissions::all()
        });
    let mut doc = open_bytes(&bytes, Some(current), &label)?;
    let user = args.str("new_password")?;
    let owner = args.opt_str("new_owner_password").map_or_else(
        || {
            if old == Permissions::all() {
                user.to_owned()
            } else {
                random_password()
            }
        },
        str::to_owned,
    );
    let encrypted = encrypt(&mut doc, user, &owner, old)?;
    let path = pdf_target(args, &input, "repassworded");
    output::write(&path, &encrypted)?;
    let mut data =
        json!({ "encryption": "AES-256", "permissions_kept": old != Permissions::all() });
    if args.opt_str("new_owner_password").is_none() && old != Permissions::all() {
        data["generated_owner_password"] = json!(owner);
    }
    Ok(Output::written(&[path], data))
}
