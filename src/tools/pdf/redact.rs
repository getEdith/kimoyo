use std::collections::{BTreeMap, HashSet};

use anyhow::{Context, Result, anyhow};
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_syntax::Pdf;
use hayro::kurbo::{Affine, Point};
use image::{DynamicImage, Rgba, RgbaImage};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat, dictionary};
use regex::Regex;
use serde_json::{Value, json};

use super::annotate::encode_text;
use super::common::{
    get_dict, invalid, name_of, open_bytes, page_ids, parse_color, password, pdf_target, round2,
    selected, to_bytes,
};
use super::draw::{Geometry, Rgb, rect_object};
use super::images::embed_pixels;
use super::locate::{Hit, PageText, Query, bounds, matcher, page_text};
use super::ops::{COORD_MAX, Obj, annots, check_point, set_annots, user_rect, visual_rect};
use super::render::{Renderer, open_pdf_bytes};
use crate::output::{self, Output};
use crate::spec::Args;

pub const PATTERNS: &[&str] = &["emails", "phones", "cards", "ssn", "ips", "urls"];
const AREA_KEYS: &[&str] = &["page", "x", "y", "width", "height"];

pub struct Rule {
    pub label: String,
    pub regex: Regex,
    min_digits: usize,
}

impl Rule {
    pub fn hits(&self, text: &PageText) -> Vec<Hit> {
        text.find(&self.regex)
            .into_iter()
            .filter(|hit| self.accepts(&hit.text))
            .collect()
    }

    fn accepts(&self, found: &str) -> bool {
        found.chars().filter(char::is_ascii_digit).count() >= self.min_digits
    }

    fn scrub(&self, text: &str) -> Option<String> {
        let mut changed = false;
        let result = self
            .regex
            .replace_all(text, |captures: &regex::Captures<'_>| {
                let found = captures.get(0).map_or("", |m| m.as_str());
                if self.accepts(found) {
                    changed = true;
                    String::new()
                } else {
                    found.to_owned()
                }
            });
        changed.then(|| result.into_owned())
    }
}

fn pattern(kind: &str) -> Result<(&'static str, usize)> {
    Ok(match kind {
        "emails" => (r"(?i)\b[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}\b", 0),
        "phones" => (
            r"(?:\+\d{1,3}[\s.-]?)?(?:\(\d{2,5}\)[\s.-]?)?\b\d{2,5}(?:[\s.-]?\d{2,5}){1,4}\b",
            7,
        ),
        "cards" => (r"\b(?:\d[ -]?){12,18}\d\b", 13),
        "ssn" => (r"\b\d{3}-\d{2}-\d{4}\b", 9),
        "ips" => (
            r"\b(?:(?:25[0-5]|2[0-4]\d|1?\d?\d)\.){3}(?:25[0-5]|2[0-4]\d|1?\d?\d)\b",
            4,
        ),
        "urls" => (r#"(?i)\b(?:https?://|www\.)[^\s<>"']+"#, 0),
        other => {
            return Err(invalid(format!(
                "`patterns` item `{other}` is not one of {}",
                PATTERNS.join(", ")
            )));
        }
    })
}

pub fn rules(args: &Args) -> Result<Vec<Rule>> {
    let mut rules = Vec::new();
    for term in args.strings("terms") {
        if term.trim().is_empty() {
            return Err(invalid("`terms` items must not be blank"));
        }
        let query = Query {
            text: &term,
            regex: args.bool("regex"),
            case_sensitive: args.bool("case_sensitive"),
            whole_word: args.bool("whole_word"),
        };
        rules.push(Rule {
            regex: matcher(&query)?,
            label: term,
            min_digits: 0,
        });
    }
    let mut seen = HashSet::new();
    for kind in args.strings("patterns") {
        let kind = kind.trim().to_ascii_lowercase();
        let (source, min_digits) = pattern(&kind)?;
        if !seen.insert(kind.clone()) {
            continue;
        }
        rules.push(Rule {
            regex: Regex::new(source).context("built-in pattern failed to compile")?,
            label: kind,
            min_digits,
        });
    }
    Ok(rules)
}

struct Area {
    page: u32,
    rect: [f64; 4],
}

fn areas(args: &Args, doc: &Document) -> Result<Vec<Area>> {
    let Some(value) = args.value("areas") else {
        return Ok(Vec::new());
    };
    let items = match value {
        Value::Array(items) => items.clone(),
        Value::Object(_) => vec![value.clone()],
        _ => return Err(invalid("`areas` must be a JSON array of rectangles")),
    };
    if items.len() > 5000 {
        return Err(invalid(format!(
            "`areas` must hold at most 5000 rectangles, got {}",
            items.len()
        )));
    }
    let ids = page_ids(doc);
    let mut found = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let label = format!("areas[{index}]");
        let obj = Obj::new(item, &label, AREA_KEYS)?;
        let pages = obj.need_pages("page", ids.len() as u32)?;
        let x = obj.need_num("x", -COORD_MAX, COORD_MAX)?;
        let y = obj.need_num("y", -COORD_MAX, COORD_MAX)?;
        let w = obj.need_num("width", 0.1, COORD_MAX)?;
        let h = obj.need_num("height", 0.1, COORD_MAX)?;
        for page in pages {
            let id = *ids.get(page as usize - 1).context("page out of range")?;
            let g = Geometry::of(doc, id);
            check_point(&label, &g, page, x, y)?;
            found.push(Area {
                page,
                rect: user_rect(&g, x, y, w, h),
            });
        }
    }
    Ok(found)
}

fn scan_copy(doc: &Document) -> Result<Vec<u8>> {
    let mut copy = doc.clone();
    if let Ok(catalog) = copy.catalog_mut() {
        drop(catalog.remove(b"OCProperties"));
    }
    let mut bytes = Vec::new();
    copy.save_to(&mut bytes)
        .context("failed to prepare the PDF for scanning")?;
    Ok(bytes)
}

struct Found {
    page: u32,
    rule: String,
    text: String,
    rect: [f64; 4],
}

fn grow(rect: [f64; 4], by: f64) -> [f64; 4] {
    [rect[0] - by, rect[1] - by, rect[2] + by, rect[3] + by]
}

pub fn redact(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let label = input.display().to_string();
    let original = std::fs::read(&input).with_context(|| format!("failed to read {label}"))?;
    let mut doc = open_bytes(&original, password(args), &label)?;
    let rules = rules(args)?;
    let areas = areas(args, &doc)?;
    if rules.is_empty() && areas.is_empty() {
        return Err(invalid(
            "nothing to redact; pass `terms`, `patterns` or `areas`",
        ));
    }
    let ids = page_ids(&doc);
    let count = ids.len() as u32;
    let mask = selected(args, "pages", count)?;
    let padding = args.f64("padding")?;
    let color = parse_color(args.str("color")?)?;
    let dpi = args.int("dpi")? as f64;
    let scan = open_pdf_bytes(scan_copy(&doc)?, None, &label)?;
    let mut found = Vec::new();
    let mut boxes: BTreeMap<u32, Vec<[f64; 4]>> = BTreeMap::new();
    let mut by_rule: BTreeMap<String, usize> = BTreeMap::new();
    if !rules.is_empty() {
        for (index, page) in scan.pages().iter().enumerate() {
            let number = index as u32 + 1;
            if !mask.get(index).copied().unwrap_or(false) {
                continue;
            }
            let text = page_text(page, true);
            for rule in &rules {
                for hit in rule.hits(&text) {
                    *by_rule.entry(rule.label.clone()).or_default() += 1;
                    let rects = boxes.entry(number).or_default();
                    for quad in &hit.quads {
                        rects.push(grow(bounds(std::slice::from_ref(quad)), padding));
                    }
                    found.push(Found {
                        page: number,
                        rule: rule.label.clone(),
                        text: hit.text.clone(),
                        rect: grow(hit.bounds(), padding),
                    });
                }
            }
        }
    }
    for area in &areas {
        boxes.entry(area.page).or_default().push(area.rect);
    }
    let pages: Vec<u32> = boxes.keys().copied().collect();
    if args.bool("dry_run") {
        return Ok(preview(&doc, &ids, &found, &areas, &pages, &by_rule));
    }
    let pdf = open_pdf_bytes(original, password(args), &label)?;
    let scale = dpi / 72.0;
    for page in &pages {
        let view = pdf
            .pages()
            .get(*page as usize - 1)
            .with_context(|| format!("page {page} could not be read"))?;
        Renderer::check(view, scale)?;
    }
    let mut dropped: HashSet<ObjectId> = HashSet::new();
    let renderer = Renderer::new();
    for (page, rects) in &boxes {
        let id = *ids.get(*page as usize - 1).context("page out of range")?;
        dropped.extend(
            annots(&doc, id)
                .iter()
                .filter_map(|item| item.as_reference().ok()),
        );
        let view = pdf
            .pages()
            .get(*page as usize - 1)
            .with_context(|| format!("page {page} could not be read"))?;
        let mut image = renderer.page(view, scale)?;
        let device = Affine::scale(scale) * view.initial_transform(true).to_kurbo();
        for rect in rects {
            burn(&mut image, device, *rect, color);
        }
        let (width, height) = view.render_dimensions();
        replace_page(&mut doc, id, &image, f64::from(width), f64::from(height))?;
    }
    let mut removed = strip_document(&mut doc, !pages.is_empty());
    let fields = scrub_forms(&mut doc, &rules, &dropped);
    removed.insert("form_fields".to_owned(), json!(fields));
    let scrubbed = scrub_strings(&mut doc, &rules);
    removed.insert("strings_scrubbed".to_owned(), json!(scrubbed));
    let bytes = to_bytes(&mut doc)?;
    verify(&bytes, &rules, &mask, &label)?;
    let path = pdf_target(args, &input, "redacted");
    output::write(&path, &bytes)?;
    Ok(Output::written(
        &[path],
        json!({
            "pages_redacted": pages,
            "matches": found.len(),
            "by_rule": by_rule,
            "areas": areas.len(),
            "dpi": dpi,
            "removed": removed,
            "verified": true,
        }),
    ))
}

fn preview(
    doc: &Document,
    ids: &[ObjectId],
    found: &[Found],
    areas: &[Area],
    pages: &[u32],
    by_rule: &BTreeMap<String, usize>,
) -> Output {
    let shown = |page: u32, rect: [f64; 4]| -> Vec<f64> {
        ids.get(page as usize - 1).map_or_else(Vec::new, |id| {
            visual_rect(&Geometry::of(doc, *id), rect)
                .iter()
                .map(|v| round2(*v))
                .collect()
        })
    };
    let mut text = format!(
        "Would redact {} match{} and {} area{} on {} page{}",
        found.len(),
        if found.len() == 1 { "" } else { "es" },
        areas.len(),
        if areas.len() == 1 { "" } else { "s" },
        pages.len(),
        if pages.len() == 1 { "" } else { "s" }
    );
    let mut items = Vec::new();
    for item in found {
        text.push_str(&format!("\n  p{} {}: {}", item.page, item.rule, item.text));
        items.push(json!({
            "page": item.page,
            "rule": item.rule,
            "text": item.text,
            "rect": shown(item.page, item.rect),
        }));
    }
    let area_items: Vec<Value> = areas
        .iter()
        .map(|area| json!({ "page": area.page, "rect": shown(area.page, area.rect) }))
        .collect();
    Output::with(
        text,
        json!({
            "dry_run": true,
            "matches": found.len(),
            "pages": pages,
            "by_rule": by_rule,
            "hits": items,
            "areas": area_items,
        }),
    )
}

fn burn(image: &mut RgbaImage, device: Affine, rect: [f64; 4], color: Rgb) {
    let corners = [
        device * Point::new(rect[0], rect[1]),
        device * Point::new(rect[2], rect[1]),
        device * Point::new(rect[0], rect[3]),
        device * Point::new(rect[2], rect[3]),
    ];
    let x0 = corners.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let x1 = corners
        .iter()
        .map(|p| p.x)
        .fold(f64::NEG_INFINITY, f64::max);
    let y0 = corners.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let y1 = corners
        .iter()
        .map(|p| p.y)
        .fold(f64::NEG_INFINITY, f64::max);
    let (width, height) = (f64::from(image.width()), f64::from(image.height()));
    let left = x0.floor().clamp(0.0, width) as u32;
    let right = x1.ceil().clamp(0.0, width) as u32;
    let top = y0.floor().clamp(0.0, height) as u32;
    let bottom = y1.ceil().clamp(0.0, height) as u32;
    let pixel = Rgba([
        (color[0] * 255.0).round() as u8,
        (color[1] * 255.0).round() as u8,
        (color[2] * 255.0).round() as u8,
        255,
    ]);
    for y in top..bottom {
        for x in left..right {
            image.put_pixel(x, y, pixel);
        }
    }
}

fn replace_page(
    doc: &mut Document,
    id: ObjectId,
    image: &RgbaImage,
    width: f64,
    height: f64,
) -> Result<()> {
    let parent = doc
        .get_dictionary(id)
        .ok()
        .and_then(|dict| dict.get(b"Parent").ok())
        .cloned()
        .context("the page has no parent page tree")?;
    let rgb = DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(image.clone()).to_rgb8());
    let picture = embed_pixels(doc, &rgb);
    let ops = format!(
        "q {} 0 0 {} 0 0 cm /KmRedacted Do Q",
        super::draw::fmt(width),
        super::draw::fmt(height)
    );
    let mut content = Stream::new(Dictionary::new(), ops.into_bytes());
    drop(content.compress());
    let content = doc.add_object(content);
    doc.objects.insert(
        id,
        Object::Dictionary(dictionary! {
            "Type" => "Page",
            "Parent" => parent,
            "MediaBox" => rect_object([0.0, 0.0, width, height]),
            "Resources" => dictionary! { "XObject" => dictionary! { "KmRedacted" => picture } },
            "Contents" => content,
        }),
    );
    Ok(())
}

fn strip_document(doc: &mut Document, rasterized: bool) -> serde_json::Map<String, Value> {
    let mut removed = serde_json::Map::new();
    let info = doc.trailer.remove(b"Info").is_some();
    removed.insert("info".to_owned(), json!(info));
    let mut xmp = false;
    let mut attachments = 0usize;
    let mut javascript = false;
    let mut structure = false;
    let names = doc
        .catalog()
        .ok()
        .and_then(|catalog| catalog.get(b"Names").ok())
        .and_then(|names| get_dict(doc, names))
        .cloned();
    if let Some(mut names) = names {
        attachments += usize::from(names.remove(b"EmbeddedFiles").is_some());
        javascript |= names.remove(b"JavaScript").is_some();
        if let Ok(catalog) = doc.catalog_mut() {
            if names.is_empty() {
                drop(catalog.remove(b"Names"));
            } else {
                catalog.set("Names", Object::Dictionary(names));
            }
        }
    }
    let open_is_script = doc
        .catalog()
        .ok()
        .and_then(|catalog| catalog.get(b"OpenAction").ok())
        .and_then(|action| get_dict(doc, action))
        .and_then(|action| action.get(b"S").ok())
        .and_then(name_of)
        .is_some_and(|kind| kind == "JavaScript");
    if let Ok(catalog) = doc.catalog_mut() {
        xmp |= catalog.remove(b"Metadata").is_some();
        attachments += usize::from(catalog.remove(b"AF").is_some());
        javascript |= catalog.remove(b"AA").is_some();
        if open_is_script {
            javascript |= catalog.remove(b"OpenAction").is_some();
        }
        drop(catalog.remove(b"PieceInfo"));
        if rasterized {
            structure |= catalog.remove(b"StructTreeRoot").is_some();
            drop(catalog.remove(b"MarkInfo"));
        }
    }
    for object in doc.objects.values_mut() {
        let dict = match object {
            Object::Dictionary(dict) => dict,
            Object::Stream(stream) => &mut stream.dict,
            _ => continue,
        };
        xmp |= dict.remove(b"Metadata").is_some();
        drop(dict.remove(b"PieceInfo"));
        if dict.has_type(b"Page") {
            drop(dict.remove(b"Thumb"));
        }
    }
    for page in page_ids(doc) {
        let items = annots(doc, page);
        let before = items.len();
        let kept: Vec<Object> = items
            .into_iter()
            .filter(|item| {
                get_dict(doc, item)
                    .and_then(|annot| annot.get(b"Subtype").ok())
                    .and_then(name_of)
                    .is_none_or(|kind| kind != "FileAttachment")
            })
            .collect();
        if kept.len() != before {
            attachments += before - kept.len();
            drop(set_annots(doc, page, kept));
        }
    }
    removed.insert("xmp".to_owned(), json!(xmp));
    removed.insert("attachments".to_owned(), json!(attachments));
    removed.insert("javascript".to_owned(), json!(javascript));
    removed.insert("structure_tree".to_owned(), json!(structure));
    removed
}

fn decode(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = bytes[2..]
            .chunks(2)
            .map(|pair| u16::from_be_bytes([pair[0], *pair.get(1).unwrap_or(&0)]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(&bytes[3..]).into_owned();
    }
    bytes.iter().map(|b| char::from(*b)).collect()
}

fn matches_any(rules: &[Rule], text: &str) -> bool {
    rules.iter().any(|rule| {
        rule.regex
            .find_iter(text)
            .any(|found| rule.accepts(found.as_str()))
    })
}

fn field_matches(doc: &Document, dict: &Dictionary, rules: &[Rule]) -> bool {
    let mut texts = Vec::new();
    for key in [&b"V"[..], b"DV", b"T", b"TU", b"TM", b"Opt", b"RV"] {
        if let Ok(value) = dict.get(key) {
            collect_strings(doc, value, &mut texts, 0);
        }
    }
    texts.iter().any(|text| matches_any(rules, text))
}

fn collect_strings(doc: &Document, value: &Object, out: &mut Vec<String>, depth: usize) {
    if depth > 8 {
        return;
    }
    match super::common::resolve(doc, value) {
        Object::String(bytes, _) => out.push(decode(bytes)),
        Object::Array(items) => {
            for item in items {
                collect_strings(doc, item, out, depth + 1);
            }
        }
        Object::Stream(stream) => {
            let data = stream
                .decompressed_content()
                .unwrap_or_else(|_| stream.content.clone());
            out.push(String::from_utf8_lossy(&data).into_owned());
        }
        _ => {}
    }
}

fn keep_field(
    doc: &mut Document,
    id: ObjectId,
    rules: &[Rule],
    dropped: &HashSet<ObjectId>,
    removed: &mut HashSet<ObjectId>,
    depth: usize,
) -> bool {
    let Ok(dict) = doc.get_dictionary(id).cloned() else {
        return false;
    };
    if depth > 32 || field_matches(doc, &dict, rules) {
        mark(doc, id, removed, 0);
        return false;
    }
    if let Ok(Object::Array(kids)) = dict
        .get(b"Kids")
        .map(|k| super::common::resolve(doc, k).clone())
    {
        let mut kept = Vec::new();
        for kid in kids {
            let Ok(kid_id) = kid.as_reference() else {
                continue;
            };
            if keep_field(doc, kid_id, rules, dropped, removed, depth + 1) {
                kept.push(kid);
            }
        }
        if kept.is_empty() {
            removed.insert(id);
            return false;
        }
        if let Ok(target) = doc.get_dictionary_mut(id) {
            target.set("Kids", Object::Array(kept));
        }
        return true;
    }
    if dropped.contains(&id) {
        removed.insert(id);
        return false;
    }
    true
}

fn mark(doc: &Document, id: ObjectId, removed: &mut HashSet<ObjectId>, depth: usize) {
    if depth > 32 || !removed.insert(id) {
        return;
    }
    if let Ok(Object::Array(kids)) = doc
        .get_dictionary(id)
        .and_then(|dict| dict.get(b"Kids"))
        .map(|k| super::common::resolve(doc, k))
    {
        for kid in kids {
            if let Ok(kid) = kid.as_reference() {
                mark(doc, kid, removed, depth + 1);
            }
        }
    }
}

fn scrub_forms(doc: &mut Document, rules: &[Rule], dropped: &HashSet<ObjectId>) -> usize {
    let Some(form) = doc
        .catalog()
        .ok()
        .and_then(|catalog| catalog.get(b"AcroForm").ok())
        .and_then(|form| get_dict(doc, form))
        .cloned()
    else {
        return 0;
    };
    let fields: Vec<Object> = match form.get(b"Fields").map(|f| super::common::resolve(doc, f)) {
        Ok(Object::Array(items)) => items.clone(),
        _ => Vec::new(),
    };
    let mut removed = HashSet::new();
    let mut kept = Vec::new();
    for field in fields {
        let Ok(id) = field.as_reference() else {
            continue;
        };
        if keep_field(doc, id, rules, dropped, &mut removed, 0) {
            kept.push(field);
        }
    }
    let mut form = form;
    drop(form.remove(b"XFA"));
    let empty = kept.is_empty();
    form.set("Fields", Object::Array(kept));
    if let Ok(catalog) = doc.catalog_mut() {
        if empty {
            drop(catalog.remove(b"AcroForm"));
        } else {
            catalog.set("AcroForm", Object::Dictionary(form));
        }
    }
    if !removed.is_empty() {
        for page in page_ids(doc) {
            let items = annots(doc, page);
            let before = items.len();
            let kept: Vec<Object> = items
                .into_iter()
                .filter(|item| !item.as_reference().is_ok_and(|id| removed.contains(&id)))
                .collect();
            if kept.len() != before {
                drop(set_annots(doc, page, kept));
            }
        }
    }
    let terminal = removed
        .iter()
        .filter(|id| {
            doc.get_dictionary(**id)
                .is_ok_and(|dict| dict.has(b"T") && !dict.has(b"Kids"))
        })
        .count();
    for id in &removed {
        drop(doc.objects.remove(id));
    }
    terminal
}

fn scrub_object(object: &mut Object, rules: &[Rule], count: &mut usize, depth: usize) {
    if depth > 64 {
        return;
    }
    match object {
        Object::String(bytes, format) => {
            let text = decode(bytes);
            let mut current = text.clone();
            for _ in 0..16 {
                let mut changed = false;
                for rule in rules {
                    if let Some(next) = rule.scrub(&current) {
                        current = next;
                        changed = true;
                    }
                }
                if !changed {
                    break;
                }
            }
            if current != text {
                *bytes = encode_text(&current);
                *format = StringFormat::Hexadecimal;
                *count += 1;
            }
        }
        Object::Array(items) => {
            for item in items {
                scrub_object(item, rules, count, depth + 1);
            }
        }
        Object::Dictionary(dict) => {
            for (_, value) in dict.iter_mut() {
                scrub_object(value, rules, count, depth + 1);
            }
        }
        Object::Stream(stream) => {
            for (_, value) in &mut stream.dict {
                scrub_object(value, rules, count, depth + 1);
            }
        }
        _ => {}
    }
}

fn scrub_strings(doc: &mut Document, rules: &[Rule]) -> usize {
    if rules.is_empty() {
        return 0;
    }
    let mut count = 0;
    for object in doc.objects.values_mut() {
        scrub_object(object, rules, &mut count, 0);
    }
    count
}

fn leftover_strings(object: &Object, rules: &[Rule], depth: usize) -> bool {
    if depth > 64 {
        return false;
    }
    match object {
        Object::String(bytes, _) => matches_any(rules, &decode(bytes)),
        Object::Array(items) => items
            .iter()
            .any(|item| leftover_strings(item, rules, depth + 1)),
        Object::Dictionary(dict) => dict
            .iter()
            .any(|(_, value)| leftover_strings(value, rules, depth + 1)),
        Object::Stream(stream) => stream
            .dict
            .iter()
            .any(|(_, value)| leftover_strings(value, rules, depth + 1)),
        _ => false,
    }
}

fn verify(bytes: &[u8], rules: &[Rule], mask: &[bool], label: &str) -> Result<()> {
    if rules.is_empty() {
        return Ok(());
    }
    let doc = Document::load_mem(bytes).context("the redacted PDF could not be read back")?;
    if doc
        .objects
        .values()
        .any(|object| leftover_strings(object, rules, 0))
    {
        return Err(anyhow!(
            "redaction check failed: a matched term is still stored in {label}; nothing was written"
        ));
    }
    let pdf: Pdf = open_pdf_bytes(scan_copy(&doc)?, None, label)?;
    for (index, page) in pdf.pages().iter().enumerate() {
        if !mask.get(index).copied().unwrap_or(false) {
            continue;
        }
        let text = page_text(page, true);
        if rules.iter().any(|rule| !rule.hits(&text).is_empty()) {
            return Err(anyhow!(
                "redaction check failed: page {} still has matching text; nothing was written",
                index + 1
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::{Map, json};

    use super::*;
    use crate::tools::pdf::render::open_pdf;

    fn run(name: &str, args: Value) -> Result<Output> {
        let found = crate::registry::find(name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        crate::cli::run_tool(&found, map)
    }

    fn sample(dir: &Path) -> std::path::PathBuf {
        let path = dir.join("secret.pdf");
        let mut text = String::from(
            "Agent Smith wrote to smith@example.com and 555-123-4567.\nCard 4111 1111 1111 1111 expires soon.\nPublic line stays.\n",
        );
        for line in 0..120 {
            text.push_str(&format!("Filler line {line} with nothing private.\n"));
        }
        text.push_str("Final note from Agent Smith.\n");
        run(
            "text-to-pdf",
            json!({ "text": text, "title": "Agent Smith dossier", "output": path.display().to_string() }),
        )
        .unwrap();
        path
    }

    fn raw_streams(path: &Path) -> Vec<u8> {
        let doc = Document::load(path).unwrap();
        let mut all = std::fs::read(path).unwrap();
        for object in doc.objects.values() {
            if let Object::Stream(stream) = object {
                all.extend(
                    stream
                        .decompressed_content()
                        .unwrap_or_else(|_| stream.content.clone()),
                );
            }
        }
        all
    }

    fn all_text(path: &Path) -> String {
        let pdf = open_pdf(path, None).unwrap();
        pdf.pages()
            .iter()
            .map(|page| page_text(page, true).text)
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn leaves_no_recoverable_text() {
        let dir = tempfile::tempdir().unwrap();
        let input = sample(dir.path());
        assert!(all_text(&input).contains("Agent Smith"));
        let out = dir.path().join("redacted.pdf");
        let result = run(
            "pdf-redact",
            json!({
                "input": input.display().to_string(),
                "terms": ["agent smith"],
                "patterns": ["emails", "phones", "cards"],
                "dpi": 100,
                "output": out.display().to_string(),
            }),
        )
        .unwrap();
        assert_eq!(result.data["verified"], true);
        assert_eq!(result.data["by_rule"]["agent smith"], 2);
        assert_eq!(result.data["by_rule"]["emails"], 1);
        assert_eq!(result.data["by_rule"]["cards"], 1);
        let pages = result.data["pages_redacted"].as_array().unwrap().len();
        let total = Document::load(&out).unwrap().get_pages().len();
        assert!(pages >= 2 && total > pages, "{pages} of {total}");
        let text = all_text(&out);
        for secret in ["Smith", "smith@example.com", "4567", "4111"] {
            assert!(!text.contains(secret), "{secret} survived: {text}");
        }
        assert!(text.contains("Filler line 60"), "{text}");
        let raw = String::from_utf8_lossy(&raw_streams(&out)).to_ascii_lowercase();
        for secret in ["smith", "example.com", "dossier"] {
            assert!(!raw.contains(secret), "{secret} found in the file bytes");
        }
    }

    #[test]
    fn burns_areas_and_previews() {
        let dir = tempfile::tempdir().unwrap();
        let input = sample(dir.path());
        let preview = run(
            "pdf-redact",
            json!({ "input": input.display().to_string(), "terms": ["Public line"], "dry_run": true }),
        )
        .unwrap();
        assert_eq!(preview.data["matches"], 1);
        assert_eq!(preview.files.len(), 0);
        let out = dir.path().join("area.pdf");
        let result = run(
            "pdf-redact",
            json!({ "input": input.display().to_string(), "areas": [{ "page": 1, "x": 0, "y": 0, "width": 600, "height": 120 }], "dpi": 72, "color": "#ff0000", "output": out.display().to_string() }),
        )
        .unwrap();
        assert_eq!(result.data["pages_redacted"], json!([1]));
        let pdf = open_pdf(&out, None).unwrap();
        let image = Renderer::new().page(&pdf.pages()[0], 1.0).unwrap();
        let pixel = image.get_pixel(300, 60);
        assert!(pixel.0[0] > 200 && pixel.0[1] < 60, "{pixel:?}");
    }

    #[test]
    fn phone_pattern_covers_whole_numbers() {
        let (source, digits) = pattern("phones").unwrap();
        let rule = Rule {
            label: "phones".to_owned(),
            regex: Regex::new(source).unwrap(),
            min_digits: digits,
        };
        for (text, expected) in [
            ("call +91 98765 43215 now", "+91 98765 43215"),
            ("or 555-123-4567.", "555-123-4567"),
            ("(020) 7946 0958 office", "(020) 7946 0958"),
        ] {
            let found = rule.regex.find(text).unwrap().as_str();
            assert_eq!(found, expected);
            assert!(rule.accepts(found));
        }
        assert_eq!(rule.scrub("room 12 34"), None);
    }

    #[test]
    fn rejects_bad_requests() {
        let dir = tempfile::tempdir().unwrap();
        let input = sample(dir.path()).display().to_string();
        let bad = [
            json!({ "input": input }),
            json!({ "input": input, "patterns": ["passports"] }),
            json!({ "input": input, "terms": ["("], "regex": true }),
            json!({ "input": input, "terms": [".*"], "regex": true }),
            json!({ "input": input, "terms": ["   "] }),
            json!({ "input": input, "areas": [{ "page": 1, "x": 1, "y": 1, "width": 5 }] }),
            json!({ "input": input, "areas": [{ "page": 99, "x": 1, "y": 1, "width": 5, "height": 5 }] }),
            json!({ "input": input, "areas": [{ "page": 1, "x": 1, "y": 1, "width": 5, "height": 5, "extra": 1 }] }),
            json!({ "input": input, "areas": "everything" }),
        ];
        for args in bad {
            let error = run("pdf-redact", args.clone()).unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{args}: {error:#}"
            );
        }
    }
}
