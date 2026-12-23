use std::collections::{HashMap, HashSet};

use anyhow::Result;
use hayro::hayro_syntax::Pdf;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};
use serde_json::{Map, Value, json};

use super::common::{
    get_dict, invalid, name_of, number, open, pdf_target, real, resolve, save, text_of, unsupported,
};
use super::draw::{Geometry, annotation_pages, fmt, rect_of};
use super::locate::{LaidLine, page_text, union};
use super::ops::{COORD_MAX, Obj, annots, check_point, set_annots, user_rect, visual_rect};
use super::render::open_pdf_bytes;
use crate::output::Output;
use crate::spec::Args;

const RADIO: i64 = 1 << 15;
const PUSH: i64 = 1 << 16;
const COMBO: i64 = 1 << 17;
const EDIT: i64 = 1 << 18;
const MULTILINE: i64 = 1 << 12;
const READ_ONLY: i64 = 1;

struct Field {
    id: ObjectId,
    name: String,
    kind: &'static str,
    flags: i64,
    value: Value,
    options: Vec<String>,
    states: Vec<String>,
    widgets: Vec<ObjectId>,
    max_len: Option<i64>,
}

fn inherited<'a>(doc: &'a Document, chain: &[&'a Dictionary], key: &[u8]) -> Option<&'a Object> {
    chain
        .iter()
        .rev()
        .find_map(|dict| dict.get(key).ok())
        .map(|value| resolve(doc, value))
}

fn on_states(doc: &Document, widget: &Dictionary) -> Vec<String> {
    widget
        .get(b"AP")
        .ok()
        .and_then(|ap| get_dict(doc, ap))
        .and_then(|ap| ap.get(b"N").ok())
        .and_then(|n| match resolve(doc, n) {
            Object::Dictionary(normal) => Some(normal),
            _ => None,
        })
        .map(|normal| {
            normal
                .iter()
                .map(|(key, _)| String::from_utf8_lossy(key).into_owned())
                .filter(|key| key != "Off")
                .collect()
        })
        .unwrap_or_default()
}

fn option_list(doc: &Document, value: Option<&Object>) -> Vec<String> {
    let Some(Object::Array(items)) = value else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| match resolve(doc, item) {
            Object::Array(pair) => pair.get(1).or(pair.first()).and_then(|v| text_of(doc, v)),
            other => text_of(doc, other),
        })
        .collect()
}

fn collect(
    doc: &Document,
    id: ObjectId,
    chain: &mut Vec<ObjectId>,
    seen: &mut HashSet<ObjectId>,
    fields: &mut Vec<Field>,
) {
    if !seen.insert(id) || chain.len() > 32 || fields.len() > 10_000 {
        return;
    }
    let Ok(dict) = doc.get_dictionary(id) else {
        return;
    };
    chain.push(id);
    let field_kids: Vec<ObjectId> = match dict.get(b"Kids").map(|k| resolve(doc, k)) {
        Ok(Object::Array(kids)) => kids
            .iter()
            .filter_map(|kid| kid.as_reference().ok())
            .filter(|kid| {
                doc.get_dictionary(*kid)
                    .is_ok_and(|k| k.has(b"T") || k.has(b"Kids"))
            })
            .collect(),
        _ => Vec::new(),
    };
    if field_kids.is_empty() {
        let dicts: Vec<&Dictionary> = chain
            .iter()
            .filter_map(|link| doc.get_dictionary(*link).ok())
            .collect();
        let name = dicts
            .iter()
            .filter_map(|d| d.get(b"T").ok().and_then(|t| text_of(doc, t)))
            .collect::<Vec<_>>()
            .join(".");
        let field_type = inherited(doc, &dicts, b"FT")
            .and_then(name_of)
            .unwrap_or_default();
        let flags = inherited(doc, &dicts, b"Ff")
            .and_then(|f| number(doc, f))
            .unwrap_or(0.0) as i64;
        let widgets: Vec<ObjectId> = match dict.get(b"Kids").map(|k| resolve(doc, k)) {
            Ok(Object::Array(kids)) => kids.iter().filter_map(|k| k.as_reference().ok()).collect(),
            _ => vec![id],
        };
        let kind = match field_type.as_str() {
            "Tx" => "text",
            "Btn" if flags & PUSH != 0 => "button",
            "Btn" if flags & RADIO != 0 => "radio",
            "Btn" => "checkbox",
            "Ch" if flags & COMBO != 0 => "dropdown",
            "Ch" => "list",
            "Sig" => "signature",
            _ => "unknown",
        };
        let raw = inherited(doc, &dicts, b"V");
        let value = match raw {
            Some(Object::Name(name)) => json!(String::from_utf8_lossy(name)),
            Some(Object::Array(items)) => json!(
                items
                    .iter()
                    .filter_map(|item| text_of(doc, item))
                    .collect::<Vec<_>>()
            ),
            Some(other) => text_of(doc, other).map_or(Value::Null, Value::from),
            None => Value::Null,
        };
        let mut states: Vec<String> = widgets
            .iter()
            .filter_map(|w| doc.get_dictionary(*w).ok())
            .flat_map(|w| on_states(doc, w))
            .collect();
        states.dedup();
        let options = option_list(doc, inherited(doc, &dicts, b"Opt"));
        let max_len = inherited(doc, &dicts, b"MaxLen")
            .and_then(|m| number(doc, m))
            .map(|m| m as i64);
        fields.push(Field {
            id,
            name,
            kind,
            flags,
            value,
            options,
            states,
            widgets,
            max_len,
        });
    } else {
        for kid in field_kids {
            collect(doc, kid, chain, seen, fields);
        }
    }
    chain.pop();
}

fn acroform_id(doc: &Document) -> Option<Result<ObjectId, Dictionary>> {
    let catalog = doc.catalog().ok()?;
    match catalog.get(b"AcroForm").ok()? {
        Object::Reference(id) => Some(Ok(*id)),
        Object::Dictionary(dict) => Some(Err(dict.clone())),
        _ => None,
    }
}

fn fields_of(doc: &Document) -> Vec<Field> {
    let form = match acroform_id(doc) {
        Some(Ok(id)) => doc.get_dictionary(id).ok().cloned(),
        Some(Err(dict)) => Some(dict),
        None => None,
    };
    let Some(form) = form else {
        return Vec::new();
    };
    let roots: Vec<ObjectId> = match form.get(b"Fields").map(|f| resolve(doc, f)) {
        Ok(Object::Array(items)) => items.iter().filter_map(|i| i.as_reference().ok()).collect(),
        _ => Vec::new(),
    };
    let mut fields = Vec::new();
    let mut seen = HashSet::new();
    for root in roots {
        collect(doc, root, &mut Vec::new(), &mut seen, &mut fields);
    }
    fields
}

fn widgets(doc: &Document, field: &Field, pages: &HashMap<ObjectId, (u32, ObjectId)>) -> Value {
    let boxes: Vec<Value> = field
        .widgets
        .iter()
        .filter_map(|widget| {
            let (number, page) = pages.get(widget)?;
            let rect = doc
                .get_dictionary(*widget)
                .ok()?
                .get(b"Rect")
                .ok()
                .and_then(|rect| rect_of(doc, rect))?;
            let geometry = Geometry::of(doc, *page);
            let shown = visual_rect(&geometry, rect).map(|value| (value * 100.0).round() / 100.0);
            let mut item = json!({ "page": number, "box": shown });
            let state = doc
                .get_dictionary(*widget)
                .ok()
                .and_then(|dict| on_states(doc, dict).into_iter().next());
            if let Some(state) = state {
                item["state"] = json!(state);
            }
            Some(item)
        })
        .collect();
    Value::Array(boxes)
}

fn describe(doc: &Document, field: &Field, pages: &HashMap<ObjectId, (u32, ObjectId)>) -> Value {
    let mut item = json!({
        "name": field.name,
        "type": field.kind,
        "value": field.value,
        "read_only": field.flags & READ_ONLY != 0,
        "widgets": widgets(doc, field, pages),
    });
    if !field.options.is_empty() {
        item["options"] = json!(field.options);
    }
    if matches!(field.kind, "checkbox" | "radio") {
        item["states"] = json!(field.states);
    }
    if let Some(max) = field.max_len {
        item["max_length"] = json!(max);
    }
    item
}

fn shown(value: &Value) -> String {
    match value {
        Value::Null => "(empty)".to_owned(),
        Value::String(text) if text.is_empty() => "(empty)".to_owned(),
        Value::String(text) => format!("\"{text}\""),
        other => other.to_string(),
    }
}

fn create(args: &Args, input: &std::path::Path, mut doc: Document) -> Result<Output> {
    let mut wanted = match args.value("fields") {
        Some(specs) => new_fields(&doc, specs)?,
        None => Vec::new(),
    };
    if args.bool("detect") {
        let bytes = super::common::to_bytes(&mut doc.clone())?;
        let pdf = open_pdf_bytes(bytes, None, &input.display().to_string())?;
        wanted.extend(detected_fields(&doc, &pdf));
    }
    if wanted.is_empty() {
        return Ok(Output::with(
            "No blanks or boxes found to turn into fields",
            json!({ "created": 0, "fields": [] }),
        ));
    }
    let created = add_fields(&mut doc, wanted)?;
    let path = pdf_target(args, input, "form");
    save(&mut doc, &path)?;
    let mut out = Output::written(
        &[path],
        json!({ "created": created.len(), "fields": created }),
    );
    out.text = format!("{}\n{}", field_summary(&created, "Added"), out.text);
    Ok(out)
}

pub fn forms(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mut doc = open(&input, args.opt_str("password"))?;
    if args.value("fields").is_some() || args.bool("detect") {
        if args.value("values").is_some() {
            return Err(invalid(
                "pass `values` to fill, or `fields` or `detect` to add fields, not both",
            ));
        }
        return create(args, &input, doc);
    }
    let fields = fields_of(&doc);
    let Some(values) = args.value("values") else {
        if fields.is_empty() {
            return Ok(Output::with(
                "No form fields",
                json!({ "count": 0, "fields": [] }),
            ));
        }
        let mut text = format!(
            "{} field{}",
            fields.len(),
            if fields.len() == 1 { "" } else { "s" }
        );
        for field in &fields {
            text.push_str(&format!(
                "\n  {} ({}) = {}",
                field.name,
                field.kind,
                shown(&field.value)
            ));
            if !field.options.is_empty() {
                text.push_str(&format!(" [{}]", field.options.join(", ")));
            } else if field.kind == "radio" && !field.states.is_empty() {
                text.push_str(&format!(" [{}]", field.states.join(", ")));
            }
        }
        let pages = annotation_pages(&doc);
        let items: Vec<Value> = fields
            .iter()
            .map(|field| describe(&doc, field, &pages))
            .collect();
        return Ok(Output::with(
            text,
            json!({ "count": fields.len(), "fields": items }),
        ));
    };
    let Value::Object(values) = values else {
        return Err(invalid(
            "`values` must be an object of field names to values, like {\"name\": \"Ada\", \"agree\": true}",
        ));
    };
    if fields.is_empty() {
        return Err(unsupported(format!(
            "{} has no form fields to fill",
            input.display()
        )));
    }
    let filled = fill(&mut doc, &fields, values)?;
    let path = pdf_target(args, &input, "filled");
    save(&mut doc, &path)?;
    Ok(Output::written(
        &[path],
        json!({ "fields_filled": filled.len(), "filled": filled }),
    ))
}

fn fill(doc: &mut Document, fields: &[Field], values: &Map<String, Value>) -> Result<Vec<String>> {
    let names: Vec<&str> = fields.iter().map(|f| f.name.as_str()).collect();
    let mut filled = Vec::new();
    let font = form_font(doc);
    for (key, value) in values {
        let Some(field) = fields.iter().find(|f| f.name == *key) else {
            return Err(invalid(format!(
                "there is no field named `{key}`; fields are: {}",
                names.join(", ")
            )));
        };
        if field.flags & READ_ONLY != 0 {
            return Err(invalid(format!("field `{key}` is read-only")));
        }
        match field.kind {
            "text" => {
                let text = scalar(value)
                    .ok_or_else(|| invalid(format!("field `{key}` needs a text value")))?;
                if let Some(max) = field.max_len {
                    if text.chars().count() as i64 > max {
                        return Err(invalid(format!(
                            "field `{key}` holds at most {max} characters"
                        )));
                    }
                }
                set_field(doc, field.id, "V", lopdf::text_string(&text));
                for widget in &field.widgets {
                    text_appearance(doc, *widget, &text, field.flags & MULTILINE != 0, &font);
                }
            }
            "checkbox" => {
                let on = match value {
                    Value::Bool(on) => *on,
                    Value::String(text) => !matches!(
                        text.to_ascii_lowercase().as_str(),
                        "off" | "false" | "no" | ""
                    ),
                    _ => return Err(invalid(format!("field `{key}` needs true or false"))),
                };
                let state = if on {
                    field
                        .states
                        .first()
                        .cloned()
                        .unwrap_or_else(|| "Yes".to_owned())
                } else {
                    "Off".to_owned()
                };
                set_field(doc, field.id, "V", Object::Name(state.clone().into_bytes()));
                for widget in &field.widgets {
                    set_field(doc, *widget, "AS", Object::Name(state.clone().into_bytes()));
                }
            }
            "radio" => {
                let choice = scalar(value)
                    .ok_or_else(|| invalid(format!("field `{key}` needs one of its options")))?;
                if !field.states.contains(&choice) && choice != "Off" {
                    return Err(invalid(format!(
                        "`{choice}` is not an option of `{key}`; choose one of {}",
                        field.states.join(", ")
                    )));
                }
                set_field(
                    doc,
                    field.id,
                    "V",
                    Object::Name(choice.clone().into_bytes()),
                );
                for widget in &field.widgets {
                    let has = doc
                        .get_dictionary(*widget)
                        .is_ok_and(|w| on_states(doc, w).contains(&choice));
                    let state = if has {
                        choice.clone()
                    } else {
                        "Off".to_owned()
                    };
                    set_field(doc, *widget, "AS", Object::Name(state.into_bytes()));
                }
            }
            "dropdown" | "list" => {
                let choice = scalar(value)
                    .ok_or_else(|| invalid(format!("field `{key}` needs one of its options")))?;
                if !field.options.is_empty()
                    && !field.options.contains(&choice)
                    && field.flags & EDIT == 0
                {
                    return Err(invalid(format!(
                        "`{choice}` is not an option of `{key}`; choose one of {}",
                        field.options.join(", ")
                    )));
                }
                set_field(doc, field.id, "V", lopdf::text_string(&choice));
                for widget in &field.widgets {
                    text_appearance(doc, *widget, &choice, false, &font);
                }
            }
            other => {
                return Err(invalid(format!(
                    "field `{key}` is a {other} field, which cannot be filled"
                )));
            }
        }
        filled.push(key.clone());
    }
    if let Some(form) = acroform_mut(doc) {
        form.set("NeedAppearances", true);
    }
    Ok(filled)
}

fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

fn set_field(doc: &mut Document, id: ObjectId, key: &str, value: Object) {
    if let Ok(dict) = doc.get_dictionary_mut(id) {
        dict.set(key, value);
    }
}

fn acroform_mut(doc: &mut Document) -> Option<&mut Dictionary> {
    match acroform_id(doc)? {
        Ok(id) => doc.get_dictionary_mut(id).ok(),
        Err(_) => doc
            .catalog_mut()
            .ok()?
            .get_mut(b"AcroForm")
            .ok()?
            .as_dict_mut()
            .ok(),
    }
}

struct FormFont {
    name: String,
    reference: Object,
    size: f64,
}

fn default_appearance(doc: &Document) -> (Option<String>, f64) {
    let da = acroform_id(doc)
        .and_then(|form| match form {
            Ok(id) => doc.get_dictionary(id).ok().cloned(),
            Err(dict) => Some(dict),
        })
        .and_then(|form| form.get(b"DA").ok().and_then(|d| text_of(doc, d)))
        .unwrap_or_default();
    parse_da(&da)
}

fn parse_da(da: &str) -> (Option<String>, f64) {
    let tokens: Vec<&str> = da.split_whitespace().collect();
    tokens
        .iter()
        .position(|t| *t == "Tf")
        .filter(|at| *at >= 2)
        .map_or((None, 0.0), |at| {
            (
                tokens[at - 2].strip_prefix('/').map(str::to_owned),
                tokens[at - 1].parse().unwrap_or(0.0),
            )
        })
}

fn form_font(doc: &mut Document) -> FormFont {
    let (name, size) = default_appearance(doc);
    let resources = acroform_id(doc)
        .and_then(|form| match form {
            Ok(id) => doc.get_dictionary(id).ok().cloned(),
            Err(dict) => Some(dict),
        })
        .and_then(|form| form.get(b"DR").ok().cloned())
        .and_then(|dr| get_dict(doc, &dr).cloned())
        .and_then(|dr| dr.get(b"Font").ok().cloned())
        .and_then(|fonts| get_dict(doc, &fonts).cloned());
    if let (Some(name), Some(fonts)) = (&name, &resources) {
        if let Ok(reference) = fonts.get(name.as_bytes()) {
            let simple = get_dict(doc, reference).is_some_and(|font| {
                font.get(b"Subtype").ok().and_then(name_of).as_deref() != Some("Type0")
            });
            if simple {
                return FormFont {
                    name: name.clone(),
                    reference: reference.clone(),
                    size,
                };
            }
        }
    }
    let helvetica = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    FormFont {
        name: "KmHelv".to_owned(),
        reference: Object::Reference(helvetica),
        size,
    }
}

fn win_ansi(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| match c {
            '\u{20}'..='\u{7e}' | '\u{a0}'..='\u{ff}' => c as u8,
            '\u{2019}' => 0x92,
            '\u{2018}' => 0x91,
            '\u{201c}' => 0x93,
            '\u{201d}' => 0x94,
            '\u{2013}' => 0x96,
            '\u{20ac}' => 0x80,
            _ => b'?',
        })
        .collect()
}

fn literal(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() + 2);
    out.push('(');
    for byte in bytes {
        match byte {
            b'(' | b')' | b'\\' => {
                out.push('\\');
                out.push(char::from(*byte));
            }
            0x20..=0x7e => out.push(char::from(*byte)),
            other => out.push_str(&format!("\\{other:03o}")),
        }
    }
    out.push(')');
    out
}

fn turned_size(rect: [f64; 4], turn: i64) -> (f64, f64) {
    let (width, height) = ((rect[2] - rect[0]).abs(), (rect[3] - rect[1]).abs());
    if turn.rem_euclid(180) == 90 {
        (height, width)
    } else {
        (width, height)
    }
}

fn turned_matrix(turn: i64) -> Vec<Object> {
    let (sin, cos) = (turn as f64).to_radians().sin_cos();
    [cos, sin, -sin, cos, 0.0, 0.0].map(real).to_vec()
}

fn text_appearance(
    doc: &mut Document,
    widget: ObjectId,
    text: &str,
    multiline: bool,
    font: &FormFont,
) {
    let Ok(dict) = doc.get_dictionary(widget) else {
        return;
    };
    let rect: Vec<f64> = match dict.get(b"Rect").map(|r| resolve(doc, r)) {
        Ok(Object::Array(items)) => items.iter().filter_map(|v| number(doc, v)).collect(),
        _ => return,
    };
    if rect.len() != 4 {
        return;
    }
    let turn = dict
        .get(b"MK")
        .ok()
        .and_then(|style| get_dict(doc, style))
        .and_then(|style| style.get(b"R").ok())
        .and_then(|turn| number(doc, turn))
        .unwrap_or(0.0) as i64;
    let (width, height) = turned_size([rect[0], rect[1], rect[2], rect[3]], turn);
    if width <= 0.0 || height <= 0.0 {
        return;
    }
    let own = dict
        .get(b"DA")
        .ok()
        .and_then(|d| text_of(doc, d))
        .map_or(0.0, |da| parse_da(&da).1);
    let requested = if own > 0.0 { own } else { font.size };
    let size = if requested > 0.0 {
        requested
    } else {
        (height * 0.65).clamp(4.0, 12.0)
    };
    let lines: Vec<&str> = if multiline {
        text.lines().collect()
    } else {
        vec![text.lines().next().unwrap_or_default()]
    };
    let mut ops = format!(
        "/Tx BMC\nq\n1 1 {} {} re W n\nBT\n/{} {} Tf\n0 g\n",
        fmt(width - 2.0),
        fmt(height - 2.0),
        font.name,
        fmt(size)
    );
    let leading = size * 1.15;
    let first = if multiline {
        height - 2.0 - size
    } else {
        ((height - size) / 2.0 + size * 0.22).max(1.0)
    };
    ops.push_str(&format!("2 {} Td\n", fmt(first)));
    for (index, line) in lines.iter().enumerate() {
        if index > 0 {
            ops.push_str(&format!("0 {} Td\n", fmt(-leading)));
        }
        ops.push_str(&literal(&win_ansi(line)));
        ops.push_str(" Tj\n");
    }
    ops.push_str("ET\nQ\nEMC\n");
    let stream = Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Form",
            "BBox" => vec![0.into(), 0.into(), Object::Real(width), Object::Real(height)],
            "Matrix" => turned_matrix(turn),
            "Resources" => dictionary! {
                "Font" => dictionary! { font.name.as_str() => font.reference.clone() },
            },
        },
        ops.into_bytes(),
    );
    let appearance = doc.add_object(stream);
    set_field(
        doc,
        widget,
        "AP",
        Object::Dictionary(dictionary! { "N" => appearance }),
    );
}

struct NewField {
    kind: String,
    page: u32,
    rect: [f64; 4],
    turn: i64,
    name: Option<String>,
    options: Vec<String>,
}

fn new_fields(doc: &Document, specs: &Value) -> Result<Vec<NewField>> {
    let items = specs
        .as_array()
        .filter(|items| (1..=500).contains(&items.len()))
        .ok_or_else(|| invalid("`fields` must be a list of 1 to 500 field objects"))?;
    let pages = doc.get_pages();
    let mut found = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let label = format!("fields[{index}]");
        let obj = Obj::new(
            item,
            &label,
            &[
                "type", "page", "x", "y", "width", "height", "name", "options",
            ],
        )?;
        let kind = obj
            .text("type", 20)?
            .map(str::to_owned)
            .ok_or_else(|| invalid(format!("{label} is missing `type`")))?;
        if !["text", "multiline", "checkbox", "dropdown"].contains(&kind.as_str()) {
            return Err(invalid(format!(
                "{label}.type must be text, multiline, checkbox or dropdown"
            )));
        }
        let page = obj.need_num("page", 1.0, 100_000.0)? as u32;
        let id = *pages.get(&page).ok_or_else(|| {
            invalid(format!(
                "{label}.page {page} is past the last page, {}",
                pages.len()
            ))
        })?;
        let g = Geometry::of(doc, id);
        let x = obj.need_num("x", -COORD_MAX, COORD_MAX)?;
        let y = obj.need_num("y", -COORD_MAX, COORD_MAX)?;
        check_point(&label, &g, page, x, y)?;
        let w = obj.need_num("width", 4.0, COORD_MAX)?;
        let h = obj.need_num("height", 4.0, COORD_MAX)?;
        let options: Vec<String> = match item.get("options") {
            Some(Value::Array(options)) => options
                .iter()
                .filter_map(|option| option.as_str().map(str::to_owned))
                .collect(),
            Some(Value::String(options)) => options
                .split(',')
                .map(|option| option.trim().to_owned())
                .filter(|option| !option.is_empty())
                .collect(),
            _ => Vec::new(),
        };
        if kind == "dropdown" && options.is_empty() {
            return Err(invalid(format!(
                "{label} is a dropdown and needs `options`"
            )));
        }
        found.push(NewField {
            kind,
            page,
            rect: user_rect(&g, x, y, w, h),
            turn: g.rotate,
            name: obj.text("name", 200)?.map(str::to_owned),
            options,
        });
    }
    Ok(found)
}

fn underline_or_box(line: &LaidLine) -> Vec<(bool, [f64; 4])> {
    let mut chars: Vec<(char, Option<[f64; 4]>)> = Vec::new();
    for word in &line.words {
        if !chars.is_empty() {
            chars.push((' ', None));
        }
        chars.extend(
            word.text
                .chars()
                .zip(word.chars.iter().map(|rect| Some(*rect))),
        );
    }
    let cover = |from: usize, to: usize| {
        let boxes: Vec<[f64; 4]> = chars[from..to]
            .iter()
            .filter_map(|(_, rect)| *rect)
            .collect();
        union(&boxes)
    };
    let is = |at: usize, wanted: char| chars.get(at).is_some_and(|(found, _)| *found == wanted);
    let mut spots = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let mut end = at;
        while is(end, '_') {
            end += 1;
        }
        if end > at {
            if end - at >= 4 {
                spots.push((true, cover(at, end)));
            }
        } else if is(at, '\u{2610}') || is(at, '\u{25a1}') {
            end = at + 1;
            spots.push((false, cover(at, end)));
        } else if is(at, '[') && is(at + 1, ']') {
            end = at + 2;
            spots.push((false, cover(at, end)));
        } else if is(at, '[') && is(at + 1, ' ') && is(at + 2, ']') {
            end = at + 3;
            spots.push((false, cover(at, end)));
        } else {
            end = at + 1;
        }
        at = end;
    }
    spots
}

fn overlaps(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

fn detected_fields(doc: &Document, pdf: &Pdf) -> Vec<NewField> {
    let pages = doc.get_pages();
    let widgets = annotation_pages(doc);
    let mut found = Vec::new();
    for (index, page) in pdf.pages().iter().enumerate() {
        let number = index as u32 + 1;
        let Some(id) = pages.get(&number) else {
            continue;
        };
        let g = Geometry::of(doc, *id);
        let mut taken: Vec<[f64; 4]> = widgets
            .iter()
            .filter(|(_, (on, _))| *on == number)
            .filter_map(|(widget, _)| {
                let dict = doc.get_dictionary(*widget).ok()?;
                let is_widget =
                    dict.get(b"Subtype").ok().and_then(name_of).as_deref() == Some("Widget");
                is_widget.then(|| dict.get(b"Rect").ok().and_then(|rect| rect_of(doc, rect)))?
            })
            .collect();
        for line in page_text(page, false).layout() {
            if line.angle % 90 != 0 {
                continue;
            }
            let upright = line.angle % 180 == 0;
            for (underline, [x, y, w, h]) in underline_or_box(&line) {
                let (along, across) = if upright { (w, h) } else { (h, w) };
                if along <= 2.0 {
                    continue;
                }
                let (x, y, w, h) = if underline {
                    let room = (across + 6.0).max(16.0);
                    match line.angle {
                        90 => (x, y, room, h),
                        180 => (x, y, w, room),
                        270 => (x + w - room, y, room, h),
                        _ => (x, y + h - room, w, room),
                    }
                } else {
                    let side = across.max(12.0);
                    (
                        x + w / 2.0 - side / 2.0,
                        y + h / 2.0 - side / 2.0,
                        side,
                        side,
                    )
                };
                let rect = user_rect(&g, x, y, w, h);
                if taken.iter().any(|other| overlaps(*other, rect)) {
                    continue;
                }
                taken.push(rect);
                found.push(NewField {
                    kind: if underline { "text" } else { "checkbox" }.to_owned(),
                    page: number,
                    rect,
                    turn: (g.rotate - i64::from(line.angle)).rem_euclid(360),
                    name: None,
                    options: Vec::new(),
                });
            }
        }
    }
    found
}

fn ensure_acroform(doc: &mut Document) -> Result<ObjectId> {
    if let Some(Ok(id)) = acroform_id(doc) {
        return Ok(id);
    }
    let existing = match acroform_id(doc) {
        Some(Err(dict)) => dict,
        _ => Dictionary::new(),
    };
    let id = doc.add_object(existing);
    doc.catalog_mut()?.set("AcroForm", id);
    Ok(id)
}

fn checkbox_look(doc: &mut Document, width: f64, height: f64, turn: i64, on: bool) -> ObjectId {
    let side = width.min(height);
    let mark = if on {
        format!(
            "0 g\nq 1.5 w 1 J 1 j {} {} m {} {} l {} {} l S Q\n",
            fmt(side * 0.22),
            fmt(side * 0.52),
            fmt(side * 0.42),
            fmt(side * 0.28),
            fmt(side * 0.8),
            fmt(side * 0.75)
        )
    } else {
        String::new()
    };
    doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Form",
            "BBox" => vec![0.into(), 0.into(), Object::Real(width), Object::Real(height)],
            "Matrix" => turned_matrix(turn),
        },
        mark.into_bytes(),
    ))
}

fn add_fields(doc: &mut Document, fields: Vec<NewField>) -> Result<Vec<Value>> {
    let mut names: HashSet<String> = fields_of(doc).into_iter().map(|field| field.name).collect();
    let form_id = ensure_acroform(doc)?;
    let font = form_font(doc);
    let pages = doc.get_pages();
    let mut created = Vec::new();
    let mut roots = Vec::new();
    for field in fields {
        let prefix = if field.kind == "checkbox" {
            "Check"
        } else {
            "Field"
        };
        let name = match field.name {
            Some(name) if names.contains(&name) => {
                return Err(invalid(format!("a field named `{name}` already exists")));
            }
            Some(name) => name,
            None => (1..=names.len() + 1)
                .map(|number| format!("{prefix} {number}"))
                .find(|candidate| !names.contains(candidate))
                .unwrap_or_default(),
        };
        names.insert(name.clone());
        let page_id = pages[&field.page];
        let [x0, y0, x1, y1] = field.rect;
        let (width, height) = turned_size(field.rect, field.turn);
        let size = (height * 0.6).clamp(8.0, 12.0);
        let mut widget = dictionary! {
            "Type" => "Annot",
            "Subtype" => "Widget",
            "T" => lopdf::text_string(&name),
            "Rect" => vec![Object::Real(x0), Object::Real(y0), Object::Real(x1), Object::Real(y1)],
            "P" => page_id,
            "F" => 4,
            "MK" => dictionary! {
                "R" => field.turn,
                "BG" => vec![Object::Real(0.86), Object::Real(0.91), Object::Real(1.0)],
                "BC" => vec![Object::Real(0.35), Object::Real(0.45), Object::Real(0.7)],
            },
            "BS" => dictionary! { "W" => 1, "S" => "S" },
            "DA" => Object::string_literal(format!("/{} {} Tf 0 g", font.name, fmt(size))),
        };
        match field.kind.as_str() {
            "checkbox" => {
                widget.set("FT", "Btn");
                widget.set("V", "Off");
                widget.set("AS", "Off");
                let yes = checkbox_look(doc, width, height, field.turn, true);
                let off = checkbox_look(doc, width, height, field.turn, false);
                widget.set(
                    "AP",
                    dictionary! { "N" => dictionary! { "Yes" => yes, "Off" => off } },
                );
            }
            "dropdown" => {
                widget.set("FT", "Ch");
                widget.set("Ff", COMBO);
                widget.set(
                    "Opt",
                    field
                        .options
                        .iter()
                        .map(|option| lopdf::text_string(option))
                        .collect::<Vec<_>>(),
                );
                widget.set("V", lopdf::text_string(&field.options[0]));
            }
            "multiline" => {
                widget.set("FT", "Tx");
                widget.set("Ff", MULTILINE);
            }
            _ => widget.set("FT", "Tx"),
        }
        let id = doc.add_object(widget);
        if field.kind == "dropdown" {
            text_appearance(doc, id, &field.options[0], false, &font);
        } else if field.kind != "checkbox" {
            text_appearance(doc, id, "", field.kind == "multiline", &font);
        }
        let mut annots = annots(doc, page_id);
        annots.push(Object::Reference(id));
        set_annots(doc, page_id, annots)?;
        roots.push(Object::Reference(id));
        let geometry = Geometry::of(doc, page_id);
        let shown = visual_rect(&geometry, field.rect).map(|value| (value * 100.0).round() / 100.0);
        created.push(json!({ "name": name, "type": field.kind, "page": field.page, "box": shown }));
    }
    let form = doc.get_dictionary(form_id)?;
    let mut all = match form.get(b"Fields").map(|items| resolve(doc, items)) {
        Ok(Object::Array(items)) => items.clone(),
        _ => Vec::new(),
    };
    all.extend(roots);
    let mut resources = form
        .get(b"DR")
        .ok()
        .and_then(|resources| get_dict(doc, resources))
        .cloned()
        .unwrap_or_default();
    let mut fonts = resources
        .get(b"Font")
        .ok()
        .and_then(|fonts| get_dict(doc, fonts))
        .cloned()
        .unwrap_or_default();
    fonts.set(font.name.as_bytes().to_vec(), font.reference.clone());
    resources.set("Font", fonts);
    let form = doc.get_dictionary_mut(form_id)?;
    form.set("Fields", all);
    form.set("DR", resources);
    form.set("NeedAppearances", true);
    if !form.has(b"DA") {
        form.set(
            "DA",
            Object::string_literal(format!("/{} 0 Tf 0 g", font.name)),
        );
    }
    Ok(created)
}

fn field_summary(created: &[Value], verb: &str) -> String {
    let mut text = format!(
        "{verb} {} field{}",
        created.len(),
        if created.len() == 1 { "" } else { "s" }
    );
    for field in created {
        text.push_str(&format!(
            "\n  {} ({}) on page {}",
            field["name"].as_str().unwrap_or_default(),
            field["type"].as_str().unwrap_or_default(),
            field["page"]
        ));
    }
    text
}
