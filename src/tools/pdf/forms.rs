use std::collections::HashSet;

use anyhow::Result;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};
use serde_json::{Map, Value, json};

use super::common::{
    get_dict, invalid, name_of, number, open, pdf_target, resolve, save, text_of, unsupported,
};
use super::draw::fmt;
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
        .and_then(|n| get_dict(doc, n))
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

fn describe(field: &Field) -> Value {
    let mut item = json!({
        "name": field.name,
        "type": field.kind,
        "value": field.value,
        "read_only": field.flags & READ_ONLY != 0,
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

pub fn forms(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mut doc = open(&input, args.opt_str("password"))?;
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
        let items: Vec<Value> = fields.iter().map(describe).collect();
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
    let width = (rect[2] - rect[0]).abs();
    let height = (rect[3] - rect[1]).abs();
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
