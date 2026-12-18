use std::fs::{self, File};
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::json;

use super::invalid;
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, file, out};
use crate::tools::security::vault::{self, DECRYPT_PASSWORD, ENCRYPT_PASSWORD, SCHEME};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "encrypt-file",
            Category::Files,
            "Encrypt a file with a password using AES-256-GCM and Argon2id, streaming in chunks",
            params![
                file("input", "File to encrypt").pos().streamed(),
                ENCRYPT_PASSWORD,
                out("Encrypted file to write (default: the input name plus .enc)"),
            ],
            encrypt_file,
        )
        .writes()
        .examples(examples![
            example("Encrypt a file", r##"{"input":"{txt}","password":"correct-horse","output":"{out}/notes.txt.enc"}"##)
                .expect("scheme: AES-256-GCM"),
        ])
        .aliases(aliases![
            alias("file-encryption", "Password-protect a file"),
            alias("aes-file-encrypt", "Encrypt a file with AES-256"),
        ]),
        Tool::new(
            "decrypt-file",
            Category::Files,
            "Decrypt a file made by encrypt-file; a wrong password is reported and nothing is written",
            params![
                file("input", "Encrypted file").pos().streamed(),
                DECRYPT_PASSWORD,
                out("Decrypted file to write (default: the input name without .enc)"),
            ],
            decrypt_file,
        )
        .writes()
        .examples(examples![
            example("Decrypt a file", r##"{"input":"{enc}","password":"correct-horse","output":"{out}/notes.txt"}"##)
                .expect("plaintext_bytes: 137"),
        ])
        .aliases(aliases![
            alias("file-decryption", "Open a password-protected file"),
            alias("aes-file-decrypt", "Decrypt an AES-256 encrypted file"),
        ]),
    ]
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

static STAGED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn staging(target: &Path) -> PathBuf {
    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let serial = STAGED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    target.with_file_name(format!(
        ".{name}.kimoyo-{}-{serial}.part",
        std::process::id()
    ))
}

pub fn transform(
    input: &Path,
    target: &Path,
    run: impl FnOnce(BufReader<File>, &mut BufWriter<File>) -> Result<u64>,
) -> Result<u64> {
    if same_file(input, target) {
        return Err(invalid("`output` must not be the input file"));
    }
    if let Some(parent) = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let reader = BufReader::new(
        File::open(input).with_context(|| format!("failed to open {}", input.display()))?,
    );
    let temporary = staging(target);
    let mut writer = BufWriter::new(
        File::create(&temporary)
            .with_context(|| format!("failed to create {}", temporary.display()))?,
    );
    let result = run(reader, &mut writer).and_then(|count| {
        writer
            .into_inner()
            .map_err(|error| {
                anyhow::anyhow!("failed to write {}: {}", temporary.display(), error.error())
            })?
            .sync_all()
            .with_context(|| format!("failed to write {}", temporary.display()))?;
        Ok(count)
    });
    match result {
        Ok(count) => {
            fs::rename(&temporary, target)
                .with_context(|| format!("failed to move the result to {}", target.display()))?;
            Ok(count)
        }
        Err(error) => {
            let _ = fs::remove_file(&temporary);
            Err(error)
        }
    }
}

fn encrypt_file(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let password = vault::password(args)?;
    let ext = input.extension().map_or_else(
        || "enc".to_owned(),
        |ext| format!("{}.enc", ext.to_string_lossy()),
    );
    let target = output::target(args, Some(&input), "encrypted", "", &ext);
    let count = transform(&input, &target, |reader, writer| {
        vault::encrypt(reader, writer, &password)
    })?;
    Ok(Output::written(
        &[target],
        json!({ "scheme": SCHEME, "plaintext_bytes": count }),
    ))
}

fn decrypt_file(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let password = vault::password(args)?;
    let inner = if input
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("enc"))
    {
        input.with_extension("")
    } else {
        input.clone()
    };
    let target = match inner.extension() {
        Some(ext) if inner != input => {
            output::target(args, Some(&inner), "decrypted", "", &ext.to_string_lossy())
        }
        Some(ext) => output::target(
            args,
            Some(&inner),
            "decrypted",
            "decrypted",
            &ext.to_string_lossy(),
        ),
        None => output::target(args, Some(&inner), "decrypted", "decrypted", "bin"),
    };
    let count = transform(&input, &target, |reader, writer| {
        vault::decrypt(reader, writer, &password)
    })?;
    Ok(Output::written(
        &[target],
        json!({ "scheme": SCHEME, "plaintext_bytes": count }),
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::spec::validate;

    fn run(name: &str, value: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map = value.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn multi_megabyte_round_trip_and_wrong_password() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("report.pdf");
        let data: Vec<u8> = (0..5 * 1024 * 1024 + 77u32)
            .map(|n| (n.wrapping_mul(2_654_435_761) >> 11) as u8)
            .collect();
        fs::write(&input, &data).unwrap();
        let sealed = run(
            "encrypt-file",
            json!({ "input": input.display().to_string(), "password": "correct horse" }),
        )
        .unwrap();
        let encrypted = dir.path().join("report.pdf.enc");
        assert_eq!(sealed.files, vec![encrypted.clone()]);
        let size = fs::metadata(&encrypted).unwrap().len() as usize;
        assert_eq!(
            size,
            vault::HEADER_LEN + data.len() + (data.len() / vault::CHUNK + 1) * 16
        );
        let error = run(
            "decrypt-file",
            json!({ "input": encrypted.display().to_string(), "password": "wrong horse" }),
        )
        .unwrap_err();
        assert!(error.to_string().contains("wrong password"));
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
        let leftovers: Vec<_> = fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(leftovers.len(), 2);
        let opened = run(
            "decrypt-file",
            json!({ "input": encrypted.display().to_string(), "password": "correct horse" }),
        )
        .unwrap();
        let restored = dir.path().join("report-2.pdf");
        assert_eq!(opened.files, vec![restored.clone()]);
        assert_eq!(fs::read(&restored).unwrap(), data);
        let error = run(
            "decrypt-file",
            json!({ "input": input.display().to_string(), "password": "correct horse" }),
        )
        .unwrap_err();
        assert!(error.to_string().contains("not data encrypted by Kimoyo"));
        let error = run(
            "encrypt-file",
            json!({ "input": input.display().to_string(), "password": "correct horse", "output": input.display().to_string() }),
        )
        .unwrap_err();
        assert!(error.to_string().contains("must not be the input"));
    }

    #[test]
    fn text_and_file_formats_interoperate() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("note.txt");
        fs::write(&input, "shared format").unwrap();
        run(
            "encrypt-file",
            json!({ "input": input.display().to_string(), "password": "password1" }),
        )
        .unwrap();
        let sealed = fs::read(dir.path().join("note.txt.enc")).unwrap();
        let armored = data_encoding::BASE64.encode(&sealed);
        let tool = vault::tools()
            .into_iter()
            .find(|tool| tool.name == "decrypt-text")
            .unwrap();
        let map = json!({ "text": armored, "password": "password1" })
            .as_object()
            .cloned()
            .unwrap();
        let output = (tool.run)(&validate(tool.params, map).unwrap()).unwrap();
        assert_eq!(output.text, "shared format");
    }
}
