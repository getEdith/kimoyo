use std::collections::{HashMap, HashSet};

use anyhow::{Context, Result};
use hayro::hayro_syntax::Pdf;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};
use serde_json::{Value, json};

use super::common::{
    get_dict, invalid, load, name_of, number, page_ids, parse_pages, password, pdf_now, pdf_target,
    real, save, text_of,
};
use super::draw::{Geometry, Rgb, apply, fmt};
use super::font::{Face3, Font};
use super::locate::{Quad, Query, bounds, matcher, page_text};
use super::ops::{
    COORD_MAX, Obj, annots, check_point, hex, numbers, set_annots, user_point, user_rect,
    visual_rect,
};
use super::render::open_pdf;
use crate::output::Output;
use crate::spec::Args;

pub const KINDS: &[&str] = &[
    "highlight",
    "underline",
    "strikeout",
    "squiggly",
    "note",
    "freetext",
    "ink",
    "rectangle",
    "ellipse",
    "line",
    "arrow",
];

const LISTED: &[&str] = &[
    "highlight",
    "underline",
    "strikeout",
    "squiggly",
    "note",
    "freetext",
    "ink",
    "rectangle",
    "ellipse",
    "line",
    "polygon",
    "polyline",
    "stamp",
    "caret",
    "fileattachment",
    "sound",
    "redact",
    "link",
];

const MARKUP_KEYS: &[&str] = &[
    "type",
    "page",
    "text",
    "rects",
    "regex",
    "match_case",
    "whole_word",
    "first_only",
    "color",
    "opacity",
    "comment",
];
const NOTE_KEYS: &[&str] = &[
    "type", "page", "x", "y", "text", "icon", "color", "opacity", "open",
];
const FREETEXT_KEYS: &[&str] = &[
    "type",
    "page",
    "x",
    "y",
    "width",
    "height",
    "text",
    "font_size",
    "color",
    "background",
    "border",
    "border_width",
    "align",
    "opacity",
];
const INK_KEYS: &[&str] = &[
    "type", "page", "paths", "width", "color", "opacity", "comment",
];
const LINE_KEYS: &[&str] = &[
    "type", "page", "from", "to", "width", "color", "opacity", "comment",
];
const SHAPE_KEYS: &[&str] = &[
    "type",
    "page",
    "x",
    "y",
    "width",
    "height",
    "color",
    "fill",
    "border_width",
    "opacity",
    "comment",
];
const ICONS: &[&str] = &[
    "note",
    "comment",
    "key",
    "help",
    "paragraph",
    "newparagraph",
    "insert",
];
const ALIGNS: &[&str] = &["left", "center", "right"];

pub fn kind_name(subtype: &str) -> String {
    match subtype {
        "Text" => "note".to_owned(),
        "FreeText" => "freetext".to_owned(),
        "Square" => "rectangle".to_owned(),
        "Circle" => "ellipse".to_owned(),
        other => other.to_ascii_lowercase(),
    }
}

fn subtype_of(annot: &Dictionary) -> String {
    annot
        .get(b"Subtype")
        .ok()
        .and_then(name_of)
        .unwrap_or_default()
}

pub fn annotate(args: &Args) -> Result<Output> {
    let action = args.str("action")?;
    let add_only = ["annotations", "author"];
    let filter_only = ["kinds", "index", "pages"];
    let present = |keys: &[&str]| -> Option<String> {
        keys.iter()
            .find(|key| has_value(args, key))
            .map(|key| (*key).to_owned())
    };
    match action {
        "list" | "remove" => {
            if let Some(key) = present(&add_only) {
                return Err(invalid(format!(
                    "`{key}` only applies when `action` is add"
                )));
            }
            if action == "list" {
                list(args)
            } else {
                remove(args)
            }
        }
        _ => {
            if let Some(key) = present(&filter_only) {
                return Err(invalid(format!(
                    "`{key}` only applies when `action` is list or remove"
                )));
            }
            add(args)
        }
    }
}

fn has_value(args: &Args, key: &str) -> bool {
    match args.value(key) {
        Some(Value::Array(items)) => !items.is_empty(),
        Some(Value::Null) | None => false,
        Some(_) => true,
    }
}

struct Built {
    page: u32,
    dict: Dictionary,
    appearance: Stream,
    summary: Value,
}

struct Session<'a> {
    pdf: Option<Pdf>,
    input: &'a std::path::Path,
    password: Option<&'a str>,
    texts: HashMap<u32, super::locate::PageText>,
    font: Option<Font>,
    stamp: String,
    serial: usize,
}

impl Session<'_> {
    fn text(&mut self, page: u32) -> Result<&super::locate::PageText> {
        if self.pdf.is_none() {
            self.pdf = Some(open_pdf(self.input, self.password)?);
        }
        if !self.texts.contains_key(&page) {
            let found = self
                .pdf
                .as_ref()
                .and_then(|pdf| {
                    pdf.pages()
                        .get(page as usize - 1)
                        .map(|p| page_text(p, false))
                })
                .with_context(|| format!("page {page} could not be read"))?;
            self.texts.insert(page, found);
        }
        self.texts
            .get(&page)
            .with_context(|| format!("page {page} could not be read"))
    }

    fn name(&mut self) -> String {
        self.serial += 1;
        format!("kimoyo-{}-{}", self.stamp, self.serial)
    }
}

fn add(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let list = args
        .value("annotations")
        .ok_or_else(|| invalid("pass `annotations`, a JSON array of annotations to add"))?;
    let items = match list {
        Value::Array(items) => items.clone(),
        Value::Object(_) => vec![list.clone()],
        _ => return Err(invalid("`annotations` must be a JSON array of objects")),
    };
    if items.is_empty() || items.len() > 1000 {
        return Err(invalid(format!(
            "`annotations` must hold 1 to 1000 items, got {}",
            items.len()
        )));
    }
    let author = args.opt_str("author");
    let mut doc = load(args, &input)?;
    let ids = page_ids(&doc);
    let mut session = Session {
        pdf: None,
        input: &input,
        password: password(args),
        texts: HashMap::new(),
        font: None,
        stamp: jiff::Timestamp::now()
            .as_nanosecond()
            .rem_euclid(1 << 40)
            .to_string(),
        serial: 0,
    };
    let mut built = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let label = format!("annotations[{index}]");
        let kind = item
            .get("type")
            .and_then(Value::as_str)
            .map(str::to_ascii_lowercase)
            .ok_or_else(|| {
                invalid(format!(
                    "{label} needs a `type`: one of {}",
                    KINDS.join(", ")
                ))
            })?;
        let made = match kind.as_str() {
            "highlight" | "underline" | "strikeout" | "squiggly" => {
                markup(&mut session, &doc, &ids, item, &label, &kind)?
            }
            "note" => vec![note(&doc, &ids, item, &label)?],
            "freetext" => {
                if session.font.is_none() {
                    session.font = Some(Font::new(&mut doc, Face3::Regular)?);
                }
                let font = session
                    .font
                    .as_mut()
                    .context("the annotation font is missing")?;
                vec![freetext(&doc, &ids, font, item, &label)?]
            }
            "ink" => vec![ink(&doc, &ids, item, &label)?],
            "rectangle" | "ellipse" => vec![shape(&doc, &ids, item, &label, &kind)?],
            "line" | "arrow" => vec![line(&doc, &ids, item, &label, &kind)?],
            other => {
                return Err(invalid(format!(
                    "{label}: unknown type `{other}`; use one of {}",
                    KINDS.join(", ")
                )));
            }
        };
        built.extend(made);
    }
    let now = pdf_now();
    let mut summaries = Vec::new();
    let mut per_page: HashMap<u32, usize> = HashMap::new();
    for item in built {
        let page_id = *ids
            .get(item.page as usize - 1)
            .context("page out of range")?;
        let appearance = doc.add_object(item.appearance);
        let mut dict = item.dict;
        dict.set("AP", dictionary! { "N" => appearance });
        dict.set("P", page_id);
        dict.set("M", Object::string_literal(now.clone()));
        dict.set("CreationDate", Object::string_literal(now.clone()));
        dict.set("NM", Object::string_literal(session.name()));
        if let Some(author) = author {
            dict.set(
                "T",
                Object::String(encode_text(author), lopdf::StringFormat::Hexadecimal),
            );
        }
        let id = doc.add_object(dict);
        let mut list = annots(&doc, page_id);
        list.push(Object::Reference(id));
        set_annots(&mut doc, page_id, list)?;
        *per_page.entry(item.page).or_default() += 1;
        summaries.push(item.summary);
    }
    if let Some(font) = &session.font {
        font.embed(&mut doc)?;
    }
    let path = pdf_target(args, &input, "annotated");
    save(&mut doc, &path)?;
    let mut pages: Vec<u32> = per_page.keys().copied().collect();
    pages.sort_unstable();
    Ok(Output::written(
        &[path],
        json!({ "added": summaries.len(), "pages": pages, "annotations": summaries }),
    ))
}

pub fn encode_text(text: &str) -> Vec<u8> {
    if text.is_ascii() {
        return text.as_bytes().to_vec();
    }
    let mut bytes = vec![0xFE, 0xFF];
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_be_bytes());
    }
    bytes
}

fn text_object(text: &str) -> Object {
    Object::String(encode_text(text), lopdf::StringFormat::Hexadecimal)
}

fn color_array(color: Rgb) -> Object {
    Object::Array(color.iter().map(|c| real(f64::from(*c))).collect())
}

fn rgb_ops(color: Rgb, stroke: bool) -> String {
    format!(
        "{} {} {} {}",
        fmt(f64::from(color[0])),
        fmt(f64::from(color[1])),
        fmt(f64::from(color[2])),
        if stroke { "RG" } else { "rg" }
    )
}

fn base(subtype: &str, rect: [f64; 4], color: Option<Rgb>, opacity: f64) -> Dictionary {
    let mut dict = dictionary! {
        "Type" => "Annot",
        "Subtype" => Object::Name(subtype.as_bytes().to_vec()),
        "Rect" => Object::Array(rect.iter().map(|v| real(*v)).collect()),
        "F" => 4,
    };
    if let Some(color) = color {
        dict.set("C", color_array(color));
    }
    if opacity < 1.0 {
        dict.set("CA", real(opacity));
    }
    dict
}

fn form(bbox: [f64; 4], matrix: Option<[f64; 6]>, ops: String, resources: Dictionary) -> Stream {
    let mut dict = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Form",
        "FormType" => 1,
        "BBox" => Object::Array(bbox.iter().map(|v| real(*v)).collect()),
        "Resources" => resources,
    };
    if let Some(matrix) = matrix {
        dict.set(
            "Matrix",
            Object::Array(matrix.iter().map(|v| real(*v)).collect()),
        );
    }
    let mut stream = Stream::new(dict, ops.into_bytes());
    drop(stream.compress());
    stream
}

fn state(opacity: f64, multiply: bool) -> Option<Dictionary> {
    if opacity >= 1.0 && !multiply {
        return None;
    }
    let mut gs =
        dictionary! { "Type" => "ExtGState", "CA" => real(opacity), "ca" => real(opacity) };
    if multiply {
        gs.set("BM", "Multiply");
    }
    Some(dictionary! { "ExtGState" => dictionary! { "GS0" => gs } })
}

fn styled(opacity: f64, multiply: bool) -> (Dictionary, String) {
    state(opacity, multiply).map_or_else(
        || (Dictionary::new(), String::new()),
        |resources| (resources, "/GS0 gs\n".to_owned()),
    )
}

fn rotation_matrix(g: &Geometry) -> [f64; 6] {
    let m = g.to_user();
    [m[0], m[1], m[2], m[3], 0.0, 0.0]
}

fn grow(rect: [f64; 4], by: f64) -> [f64; 4] {
    [rect[0] - by, rect[1] - by, rect[2] + by, rect[3] + by]
}

fn single_page(obj: &Obj<'_>, ids: &[ObjectId]) -> Result<u32> {
    obj.page("page", ids.len() as u32)?
        .ok_or_else(|| invalid(format!("{} is missing `page`", obj.label())))
}

fn opacity(obj: &Obj<'_>) -> Result<f64> {
    Ok(obj.num("opacity", 0.05, 1.0)?.unwrap_or(1.0))
}

fn markup(
    session: &mut Session<'_>,
    doc: &Document,
    ids: &[ObjectId],
    item: &Value,
    label: &str,
    kind: &str,
) -> Result<Vec<Built>> {
    let obj = Obj::new(item, label, MARKUP_KEYS)?;
    let count = ids.len() as u32;
    let default = match kind {
        "highlight" => [1.0, 0.83, 0.0],
        "underline" => [0.15, 0.39, 0.92],
        "strikeout" => [0.86, 0.15, 0.15],
        _ => [0.09, 0.64, 0.29],
    };
    let color = obj.color("color")?.unwrap_or(default);
    let alpha = opacity(&obj)?;
    let comment = obj.text("comment", 5000)?;
    let mut groups: Vec<(u32, Vec<Quad>, String)> = Vec::new();
    match (obj.text("text", 2000)?, obj.array("rects", 1, 500)?) {
        (Some(_), Some(_)) | (None, None) => {
            return Err(invalid(format!(
                "{label} needs either `text` to search for or `rects` to mark, not both"
            )));
        }
        (Some(text), None) => {
            let query = Query {
                text,
                regex: obj.flag("regex")?,
                case_sensitive: obj.flag("match_case")?,
                whole_word: obj.flag("whole_word")?,
            };
            let found = matcher(&query).map_err(|error| invalid(format!("{label}: {error}")))?;
            let pages = obj
                .pages("page", count)?
                .unwrap_or_else(|| (1..=count).collect());
            let first_only = obj.flag("first_only")?;
            'pages: for page in pages {
                for hit in session.text(page)?.find(&found) {
                    groups.push((page, hit.quads, hit.text));
                    if first_only {
                        break 'pages;
                    }
                }
            }
            if groups.is_empty() {
                return Err(anyhow::anyhow!(
                    "{label}: \"{text}\" was not found on the searched pages; nothing was written"
                ));
            }
        }
        (None, Some(rects)) => {
            for key in ["regex", "match_case", "whole_word", "first_only"] {
                if obj.has(key) {
                    return Err(invalid(format!(
                        "{label}: `{key}` only applies to a `text` search"
                    )));
                }
            }
            let page = single_page(&obj, ids)?;
            let id = *ids.get(page as usize - 1).context("page out of range")?;
            let g = Geometry::of(doc, id);
            let mut quads = Vec::new();
            for (index, rect) in rects.iter().enumerate() {
                let place = format!("{label}.rects[{index}]");
                let values = numbers(rect, &place, 4, -COORD_MAX, COORD_MAX)?;
                let [x, y, w, h] = [values[0], values[1], values[2], values[3]];
                if w <= 0.0 || h <= 0.0 {
                    return Err(invalid(format!(
                        "{place} needs a positive width and height, as [x, y, width, height]"
                    )));
                }
                check_point(&place, &g, page, x, y)?;
                quads.push([
                    user_point(&g, x, y),
                    user_point(&g, x + w, y),
                    user_point(&g, x, y + h),
                    user_point(&g, x + w, y + h),
                ]);
            }
            groups.push((page, quads, String::new()));
        }
    }
    let subtype = match kind {
        "highlight" => "Highlight",
        "underline" => "Underline",
        "strikeout" => "StrikeOut",
        _ => "Squiggly",
    };
    let mut out = Vec::new();
    for (page, quads, found) in groups {
        let rect = grow(bounds(&quads), 1.0);
        let (resources, mut ops) = styled(alpha, kind == "highlight");
        for quad in &quads {
            ops.push_str(&markup_ops(kind, quad, color));
        }
        let mut dict = base(subtype, rect, Some(color), alpha);
        let points: Vec<Object> = quads
            .iter()
            .flatten()
            .flat_map(|(x, y)| [real(*x), real(*y)])
            .collect();
        dict.set("QuadPoints", Object::Array(points));
        if let Some(comment) = comment {
            dict.set("Contents", text_object(comment));
        }
        out.push(Built {
            page,
            dict,
            appearance: form(rect, None, ops, resources),
            summary: json!({ "type": kind, "page": page, "text": found, "color": hex(color) }),
        });
    }
    Ok(out)
}

fn lerp(a: (f64, f64), b: (f64, f64), t: f64) -> (f64, f64) {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

fn markup_ops(kind: &str, quad: &Quad, color: Rgb) -> String {
    let [ul, ur, ll, lr] = *quad;
    let height = (ul.0 - ll.0).hypot(ul.1 - ll.1);
    let point = |p: (f64, f64)| format!("{} {}", fmt(p.0), fmt(p.1));
    match kind {
        "highlight" => format!(
            "{}\n{} m {} l {} l {} l h f\n",
            rgb_ops(color, false),
            point(ul),
            point(ur),
            point(lr),
            point(ll)
        ),
        "underline" | "strikeout" => {
            let t = if kind == "underline" { 0.14 } else { 0.43 };
            format!(
                "{}\n{} w 0 J\n{} m {} l S\n",
                rgb_ops(color, true),
                fmt((height * 0.07).max(0.6)),
                point(lerp(ll, ul, t)),
                point(lerp(lr, ur, t))
            )
        }
        _ => {
            let start = lerp(ll, ul, 0.08);
            let end = lerp(lr, ur, 0.08);
            let up = ((ul.0 - ll.0) * 0.06, (ul.1 - ll.1) * 0.06);
            let length = (end.0 - start.0).hypot(end.1 - start.1);
            let steps = ((length / (height * 0.16).max(1.0)).ceil() as usize).clamp(2, 4000);
            let mut ops = format!(
                "{}\n{} w 1 j\n{} m",
                rgb_ops(color, true),
                fmt((height * 0.05).max(0.5)),
                point(start)
            );
            for step in 1..=steps {
                let base = lerp(start, end, step as f64 / steps as f64);
                let sign = if step % 2 == 1 { 1.0 } else { 0.0 };
                ops.push_str(&format!(
                    " {} l",
                    point((base.0 + up.0 * sign, base.1 + up.1 * sign))
                ));
            }
            ops.push_str(" S\n");
            ops
        }
    }
}

fn note(doc: &Document, ids: &[ObjectId], item: &Value, label: &str) -> Result<Built> {
    let obj = Obj::new(item, label, NOTE_KEYS)?;
    let page = single_page(&obj, ids)?;
    let id = *ids.get(page as usize - 1).context("page out of range")?;
    let g = Geometry::of(doc, id);
    let x = obj.need_num("x", -COORD_MAX, COORD_MAX)?;
    let y = obj.need_num("y", -COORD_MAX, COORD_MAX)?;
    check_point(label, &g, page, x, y)?;
    let text = obj.need_text("text", 20_000)?;
    let icon = obj.choice("icon", ICONS)?.unwrap_or("note");
    let color = obj.color("color")?.unwrap_or([1.0, 0.83, 0.0]);
    let alpha = opacity(&obj)?;
    let size = 20.0;
    let rect = user_rect(&g, x, y, size, size);
    let (resources, mut ops) = styled(alpha, false);
    ops.push_str(&format!(
        "{}\n0.25 0.25 0.25 RG 0.8 w 1 j\n1.5 4.5 m 1.5 18.5 l 18.5 18.5 l 18.5 4.5 l 9 4.5 l 5 1 l 5.5 4.5 l h B\n",
        rgb_ops(color, false)
    ));
    ops.push_str("0.25 0.25 0.25 RG 1 w 1 J\n5 14.5 m 15 14.5 l S\n5 11.5 m 15 11.5 l S\n5 8.5 m 12 8.5 l S\n");
    let name = match icon {
        "comment" => "Comment",
        "key" => "Key",
        "help" => "Help",
        "paragraph" => "Paragraph",
        "newparagraph" => "NewParagraph",
        "insert" => "Insert",
        _ => "Note",
    };
    let mut dict = base("Text", rect, Some(color), alpha);
    dict.set("F", 28);
    dict.set("Name", Object::Name(name.as_bytes().to_vec()));
    dict.set("Contents", text_object(text));
    dict.set("Open", obj.flag("open")?);
    Ok(Built {
        page,
        dict,
        appearance: form(
            [0.0, 0.0, size, size],
            Some(rotation_matrix(&g)),
            ops,
            resources,
        ),
        summary: json!({ "type": "note", "page": page, "text": text, "color": hex(color) }),
    })
}

pub fn wrap(font: &Font, text: &str, size: f32, max: Option<f64>) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let paragraph = paragraph.trim_end_matches('\r');
        let Some(max) = max else {
            lines.push(paragraph.to_owned());
            continue;
        };
        let mut current = String::new();
        for word in paragraph.split(' ') {
            let candidate = if current.is_empty() {
                word.to_owned()
            } else {
                format!("{current} {word}")
            };
            if current.is_empty() || f64::from(font.width(&candidate, size)) <= max {
                current = candidate;
            } else {
                lines.push(std::mem::take(&mut current));
                word.clone_into(&mut current);
            }
        }
        lines.push(current);
    }
    lines
}

fn freetext(
    doc: &Document,
    ids: &[ObjectId],
    font: &mut Font,
    item: &Value,
    label: &str,
) -> Result<Built> {
    let obj = Obj::new(item, label, FREETEXT_KEYS)?;
    let page = single_page(&obj, ids)?;
    let id = *ids.get(page as usize - 1).context("page out of range")?;
    let g = Geometry::of(doc, id);
    let x = obj.need_num("x", -COORD_MAX, COORD_MAX)?;
    let y = obj.need_num("y", -COORD_MAX, COORD_MAX)?;
    check_point(label, &g, page, x, y)?;
    let text = obj.need_text("text", 20_000)?;
    let size = obj.num("font_size", 4.0, 144.0)?.unwrap_or(12.0);
    let color = obj.color("color")?.unwrap_or([0.0, 0.0, 0.0]);
    let background = obj.color("background")?;
    let border = obj.color("border")?;
    let border_width = obj
        .num("border_width", 0.0, 20.0)?
        .unwrap_or(if border.is_some() { 1.0 } else { 0.0 });
    let align = obj.choice("align", ALIGNS)?.unwrap_or("left");
    let alpha = opacity(&obj)?;
    let pad = 4.0 + border_width;
    let width = obj.num("width", 10.0, COORD_MAX)?;
    let lines = wrap(
        font,
        text,
        size as f32,
        width.map(|w| (w - 2.0 * pad).max(1.0)),
    );
    let leading = size * 1.25;
    let widest = lines
        .iter()
        .map(|line| f64::from(font.width(line, size as f32)))
        .fold(0.0, f64::max);
    let w = width.unwrap_or(widest + 2.0 * pad).max(10.0);
    let h = obj
        .num("height", 10.0, COORD_MAX)?
        .unwrap_or(lines.len() as f64 * leading + 2.0 * pad - (leading - size))
        .max(10.0);
    let rect = user_rect(&g, x, y, w, h);
    let (mut resources, mut ops) = styled(alpha, false);
    resources.set("Font", dictionary! { "KmF" => Object::Reference(font.id) });
    if let Some(fill) = background {
        ops.push_str(&format!(
            "{}\n0 0 {} {} re f\n",
            rgb_ops(fill, false),
            fmt(w),
            fmt(h)
        ));
    }
    if let (Some(stroke), true) = (border, border_width > 0.0) {
        ops.push_str(&format!(
            "{}\n{} w {} {} {} {} re S\n",
            rgb_ops(stroke, true),
            fmt(border_width),
            fmt(border_width / 2.0),
            fmt(border_width / 2.0),
            fmt(w - border_width),
            fmt(h - border_width)
        ));
    }
    ops.push_str(&format!("q 0 0 {} {} re W n\n", fmt(w), fmt(h)));
    let cap = f64::from(font.cap_height(size as f32));
    for (index, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let line_width = f64::from(font.width(line, size as f32));
        let left = match align {
            "center" => (w - line_width) / 2.0,
            "right" => w - pad - line_width,
            _ => pad,
        };
        let baseline = h - pad - cap - index as f64 * leading;
        let hex_text = font.encode(line);
        ops.push_str(&format!(
            "BT /KmF {} Tf {} {} {} Td {hex_text} Tj ET\n",
            fmt(size),
            rgb_ops(color, false),
            fmt(left),
            fmt(baseline)
        ));
    }
    ops.push_str("Q\n");
    let mut dict = base("FreeText", rect, background, alpha);
    dict.set("Contents", text_object(text));
    dict.set(
        "DA",
        Object::string_literal(format!("/Helv {} Tf {}", fmt(size), rgb_ops(color, false))),
    );
    dict.set(
        "DS",
        Object::string_literal(format!(
            "font: Helvetica,sans-serif {}pt; text-align:{align}; color:{}",
            fmt(size),
            hex(color)
        )),
    );
    dict.set(
        "Q",
        match align {
            "center" => 1,
            "right" => 2,
            _ => 0,
        },
    );
    dict.set("BS", dictionary! { "W" => real(border_width), "S" => "S" });
    Ok(Built {
        page,
        dict,
        appearance: form([0.0, 0.0, w, h], Some(rotation_matrix(&g)), ops, resources),
        summary: json!({ "type": "freetext", "page": page, "text": text, "lines": lines.len() }),
    })
}

fn ink(doc: &Document, ids: &[ObjectId], item: &Value, label: &str) -> Result<Built> {
    let obj = Obj::new(item, label, INK_KEYS)?;
    let page = single_page(&obj, ids)?;
    let id = *ids.get(page as usize - 1).context("page out of range")?;
    let g = Geometry::of(doc, id);
    let paths = obj
        .array("paths", 1, 100)?
        .ok_or_else(|| invalid(format!("{label} is missing `paths`, a list of point lists")))?;
    let width = obj.num("width", 0.25, 50.0)?.unwrap_or(2.0);
    let color = obj.color("color")?.unwrap_or([0.15, 0.39, 0.92]);
    let alpha = opacity(&obj)?;
    let comment = obj.text("comment", 5000)?;
    let mut strokes: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut total = 0;
    for (index, path) in paths.iter().enumerate() {
        let place = format!("{label}.paths[{index}]");
        let points = path
            .as_array()
            .filter(|points| (2..=5000).contains(&points.len()))
            .ok_or_else(|| invalid(format!("{place} must be a list of 2 to 5000 [x, y] points")))?;
        let mut stroke = Vec::new();
        for (at, point) in points.iter().enumerate() {
            let spot = format!("{place}[{at}]");
            let values = numbers(point, &spot, 2, -COORD_MAX, COORD_MAX)?;
            check_point(&spot, &g, page, values[0], values[1])?;
            stroke.push(user_point(&g, values[0], values[1]));
        }
        total += stroke.len();
        strokes.push(stroke);
    }
    let quads: Vec<Quad> = strokes.iter().flatten().map(|p| [*p, *p, *p, *p]).collect();
    let rect = grow(bounds(&quads), width + 1.0);
    let (resources, mut ops) = styled(alpha, false);
    ops.push_str(&format!(
        "{}\n{} w 1 J 1 j\n",
        rgb_ops(color, true),
        fmt(width)
    ));
    let mut list = Vec::new();
    for stroke in &strokes {
        let mut segment = String::new();
        for (index, (x, y)) in stroke.iter().enumerate() {
            segment.push_str(&format!(
                "{} {} {} ",
                fmt(*x),
                fmt(*y),
                if index == 0 { "m" } else { "l" }
            ));
        }
        segment.push_str("S\n");
        ops.push_str(&segment);
        list.push(Object::Array(
            stroke
                .iter()
                .flat_map(|(x, y)| [real(*x), real(*y)])
                .collect(),
        ));
    }
    let mut dict = base("Ink", rect, Some(color), alpha);
    dict.set("InkList", Object::Array(list));
    dict.set("BS", dictionary! { "W" => real(width), "S" => "S" });
    if let Some(comment) = comment {
        dict.set("Contents", text_object(comment));
    }
    Ok(Built {
        page,
        dict,
        appearance: form(rect, None, ops, resources),
        summary: json!({ "type": "ink", "page": page, "strokes": strokes.len(), "points": total }),
    })
}

fn shape(doc: &Document, ids: &[ObjectId], item: &Value, label: &str, kind: &str) -> Result<Built> {
    let obj = Obj::new(item, label, SHAPE_KEYS)?;
    let page = single_page(&obj, ids)?;
    let id = *ids.get(page as usize - 1).context("page out of range")?;
    let g = Geometry::of(doc, id);
    let x = obj.need_num("x", -COORD_MAX, COORD_MAX)?;
    let y = obj.need_num("y", -COORD_MAX, COORD_MAX)?;
    check_point(label, &g, page, x, y)?;
    let w = obj.need_num("width", 1.0, COORD_MAX)?;
    let h = obj.need_num("height", 1.0, COORD_MAX)?;
    let color = obj.color("color")?.unwrap_or([0.86, 0.15, 0.15]);
    let fill = obj.color("fill")?;
    let border = obj.num("border_width", 0.0, 50.0)?.unwrap_or(2.0);
    if border == 0.0 && fill.is_none() {
        return Err(invalid(format!(
            "{label} would be invisible; give it a `fill` or a `border_width` above 0"
        )));
    }
    let alpha = opacity(&obj)?;
    let comment = obj.text("comment", 5000)?;
    let inner = user_rect(&g, x, y, w, h);
    let rect = grow(inner, border / 2.0);
    let (resources, mut ops) = styled(alpha, false);
    if let Some(fill) = fill {
        ops.push_str(&rgb_ops(fill, false));
        ops.push('\n');
    }
    ops.push_str(&format!("{}\n{} w\n", rgb_ops(color, true), fmt(border)));
    let paint = match (fill.is_some(), border > 0.0) {
        (true, true) => "B",
        (true, false) => "f",
        _ => "S",
    };
    let [x0, y0, x1, y1] = inner;
    if kind == "rectangle" {
        ops.push_str(&format!(
            "{} {} {} {} re {paint}\n",
            fmt(x0),
            fmt(y0),
            fmt(x1 - x0),
            fmt(y1 - y0)
        ));
    } else {
        ops.push_str(&ellipse_path(x0, y0, x1, y1));
        ops.push_str(paint);
        ops.push('\n');
    }
    let subtype = if kind == "rectangle" {
        "Square"
    } else {
        "Circle"
    };
    let mut dict = base(subtype, rect, Some(color), alpha);
    if let Some(fill) = fill {
        dict.set("IC", color_array(fill));
    }
    dict.set("BS", dictionary! { "W" => real(border), "S" => "S" });
    if let Some(comment) = comment {
        dict.set("Contents", text_object(comment));
    }
    Ok(Built {
        page,
        dict,
        appearance: form(rect, None, ops, resources),
        summary: json!({ "type": kind, "page": page, "color": hex(color) }),
    })
}

fn line(doc: &Document, ids: &[ObjectId], item: &Value, label: &str, kind: &str) -> Result<Built> {
    let obj = Obj::new(item, label, LINE_KEYS)?;
    let page = single_page(&obj, ids)?;
    let id = *ids.get(page as usize - 1).context("page out of range")?;
    let g = Geometry::of(doc, id);
    let mut ends = Vec::new();
    for key in ["from", "to"] {
        let spot = format!("{label}.{key}");
        let value = item
            .get(key)
            .ok_or_else(|| invalid(format!("{label} is missing `{key}`, an [x, y] point")))?;
        let values = numbers(value, &spot, 2, -COORD_MAX, COORD_MAX)?;
        check_point(&spot, &g, page, values[0], values[1])?;
        ends.push(user_point(&g, values[0], values[1]));
    }
    let (start, end) = (ends[0], ends[1]);
    let width = obj.num("width", 0.25, 50.0)?.unwrap_or(2.0);
    let color = obj.color("color")?.unwrap_or([0.86, 0.15, 0.15]);
    let alpha = opacity(&obj)?;
    let comment = obj.text("comment", 5000)?;
    let arrow = kind == "arrow";
    let head = (width * 4.0).max(8.0);
    let reach = if arrow { head + width } else { width };
    let quads = [[start, start, start, start], [end, end, end, end]];
    let rect = grow(bounds(&quads), reach + 1.0);
    let (resources, mut ops) = styled(alpha, false);
    ops.push_str(&format!(
        "{}\n{}\n{} w 1 J 1 j\n{} {} m {} {} l S\n",
        rgb_ops(color, true),
        rgb_ops(color, false),
        fmt(width),
        fmt(start.0),
        fmt(start.1),
        fmt(end.0),
        fmt(end.1)
    ));
    if arrow {
        let angle = (end.1 - start.1).atan2(end.0 - start.0);
        let wing = |turn: f64| {
            (
                end.0 - head * (angle + turn).cos(),
                end.1 - head * (angle + turn).sin(),
            )
        };
        let (left, right) = (wing(0.45), wing(-0.45));
        ops.push_str(&format!(
            "{} {} m {} {} l {} {} l h f\n",
            fmt(end.0),
            fmt(end.1),
            fmt(left.0),
            fmt(left.1),
            fmt(right.0),
            fmt(right.1)
        ));
    }
    let mut dict = base("Line", rect, Some(color), alpha);
    dict.set(
        "L",
        Object::Array(vec![real(start.0), real(start.1), real(end.0), real(end.1)]),
    );
    dict.set("BS", dictionary! { "W" => real(width), "S" => "S" });
    if arrow {
        dict.set(
            "LE",
            vec![
                Object::Name(b"None".to_vec()),
                Object::Name(b"ClosedArrow".to_vec()),
            ],
        );
        dict.set("IC", color_array(color));
    }
    if let Some(comment) = comment {
        dict.set("Contents", text_object(comment));
    }
    Ok(Built {
        page,
        dict,
        appearance: form(rect, None, ops, resources),
        summary: json!({ "type": kind, "page": page, "color": hex(color) }),
    })
}

pub fn ellipse_path(x0: f64, y0: f64, x1: f64, y1: f64) -> String {
    let k = 0.552_284_75;
    let (cx, cy) = (f64::midpoint(x0, x1), f64::midpoint(y0, y1));
    let (rx, ry) = ((x1 - x0) / 2.0, (y1 - y0) / 2.0);
    let p = |x: f64, y: f64| format!("{} {}", fmt(x), fmt(y));
    format!(
        "{} m {} {} {} c {} {} {} c {} {} {} c {} {} {} c h ",
        p(cx + rx, cy),
        p(cx + rx, cy + k * ry),
        p(cx + k * rx, cy + ry),
        p(cx, cy + ry),
        p(cx - k * rx, cy + ry),
        p(cx - rx, cy + k * ry),
        p(cx - rx, cy),
        p(cx - rx, cy - k * ry),
        p(cx - k * rx, cy - ry),
        p(cx, cy - ry),
        p(cx + k * rx, cy - ry),
        p(cx + rx, cy - k * ry),
        p(cx + rx, cy)
    )
}

struct Listed {
    page: u32,
    index: usize,
    id: Option<ObjectId>,
    kind: String,
    entry: Value,
}

fn rect_numbers(doc: &Document, annot: &Dictionary) -> Option<[f64; 4]> {
    let Ok(Object::Array(items)) = annot.get(b"Rect").map(|r| super::common::resolve(doc, r))
    else {
        return None;
    };
    let values: Vec<f64> = items.iter().filter_map(|v| number(doc, v)).collect();
    (values.len() == 4).then(|| {
        [
            values[0].min(values[2]),
            values[1].min(values[3]),
            values[0].max(values[2]),
            values[1].max(values[3]),
        ]
    })
}

fn collect(doc: &Document, pages: Option<&HashSet<u32>>) -> Vec<Listed> {
    let mut found = Vec::new();
    for (page, page_id) in doc.get_pages() {
        if pages.is_some_and(|pages| !pages.contains(&page)) {
            continue;
        }
        let g = Geometry::of(doc, page_id);
        let mut index = 0;
        for item in annots(doc, page_id) {
            let Some(annot) = get_dict(doc, &item) else {
                continue;
            };
            let subtype = subtype_of(annot);
            if subtype == "Popup" || subtype.is_empty() {
                continue;
            }
            index += 1;
            let kind = kind_name(&subtype);
            let field = |key: &[u8]| annot.get(key).ok().and_then(|v| text_of(doc, v));
            let color = match annot.get(b"C").map(|c| super::common::resolve(doc, c)) {
                Ok(Object::Array(items)) if items.len() == 3 => {
                    let values: Vec<f32> = items
                        .iter()
                        .filter_map(|v| number(doc, v))
                        .map(|v| v as f32)
                        .collect();
                    (values.len() == 3).then(|| hex([values[0], values[1], values[2]]))
                }
                _ => None,
            };
            let rect = rect_numbers(doc, annot).map(|r| {
                let v = visual_rect(&g, r);
                v.iter()
                    .map(|n| (n * 100.0).round() / 100.0)
                    .collect::<Vec<f64>>()
            });
            found.push(Listed {
                page,
                index,
                id: item.as_reference().ok(),
                kind: kind.clone(),
                entry: json!({
                    "page": page,
                    "index": index,
                    "type": kind,
                    "rect": rect,
                    "contents": field(b"Contents"),
                    "author": field(b"T"),
                    "color": color,
                    "name": field(b"NM"),
                    "modified": field(b"M"),
                }),
            });
            if let Some(listed) = found.last_mut() {
                geometry_of(doc, annot, &g, &mut listed.entry);
            }
        }
    }
    found
}

fn numbers_of(doc: &Document, object: Option<&Object>) -> Vec<f64> {
    match object.map(|object| super::common::resolve(doc, object)) {
        Some(Object::Array(items)) => items.iter().filter_map(|v| number(doc, v)).collect(),
        _ => Vec::new(),
    }
}

fn visual_point(g: &Geometry, x: f64, y: f64) -> Value {
    let (vx, vy) = apply(g.to_visual(), x, y);
    json!([
        (vx * 100.0).round() / 100.0,
        ((g.height - vy) * 100.0).round() / 100.0
    ])
}

fn color_of(doc: &Document, object: Option<&Object>) -> Option<String> {
    let values = numbers_of(doc, object);
    match values.as_slice() {
        [r, g, b] => Some(hex([*r as f32, *g as f32, *b as f32])),
        [gray] => Some(hex([*gray as f32, *gray as f32, *gray as f32])),
        _ => None,
    }
}

fn geometry_of(doc: &Document, annot: &Dictionary, g: &Geometry, entry: &mut Value) {
    if let Some(opacity) = annot.get(b"CA").ok().and_then(|v| number(doc, v)) {
        entry["opacity"] = json!(opacity);
    }
    if let Some(fill) = color_of(doc, annot.get(b"IC").ok()) {
        entry["fill"] = json!(fill);
    }
    let width = annot
        .get(b"BS")
        .ok()
        .and_then(|bs| get_dict(doc, bs))
        .and_then(|bs| bs.get(b"W").ok())
        .and_then(|w| number(doc, w));
    if let Some(width) = width {
        entry["border_width"] = json!(width);
    }
    let quads = numbers_of(doc, annot.get(b"QuadPoints").ok());
    if quads.len() >= 8 {
        let boxes: Vec<Value> = quads
            .as_chunks::<8>()
            .0
            .iter()
            .map(|q| {
                let xs = [q[0], q[2], q[4], q[6]];
                let ys = [q[1], q[3], q[5], q[7]];
                let rect = [
                    xs.iter().copied().fold(f64::INFINITY, f64::min),
                    ys.iter().copied().fold(f64::INFINITY, f64::min),
                    xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                    ys.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                ];
                json!(visual_rect(g, rect).map(|v| (v * 100.0).round() / 100.0))
            })
            .collect();
        entry["rects"] = Value::Array(boxes);
    }
    if let Ok(ink) = annot
        .get(b"InkList")
        .map(|ink| super::common::resolve(doc, ink))
        && let Object::Array(strokes) = ink
    {
        let paths: Vec<Value> = strokes
            .iter()
            .map(|stroke| {
                let points = numbers_of(doc, Some(stroke));
                Value::Array(
                    points
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|p| visual_point(g, p[0], p[1]))
                        .collect(),
                )
            })
            .collect();
        entry["paths"] = Value::Array(paths);
    }
    let line = numbers_of(doc, annot.get(b"L").ok());
    if line.len() == 4 {
        entry["from"] = visual_point(g, line[0], line[1]);
        entry["to"] = visual_point(g, line[2], line[3]);
        let ends: Vec<String> = match annot.get(b"LE").map(|le| super::common::resolve(doc, le)) {
            Ok(Object::Array(items)) => items
                .iter()
                .filter_map(|item| item.as_name().ok())
                .map(|name| String::from_utf8_lossy(name).into_owned())
                .collect(),
            _ => Vec::new(),
        };
        if !ends.is_empty() {
            entry["ends"] = json!(ends);
        }
    }
    if let Some(appearance) = annot.get(b"DA").ok().and_then(|da| text_of(doc, da)) {
        let words: Vec<&str> = appearance.split_whitespace().collect();
        if let Some(at) = words.iter().position(|word| *word == "Tf")
            && let Some(size) = at.checked_sub(1).and_then(|i| words[i].parse::<f64>().ok())
        {
            entry["font_size"] = json!(size);
        }
    }
}

fn page_filter(args: &Args, count: u32) -> Result<Option<HashSet<u32>>> {
    args.opt_str("pages")
        .map(|spec| parse_pages(spec, count).map(|pages| pages.into_iter().collect()))
        .transpose()
}

fn kind_filter(args: &Args) -> Result<Vec<String>> {
    let kinds: Vec<String> = args
        .strings("kinds")
        .iter()
        .map(|kind| kind.trim().to_ascii_lowercase())
        .collect();
    for kind in &kinds {
        if !LISTED.contains(&kind.as_str()) {
            return Err(invalid(format!(
                "`kinds` has unknown type `{kind}`; use any of {}",
                LISTED.join(", ")
            )));
        }
    }
    Ok(kinds)
}

fn list(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let doc = load(args, &input)?;
    if args.opt_int("index").is_some() {
        return Err(invalid("`index` only applies when `action` is remove"));
    }
    let pages = page_filter(args, doc.get_pages().len() as u32)?;
    let kinds = kind_filter(args)?;
    let found: Vec<Listed> = collect(&doc, pages.as_ref())
        .into_iter()
        .filter(|item| kinds.is_empty() || kinds.contains(&item.kind))
        .collect();
    let mut text = format!(
        "{} annotation{}",
        found.len(),
        if found.len() == 1 { "" } else { "s" }
    );
    let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for item in &found {
        *counts.entry(item.kind.clone()).or_default() += 1;
        let contents = item.entry["contents"]
            .as_str()
            .map(|c| {
                let short: String = c.chars().take(60).collect();
                format!(": {}", short.replace('\n', " "))
            })
            .unwrap_or_default();
        text.push_str(&format!(
            "\n  p{} #{} {}{contents}",
            item.page, item.index, item.kind
        ));
    }
    let entries: Vec<Value> = found.into_iter().map(|item| item.entry).collect();
    Ok(Output::with(
        text,
        json!({ "count": entries.len(), "by_type": counts, "annotations": entries }),
    ))
}

fn remove(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mut doc = load(args, &input)?;
    let count = doc.get_pages().len() as u32;
    let pages = page_filter(args, count)?;
    let kinds = kind_filter(args)?;
    let index = args.opt_int("index");
    if index.is_some() && pages.as_ref().is_none_or(|pages| pages.len() != 1) {
        return Err(invalid(
            "`index` needs `pages` to name exactly one page, like pages: \"2\"",
        ));
    }
    let found = collect(&doc, pages.as_ref());
    if let Some(index) = index {
        let available = found.len();
        if index as usize > available {
            return Err(invalid(format!(
                "`index` {index} is out of range; that page has {available} annotation{}",
                if available == 1 { "" } else { "s" }
            )));
        }
    }
    let doomed: HashSet<ObjectId> = found
        .iter()
        .filter(|item| {
            if kinds.is_empty() {
                item.kind != "link"
            } else {
                kinds.contains(&item.kind)
            }
        })
        .filter(|item| index.is_none_or(|index| item.index as i64 == index))
        .filter_map(|item| item.id)
        .collect();
    let mut removed = 0;
    let mut remaining = 0;
    for page_id in page_ids(&doc) {
        let items = annots(&doc, page_id);
        if items.is_empty() {
            continue;
        }
        let mut keep = Vec::new();
        for item in items {
            let id = item.as_reference().ok();
            let annot = get_dict(&doc, &item);
            let parent_gone = annot
                .and_then(|a| a.get(b"Parent").ok())
                .and_then(|p| p.as_reference().ok())
                .is_some_and(|parent| doomed.contains(&parent));
            let is_popup = annot.is_some_and(|a| subtype_of(a) == "Popup");
            if id.is_some_and(|id| doomed.contains(&id)) {
                removed += 1;
            } else if !(is_popup && parent_gone) {
                if !is_popup {
                    remaining += 1;
                }
                keep.push(item);
            }
        }
        set_annots(&mut doc, page_id, keep)?;
    }
    for id in &doomed {
        drop(doc.objects.remove(id));
    }
    let path = pdf_target(args, &input, "cleaned");
    save(&mut doc, &path)?;
    Ok(Output::written(
        &[path],
        json!({ "removed": removed, "remaining": remaining }),
    ))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::{Map, json};

    use super::*;

    fn run(name: &str, args: Value) -> Result<Output> {
        let found = crate::registry::find(name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        crate::cli::run_tool(&found, map)
    }

    fn sample(dir: &Path) -> std::path::PathBuf {
        let path = dir.join("sample.pdf");
        run(
            "text-to-pdf",
            json!({ "text": "The quick brown fox jumps over the lazy dog.\nSecond line with Kimoyo text.", "output": path.display().to_string() }),
        )
        .unwrap();
        path
    }

    #[test]
    fn adds_lists_and_removes_every_kind() {
        let dir = tempfile::tempdir().unwrap();
        let input = sample(dir.path());
        let out = dir.path().join("annotated.pdf");
        let added = run(
            "pdf-annotate",
            json!({
                "input": input.display().to_string(),
                "author": "Ada",
                "annotations": [
                    { "type": "highlight", "text": "quick brown", "comment": "nice" },
                    { "type": "underline", "text": "lazy dog" },
                    { "type": "strikeout", "page": 1, "rects": [[60, 60, 100, 12]] },
                    { "type": "squiggly", "text": "Kimoyo", "color": "#00ff00" },
                    { "type": "note", "page": 1, "x": 500, "y": 40, "text": "Check this", "icon": "comment" },
                    { "type": "freetext", "page": 1, "x": 72, "y": 300, "text": "Reviewed\nby Ada", "font_size": 14, "background": "#fffbe6", "border": "#333333" },
                    { "type": "ink", "page": 1, "paths": [[[100, 400], [150, 420], [200, 400]]], "width": 3 },
                    { "type": "rectangle", "page": 1, "x": 300, "y": 400, "width": 100, "height": 50, "fill": "#ff0000", "opacity": 0.4 },
                    { "type": "ellipse", "page": 1, "x": 300, "y": 500, "width": 80, "height": 40 }
                ],
                "output": out.display().to_string(),
            }),
        )
        .unwrap();
        assert_eq!(added.data["added"], 9);
        let listed = run(
            "pdf-annotate",
            json!({ "input": out.display().to_string(), "action": "list" }),
        )
        .unwrap();
        assert_eq!(listed.data["count"], 9, "{}", listed.text);
        assert_eq!(listed.data["annotations"][0]["author"], "Ada");
        assert_eq!(listed.data["annotations"][0]["contents"], "nice");
        let doc = Document::load(&out).unwrap();
        for object in doc.objects.values() {
            if let Ok(dict) = object.as_dict() {
                if dict.has_type(b"Annot") {
                    assert!(dict.get(b"AP").is_ok());
                }
            }
        }
        let pdf = open_pdf(&out, None).unwrap();
        let page = &pdf.pages()[0];
        let text = page_text(page, true).text;
        assert!(text.contains("Reviewed by Ada"), "{text}");
        let cleaned = dir.path().join("cleaned.pdf");
        let removed = run(
            "pdf-annotate",
            json!({ "input": out.display().to_string(), "action": "remove", "kinds": ["highlight", "note"], "output": cleaned.display().to_string() }),
        )
        .unwrap();
        assert_eq!(removed.data["removed"], 2);
        assert_eq!(removed.data["remaining"], 7);
        let single = dir.path().join("single.pdf");
        let removed = run(
            "pdf-annotate",
            json!({ "input": cleaned.display().to_string(), "action": "remove", "pages": "1", "index": 1, "output": single.display().to_string() }),
        )
        .unwrap();
        assert_eq!(removed.data["remaining"], 6);
    }

    #[test]
    fn rejects_bad_annotations() {
        let dir = tempfile::tempdir().unwrap();
        let input = sample(dir.path());
        let input = input.display().to_string();
        let bad = [
            json!([{ "type": "blink", "page": 1 }]),
            json!([{ "type": "highlight", "text": "fox", "extra": 1 }]),
            json!([{ "type": "highlight", "page": 1 }]),
            json!([{ "type": "highlight", "page": 1, "rects": [[1, 2, 3]] }]),
            json!([{ "type": "note", "page": 9, "x": 1, "y": 1, "text": "x" }]),
            json!([{ "type": "note", "page": 1, "x": 5000, "y": 1, "text": "x" }]),
            json!([{ "type": "rectangle", "page": 1, "x": 1, "y": 1, "width": 5, "height": 5, "border_width": 0 }]),
            json!([{ "type": "ink", "page": 1, "paths": [[[1, 1]]] }]),
            json!([{ "type": "freetext", "page": 1, "x": 1, "y": 1, "text": "x", "align": "middle" }]),
            json!([]),
        ];
        for annotations in bad {
            let error = run(
                "pdf-annotate",
                json!({ "input": input, "annotations": annotations }),
            )
            .unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{annotations}: {error:#}"
            );
        }
        let missing = run(
            "pdf-annotate",
            json!({ "input": input, "annotations": [{ "type": "highlight", "text": "missing words here" }] }),
        )
        .unwrap_err();
        assert_eq!(
            crate::spec::ErrorKind::of(&missing),
            crate::spec::ErrorKind::Failed,
            "{missing:#}"
        );
        assert!(missing.to_string().contains("was not found"), "{missing:#}");
        let error = run(
            "pdf-annotate",
            json!({ "input": input, "action": "list", "author": "x" }),
        )
        .unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
        let error = run(
            "pdf-annotate",
            json!({ "input": input, "kinds": ["ink"], "annotations": [] }),
        )
        .unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
        let error = run(
            "pdf-annotate",
            json!({ "input": input, "action": "remove", "index": 1 }),
        )
        .unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
    }
}
