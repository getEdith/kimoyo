use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

use crate::registry::Tool;
use crate::spec::{Args, Invalid};

mod codecs;
mod codes;
mod encode;
mod git;
mod http;
mod ids;
mod jwt;
mod markup;
mod net;
mod numbers;
mod patterns;
pub(super) mod snippets;
#[cfg(test)]
mod testkeys;
mod time;
mod versions;
pub(super) mod web;

pub fn tools() -> Vec<Tool> {
    let mut tools = Vec::new();
    tools.extend(patterns::tools());
    tools.extend(jwt::tools());
    tools.extend(ids::tools());
    tools.extend(encode::tools());
    tools.extend(codes::tools());
    tools.extend(numbers::tools());
    tools.extend(web::tools());
    tools.extend(markup::tools());
    tools.extend(time::tools());
    tools.extend(http::tools());
    tools.extend(snippets::tools());
    tools.extend(git::tools());
    tools.extend(versions::tools());
    tools.extend(net::tools());
    tools.extend(codecs::tools());
    tools
}

fn invalid(message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Invalid(message.into()))
}

fn unsupported(message: impl Into<String>) -> anyhow::Error {
    crate::spec::unsupported(message)
}

fn read_input(args: &Args, text_key: &str, file_key: &str) -> Result<(Vec<u8>, Option<String>)> {
    match (args.opt_str(text_key), args.opt_str(file_key)) {
        (Some(_), Some(_)) => Err(invalid(format!(
            "pass either `{text_key}` or `{file_key}`, not both"
        ))),
        (Some(text), None) => Ok((text.as_bytes().to_vec(), None)),
        (None, Some(path)) => {
            let bytes = fs::read(path).with_context(|| format!("failed to read {path}"))?;
            Ok((bytes, Some(path.to_owned())))
        }
        (None, None) => Err(invalid(format!("pass `{text_key}` or `{file_key}`"))),
    }
}

fn detect_mime(bytes: &[u8], path: Option<&Path>) -> String {
    if let Some(kind) = infer::get(bytes) {
        return kind.mime_type().to_owned();
    }
    if let Some(guess) = path.and_then(|path| mime_guess::from_path(path).first()) {
        return guess.essence_str().to_owned();
    }
    if std::str::from_utf8(bytes).is_ok() {
        "text/plain".to_owned()
    } else {
        "application/octet-stream".to_owned()
    }
}

fn extension_for(bytes: &[u8], mime: Option<&str>) -> String {
    let essence = mime
        .and_then(|mime| mime.split(';').next())
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let preferred = match essence.as_str() {
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/avif" => "avif",
        "image/svg+xml" => "svg",
        "image/x-icon" | "image/vnd.microsoft.icon" => "ico",
        "image/bmp" => "bmp",
        "image/tiff" => "tiff",
        "application/pdf" => "pdf",
        "application/octet-stream" => "bin",
        "application/zip" => "zip",
        "application/gzip" => "gz",
        "application/json" => "json",
        "application/xml" | "text/xml" => "xml",
        "text/plain" => "txt",
        "text/html" => "html",
        "text/css" => "css",
        "text/csv" => "csv",
        "text/javascript" | "application/javascript" => "js",
        "audio/mpeg" => "mp3",
        "audio/wav" | "audio/x-wav" => "wav",
        "audio/ogg" => "ogg",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "font/woff" => "woff",
        "font/woff2" => "woff2",
        _ => "",
    };
    if !preferred.is_empty() {
        return preferred.to_owned();
    }
    if let Some(kind) = infer::get(bytes) {
        return kind.extension().to_owned();
    }
    if let Some(ext) = mime_guess::get_mime_extensions_str(&essence).and_then(|list| list.first()) {
        return (*ext).to_owned();
    }
    if std::str::from_utf8(bytes).is_ok() {
        "txt".to_owned()
    } else {
        "bin".to_owned()
    }
}

fn char_offset(text: &str, byte: usize) -> usize {
    text.get(..byte).map_or(0, |prefix| prefix.chars().count())
}
