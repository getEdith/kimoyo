use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use lopdf::{Dictionary, Document, Object, ObjectId};

use crate::output;
use crate::spec::{Args, Invalid};

pub const PAGES_HELP: &str =
    "Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1)";

pub fn invalid(message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Invalid(message.into()))
}

pub fn unsupported(message: impl Into<String>) -> anyhow::Error {
    crate::spec::unsupported(message)
}

pub fn password(args: &Args) -> Option<&str> {
    args.opt_str("password")
}

pub fn load(args: &Args, path: &Path) -> Result<Document> {
    open(path, password(args))
}

pub fn open(path: &Path, password: Option<&str>) -> Result<Document> {
    let bytes = fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
    open_bytes(&bytes, password, &path.display().to_string())
}

pub fn open_bytes(bytes: &[u8], password: Option<&str>, label: &str) -> Result<Document> {
    let mut doc = open_raw(bytes, password, label)?;
    if doc.trailer.has(b"Encrypt") && doc.encryption_state.is_none() {
        return Err(invalid(if password.is_some() {
            format!("the password is wrong for {label}; pass the correct `password`")
        } else {
            format!(
                "{label} is password protected; pass `password` or unlock it with pdf-unlock first"
            )
        }));
    }
    strip_encryption(&mut doc);
    if doc.get_pages().is_empty() {
        return Err(unsupported(format!("{label} has no pages")));
    }
    Ok(doc)
}

pub fn open_raw(bytes: &[u8], password: Option<&str>, label: &str) -> Result<Document> {
    if !bytes.starts_with(b"%PDF") && !bytes.windows(5).take(1024).any(|w| w == b"%PDF-") {
        return Err(unsupported(format!("{label} is not a PDF file")));
    }
    let loaded = match password {
        Some(password) => {
            Document::load_mem_with_options(bytes, lopdf::LoadOptions::with_password(password))
        }
        None => Document::load_mem(bytes),
    };
    loaded.map_err(|error| match error {
        lopdf::Error::InvalidPassword => invalid(format!(
            "the password is wrong for {label}; pass the correct `password`"
        )),
        other => unsupported(format!(
            "{label} could not be read as a PDF (it may be damaged or truncated): {other}"
        )),
    })
}

pub fn strip_encryption(doc: &mut Document) {
    if let Ok(id) = doc.trailer.get(b"Encrypt").and_then(Object::as_reference) {
        drop(doc.objects.remove(&id));
    }
    drop(doc.trailer.remove(b"Encrypt"));
    doc.encryption_state = None;
}

pub fn to_bytes(doc: &mut Document) -> Result<Vec<u8>> {
    drop(doc.prune_objects());
    doc.compress();
    let mut buffer = Vec::new();
    doc.save_to(&mut buffer)
        .context("failed to serialize the PDF")?;
    Ok(buffer)
}

pub fn save(doc: &mut Document, path: &Path) -> Result<()> {
    let bytes = to_bytes(doc)?;
    output::write(path, &bytes)
}

pub fn pdf_target(args: &Args, input: &Path, suffix: &str) -> PathBuf {
    output::target(args, Some(input), "output", suffix, "pdf")
}

pub fn unique(path: PathBuf) -> PathBuf {
    if !path.exists() {
        return path;
    }
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|ext| format!(".{}", ext.to_string_lossy()))
        .unwrap_or_default();
    let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
    (2..100_000)
        .map(|index| parent.join(format!("{stem}-{index}{ext}")))
        .find(|candidate| !candidate.exists())
        .unwrap_or(path)
}

pub fn multi_targets(
    args: &Args,
    input: &Path,
    suffixes: &[String],
    ext: &str,
) -> Result<Vec<PathBuf>> {
    let stem = input
        .file_stem()
        .map_or_else(|| "output".to_owned(), |s| s.to_string_lossy().into_owned());
    let folder = match args.opt_path("output") {
        Some(folder) => {
            crate::output::require_folder(&folder, suffixes.len())?;
            fs::create_dir_all(&folder)
                .with_context(|| format!("failed to create {}", folder.display()))?;
            folder
        }
        None => input.parent().map(Path::to_path_buf).unwrap_or_default(),
    };
    Ok(suffixes
        .iter()
        .map(|suffix| unique(folder.join(format!("{stem}-{suffix}.{ext}"))))
        .collect())
}

pub fn folder_target(args: &Args, input: &Path, suffix: &str) -> Result<PathBuf> {
    let folder = if let Some(folder) = args.opt_path("output") {
        folder
    } else {
        {
            let stem = input
                .file_stem()
                .map_or_else(|| "output".to_owned(), |s| s.to_string_lossy().into_owned());
            unique(
                input
                    .parent()
                    .map(Path::to_path_buf)
                    .unwrap_or_default()
                    .join(format!("{stem}-{suffix}")),
            )
        }
    };
    fs::create_dir_all(&folder)
        .with_context(|| format!("failed to create {}", folder.display()))?;
    Ok(folder)
}

pub fn page_ids(doc: &Document) -> Vec<ObjectId> {
    doc.get_pages().into_values().collect()
}

fn page_number(token: &str, count: u32, item: &str) -> Result<u32> {
    let value = if token.eq_ignore_ascii_case("last") || token.eq_ignore_ascii_case("end") {
        count
    } else {
        token.parse::<u32>().map_err(|_| {
            invalid(format!(
                "`{item}` is not a page number or range; use forms like 3, 2-5, 7-, odd, even or last"
            ))
        })?
    };
    if value == 0 {
        return Err(invalid("page numbers start at 1"));
    }
    if value > count {
        return Err(invalid(format!(
            "page {value} is out of range; the document has {count} page{}",
            if count == 1 { "" } else { "s" }
        )));
    }
    Ok(value)
}

pub fn parse_pages(spec: &str, count: u32) -> Result<Vec<u32>> {
    let mut pages = Vec::new();
    for raw in spec.split(',') {
        let item = raw.trim();
        if item.is_empty() {
            return Err(invalid(format!("page list `{spec}` has an empty item")));
        }
        match item.to_ascii_lowercase().as_str() {
            "all" => pages.extend(1..=count),
            "odd" => pages.extend((1..=count).step_by(2)),
            "even" => pages.extend((2..=count).step_by(2)),
            _ => {
                if let Some((start, end)) = item.split_once('-') {
                    let start = start.trim();
                    let end = end.trim();
                    let first = if start.is_empty() {
                        1
                    } else {
                        page_number(start, count, item)?
                    };
                    let last = if end.is_empty() {
                        count
                    } else {
                        page_number(end, count, item)?
                    };
                    if first <= last {
                        pages.extend(first..=last);
                    } else {
                        pages.extend((last..=first).rev());
                    }
                } else {
                    pages.push(page_number(item, count, item)?);
                }
            }
        }
    }
    if pages.is_empty() {
        return Err(invalid(format!("page list `{spec}` selects no pages")));
    }
    Ok(pages)
}

pub fn selected(args: &Args, key: &str, count: u32) -> Result<Vec<bool>> {
    let spec = args.opt_str(key).unwrap_or("all");
    let mut mask = vec![false; count as usize];
    for page in parse_pages(spec, count)? {
        if let Some(slot) = mask.get_mut(page as usize - 1) {
            *slot = true;
        }
    }
    Ok(mask)
}

pub fn get_dict<'a>(doc: &'a Document, object: &'a Object) -> Option<&'a Dictionary> {
    match object {
        Object::Dictionary(dict) => Some(dict),
        Object::Stream(stream) => Some(&stream.dict),
        Object::Reference(id) => match doc.get_object(*id).ok()? {
            Object::Dictionary(dict) => Some(dict),
            Object::Stream(stream) => Some(&stream.dict),
            _ => None,
        },
        _ => None,
    }
}

pub fn resolve<'a>(doc: &'a Document, object: &'a Object) -> &'a Object {
    doc.dereference(object).map_or(object, |(_, target)| target)
}

pub fn number(doc: &Document, object: &Object) -> Option<f64> {
    match resolve(doc, object) {
        Object::Integer(value) => Some(*value as f64),
        Object::Real(value) => Some(*value),
        _ => None,
    }
}

pub fn name_of(object: &Object) -> Option<String> {
    match object {
        Object::Name(name) => Some(String::from_utf8_lossy(name).into_owned()),
        _ => None,
    }
}

pub fn text_of(doc: &Document, object: &Object) -> Option<String> {
    match resolve(doc, object) {
        Object::String(bytes, _) => Some(
            lopdf::decode_text_string(&Object::String(bytes.clone(), lopdf::StringFormat::Literal))
                .unwrap_or_else(|_| String::from_utf8_lossy(bytes).into_owned()),
        ),
        Object::Name(name) => Some(String::from_utf8_lossy(name).into_owned()),
        _ => None,
    }
}

pub fn real(value: f64) -> Object {
    Object::Real((value * 10_000.0).round() / 10_000.0)
}

pub fn today() -> String {
    jiff::ZonedDateTime::now().date().to_string()
}

pub fn pdf_now() -> String {
    let now = jiff::ZonedDateTime::now();
    let offset = now.offset().seconds();
    let sign = if offset < 0 { '-' } else { '+' };
    let minutes = offset.abs() / 60;
    format!(
        "D:{}{sign}{:02}'{:02}'",
        now.strftime("%Y%m%d%H%M%S"),
        minutes / 60,
        minutes % 60
    )
}

pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn file_size(path: &Path) -> u64 {
    fs::metadata(path)
        .map(|meta| meta.len())
        .unwrap_or_default()
}

pub fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

pub fn parse_color(raw: &str) -> Result<[f32; 3]> {
    let hex = raw.trim().trim_start_matches('#');
    let expanded: String = if hex.len() == 3 {
        hex.chars().flat_map(|c| [c, c]).collect()
    } else {
        hex.to_owned()
    };
    if expanded.len() != 6 || !expanded.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(invalid(format!(
            "color `{raw}` must be a hex color like #1f6feb or #888"
        )));
    }
    let channel = |index: usize| {
        u8::from_str_radix(expanded.get(index..index + 2).unwrap_or("00"), 16)
            .map(|value| f32::from(value) / 255.0)
            .unwrap_or_default()
    };
    Ok([channel(0), channel(2), channel(4)])
}

pub const PAPERS: &[&str] = &["a3", "a4", "a5", "letter", "legal", "tabloid"];

pub fn paper_size(name: &str) -> Option<(f64, f64)> {
    Some(match name {
        "a3" => (841.89, 1190.55),
        "a4" => (595.28, 841.89),
        "a5" => (419.53, 595.28),
        "letter" => (612.0, 792.0),
        "legal" => (612.0, 1008.0),
        "tabloid" => (792.0, 1224.0),
        _ => return None,
    })
}

pub fn paper_name(width: f64, height: f64) -> Option<String> {
    let (short, long) = if width <= height {
        (width, height)
    } else {
        (height, width)
    };
    let names = [
        ("A3", "a3"),
        ("A4", "a4"),
        ("A5", "a5"),
        ("Letter", "letter"),
        ("Legal", "legal"),
        ("Tabloid", "tabloid"),
    ];
    names.iter().find_map(|(label, key)| {
        let (w, h) = paper_size(key)?;
        ((short - w).abs() < 3.0 && (long - h).abs() < 3.0).then(|| {
            let orientation = if width > height { " landscape" } else { "" };
            format!("{label}{orientation}")
        })
    })
}
