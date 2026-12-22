use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};
use lopdf::content::Content;
use lopdf::{Document, Object, ObjectId, Writer};
use serde_json::{Value, json};

use super::common::{
    file_name, file_size, folder_target, get_dict, invalid, load, name_of, number, open_raw,
    page_ids, paper_name, pdf_now, pdf_target, resolve, round2, save, strip_encryption, text_of,
    unique,
};
use super::draw::{Geometry, page_content, page_resources, rotation};
use crate::output::{Output, human_bytes};
use crate::spec::Args;

const INFO_KEYS: [&str; 8] = [
    "Title",
    "Author",
    "Subject",
    "Keywords",
    "Creator",
    "Producer",
    "CreationDate",
    "ModDate",
];

fn info_dict(doc: &Document) -> Option<&lopdf::Dictionary> {
    doc.trailer
        .get(b"Info")
        .ok()
        .and_then(|object| get_dict(doc, object))
}

fn metadata(doc: &Document) -> serde_json::Map<String, Value> {
    let mut map = serde_json::Map::new();
    if let Some(info) = info_dict(doc) {
        for key in INFO_KEYS {
            if let Some(text) = info
                .get(key.as_bytes())
                .ok()
                .and_then(|object| text_of(doc, object))
                .filter(|text| !text.trim().is_empty())
            {
                drop(map.insert(key.to_lowercase(), Value::String(text)));
            }
        }
    }
    map
}

fn catalog_has(doc: &Document, key: &[u8]) -> bool {
    doc.catalog().is_ok_and(|catalog| catalog.has(key))
}

fn header_version(bytes: &[u8]) -> String {
    bytes
        .windows(5)
        .take(1024)
        .position(|window| window == b"%PDF-")
        .and_then(|start| bytes.get(start + 5..start + 8))
        .map(|raw| String::from_utf8_lossy(raw).trim().to_owned())
        .unwrap_or_default()
}

pub fn info(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let bytes = fs::read(&input).with_context(|| format!("failed to read {}", input.display()))?;
    let label = input.display().to_string();
    let mut doc = open_raw(&bytes, args.opt_str("password"), &label)?;
    let encrypted = doc.trailer.has(b"Encrypt") || doc.encryption_state.is_some();
    let locked = encrypted && doc.encryption_state.is_none();
    let permissions = doc
        .encryption_state
        .as_ref()
        .map(|state| state.permissions().bits() as i64)
        .or_else(|| {
            doc.get_encrypted()
                .ok()
                .and_then(|dict| dict.get(b"P").ok())
                .and_then(|p| p.as_i64().ok())
        });
    if encrypted && !locked {
        strip_encryption(&mut doc);
    }
    let ids = page_ids(&doc);
    let first = ids.first().map(|id| Geometry::of(&doc, *id));
    let uniform = ids.iter().all(|id| {
        let g = Geometry::of(&doc, *id);
        first.is_some_and(|f| (f.width - g.width).abs() < 1.0 && (f.height - g.height).abs() < 1.0)
    });
    let catalog_version = doc
        .catalog()
        .ok()
        .and_then(|catalog| catalog.get(b"Version").ok())
        .and_then(name_of);
    let header = header_version(&bytes);
    let version = catalog_version
        .clone()
        .filter(|catalog| catalog.as_str() > header.as_str())
        .unwrap_or_else(|| header.clone());
    let mut data = json!({
        "file": file_name(&input),
        "bytes": bytes.len(),
        "size": human_bytes(bytes.len() as u64),
        "version": version,
        "header_version": header,
        "pages": if locked { Value::Null } else { json!(ids.len()) },
        "encrypted": encrypted,
        "needs_password": locked,
        "tagged": doc.catalog().ok().and_then(|c| c.get(b"MarkInfo").ok()).and_then(|m| get_dict(&doc, m)).and_then(|m| m.get(b"Marked").ok()).and_then(|m| m.as_bool().ok()).unwrap_or(false),
        "has_forms": catalog_has(&doc, b"AcroForm"),
        "has_outline": catalog_has(&doc, b"Outlines"),
        "has_xmp": catalog_has(&doc, b"Metadata"),
        "linearized": bytes.get(..1024).is_some_and(|head| head.windows(11).any(|w| w == b"/Linearized")),
        "incremental_updates": bytes.windows(5).filter(|w| *w == b"%%EOF").count().saturating_sub(1),
        "metadata": if locked { Value::Null } else { Value::Object(metadata(&doc)) },
    });
    if let Some(first) = first {
        data["page_size"] = json!({
            "width_pt": round2(first.width),
            "height_pt": round2(first.height),
            "width_mm": round2(first.width / 72.0 * 25.4),
            "height_mm": round2(first.height / 72.0 * 25.4),
            "paper": paper_name(first.width, first.height),
            "uniform": uniform,
        });
    }
    if let Some(p) = permissions {
        data["permissions"] = json!({
            "print": p & (1 << 2) != 0,
            "modify": p & (1 << 3) != 0,
            "copy": p & (1 << 4) != 0,
            "annotate": p & (1 << 5) != 0,
        });
    }
    let mut lines = vec![
        format!(
            "File: {} ({})",
            file_name(&input),
            human_bytes(bytes.len() as u64)
        ),
        format!("PDF version: {version}"),
        if locked {
            "Pages: unknown until opened with `password`".to_owned()
        } else {
            format!("Pages: {}", ids.len())
        },
    ];
    if let Some(first) = first {
        lines.push(format!(
            "Page size: {} x {} pt{}{}",
            round2(first.width),
            round2(first.height),
            paper_name(first.width, first.height)
                .map(|name| format!(" ({name})"))
                .unwrap_or_default(),
            if uniform { "" } else { ", sizes vary" }
        ));
    }
    lines.push(format!(
        "Encrypted: {}",
        if locked {
            "yes, password needed"
        } else if encrypted {
            "yes"
        } else {
            "no"
        }
    ));
    if let Some(meta) = data["metadata"].as_object() {
        for (key, value) in meta {
            lines.push(format!("{key}: {}", value.as_str().unwrap_or_default()));
        }
    }
    Ok(Output::with(lines.join("\n"), data))
}

pub fn edit_metadata(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let fields = [
        ("title", "Title"),
        ("author", "Author"),
        ("subject", "Subject"),
        ("keywords", "Keywords"),
        ("creator", "Creator"),
        ("producer", "Producer"),
    ];
    if !fields.iter().any(|(key, _)| args.has(key)) {
        return Err(invalid(
            "pass at least one of title, author, subject, keywords, creator or producer (an empty value clears it)",
        ));
    }
    let mut doc = load(args, &input)?;
    let mut info = info_dict(&doc).cloned().unwrap_or_default();
    let mut changed = serde_json::Map::new();
    for (key, pdf_key) in fields {
        if let Some(value) = args.opt_str(key) {
            if value.is_empty() {
                drop(info.remove(pdf_key.as_bytes()));
                drop(changed.insert(key.to_owned(), Value::Null));
            } else {
                info.set(pdf_key, lopdf::text_string(value));
                drop(changed.insert(key.to_owned(), Value::String(value.to_owned())));
            }
        }
    }
    info.set("ModDate", Object::string_literal(pdf_now()));
    let info_id = doc.add_object(info);
    doc.trailer.set("Info", info_id);
    let had_xmp = doc
        .catalog_mut()
        .is_ok_and(|catalog| catalog.remove(b"Metadata").is_some());
    let path = pdf_target(args, &input, "metadata");
    save(&mut doc, &path)?;
    Ok(Output::written(
        &[path],
        json!({ "changed": changed, "xmp_removed": had_xmp }),
    ))
}

pub fn remove_metadata(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mut doc = load(args, &input)?;
    let removed_info = doc.trailer.remove(b"Info").is_some();
    let mut xmp_streams = 0;
    let mut piece_info = 0;
    for object in doc.objects.values_mut() {
        let dict = match object {
            Object::Dictionary(dict) => dict,
            Object::Stream(stream) => &mut stream.dict,
            _ => continue,
        };
        if dict.remove(b"Metadata").is_some() {
            xmp_streams += 1;
        }
        if dict.remove(b"PieceInfo").is_some() {
            piece_info += 1;
        }
    }
    let metadata_ids: Vec<ObjectId> = doc
        .objects
        .iter()
        .filter(|(_, object)| {
            object
                .as_stream()
                .is_ok_and(|stream| stream.dict.has_type(b"Metadata"))
        })
        .map(|(id, _)| *id)
        .collect();
    for id in &metadata_ids {
        drop(doc.objects.remove(id));
    }
    let path = pdf_target(args, &input, "clean");
    save(&mut doc, &path)?;
    Ok(Output::written(
        &[path],
        json!({
            "info_removed": removed_info,
            "xmp_removed": xmp_streams.max(metadata_ids.len()),
            "piece_info_removed": piece_info,
        }),
    ))
}

fn kind(object: &Object) -> String {
    match object {
        Object::Stream(stream) => {
            let dict = &stream.dict;
            if let Some(sub) = dict.get(b"Subtype").ok().and_then(name_of) {
                format!("stream/{sub}")
            } else if let Some(kind) = dict.get(b"Type").ok().and_then(name_of) {
                format!("stream/{kind}")
            } else if dict.has(b"Length1") || dict.has(b"Length2") {
                "stream/FontFile".to_owned()
            } else {
                "stream".to_owned()
            }
        }
        Object::Dictionary(dict) => dict
            .get(b"Type")
            .ok()
            .and_then(name_of)
            .unwrap_or_else(|| "dictionary".to_owned()),
        Object::Array(_) => "array".to_owned(),
        Object::String(..) => "string".to_owned(),
        Object::Integer(_) | Object::Real(_) => "number".to_owned(),
        Object::Name(_) => "name".to_owned(),
        Object::Boolean(_) => "boolean".to_owned(),
        Object::Null => "null".to_owned(),
        Object::Reference(_) => "reference".to_owned(),
    }
}

fn tree_depth(doc: &Document, id: ObjectId, depth: usize) -> usize {
    if depth > 64 {
        return depth;
    }
    let Ok(dict) = doc.get_dictionary(id) else {
        return depth;
    };
    let Ok(Object::Array(kids)) = dict.get(b"Kids").map(|kids| resolve(doc, kids)) else {
        return depth;
    };
    kids.iter()
        .filter_map(|kid| kid.as_reference().ok())
        .filter(|kid| {
            doc.get_dictionary(*kid)
                .is_ok_and(|kid| kid.has_type(b"Pages"))
        })
        .map(|kid| tree_depth(doc, kid, depth + 1))
        .max()
        .unwrap_or(depth)
}

pub fn structure(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let bytes = fs::read(&input).with_context(|| format!("failed to read {}", input.display()))?;
    let doc = open_raw(
        &bytes,
        args.opt_str("password"),
        &input.display().to_string(),
    )?;
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    let mut filters: BTreeMap<String, usize> = BTreeMap::new();
    let mut streams = 0;
    let mut stream_bytes = 0usize;
    for object in doc.objects.values() {
        *kinds.entry(kind(object)).or_default() += 1;
        if let Object::Stream(stream) = object {
            streams += 1;
            stream_bytes += stream.content.len();
            let names = stream.filters().unwrap_or_default();
            if names.is_empty() {
                *filters.entry("none".to_owned()).or_default() += 1;
            }
            for name in names {
                *filters
                    .entry(String::from_utf8_lossy(name).into_owned())
                    .or_default() += 1;
            }
        }
    }
    let catalog_keys: Vec<String> = doc
        .catalog()
        .map(|catalog| {
            catalog
                .iter()
                .map(|(key, _)| String::from_utf8_lossy(key).into_owned())
                .collect()
        })
        .unwrap_or_default();
    let trailer_keys: Vec<String> = doc
        .trailer
        .iter()
        .map(|(key, _)| String::from_utf8_lossy(key).into_owned())
        .collect();
    let root_pages = doc
        .catalog()
        .ok()
        .and_then(|catalog| catalog.get(b"Pages").ok())
        .and_then(|pages| pages.as_reference().ok());
    let depth = root_pages.map_or(0, |id| tree_depth(&doc, id, 1));
    let xref = match doc.reference_table.cross_reference_type {
        lopdf::xref::XrefType::CrossReferenceStream => "stream",
        lopdf::xref::XrefType::CrossReferenceTable => "table",
    };
    let data = json!({
        "file": file_name(&input),
        "bytes": bytes.len(),
        "header_version": header_version(&bytes),
        "objects": doc.objects.len(),
        "max_object_id": doc.max_id,
        "pages": doc.get_pages().len(),
        "page_tree_depth": depth,
        "streams": streams,
        "stream_bytes": stream_bytes,
        "xref": xref,
        "revisions": bytes.windows(5).filter(|w| *w == b"%%EOF").count(),
        "encrypted": doc.trailer.has(b"Encrypt") || doc.encryption_state.is_some(),
        "object_types": kinds,
        "stream_filters": filters,
        "catalog_keys": catalog_keys,
        "trailer_keys": trailer_keys,
    });
    let mut text = format!(
        "{}: {} objects, {} streams ({}), {} pages, page tree depth {depth}, xref {xref}\nObject types:",
        file_name(&input),
        doc.objects.len(),
        streams,
        human_bytes(stream_bytes as u64),
        doc.get_pages().len()
    );
    for (name, count) in &kinds {
        text.push_str(&format!("\n  {name}: {count}"));
    }
    text.push_str("\nStream filters:");
    for (name, count) in &filters {
        text.push_str(&format!("\n  {name}: {count}"));
    }
    text.push_str(&format!("\nCatalog keys: {}", catalog_keys.join(", ")));
    Ok(Output::with(text, data))
}

pub fn page_count(args: &Args) -> Result<Output> {
    let inputs = args.paths("input");
    let mut files = Vec::new();
    let mut total = 0;
    let mut lines = Vec::new();
    for path in &inputs {
        let bytes = fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
        let doc = open_raw(&bytes, None, &path.display().to_string())?;
        let pages = doc.get_pages().len();
        total += pages;
        lines.push(format!("{}: {pages}", path.display()));
        files.push(json!({ "path": path.display().to_string(), "pages": pages }));
    }
    if inputs.len() > 1 {
        lines.push(format!("Total: {total}"));
    }
    Ok(Output::with(
        if inputs.len() == 1 {
            total.to_string()
        } else {
            lines.join("\n")
        },
        json!({ "total": total, "files": files }),
    ))
}

pub fn dimensions(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let doc = load(args, &input)?;
    let unit = args.str("unit")?;
    let factor = match unit {
        "mm" => 25.4 / 72.0,
        "cm" => 2.54 / 72.0,
        "in" => 1.0 / 72.0,
        "px" => 96.0 / 72.0,
        _ => 1.0,
    };
    let mut pages = Vec::new();
    let mut sizes: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (index, id) in page_ids(&doc).iter().enumerate() {
        let g = Geometry::of(&doc, *id);
        let (w, h) = (round2(g.width * factor), round2(g.height * factor));
        let paper = paper_name(g.width, g.height);
        let label = format!(
            "{w} x {h} {unit}{}",
            paper
                .as_ref()
                .map(|name| format!(" ({name})"))
                .unwrap_or_default()
        );
        sizes.entry(label).or_default().push(index + 1);
        pages.push(json!({
            "page": index + 1,
            "width": w,
            "height": h,
            "unit": unit,
            "width_pt": round2(g.width),
            "height_pt": round2(g.height),
            "rotation": rotation(&doc, *id),
            "orientation": if g.width > g.height { "landscape" } else { "portrait" },
            "paper": paper,
        }));
    }
    let text = sizes
        .iter()
        .map(|(label, list)| {
            format!(
                "{label}: {} page{} ({})",
                list.len(),
                if list.len() == 1 { "" } else { "s" },
                compress_list(list)
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    Ok(Output::with(
        text,
        json!({ "pages": pages, "distinct_sizes": sizes.len() }),
    ))
}

fn compress_list(list: &[usize]) -> String {
    let mut parts = Vec::new();
    let mut iter = list.iter().copied().peekable();
    while let Some(start) = iter.next() {
        let mut end = start;
        while iter.peek() == Some(&(end + 1)) {
            end += 1;
            iter.next();
        }
        parts.push(if start == end {
            start.to_string()
        } else {
            format!("{start}-{end}")
        });
    }
    parts.join(",")
}

fn font_entries(doc: &Document, resources: &lopdf::Dictionary) -> Vec<(ObjectId, String)> {
    let Some(fonts) = resources
        .get(b"Font")
        .ok()
        .and_then(|fonts| get_dict(doc, fonts))
    else {
        return Vec::new();
    };
    fonts
        .iter()
        .filter_map(|(name, object)| {
            object
                .as_reference()
                .ok()
                .map(|id| (id, String::from_utf8_lossy(name).into_owned()))
        })
        .collect()
}

fn xobject_resources(doc: &Document, resources: &lopdf::Dictionary) -> Vec<lopdf::Dictionary> {
    let Some(xobjects) = resources
        .get(b"XObject")
        .ok()
        .and_then(|x| get_dict(doc, x))
    else {
        return Vec::new();
    };
    xobjects
        .iter()
        .filter_map(|(_, object)| get_dict(doc, object))
        .filter(|dict| dict.get(b"Subtype").ok().and_then(name_of).as_deref() == Some("Form"))
        .filter_map(|dict| {
            dict.get(b"Resources")
                .ok()
                .and_then(|r| get_dict(doc, r))
                .cloned()
        })
        .collect()
}

fn embedded_file(descriptor: Option<&lopdf::Dictionary>) -> Option<&'static str> {
    let descriptor = descriptor?;
    if descriptor.has(b"FontFile2") {
        Some("TrueType")
    } else if descriptor.has(b"FontFile3") {
        Some("CFF/OpenType")
    } else if descriptor.has(b"FontFile") {
        Some("Type 1")
    } else {
        None
    }
}

pub fn fonts(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let doc = load(args, &input)?;
    let mut usage: HashMap<ObjectId, BTreeSet<usize>> = HashMap::new();
    for (index, id) in page_ids(&doc).iter().enumerate() {
        let mut stack = vec![page_resources(&doc, *id)];
        let mut guard = 0;
        while let Some(resources) = stack.pop() {
            guard += 1;
            if guard > 500 {
                break;
            }
            for (font, _) in font_entries(&doc, &resources) {
                usage.entry(font).or_default().insert(index + 1);
            }
            stack.extend(xobject_resources(&doc, &resources));
        }
    }
    let mut fonts = Vec::new();
    for (id, object) in &doc.objects {
        let Ok(dict) = object.as_dict() else {
            continue;
        };
        if !dict.has_type(b"Font") {
            continue;
        }
        let subtype = dict
            .get(b"Subtype")
            .ok()
            .and_then(name_of)
            .unwrap_or_default();
        if subtype == "CIDFontType0" || subtype == "CIDFontType2" {
            continue;
        }
        let base = dict
            .get(b"BaseFont")
            .ok()
            .and_then(name_of)
            .unwrap_or_else(|| {
                if subtype == "Type3" {
                    "(Type 3 font)".to_owned()
                } else {
                    "(unnamed)".to_owned()
                }
            });
        let descendant = dict
            .get(b"DescendantFonts")
            .ok()
            .map(|d| resolve(&doc, d))
            .and_then(|d| d.as_array().ok())
            .and_then(|items| items.first())
            .and_then(|first| get_dict(&doc, first));
        let descriptor = descendant
            .unwrap_or(dict)
            .get(b"FontDescriptor")
            .ok()
            .and_then(|d| get_dict(&doc, d));
        let file = embedded_file(descriptor);
        let embedded = file.is_some() || subtype == "Type3";
        let encoding = dict
            .get(b"Encoding")
            .ok()
            .map(|e| resolve(&doc, e))
            .and_then(|e| {
                name_of(e).or_else(|| {
                    e.as_dict()
                        .ok()
                        .and_then(|d| d.get(b"BaseEncoding").ok())
                        .and_then(name_of)
                        .or(Some("custom".to_owned()))
                })
            });
        let subset = base.len() > 7
            && base.as_bytes().get(6) == Some(&b'+')
            && base.chars().take(6).all(|c| c.is_ascii_uppercase());
        let pages: Vec<usize> = usage
            .get(id)
            .map(|set| set.iter().copied().collect())
            .unwrap_or_default();
        fonts.push(json!({
            "name": base,
            "type": subtype,
            "embedded": embedded,
            "subset": subset,
            "font_file": file,
            "encoding": encoding,
            "to_unicode": dict.has(b"ToUnicode"),
            "pages": compress_list(&pages),
            "object": id.0,
        }));
    }
    fonts.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    let not_embedded = fonts.iter().filter(|f| f["embedded"] == false).count();
    let mut lines = vec![format!(
        "{} font{}, {not_embedded} not embedded",
        fonts.len(),
        if fonts.len() == 1 { "" } else { "s" }
    )];
    for font in &fonts {
        lines.push(format!(
            "  {} ({}{}{}) pages {}",
            font["name"].as_str().unwrap_or_default(),
            font["type"].as_str().unwrap_or_default(),
            if font["embedded"] == true {
                ", embedded"
            } else {
                ", not embedded"
            },
            if font["subset"] == true {
                ", subset"
            } else {
                ""
            },
            font["pages"]
                .as_str()
                .filter(|p| !p.is_empty())
                .unwrap_or("-")
        ));
    }
    Ok(Output::with(
        lines.join("\n"),
        json!({ "count": fonts.len(), "not_embedded": not_embedded, "fonts": fonts }),
    ))
}

struct Attachment {
    name: String,
    description: Option<String>,
    mime: Option<String>,
    stream: ObjectId,
    source: &'static str,
}

fn walk_names(
    doc: &Document,
    node: &lopdf::Dictionary,
    out: &mut Vec<(String, Object)>,
    depth: usize,
) {
    if depth > 32 {
        return;
    }
    if let Ok(Object::Array(names)) = node.get(b"Names").map(|n| resolve(doc, n)) {
        for pair in names.chunks(2) {
            if let [key, value] = pair {
                out.push((text_of(doc, key).unwrap_or_default(), value.clone()));
            }
        }
    }
    if let Ok(Object::Array(kids)) = node.get(b"Kids").map(|k| resolve(doc, k)) {
        for kid in kids {
            if let Some(kid) = get_dict(doc, kid) {
                walk_names(doc, kid, out, depth + 1);
            }
        }
    }
}

fn filespec(
    doc: &Document,
    spec: &Object,
    fallback: &str,
    source: &'static str,
) -> Option<Attachment> {
    let spec = get_dict(doc, spec)?;
    let name = spec
        .get(b"UF")
        .ok()
        .or_else(|| spec.get(b"F").ok())
        .and_then(|n| text_of(doc, n))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| fallback.to_owned());
    let ef = spec.get(b"EF").ok().and_then(|ef| get_dict(doc, ef))?;
    let stream = ef
        .get(b"UF")
        .ok()
        .or_else(|| ef.get(b"F").ok())
        .and_then(|s| s.as_reference().ok())?;
    let mime = doc
        .get_object(stream)
        .ok()
        .and_then(|s| s.as_stream().ok())
        .and_then(|s| s.dict.get(b"Subtype").ok())
        .and_then(name_of)
        .map(|m| m.replace("#2F", "/"));
    Some(Attachment {
        name,
        description: spec.get(b"Desc").ok().and_then(|d| text_of(doc, d)),
        mime,
        stream,
        source,
    })
}

fn attachments_of(doc: &Document) -> Vec<Attachment> {
    let mut list = Vec::new();
    let mut seen = HashSet::new();
    let tree = doc
        .catalog()
        .ok()
        .and_then(|catalog| catalog.get(b"Names").ok())
        .and_then(|names| get_dict(doc, names))
        .and_then(|names| names.get(b"EmbeddedFiles").ok())
        .and_then(|files| get_dict(doc, files));
    if let Some(tree) = tree {
        let mut entries = Vec::new();
        walk_names(doc, tree, &mut entries, 0);
        for (key, value) in entries {
            if let Some(found) = filespec(doc, &value, &key, "document") {
                if seen.insert(found.stream) {
                    list.push(found);
                }
            }
        }
    }
    for id in page_ids(doc) {
        let Ok(annots) = doc.get_page_annotations(id) else {
            continue;
        };
        for annot in annots {
            if annot.get(b"Subtype").ok().and_then(name_of).as_deref() != Some("FileAttachment") {
                continue;
            }
            if let Some(found) = annot
                .get(b"FS")
                .ok()
                .and_then(|fs| filespec(doc, fs, "attachment", "annotation"))
            {
                if seen.insert(found.stream) {
                    list.push(found);
                }
            }
        }
    }
    list
}

fn safe_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_start_matches('.');
    if trimmed.is_empty() {
        "attachment".to_owned()
    } else {
        trimmed.to_owned()
    }
}

pub fn attachments(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let doc = load(args, &input)?;
    let found = attachments_of(&doc);
    let mut items = Vec::new();
    let mut paths: Vec<PathBuf> = Vec::new();
    let folder = if args.bool("extract") && !found.is_empty() {
        Some(folder_target(args, &input, "attachments")?)
    } else {
        None
    };
    for attachment in &found {
        let data = doc
            .get_object(attachment.stream)
            .ok()
            .and_then(|s| s.as_stream().ok())
            .map(|stream| {
                stream
                    .decompressed_content()
                    .unwrap_or_else(|_| stream.content.clone())
            })
            .unwrap_or_default();
        let mut item = json!({
            "name": attachment.name,
            "bytes": data.len(),
            "mime": attachment.mime,
            "description": attachment.description,
            "source": attachment.source,
        });
        if let Some(folder) = &folder {
            let path = unique(folder.join(safe_name(&attachment.name)));
            crate::output::write(&path, &data)?;
            item["path"] = json!(path.display().to_string());
            paths.push(path);
        }
        items.push(item);
    }
    if folder.is_some() {
        return Ok(Output::written(
            &paths,
            json!({ "count": items.len(), "attachments": items }),
        ));
    }
    let mut lines = vec![format!(
        "{} attachment{}",
        items.len(),
        if items.len() == 1 { "" } else { "s" }
    )];
    for item in &items {
        lines.push(format!(
            "  {} ({})",
            item["name"].as_str().unwrap_or_default(),
            human_bytes(item["bytes"].as_u64().unwrap_or_default())
        ));
    }
    if !items.is_empty() {
        lines.push("Pass `extract` to save them.".to_owned());
    }
    Ok(Output::with(
        lines.join("\n"),
        json!({ "count": items.len(), "attachments": items }),
    ))
}

fn describe_space(doc: &Document, object: &Object, depth: usize) -> String {
    let object = resolve(doc, object);
    if depth > 4 {
        return "unknown".to_owned();
    }
    match object {
        Object::Name(name) => String::from_utf8_lossy(name).into_owned(),
        Object::Array(items) => {
            let family = items.first().and_then(name_of).unwrap_or_default();
            match family.as_str() {
                "ICCBased" => {
                    let n = items
                        .get(1)
                        .and_then(|s| get_dict(doc, s))
                        .and_then(|d| d.get(b"N").ok())
                        .and_then(|n| number(doc, n))
                        .unwrap_or(0.0) as i64;
                    let base = match n {
                        1 => "Gray",
                        3 => "RGB",
                        4 => "CMYK",
                        _ => "?",
                    };
                    format!("ICCBased {base}")
                }
                "Indexed" => format!(
                    "Indexed {}",
                    items
                        .get(1)
                        .map_or_else(|| "?".to_owned(), |b| describe_space(doc, b, depth + 1))
                ),
                "Separation" => format!(
                    "Separation {}",
                    items.get(1).and_then(name_of).unwrap_or_default()
                ),
                "DeviceN" => "DeviceN".to_owned(),
                other => other.to_owned(),
            }
        }
        _ => "unknown".to_owned(),
    }
}

pub fn color_spaces(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let doc = load(args, &input)?;
    let mut overall: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    let mut spots: BTreeSet<String> = BTreeSet::new();
    let mut pages_out = Vec::new();
    for (index, id) in page_ids(&doc).iter().enumerate() {
        let page = index + 1;
        let mut used: BTreeSet<String> = BTreeSet::new();
        let resources = page_resources(&doc, *id);
        let named = resources
            .get(b"ColorSpace")
            .ok()
            .and_then(|c| get_dict(&doc, c))
            .cloned()
            .unwrap_or_default();
        let content = page_content(&doc, *id);
        if let Ok(content) = Content::decode(&content) {
            for op in &content.operations {
                match op.operator.as_str() {
                    "rg" | "RG" => {
                        used.insert("DeviceRGB".to_owned());
                    }
                    "k" | "K" => {
                        used.insert("DeviceCMYK".to_owned());
                    }
                    "g" | "G" => {
                        used.insert("DeviceGray".to_owned());
                    }
                    "cs" | "CS" => {
                        if let Some(name) = op.operands.first().and_then(name_of) {
                            let space = named
                                .get(name.as_bytes())
                                .map_or_else(|_| name.clone(), |o| describe_space(&doc, o, 0));
                            used.insert(space);
                        }
                    }
                    _ => {}
                }
            }
        }
        if let Some(xobjects) = resources
            .get(b"XObject")
            .ok()
            .and_then(|x| get_dict(&doc, x))
        {
            for (_, object) in xobjects {
                let Some(dict) = get_dict(&doc, object) else {
                    continue;
                };
                if dict.get(b"Subtype").ok().and_then(name_of).as_deref() == Some("Image") {
                    if let Ok(space) = dict.get(b"ColorSpace") {
                        used.insert(format!("{} (image)", describe_space(&doc, space, 0)));
                    } else if dict.get(b"ImageMask").ok().and_then(|m| m.as_bool().ok())
                        == Some(true)
                    {
                        used.insert("ImageMask (image)".to_owned());
                    }
                }
            }
        }
        for space in &used {
            if let Some(name) = space.strip_prefix("Separation ") {
                spots.insert(name.trim_end_matches(" (image)").to_owned());
            }
            overall.entry(space.clone()).or_default().insert(page);
        }
        pages_out.push(json!({ "page": page, "color_spaces": used }));
    }
    let uses_cmyk = overall.keys().any(|k| k.contains("CMYK"));
    let uses_rgb = overall.keys().any(|k| k.contains("RGB"));
    let summary: Vec<Value> = overall
        .iter()
        .map(|(space, pages)| {
            let list: Vec<usize> = pages.iter().copied().collect();
            json!({ "color_space": space, "pages": compress_list(&list) })
        })
        .collect();
    let mut lines: Vec<String> = overall
        .iter()
        .map(|(space, pages)| {
            let list: Vec<usize> = pages.iter().copied().collect();
            format!("{space}: pages {}", compress_list(&list))
        })
        .collect();
    if lines.is_empty() {
        lines.push("No color operators found".to_owned());
    }
    Ok(Output::with(
        lines.join("\n"),
        json!({
            "uses_rgb": uses_rgb,
            "uses_cmyk": uses_cmyk,
            "spot_colors": spots,
            "summary": summary,
            "pages": pages_out,
        }),
    ))
}

fn serialized_len(object: &Object) -> usize {
    let mut buffer = Vec::new();
    match object {
        Object::Stream(stream) => {
            drop(Writer::write_object(
                &mut buffer,
                &Object::Dictionary(stream.dict.clone()),
            ));
            buffer.len() + stream.content.len() + 20
        }
        other => {
            drop(Writer::write_object(&mut buffer, other));
            buffer.len() + 20
        }
    }
}

pub fn size_analyzer(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let doc = load(args, &input)?;
    let file_bytes = file_size(&input);
    let content_ids: HashSet<ObjectId> = page_ids(&doc)
        .iter()
        .flat_map(|id| super::draw::content_refs(&doc, *id))
        .filter_map(|object| object.as_reference().ok())
        .collect();
    let font_files: HashSet<ObjectId> = doc
        .objects
        .values()
        .filter_map(|object| object.as_dict().ok())
        .filter(|dict| dict.has_type(b"FontDescriptor"))
        .flat_map(|dict| {
            [&b"FontFile"[..], b"FontFile2", b"FontFile3"]
                .into_iter()
                .filter_map(|key| dict.get(key).ok().and_then(|o| o.as_reference().ok()))
                .collect::<Vec<_>>()
        })
        .collect();
    let mut categories: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    let mut largest: Vec<(usize, String, ObjectId)> = Vec::new();
    for (id, object) in &doc.objects {
        let size = serialized_len(object);
        let label = match object {
            Object::Stream(stream) => {
                let subtype = stream.dict.get(b"Subtype").ok().and_then(name_of);
                let kind = stream.dict.get(b"Type").ok().and_then(name_of);
                if subtype.as_deref() == Some("Image") {
                    "images"
                } else if font_files.contains(id) {
                    "fonts"
                } else if content_ids.contains(id) {
                    "page content"
                } else if subtype.as_deref() == Some("Form") {
                    "forms and graphics"
                } else if kind.as_deref() == Some("Metadata") {
                    "metadata"
                } else if kind.as_deref() == Some("EmbeddedFile") {
                    "attachments"
                } else if kind.as_deref() == Some("XRef") || kind.as_deref() == Some("ObjStm") {
                    "structure"
                } else {
                    "other streams"
                }
            }
            Object::Dictionary(dict)
                if dict.has_type(b"Font") || dict.has_type(b"FontDescriptor") =>
            {
                "fonts"
            }
            _ => "structure",
        };
        let entry = categories.entry(label).or_default();
        entry.0 += size;
        entry.1 += 1;
        if matches!(object, Object::Stream(_)) {
            largest.push((size, label.to_owned(), *id));
        }
    }
    largest.sort_by_key(|item| std::cmp::Reverse(item.0));
    let total: usize = categories
        .values()
        .map(|(bytes, _)| *bytes)
        .sum::<usize>()
        .max(1);
    let mut ranked: Vec<(&str, (usize, usize))> = categories.into_iter().collect();
    ranked.sort_by_key(|item| std::cmp::Reverse(item.1.0));
    let breakdown: Vec<Value> = ranked
        .iter()
        .map(|(label, (bytes, count))| {
            json!({
                "category": label,
                "bytes": bytes,
                "objects": count,
                "percent": round2(*bytes as f64 * 100.0 / total as f64),
            })
        })
        .collect();
    let top: Vec<Value> = largest
        .iter()
        .take(10)
        .map(|(bytes, label, id)| {
            let mut item = json!({ "object": id.0, "bytes": bytes, "category": label });
            if let Ok(stream) = doc.get_object(*id).and_then(Object::as_stream) {
                if label == "images" {
                    item["width"] =
                        json!(stream.dict.get(b"Width").ok().and_then(|w| number(&doc, w)));
                    item["height"] = json!(
                        stream
                            .dict
                            .get(b"Height")
                            .ok()
                            .and_then(|h| number(&doc, h))
                    );
                }
                item["filters"] = json!(
                    stream
                        .filters()
                        .unwrap_or_default()
                        .iter()
                        .map(|f| String::from_utf8_lossy(f).into_owned())
                        .collect::<Vec<_>>()
                );
            }
            item
        })
        .collect();
    let mut lines = vec![format!(
        "{} ({}), {} objects",
        file_name(&input),
        human_bytes(file_bytes),
        doc.objects.len()
    )];
    for (label, (bytes, count)) in &ranked {
        lines.push(format!(
            "  {label:<20} {:>10} {:>6.1}%  ({count} objects)",
            human_bytes(*bytes as u64),
            *bytes as f64 * 100.0 / total as f64
        ));
    }
    Ok(Output::with(
        lines.join("\n"),
        json!({ "bytes": file_bytes, "objects": doc.objects.len(), "breakdown": breakdown, "largest": top }),
    ))
}
