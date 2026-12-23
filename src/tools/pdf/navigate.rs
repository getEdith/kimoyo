use std::collections::{HashMap, HashSet};

use anyhow::Result;
use lopdf::{Dictionary, Document, Object, ObjectId};
use regex::RegexBuilder;
use serde_json::{Value, json};

use super::common::{get_dict, invalid, open, parse_pages, resolve, text_of};
use super::extract::document_lines;
use super::locate::{Box2, page_text, union};
use super::render::open_pdf;
use crate::output::Output;
use crate::spec::Args;

pub fn search(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let query = args.str("query")?;
    let pattern = if args.bool("regex") {
        query.to_owned()
    } else {
        regex::escape(query)
    };
    let pattern = if args.bool("whole_word") {
        format!(r"\b(?:{pattern})\b")
    } else {
        pattern
    };
    let matcher = RegexBuilder::new(&pattern)
        .case_insensitive(!args.bool("case_sensitive"))
        .size_limit(1 << 20)
        .build()
        .map_err(|error| {
            invalid(format!(
                "`query` is not a valid regular expression: {error}"
            ))
        })?;
    let limit = args.usize("limit")?;
    let pages = document_lines(&input, args.opt_str("password"), args.str("pages")?)?;
    let mut results = Vec::new();
    let mut lines_out = Vec::new();
    let mut hit_pages: Vec<u32> = Vec::new();
    let mut total = 0usize;
    let mut truncated = false;
    'pages: for (number, lines) in &pages {
        for (index, line) in lines.iter().enumerate() {
            for found in matcher.find_iter(&line.text) {
                if found.as_str().is_empty() {
                    continue;
                }
                if total >= limit {
                    truncated = true;
                    break 'pages;
                }
                total += 1;
                if hit_pages.last() != Some(number) {
                    hit_pages.push(*number);
                }
                let column = line.text[..found.start()].chars().count();
                lines_out.push(format!("  p{number} line {}: {}", index + 1, line.text));
                results.push(json!({
                    "page": number,
                    "line": index + 1,
                    "column": column + 1,
                    "match": found.as_str(),
                    "text": line.text,
                }));
            }
        }
    }
    lines_out.dedup();
    let mut text = format!(
        "{total} match{} for \"{query}\" on {} page{}",
        if total == 1 { "" } else { "es" },
        hit_pages.len(),
        if hit_pages.len() == 1 { "" } else { "s" }
    );
    if !hit_pages.is_empty() {
        let list: Vec<String> = hit_pages.iter().map(u32::to_string).collect();
        text.push_str(&format!(" ({})", list.join(", ")));
    }
    for line in &lines_out {
        text.push('\n');
        text.push_str(line);
    }
    if truncated {
        text.push_str(&format!("\nStopped after {limit} matches"));
    }
    Ok(Output::with(
        text,
        json!({
            "query": query,
            "matches": total,
            "pages": hit_pages,
            "pages_searched": pages.len(),
            "truncated": truncated,
            "results": results,
        }),
    ))
}

fn page_numbers(doc: &Document) -> HashMap<ObjectId, u32> {
    doc.get_pages()
        .into_iter()
        .map(|(number, id)| (id, number))
        .collect()
}

fn named_destinations(doc: &Document) -> HashMap<Vec<u8>, Object> {
    let mut found = HashMap::new();
    let Ok(catalog) = doc.catalog() else {
        return found;
    };
    if let Some(dests) = catalog.get(b"Dests").ok().and_then(|d| get_dict(doc, d)) {
        for (key, value) in dests {
            found.insert(key.clone(), value.clone());
        }
    }
    let tree = catalog
        .get(b"Names")
        .ok()
        .and_then(|n| get_dict(doc, n))
        .and_then(|n| n.get(b"Dests").ok())
        .and_then(|d| get_dict(doc, d));
    if let Some(tree) = tree {
        let mut seen = HashSet::new();
        walk_name_tree(doc, tree, &mut found, &mut seen, 0);
    }
    found
}

fn walk_name_tree(
    doc: &Document,
    node: &Dictionary,
    found: &mut HashMap<Vec<u8>, Object>,
    seen: &mut HashSet<ObjectId>,
    depth: usize,
) {
    if depth > 32 {
        return;
    }
    if let Ok(Object::Array(names)) = node.get(b"Names").map(|n| resolve(doc, n)) {
        for pair in names.chunks(2) {
            if let [Object::String(key, _), value] = pair {
                found.insert(key.clone(), value.clone());
            }
        }
    }
    if let Ok(Object::Array(kids)) = node.get(b"Kids").map(|k| resolve(doc, k)) {
        for kid in kids {
            if let Object::Reference(id) = kid {
                if !seen.insert(*id) {
                    continue;
                }
            }
            if let Some(child) = get_dict(doc, kid) {
                walk_name_tree(doc, child, found, seen, depth + 1);
            }
        }
    }
}

fn destination_page(
    doc: &Document,
    dest: &Object,
    pages: &HashMap<ObjectId, u32>,
    names: &HashMap<Vec<u8>, Object>,
    depth: usize,
) -> Option<u32> {
    if depth > 4 {
        return None;
    }
    match resolve(doc, dest) {
        Object::Array(items) => match items.first()? {
            Object::Reference(id) => pages.get(id).copied(),
            Object::Integer(index) => u32::try_from(*index).ok().map(|i| i + 1),
            _ => None,
        },
        Object::String(name, _) | Object::Name(name) => {
            destination_page(doc, names.get(name)?, pages, names, depth + 1)
        }
        Object::Dictionary(dict) => {
            destination_page(doc, dict.get(b"D").ok()?, pages, names, depth + 1)
        }
        _ => None,
    }
}

fn action_target(
    doc: &Document,
    item: &Dictionary,
    pages: &HashMap<ObjectId, u32>,
    names: &HashMap<Vec<u8>, Object>,
) -> (String, Option<u32>, Option<String>) {
    if let Ok(dest) = item.get(b"Dest") {
        return (
            "internal".to_owned(),
            destination_page(doc, dest, pages, names, 0),
            None,
        );
    }
    let Some(action) = item.get(b"A").ok().and_then(|a| get_dict(doc, a)) else {
        return ("none".to_owned(), None, None);
    };
    let kind = action
        .get(b"S")
        .ok()
        .and_then(|s| text_of(doc, s))
        .unwrap_or_default();
    match kind.as_str() {
        "URI" => (
            "web".to_owned(),
            None,
            action.get(b"URI").ok().and_then(|u| text_of(doc, u)),
        ),
        "GoTo" => (
            "internal".to_owned(),
            action
                .get(b"D")
                .ok()
                .and_then(|d| destination_page(doc, d, pages, names, 0)),
            None,
        ),
        "GoToR" | "Launch" | "GoToE" => {
            let file = action.get(b"F").ok().and_then(|f| match resolve(doc, f) {
                Object::Dictionary(spec) => spec
                    .get(b"UF")
                    .or_else(|_| spec.get(b"F"))
                    .ok()
                    .and_then(|f| text_of(doc, f)),
                other => text_of(doc, other),
            });
            ("file".to_owned(), None, file)
        }
        "" => ("none".to_owned(), None, None),
        other => (other.to_ascii_lowercase(), None, None),
    }
}

pub fn links(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let doc = open(&input, args.opt_str("password"))?;
    let pages = page_numbers(&doc);
    let names = named_destinations(&doc);
    let mut items = Vec::new();
    let mut lines = Vec::new();
    let mut seen_on_page: HashSet<(u32, String, Option<String>, Option<u32>)> = HashSet::new();
    for (number, page_id) in doc.get_pages() {
        let Ok(page) = doc.get_dictionary(page_id) else {
            continue;
        };
        let Ok(Object::Array(annots)) = page.get(b"Annots").map(|a| resolve(&doc, a)) else {
            continue;
        };
        for annot in annots {
            let Some(annot) = get_dict(&doc, annot) else {
                continue;
            };
            if annot
                .get(b"Subtype")
                .ok()
                .and_then(|s| text_of(&doc, s))
                .as_deref()
                != Some("Link")
            {
                continue;
            }
            let (kind, target_page, target) = action_target(&doc, annot, &pages, &names);
            if !seen_on_page.insert((number, kind.clone(), target.clone(), target_page)) {
                continue;
            }
            let label = match (&target, target_page) {
                (Some(target), _) => target.clone(),
                (None, Some(page)) => format!("page {page}"),
                (None, None) => kind.clone(),
            };
            lines.push(format!("  p{number}: {label}"));
            items.push(json!({
                "page": number,
                "kind": kind,
                "target": target,
                "target_page": target_page,
            }));
        }
    }
    if args.bool("text_urls") {
        let linked: HashSet<String> = items
            .iter()
            .filter_map(|item| item["target"].as_str().map(str::to_owned))
            .collect();
        let finder = regex::Regex::new(r#"(?i)\b(?:https?://|www\.)[^\s<>"')\]]+"#)?;
        for (number, page_lines) in document_lines(&input, args.opt_str("password"), "all")? {
            for line in page_lines {
                for found in finder.find_iter(&line.text) {
                    let url = found.as_str().trim_end_matches(['.', ',', ';', ':']);
                    if linked.contains(url) {
                        continue;
                    }
                    lines.push(format!("  p{number}: {url} (text only)"));
                    items.push(json!({
                        "page": number,
                        "kind": "text",
                        "target": url,
                        "target_page": Value::Null,
                    }));
                }
            }
        }
    }
    let count = |kind: &str| items.iter().filter(|item| item["kind"] == kind).count();
    let web = count("web");
    let internal = count("internal");
    let mut text = format!(
        "{} link{} ({web} web, {internal} internal",
        items.len(),
        if items.len() == 1 { "" } else { "s" }
    );
    let text_only = count("text");
    if text_only > 0 {
        text.push_str(&format!(", {text_only} in text only"));
    }
    text.push(')');
    for line in &lines {
        text.push('\n');
        text.push_str(line);
    }
    let unique: Vec<String> = {
        let mut seen = HashSet::new();
        items
            .iter()
            .filter(|item| item["kind"] == "web" || item["kind"] == "text")
            .filter_map(|item| item["target"].as_str().map(str::to_owned))
            .filter(|url| seen.insert(url.clone()))
            .collect()
    };
    Ok(Output::with(
        text,
        json!({ "count": items.len(), "web": web, "internal": internal, "urls": unique, "links": items }),
    ))
}

struct Mark {
    level: usize,
    title: String,
    page: Option<u32>,
    target: Option<String>,
}

fn walk_outline(
    doc: &Document,
    first: Option<&Object>,
    level: usize,
    context: &(HashMap<ObjectId, u32>, HashMap<Vec<u8>, Object>),
    seen: &mut HashSet<ObjectId>,
    marks: &mut Vec<Mark>,
) {
    if level > 64 {
        return;
    }
    let mut current = first.and_then(|item| item.as_reference().ok());
    while let Some(id) = current {
        if !seen.insert(id) || marks.len() > 100_000 {
            return;
        }
        let Ok(item) = doc.get_dictionary(id) else {
            return;
        };
        let title = item
            .get(b"Title")
            .ok()
            .and_then(|t| text_of(doc, t))
            .unwrap_or_default();
        let (_, page, target) = action_target(doc, item, &context.0, &context.1);
        marks.push(Mark {
            level,
            title: title.split_whitespace().collect::<Vec<_>>().join(" "),
            page,
            target,
        });
        walk_outline(
            doc,
            item.get(b"First").ok(),
            level + 1,
            context,
            seen,
            marks,
        );
        current = item.get(b"Next").ok().and_then(|n| n.as_reference().ok());
    }
}

pub fn outline(doc: &Document) -> Vec<(usize, String, Option<u32>)> {
    let context = (page_numbers(doc), named_destinations(doc));
    let first = doc
        .catalog()
        .ok()
        .and_then(|catalog| catalog.get(b"Outlines").ok())
        .and_then(|outlines| get_dict(doc, outlines))
        .and_then(|outlines| outlines.get(b"First").ok());
    let mut marks = Vec::new();
    walk_outline(doc, first, 1, &context, &mut HashSet::new(), &mut marks);
    marks
        .into_iter()
        .map(|mark| (mark.level, mark.title, mark.page))
        .collect()
}

pub fn bookmarks(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let doc = open(&input, args.opt_str("password"))?;
    let context = (page_numbers(&doc), named_destinations(&doc));
    let first = doc
        .catalog()
        .ok()
        .and_then(|catalog| catalog.get(b"Outlines").ok())
        .and_then(|outlines| get_dict(&doc, outlines))
        .and_then(|outlines| outlines.get(b"First").ok());
    let mut marks = Vec::new();
    walk_outline(&doc, first, 1, &context, &mut HashSet::new(), &mut marks);
    let max_level = args.usize("max_level")?;
    marks.retain(|mark| mark.level <= max_level);
    if marks.is_empty() {
        return Ok(Output::with(
            "No bookmarks",
            json!({ "count": 0, "bookmarks": [] }),
        ));
    }
    let mut text = format!(
        "{} bookmark{}",
        marks.len(),
        if marks.len() == 1 { "" } else { "s" }
    );
    let mut items = Vec::new();
    for mark in &marks {
        let place = match (mark.page, &mark.target) {
            (Some(page), _) => format!(" (p{page})"),
            (None, Some(target)) => format!(" ({target})"),
            (None, None) => String::new(),
        };
        text.push_str(&format!(
            "\n{}{}{place}",
            "  ".repeat(mark.level),
            mark.title
        ));
        items.push(json!({
            "level": mark.level,
            "title": mark.title,
            "page": mark.page,
            "target": mark.target,
        }));
    }
    Ok(Output::with(
        text,
        json!({ "count": marks.len(), "bookmarks": items }),
    ))
}

fn rounded(rect: Box2) -> Value {
    json!(rect.map(|value| (value * 100.0).round() / 100.0))
}

pub fn text_layout(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let pdf = open_pdf(&input, args.opt_str("password"))?;
    let pages = pdf.pages();
    let selection = parse_pages(args.str("pages")?, pages.len() as u32)?;
    let characters = args.bool("chars");
    let mut report = Vec::new();
    let mut word_count = 0usize;
    for number in selection {
        let Some(page) = pages.get(number as usize - 1) else {
            continue;
        };
        let text = page_text(page, args.bool("annotations"));
        let (width, height) = text.size();
        let rotation = match page.rotation() {
            hayro::hayro_syntax::page::Rotation::None => 0,
            hayro::hayro_syntax::page::Rotation::Horizontal => 90,
            hayro::hayro_syntax::page::Rotation::Flipped => 180,
            hayro::hayro_syntax::page::Rotation::FlippedHorizontal => 270,
        };
        let fonts = text.fonts();
        let lines: Vec<Value> = text
            .layout()
            .into_iter()
            .map(|line| {
                let boxes: Vec<Box2> = line.words.iter().map(|word| union(&word.chars)).collect();
                let words: Vec<Value> = line
                    .words
                    .iter()
                    .zip(&boxes)
                    .map(|(word, bounds)| {
                        word_count += 1;
                        let style = word.font.and_then(|index| fonts.get(index));
                        let mut item = json!({
                            "text": word.text,
                            "box": rounded(*bounds),
                            "size": (word.size * 100.0).round() / 100.0,
                            "font": style.map_or("", |style| style.name.as_str()),
                            "bold": style.is_some_and(|style| style.bold),
                            "italic": style.is_some_and(|style| style.italic),
                        });
                        if characters {
                            item["chars"] =
                                Value::Array(word.chars.iter().map(|c| rounded(*c)).collect());
                        }
                        item
                    })
                    .collect();
                let text = line
                    .words
                    .iter()
                    .map(|word| word.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                json!({
                    "text": text,
                    "box": rounded(union(&boxes)),
                    "angle": line.angle,
                    "words": words,
                })
            })
            .collect();
        report.push(json!({
            "page": number,
            "width": (width * 100.0).round() / 100.0,
            "height": (height * 100.0).round() / 100.0,
            "rotation": rotation,
            "lines": lines,
        }));
    }
    let summary = format!(
        "{word_count} word{} on {} page{}; boxes are in points from the top-left corner of each page as displayed",
        if word_count == 1 { "" } else { "s" },
        report.len(),
        if report.len() == 1 { "" } else { "s" },
    );
    Ok(Output::with(
        summary,
        json!({ "words": word_count, "pages": report }),
    ))
}
