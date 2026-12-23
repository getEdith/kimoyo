use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ops::Range;
use std::path::Path;

use anyhow::{Context, Result};
use hayro::hayro_interpret::util::TransformExt;
use hayro::kurbo::{Affine, Point, Rect};
use image::{DynamicImage, Rgba, RgbaImage};
use lopdf::content::Content;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat, dictionary};
use regex::{Regex, RegexBuilder};
use serde_json::{Value, json};

use super::annotate::encode_text;
use super::artwork::needs_review;
use super::common::{
    get_dict, invalid, name_of, open_bytes, page_ids, parse_color, password, round2, selected,
    to_bytes,
};
use super::draw::{Geometry, Rgb, inherited, set_upright_page};
use super::font::{Face3, Font};
use super::images::embed_pixels;
use super::locate::{PageText, Query, bounds, matcher, page_text};
use super::ops::{COORD_MAX, Obj, annots, check_point, set_annots, user_rect, visual_rect};
use super::raster::{invisible_text, text_outside};
use super::readings::{Found as Match, Readings, fold};
use super::redact_check::{
    Covered, Limits, Literal, Term, Wanted, all_layers, check, drawings, drawings_as_pages,
    drawn_by, follow, is_drawing, stores_any,
};
use super::render::{Renderer, open_pdf_bytes};
use crate::output::{self, Output};
use crate::spec::{Args, ErrorKind, Partial};
use crate::tools::dev::web::percent_decode;

pub const PATTERNS: &[&str] = &["emails", "phones", "cards", "ssn", "ips", "urls", "dates"];
const NOTHING_MATCHED: &str = "nothing_matched";
const LEFT_BEHIND: &str = "left_behind";
const AREA_KEYS: &[&str] = &["page", "x", "y", "width", "height"];

pub struct Rule {
    pub label: String,
    name: String,
    pub regex: Regex,
    folded: Option<Regex>,
    literal: Option<Literal>,
    limits: Limits,
    builtin: bool,
}

impl Rule {
    fn literal(term: String, name: String, case_sensitive: bool, whole_word: bool) -> Result<Self> {
        let folded = fold(&term);
        Ok(Self {
            regex: spelled(&term, case_sensitive, whole_word)?,
            folded: if folded.trim().is_empty() || folded == term {
                None
            } else {
                Some(spelled(&folded, case_sensitive, whole_word)?)
            },
            literal: Some(Literal {
                text: term.clone(),
                case_sensitive,
                whole_word,
            }),
            label: term,
            name,
            limits: Limits::default(),
            builtin: false,
        })
    }

    fn spans(&self, text: &str) -> Vec<Range<usize>> {
        std::iter::once(&self.regex)
            .chain(&self.folded)
            .flat_map(|regex| self.limits.spans(regex, text))
            .collect()
    }

    fn wraps(&self) -> bool {
        !self.builtin || self.label == "dates"
    }

    fn matches(&self, text: &str) -> bool {
        !self.spans(text).is_empty()
            || !self.spans(&fold(text)).is_empty()
            || (text.contains('%') && !self.spans(&fold(&percent_decoded(text))).is_empty())
    }

    fn scrub(&self, text: &str) -> Option<String> {
        let spans = self.limits.spans(&self.regex, text);
        if spans.is_empty() {
            return None;
        }
        let mut kept = String::with_capacity(text.len());
        let mut from = 0;
        for span in spans {
            kept.push_str(&text[from..span.start]);
            from = span.end;
        }
        kept.push_str(&text[from..]);
        Some(kept)
    }

    fn term(&self) -> Term<'_> {
        Term {
            label: &self.name,
            wanted: match &self.literal {
                Some(literal) => Wanted::Literal(literal),
                None => Wanted::Pattern {
                    regex: &self.regex,
                    folded: self.folded.as_ref(),
                    limits: self.limits,
                    custom: !self.builtin,
                },
            },
        }
    }
}

fn percent_decoded(text: &str) -> String {
    String::from_utf8_lossy(&percent_decode(text, false)).into_owned()
}

fn spelled(term: &str, case_sensitive: bool, whole_word: bool) -> Result<Regex> {
    let words: Vec<String> = term
        .split_whitespace()
        .map(|word| {
            let mut pattern = String::new();
            let mut previous = None;
            for c in word.chars() {
                match previous {
                    None => {}
                    Some('-' | '\u{2010}') => pattern.push_str(r"\s*"),
                    Some(_) => pattern.push_str(r"(?:\x{ad}|[-\x{2010}]\s+)?"),
                }
                pattern.push_str(&regex::escape(&c.to_string()));
                previous = Some(c);
            }
            pattern
        })
        .collect();
    let mut pattern = words.join(r"(?:[\s+_-]|%20)*");
    if whole_word {
        pattern = format!(r"\b(?:{pattern})\b");
    }
    RegexBuilder::new(&pattern)
        .case_insensitive(!case_sensitive)
        .size_limit(1 << 26)
        .build()
        .with_context(|| format!("`{term}` is too long to search for"))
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
        "dates" => (
            r"(?ix)\b(?:
                (?:(?:0?[1-9]|[12]\d|3[01])[/.-](?:0?[1-9]|1[0-2])|(?:0?[1-9]|1[0-2])[/.-](?:0?[1-9]|[12]\d|3[01]))[/.-]\d{2,4}
                |(?:(?:0?[1-9]|[12]\d|3[01])\.\s(?:0?[1-9]|1[0-2])|(?:0?[1-9]|1[0-2])\.\s(?:0?[1-9]|[12]\d|3[01]))\.\s\d{2,4}(?:\.\s\d{4})?
                |\d{4}[/.-](?:0?[1-9]|1[0-2])[/.-](?:0?[1-9]|[12]\d|3[01])(?:T\d{2}(?::?\d{2})*)?
                |(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\.?\s+\d{1,2}(?:st|nd|rd|th)?,?\s+\d{4}
                |\d{1,2}(?:st|nd|rd|th|\.)?\s+(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\.?,?\s+\d{4}
            )\b",
            0,
        ),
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
    for (index, term) in args.strings("terms").into_iter().enumerate() {
        let name = format!("term {}", index + 1);
        if term.trim().is_empty() {
            return Err(invalid("`terms` items must not be blank"));
        }
        let (case_sensitive, whole_word) = (args.bool("case_sensitive"), args.bool("whole_word"));
        if !args.bool("regex") {
            rules.push(Rule::literal(term, name, case_sensitive, whole_word)?);
            continue;
        }
        let query = Query {
            text: &term,
            regex: true,
            case_sensitive,
            whole_word,
        };
        let common = fold(query.text);
        rules.push(Rule {
            regex: matcher(&query)?,
            folded: (common != query.text)
                .then(|| {
                    matcher(&Query {
                        text: &common,
                        ..query
                    })
                })
                .transpose()?,
            label: term,
            name,
            literal: None,
            limits: Limits::default(),
            builtin: false,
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
            name: format!("the {kind} pattern"),
            folded: None,
            literal: None,
            limits: Limits {
                min_digits,
                standalone: kind == "dates",
            },
            builtin: true,
            label: kind,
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

struct Found {
    page: u32,
    rule: String,
    text: String,
    rect: [f64; 4],
}

fn grow(rect: [f64; 4], by: f64) -> [f64; 4] {
    [rect[0] - by, rect[1] - by, rect[2] + by, rect[3] + by]
}

#[derive(Debug)]
struct Refused {
    status: &'static str,
    reason: String,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.reason)
    }
}

impl std::error::Error for Refused {}

fn refused(status: &'static str, reason: String) -> anyhow::Error {
    anyhow::Error::new(Refused { status, reason })
}

pub fn redact(args: &Args) -> Result<Output> {
    let inputs = args.paths("input");
    let rules = rules(args)?;
    let targets = output::targets(args, &inputs, "redacted", &|_| "pdf".to_owned())?;
    let mut done = Vec::new();
    let mut results = Vec::new();
    let mut lines = Vec::new();
    let (mut unmatched, mut unchecked, mut broken) = (0usize, 0usize, 0usize);
    for (input, path) in inputs.iter().zip(&targets) {
        let label = input.display().to_string();
        let error = match redact_file(args, input, path, &rules) {
            Ok(output) => {
                if inputs.len() == 1 {
                    return Ok(output);
                }
                let mut result = json!({ "input": label, "status": "redacted" });
                if args.bool("dry_run") {
                    result["status"] = json!("previewed");
                } else if output.data["verified"] == false {
                    result["status"] = json!("unverified");
                }
                if let (Some(result), Some(data)) =
                    (result.as_object_mut(), output.data.as_object())
                {
                    result.extend(data.clone());
                }
                lines.push(format!("{label}: {}", output.text));
                results.push(result);
                done.extend(output.files);
                continue;
            }
            Err(error) => error,
        };
        if matches!(ErrorKind::of(&error), ErrorKind::Cancelled) {
            return Err(error);
        }
        let status = error
            .downcast_ref::<Refused>()
            .map(|refused| refused.status);
        if inputs.len() == 1 && status.is_none() {
            return Err(error);
        }
        match status {
            Some(NOTHING_MATCHED) => unmatched += 1,
            Some(_) => unchecked += 1,
            None => broken += 1,
        }
        let reason = format!("{error:#}");
        results.push(json!({
            "input": label,
            "status": status.unwrap_or("failed"),
            "reason": reason,
        }));
        lines.push(if inputs.len() == 1 {
            reason
        } else {
            format!("{label}: {reason}")
        });
    }
    let failed = unmatched + unchecked + broken;
    if failed == 0 {
        if args.bool("dry_run") {
            return Ok(Output::with(
                lines.join("\n"),
                json!({ "count": inputs.len(), "results": results }),
            ));
        }
        let unfinished = results
            .iter()
            .filter(|result| result["verified"] == false)
            .count();
        if unfinished > 0 && !rules.is_empty() {
            lines.insert(
                0,
                format!(
                    "Not finished: {unfinished} of {} files are not verified",
                    inputs.len()
                ),
            );
        }
        let mut out = Output::written(
            &done,
            json!({ "count": inputs.len(), "verified": unfinished == 0, "results": results }),
        );
        out.text = lines.join("\n");
        return Ok(out);
    }
    if inputs.len() > 1 {
        let counts: Vec<String> = [
            (unmatched, "nothing matched"),
            (
                unchecked,
                "something was left behind or could not be checked",
            ),
            (broken, "could not be processed"),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, what)| format!("{count}: {what}"))
        .collect();
        lines.insert(
            0,
            format!(
                "{failed} of {} files were not redacted ({})",
                inputs.len(),
                counts.join("; ")
            ),
        );
    }
    Err(anyhow::Error::new(Partial {
        message: lines.join("\n"),
        results,
    }))
}

fn redact_file(args: &Args, input: &Path, path: &Path, rules: &[Rule]) -> Result<Output> {
    let label = input.display().to_string();
    let original = std::fs::read(input).with_context(|| format!("failed to read {label}"))?;
    let mut doc = open_bytes(&original, password(args), &label)?;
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
    let scan = open_pdf_bytes(all_layers(&doc)?, None, &label)?;
    let mut found = Vec::new();
    let mut boxes: BTreeMap<u32, Vec<[f64; 4]>> = BTreeMap::new();
    let mut by_rule: BTreeMap<String, usize> = BTreeMap::new();
    let record = |boxes: &mut BTreeMap<u32, Vec<[f64; 4]>>, page: u32, hit: &Match| {
        let rects = boxes.entry(page).or_default();
        for quad in &hit.quads {
            rects.push(grow(bounds(std::slice::from_ref(quad)), padding));
        }
        grow(bounds(&hit.quads), padding)
    };
    let mut unmeasured: BTreeSet<u32> = BTreeSet::new();
    let mut previous: Option<PageText> = None;
    for (index, page) in scan.pages().iter().enumerate() {
        let number = index as u32 + 1;
        if rules.is_empty() || !mask.get(index).copied().unwrap_or(false) {
            previous = None;
            continue;
        }
        let text = page_text(page, true);
        let readings = Readings::new(&text);
        for rule in rules {
            for hit in readings.find(&|text| rule.spans(text), rule.wraps()) {
                *by_rule.entry(rule.label.clone()).or_default() += 1;
                if hit.unmeasured {
                    unmeasured.insert(number);
                }
                let rect = record(&mut boxes, number, &hit);
                found.push(Found {
                    page: number,
                    rule: rule.label.clone(),
                    text: hit.text,
                    rect,
                });
            }
        }
        if let Some(before) = &previous {
            let before = Readings::new(before);
            for rule in rules.iter().filter(|rule| rule.wraps()) {
                for (tail, head) in before.find_across(&readings, &|text| rule.spans(text)) {
                    *by_rule.entry(rule.label.clone()).or_default() += 1;
                    for (number, part) in [(number - 1, &tail), (number, &head)] {
                        if part.unmeasured {
                            unmeasured.insert(number);
                        }
                    }
                    let rect = record(&mut boxes, number - 1, &tail);
                    record(&mut boxes, number, &head);
                    found.push(Found {
                        page: number - 1,
                        rule: rule.label.clone(),
                        text: format!("{} {}", tail.text, head.text),
                        rect,
                    });
                }
            }
        }
        previous = Some(text);
    }
    let mut hidden = 0usize;
    for (index, id) in ids.iter().enumerate() {
        let number = index as u32 + 1;
        let wanted = mask.get(index).copied().unwrap_or(false);
        if wanted && !boxes.contains_key(&number) && hides_text(&doc, *id, rules) {
            boxes.insert(number, Vec::new());
            hidden += 1;
        }
    }
    for area in &areas {
        boxes.entry(area.page).or_default().push(area.rect);
    }
    let mut shown = Vec::new();
    for (page, rects) in &boxes {
        let view = scan
            .pages()
            .get(*page as usize - 1)
            .context("page out of range")?;
        let transform = view.initial_transform(true).to_kurbo();
        shown.extend(rects.iter().map(|[x0, y0, x1, y1]| {
            let area = Rect::new(*x0, *y0, *x1, *y1);
            (*page, transform.transform_rect_bbox(area))
        }));
    }
    let pages: Vec<u32> = boxes.keys().copied().collect();
    if args.bool("dry_run") {
        let mut out = preview(&doc, &ids, &found, &areas, &pages, &by_rule, &shown);
        out.text.push_str(&unsearched_note(&mask));
        return Ok(out);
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
    let searchable = args.bool("searchable");
    let mut font = if searchable {
        Some(Font::new(&mut doc, Face3::Regular)?)
    } else {
        None
    };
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
        let text = match font.as_mut() {
            Some(font) => {
                let holes: Vec<Rect> = shown
                    .iter()
                    .filter(|(number, _)| number == page)
                    .map(|(_, area)| *area)
                    .collect();
                let layers = text_outside(view, &holes);
                Some((invisible_text(font, &layers, f64::from(height)), font.id))
            }
            None => None,
        };
        replace_page(
            &mut doc,
            id,
            &image,
            f64::from(width),
            f64::from(height),
            text,
        )?;
    }
    if let Some(font) = font {
        font.embed(&mut doc)?;
    }
    let stored = stores_any(&doc, &rules.iter().map(Rule::term).collect::<Vec<_>>());
    let mut removed = strip_document(&mut doc, !pages.is_empty());
    let fields = scrub_forms(&mut doc, rules, &dropped);
    removed.insert("form_fields".to_owned(), json!(fields));
    drop(doc.prune_objects());
    let scrubbed = scrub_strings(&mut doc, rules);
    removed.insert("strings_scrubbed".to_owned(), json!(scrubbed));
    hidden += scrub_hidden(&mut doc, rules, &mask, &label)?;
    removed.insert("hidden_text".to_owned(), json!(hidden));
    let terms: Vec<Term<'_>> = rules.iter().map(Rule::term).collect();
    let nothing = found.is_empty() && areas.is_empty();
    if nothing && !stored && fields == 0 && scrubbed == 0 && hidden == 0 {
        let unread = scan
            .pages()
            .iter()
            .enumerate()
            .filter(|(index, _)| mask.get(*index).copied().unwrap_or(false))
            .filter(|(_, page)| page_text(page, true).text.trim().is_empty())
            .map(|(index, _)| (index + 1).to_string())
            .collect::<Vec<_>>();
        let hint = if unread.is_empty() {
            String::new()
        } else {
            format!(
                "; no readable text on page {}, which may be a picture, so use `areas` there",
                unread.join(", ")
            )
        };
        return Err(refused(
            NOTHING_MATCHED,
            format!(
                "nothing was redacted and nothing was written: no match for {}{hint}",
                rules
                    .iter()
                    .map(|rule| rule.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ));
    }
    let (unmatched_patterns, not_found): (Vec<&Rule>, Vec<&Rule>) = rules
        .iter()
        .filter(|rule| !by_rule.contains_key(&rule.label))
        .partition(|rule| rule.builtin);
    let labels = |rules: Vec<&Rule>| -> Vec<String> {
        rules.into_iter().map(|rule| rule.label.clone()).collect()
    };
    let (patterns_without_match, not_found) = (labels(unmatched_patterns), labels(not_found));
    let bytes = to_bytes(&mut doc)?;
    let problems = check(
        &bytes,
        &terms,
        &mask,
        &Covered {
            before: &scan,
            pages: &pages,
            boxes: &shown,
            color,
            scale,
        },
        &label,
    )?;
    let review: Vec<u32> = scan
        .pages()
        .iter()
        .zip(1u32..)
        .filter(|(page, number)| {
            mask.get(*number as usize - 1) == Some(&true)
                && (unmeasured.contains(number) || needs_review(page))
        })
        .map(|(_, number)| number)
        .collect();
    if !problems.is_empty() && !args.bool("allow_unverified") {
        return Err(refused(
            LEFT_BEHIND,
            format!(
                "something was left behind or could not be checked, so nothing was written: {}; pass `allow_unverified` to write it anyway",
                listed(&problems)
            ),
        ));
    }
    output::write(path, &bytes)?;
    let unfinished = unfinished(&review, &problems, &not_found, &mask);
    let verified = !rules.is_empty() && unfinished.is_empty();
    let mut out = Output::written(
        &[path.to_path_buf()],
        json!({
            "pages_redacted": pages,
            "matches": found.len(),
            "by_rule": by_rule,
            "not_found": not_found,
            "patterns_without_match": patterns_without_match,
            "areas": areas.len(),
            "dpi": dpi,
            "searchable": searchable,
            "removed": removed,
            "verified": verified,
            "problems": problems,
            "review_pages": review,
        }),
    );
    let verdict = if rules.is_empty() {
        areas_note(areas.len(), &problems)
    } else if verified {
        "Text check passed.".to_owned()
    } else {
        unfinished.join("\n")
    };
    let silent = if patterns_without_match.is_empty() {
        String::new()
    } else {
        format!(
            "\nNothing in the text matched these patterns: {}",
            patterns_without_match.join(", ")
        )
    };
    out.text = format!("{verdict}{silent}\n{}", out.text);
    if !unmeasured.is_empty() {
        out.text.push_str(&format!(
            "\nSome matched letters draw nothing that can be measured, so their boxes use the full line height: page {}.",
            unmeasured
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    Ok(out)
}

fn unsearched_note(mask: &[bool]) -> String {
    let left_out: Vec<usize> = (1..)
        .zip(mask)
        .filter(|(_, checked)| !**checked)
        .map(|(page, _)| page)
        .collect();
    let ranges: Vec<String> = left_out
        .chunk_by(|page, next| page + 1 == *next)
        .map(|run| match run {
            [first, .., last] => format!("{first} to {last}"),
            _ => run.iter().map(usize::to_string).collect(),
        })
        .collect();
    match (left_out.len(), ranges.split_last()) {
        (0, _) | (_, None) => String::new(),
        (1, Some((page, _))) => format!("\nPage {page} was not searched."),
        (_, Some((last, []))) => format!("\nPages {last} were not searched."),
        (_, Some((last, rest))) => {
            format!("\nPages {} and {last} were not searched.", rest.join(", "))
        }
    }
}

fn unfinished(
    review: &[u32],
    problems: &[String],
    not_found: &[String],
    mask: &[bool],
) -> Vec<String> {
    let mut notes = Vec::new();
    if !review.is_empty() {
        notes.push(review_note(review));
    }
    if !problems.is_empty() {
        let lead = if review.is_empty() {
            "Not finished: this"
        } else {
            "This"
        };
        notes.push(format!("{lead} {}", problem_note(problems)));
    }
    if !not_found.is_empty() {
        notes.push(format!(
            "Not found on any page: {}",
            quoted(not_found.iter().map(String::as_str))
        ));
    }
    let left_out = unsearched_note(mask);
    if !left_out.is_empty() {
        notes.push(left_out.trim_start().to_owned());
    }
    notes
}

fn problem_note(problems: &[String]) -> String {
    format!(
        "file may still hold what you meant to remove: {}",
        listed(problems)
    )
}

fn areas_note(areas: usize, problems: &[String]) -> String {
    let noun = if areas == 1 { "area" } else { "areas" };
    let done = format!("Covered {areas} {noun}. No words were searched for.");
    if problems.is_empty() {
        done
    } else {
        format!("Not finished: this {}\n{done}", problem_note(problems))
    }
}

fn review_note(pages: &[u32]) -> String {
    let (pages, they) = match pages {
        [rest @ .., last] if !rest.is_empty() => {
            let rest: Vec<String> = rest.iter().map(u32::to_string).collect();
            (
                format!("pages {} and {last}", rest.join(", ")),
                "They contain",
            )
        }
        _ => (
            format!("page {}", pages.first().copied().unwrap_or_default()),
            "It contains",
        ),
    };
    format!(
        "Not finished: look at {pages} yourself. {they} pictures or drawn shapes, which can't be searched and may still show what you searched for."
    )
}

fn quoted<'a>(labels: impl Iterator<Item = &'a str>) -> String {
    labels
        .map(|label| format!("`{label}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn listed(problems: &[String]) -> String {
    let mut text = problems
        .iter()
        .take(5)
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    if problems.len() > 5 {
        text.push_str(&format!("; and {} more", problems.len() - 5));
    }
    text
}

fn dictionary_texts(object: &Object, out: &mut Vec<String>) {
    match object {
        Object::String(bytes, _) => out.push(decode(bytes)),
        Object::Array(items) => {
            for item in items {
                dictionary_texts(item, out);
            }
        }
        Object::Dictionary(dict) => {
            for (_, value) in dict {
                dictionary_texts(value, out);
            }
        }
        _ => {}
    }
}

fn tagged_text_matches(stream: &Stream, rules: &[Rule]) -> bool {
    let Some(content) = stream
        .decompressed_content()
        .ok()
        .and_then(|data| Content::decode(&data).ok())
    else {
        return false;
    };
    let mut texts = Vec::new();
    for operand in content.operations.iter().flat_map(|op| &op.operands) {
        if matches!(operand, Object::Dictionary(_)) {
            dictionary_texts(operand, &mut texts);
        }
    }
    texts.iter().any(|text| matches_any(rules, text))
}

fn hides_text(doc: &Document, page: ObjectId, rules: &[Rule]) -> bool {
    if rules.is_empty() {
        return false;
    }
    let mut direct = HashSet::new();
    if let Some(contents) = inherited(doc, page, b"Contents") {
        follow(doc, &contents, &mut direct);
    }
    let mut reached = HashSet::new();
    if let Some(resources) = inherited(doc, page, b"Resources") {
        follow(doc, &resources, &mut reached);
    }
    reached.retain(
        |id| matches!(doc.get_object(*id), Ok(Object::Stream(stream)) if is_drawing(stream)),
    );
    direct.union(&reached).any(|id| {
        matches!(doc.get_object(*id), Ok(Object::Stream(stream)) if tagged_text_matches(stream, rules))
    })
}

fn scrub_hidden(doc: &mut Document, rules: &[Rule], mask: &[bool], label: &str) -> Result<usize> {
    if rules.is_empty() {
        return Ok(0);
    }
    let mut count = scrub_text_streams(doc, rules) + scrub_destinations(doc, rules);
    let outside = drawn_by(doc, |index| !mask.get(index).copied().unwrap_or(false));
    let stored: Vec<ObjectId> = drawings(doc)
        .into_iter()
        .filter(|id| !outside.contains(id))
        .collect();
    if stored.is_empty() {
        return Ok(count);
    }
    let pdf = open_pdf_bytes(drawings_as_pages(doc, &stored)?, None, label)?;
    for (id, page) in stored.iter().zip(pdf.pages().iter()) {
        let text = page_text(page, true);
        let readings = Readings::new(&text);
        let drawn = rules.iter().any(|rule| {
            !readings
                .find(&|text| rule.spans(text), rule.wraps())
                .is_empty()
        });
        if let Ok(Object::Stream(stream)) = doc.get_object_mut(*id)
            && (drawn || tagged_text_matches(stream, rules))
        {
            stream.set_plain_content(Vec::new());
            count += 1;
        }
    }
    Ok(count)
}

fn scrub_text_streams(doc: &mut Document, rules: &[Rule]) -> usize {
    let mut ids = HashSet::new();
    let mut waiting: Vec<&Object> = doc.objects.values().collect();
    while let Some(object) = waiting.pop() {
        let dict = match object {
            Object::Array(items) => {
                waiting.extend(items);
                continue;
            }
            Object::Dictionary(dict) => dict,
            Object::Stream(stream) => &stream.dict,
            _ => continue,
        };
        for (key, value) in dict {
            match value {
                Object::Reference(id)
                    if matches!(key.as_slice(), b"JS" | b"RC" | b"RV" | b"V" | b"DV") =>
                {
                    ids.insert(*id);
                }
                other => waiting.push(other),
            }
        }
    }
    let mut count = 0;
    for id in ids {
        let Ok(Object::Stream(stream)) = doc.get_object_mut(id) else {
            continue;
        };
        let clean = match stream.decompressed_content() {
            Ok(data) => scrubbed(&decode(&data), rules).map(|text| encode_text(&text)),
            Err(_) => Some(Vec::new()),
        };
        if let Some(clean) = clean {
            stream.set_plain_content(clean);
            count += 1;
        }
    }
    count
}

fn drop_named_targets(object: &mut Object, rules: &[Rule], count: &mut usize) {
    let dict = match object {
        Object::Array(items) => {
            for item in items {
                drop_named_targets(item, rules, count);
            }
            return;
        }
        Object::Dictionary(dict) => dict,
        Object::Stream(stream) => &mut stream.dict,
        _ => return,
    };
    for key in [&b"D"[..], b"Dest"] {
        let named =
            matches!(dict.get(key), Ok(Object::Name(name)) if matches_any(rules, &decode(name)));
        if named {
            drop(dict.remove(key));
            *count += 1;
        }
    }
    for (_, value) in dict.iter_mut() {
        drop_named_targets(value, rules, count);
    }
}

fn scrub_destinations(doc: &mut Document, rules: &[Rule]) -> usize {
    let mut count = 0;
    let named = doc
        .catalog()
        .ok()
        .and_then(|catalog| catalog.get(b"Dests").ok())
        .and_then(|dests| get_dict(doc, dests))
        .cloned();
    if let Some(mut named) = named {
        let private: Vec<Vec<u8>> = named
            .iter()
            .map(|(key, _)| key.clone())
            .filter(|key| matches_any(rules, &decode(key)))
            .collect();
        for key in &private {
            drop(named.remove(key));
            count += 1;
        }
        if let Ok(catalog) = doc.catalog_mut() {
            catalog.set("Dests", Object::Dictionary(named));
        }
        drop(doc.prune_objects());
    }
    for object in doc.objects.values_mut() {
        drop_named_targets(object, rules, &mut count);
    }
    count
}

fn preview(
    doc: &Document,
    ids: &[ObjectId],
    found: &[Found],
    areas: &[Area],
    pages: &[u32],
    by_rule: &BTreeMap<String, usize>,
    boxes: &[(u32, Rect)],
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
            "boxes": boxes
                .iter()
                .map(|(page, rect)| json!({
                    "page": page,
                    "rect": [rect.x0, rect.y0, rect.width(), rect.height()],
                }))
                .collect::<Vec<_>>(),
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
    text: Option<(String, ObjectId)>,
) -> Result<()> {
    let parent = doc
        .get_dictionary(id)
        .ok()
        .and_then(|dict| dict.get(b"Parent").ok())
        .cloned()
        .context("the page has no parent page tree")?;
    let rgb = DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(image.clone()).to_rgb8());
    let picture = embed_pixels(doc, &rgb);
    let mut ops = format!(
        "q {} 0 0 {} 0 0 cm /KmRedacted Do Q\n",
        super::draw::fmt(width),
        super::draw::fmt(height)
    );
    let mut resources = dictionary! { "XObject" => dictionary! { "KmRedacted" => picture } };
    if let Some((text, font)) = text {
        ops.push_str(&text);
        resources.set("Font", dictionary! { "KimoyoText" => font });
    }
    let mut content = Stream::new(Dictionary::new(), ops.into_bytes());
    drop(content.compress());
    let content = doc.add_object(content);
    let mut page = dictionary! {
        "Type" => "Page",
        "Parent" => parent,
        "Resources" => resources,
        "Contents" => content,
    };
    set_upright_page(&mut page, width, height);
    doc.objects.insert(id, Object::Dictionary(page));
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
    rules.iter().any(|rule| rule.matches(text))
}

fn scrubbed(text: &str, rules: &[Rule]) -> Option<String> {
    let mut current = text.to_owned();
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
    if matches_any(rules, &current) {
        current.clear();
    }
    (current != text).then_some(current)
}

fn field_matches(doc: &Document, dict: &Dictionary, rules: &[Rule]) -> bool {
    let mut texts = Vec::new();
    for key in [&b"V"[..], b"DV", b"T", b"TU", b"TM", b"Opt", b"RV"] {
        if let Ok(value) = dict.get(key) {
            collect_strings(doc, value, &mut texts, 0);
        }
    }
    if let Ok(looks) = dict.get(b"AP")
        && let Some(looks) = get_dict(doc, looks)
    {
        for (_, look) in looks {
            if let Object::Dictionary(states) = super::common::resolve(doc, look) {
                texts.extend(states.iter().map(|(state, _)| decode(state)));
            }
        }
    }
    texts.iter().any(|text| matches_any(rules, text))
}

fn collect_strings(doc: &Document, value: &Object, out: &mut Vec<String>, depth: usize) {
    if depth > 8 {
        return;
    }
    match super::common::resolve(doc, value) {
        Object::String(bytes, _) | Object::Name(bytes) => out.push(decode(bytes)),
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
            if let Some(clean) = scrubbed(&decode(bytes), rules) {
                *bytes = encode_text(&clean);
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

#[cfg(test)]
mod tests {
    use serde_json::{Map, json};

    use super::*;
    use crate::tools::pdf::raster::Layer;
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
    fn keeps_the_rest_of_a_redacted_page_searchable() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("dated.pdf");
        run(
            "text-to-pdf",
            json!({ "text": "Signed by Agent Smith on 2026-03-14.\nDue March 3, 2027 or 04/05/2027.\nPublic line stays.\n", "output": input.display().to_string() }),
        )
        .unwrap();
        let out = dir.path().join("searchable.pdf");
        let result = run(
            "pdf-redact",
            json!({
                "input": input.display().to_string(),
                "terms": ["agent smith"],
                "patterns": ["dates"],
                "searchable": true,
                "dpi": 72,
                "output": out.display().to_string(),
            }),
        )
        .unwrap();
        assert_eq!(result.data["by_rule"]["dates"], 3);
        assert_eq!(result.data["searchable"], true);
        let text = all_text(&out);
        for secret in ["Smith", "2026", "March", "2027"] {
            assert!(!text.contains(secret), "{secret} survived: {text}");
        }
        assert!(text.contains("Public line stays."), "{text}");
        assert!(text.contains("Signed by"), "{text}");
    }

    #[test]
    fn the_final_check_reads_the_searchable_copy_of_a_page() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("in.pdf");
        run(
            "text-to-pdf",
            json!({ "text": "Public line stays.\n", "output": input.display().to_string() }),
        )
        .unwrap();
        let before = open_pdf_bytes(std::fs::read(&input).unwrap(), None, "in").unwrap();
        let rules = vec![
            Rule::literal(
                "Agent Smith".to_owned(),
                "Agent Smith".to_owned(),
                false,
                false,
            )
            .unwrap(),
        ];
        let terms: Vec<Term<'_>> = rules.iter().map(Rule::term).collect();
        let hole = Rect::new(300.0, 300.0, 400.0, 340.0);
        let problems = |text: &str, at: (f64, f64)| {
            let mut doc = Document::load(&input).unwrap();
            let id = page_ids(&doc)[0];
            let image = RgbaImage::from_pixel(595, 842, Rgba([0, 0, 0, 255]));
            let mut font = Font::new(&mut doc, Face3::Regular).unwrap();
            let layer = Layer {
                text: text.to_owned(),
                start: [at.0, at.1],
                length: 80.0,
                size: 12.0,
                angle: 0,
            };
            let ops = invisible_text(&mut font, &[layer], 842.0);
            replace_page(&mut doc, id, &image, 595.0, 842.0, Some((ops, font.id))).unwrap();
            font.embed(&mut doc).unwrap();
            drop(doc.prune_objects());
            check(
                &to_bytes(&mut doc).unwrap(),
                &terms,
                &[true],
                &Covered {
                    before: &before,
                    pages: &[1],
                    boxes: &[(1, hole)],
                    color: [0.0, 0.0, 0.0],
                    scale: 1.0,
                },
                "leaky",
            )
            .unwrap()
        };
        assert_eq!(problems("harmless", (60.0, 600.0)), Vec::<String>::new());
        assert_eq!(
            problems("harmless", (310.0, 325.0)),
            ["page 1 still has text under a box"]
        );
        let leaked = problems("Agent Smith", (60.0, 600.0)).join("; ");
        assert!(leaked.contains("is still on page 1"), "{leaked}");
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
            name: "the phones pattern".to_owned(),
            regex: Regex::new(source).unwrap(),
            folded: None,
            literal: None,
            limits: Limits {
                min_digits: digits,
                standalone: false,
            },
            builtin: true,
        };
        for (text, expected) in [
            ("call +91 98765 43215 now", "+91 98765 43215"),
            ("or 555-123-4567.", "555-123-4567"),
            ("(020) 7946 0958 office", "(020) 7946 0958"),
        ] {
            let found: Vec<&str> = rule.spans(text).into_iter().map(|at| &text[at]).collect();
            assert_eq!(found, [expected]);
        }
        assert_eq!(rule.scrub("room 12 34"), None);
    }

    #[test]
    fn names_the_pages_that_were_left_out() {
        let note =
            |checked: &str| unsearched_note(&checked.chars().map(|c| c == 'x').collect::<Vec<_>>());
        assert_eq!(note("xxx"), "");
        assert_eq!(note("x-x"), "\nPage 2 was not searched.");
        assert_eq!(note("xxx------"), "\nPages 4 to 9 were not searched.");
        assert_eq!(note("-x--x-"), "\nPages 1, 3 to 4 and 6 were not searched.");
    }

    type Line<'a> = (f64, f64, &'a str);

    fn lined(path: &Path, pages: &[&[Line<'_>]], extra: &str) {
        let mut objects = vec![
            "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
            String::new(),
            "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".to_owned(),
        ];
        let mut kids = Vec::new();
        for lines in pages {
            let content: String = lines
                .iter()
                .map(|(x, y, text)| format!("BT /F1 14 Tf {x} {y} Td ({text}) Tj ET\n"))
                .collect::<Vec<_>>()
                .concat();
            objects.push(format!(
                "<</Length {}>>stream\n{content}endstream",
                content.len()
            ));
            objects.push(format!(
                "<</Type/Page/Parent 2 0 R/MediaBox[0 0 420 300]{extra}/Resources<</Font<</F1 3 0 R>>>>/Contents {} 0 R>>",
                objects.len()
            ));
            kids.push(format!("{} 0 R", objects.len()));
        }
        objects[1] = format!(
            "<</Type/Pages/Count {}/Kids[{}]>>",
            kids.len(),
            kids.join(" ")
        );
        let mut file = "%PDF-1.4\n".to_owned();
        let mut offsets = Vec::new();
        for (index, object) in objects.iter().enumerate() {
            offsets.push(format!("{:010} 00000 n \n", file.len()));
            file.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 1));
        }
        let start = file.len();
        let size = objects.len() + 1;
        file.push_str(&format!(
            "xref\n0 {size}\n0000000000 65535 f \n{}trailer<</Size {size}/Root 1 0 R>>\nstartxref\n{start}\n%%EOF\n",
            offsets.concat()
        ));
        std::fs::write(path, file).unwrap();
    }

    fn covers_only(path: &Path, boxes: &[(u32, [f64; 4])]) {
        let pdf = open_pdf(path, None).unwrap();
        let scale = 2.0;
        for (page, number) in pdf.pages().iter().zip(1u32..) {
            let image = Renderer::new().page(page, scale).unwrap();
            let within = |x: f64, y: f64, by: f64| {
                boxes.iter().any(|(at, [left, top, width, height])| {
                    *at == number
                        && x >= left * scale - by
                        && x <= (left + width) * scale + by
                        && y >= top * scale - by
                        && y <= (top + height) * scale + by
                })
            };
            for (x, y, pixel) in image.enumerate_pixels() {
                let red = pixel.0[0] > 180 && pixel.0[1] < 80;
                let (x, y) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                if within(x, y, -1.5) {
                    assert!(red, "page {number}: {x},{y} is not covered");
                }
                if !within(x, y, 1.5) {
                    assert!(!red, "page {number}: {x},{y} is covered");
                }
            }
        }
    }

    #[test]
    fn previews_the_boxes_that_saving_covers() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("in.pdf");
        let out = dir.path().join("out.pdf");
        let cases: [(&[&[Line<'_>]], usize); 4] = [
            (&[&[(40.0, 250.0, "Meet Diana Prince today")]], 1),
            (
                &[&[
                    (40.0, 250.0, "This was written for you by Diana"),
                    (40.0, 230.0, "Prince last week in the office."),
                ]],
                2,
            ),
            (
                &[&[
                    (40.0, 250.0, "One more line of text"),
                    (40.0, 60.0, "and signed by Diana"),
                    (240.0, 250.0, "Prince on Monday."),
                    (240.0, 230.0, "A second line."),
                ]],
                2,
            ),
            (
                &[
                    &[(40.0, 250.0, "Hello"), (40.0, 40.0, "Signed by Diana")],
                    &[(40.0, 250.0, "Prince on Monday."), (40.0, 60.0, "The end")],
                ],
                2,
            ),
        ];
        let turns = [
            "",
            "/Rotate 90",
            "/Rotate 180",
            "/Rotate 270",
            "/CropBox[20 20 400 280]",
            "/CropBox[20 10 400 280]/Rotate 90",
        ];
        for (pages, count) in cases {
            for extra in turns {
                lined(&input, pages, extra);
                let request = |more: Value| {
                    let mut args = json!({
                        "input": input.display().to_string(),
                        "dpi": 144,
                        "color": "#ff0000",
                        "overwrite": true,
                        "output": out.display().to_string(),
                    });
                    args.as_object_mut()
                        .unwrap()
                        .extend(more.as_object().cloned().unwrap());
                    run("pdf-redact", args).unwrap()
                };
                let preview = request(json!({ "terms": ["Diana Prince"], "dry_run": true }));
                let boxes: Vec<(u32, [f64; 4])> = preview.data["boxes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|item| {
                        (
                            serde_json::from_value(item["page"].clone()).unwrap(),
                            serde_json::from_value(item["rect"].clone()).unwrap(),
                        )
                    })
                    .collect();
                assert_eq!(boxes.len(), count, "{extra}: {boxes:?}");
                let saved = request(json!({ "terms": ["Diana Prince"] }));
                assert_eq!(saved.data["verified"], true, "{}", saved.text);
                covers_only(&out, &boxes);
                let areas: Vec<Value> = boxes
                    .iter()
                    .map(|(page, [x, y, width, height])| {
                        json!({ "page": page, "x": x, "y": y, "width": width, "height": height })
                    })
                    .collect();
                request(json!({ "areas": areas }));
                covers_only(&out, &boxes);
            }
        }
    }

    #[test]
    fn a_pattern_without_a_match_does_not_hold_the_file_back() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("in.pdf");
        let out = dir.path().join("out.pdf");
        let redact = |terms: &[&str]| {
            run(
                "pdf-redact",
                json!({
                    "input": input.display().to_string(),
                    "terms": terms,
                    "patterns": ["emails", "phones"],
                    "overwrite": true,
                    "output": out.display().to_string(),
                }),
            )
            .unwrap()
        };
        lined(&input, &[&[(40.0, 250.0, "Meet Diana Prince today")]], "");
        let done = redact(&["Diana Prince"]);
        assert_eq!(done.data["verified"], true, "{}", done.text);
        assert_eq!(done.data["not_found"], json!([]));
        assert_eq!(
            done.data["patterns_without_match"],
            json!(["emails", "phones"])
        );
        assert!(
            done.text
                .contains("Nothing in the text matched these patterns: emails, phones"),
            "{}",
            done.text
        );
        let missing = redact(&["Diana Prince", "Clark Kent"]);
        assert_eq!(missing.data["verified"], false);
        assert_eq!(missing.data["not_found"], json!(["Clark Kent"]));
        let picture = dir.path().join("picture.png");
        let mut bytes = Vec::new();
        image::RgbImage::from_pixel(8, 8, image::Rgb([10, 90, 200]))
            .write_with_encoder(image::codecs::png::PngEncoder::new(&mut bytes))
            .unwrap();
        std::fs::write(&picture, bytes).unwrap();
        let marked = dir.path().join("marked.pdf");
        run(
            "pdf-watermark",
            json!({
                "input": input.display().to_string(),
                "image": picture.display().to_string(),
                "output": marked.display().to_string(),
            }),
        )
        .unwrap();
        std::fs::copy(&marked, &input).unwrap();
        let pictured = redact(&["Diana Prince"]);
        assert_eq!(pictured.data["verified"], false, "{}", pictured.text);
        assert_eq!(pictured.data["review_pages"], json!([1]));
    }

    #[test]
    fn dates_are_found_and_other_numbers_are_not() {
        let (source, min_digits) = pattern("dates").unwrap();
        let regex = Regex::new(source).unwrap();
        let limits = Limits {
            min_digits,
            standalone: true,
        };
        let found = |text: &str| -> Vec<String> {
            limits
                .spans(&regex, text)
                .into_iter()
                .map(|at| text[at].to_owned())
                .collect()
        };
        for date in [
            "22.12.2026",
            "22.12.26",
            "1.2.26",
            "12.22.26",
            "12/22/2026",
            "22/12/26",
            "1/2/26",
            "22-12-2026",
            "12-22-26",
            "22.12-2026",
            "22/12.026",
            "2026-12-22",
            "2026/12/22",
            "2026.12.22",
            "2026-12-22T10:30:00",
            "22 December 2026",
            "22. December 2026",
            "22nd December 2026",
            "Dec 22, 2026",
            "Dec 22 2026",
            "Dec. 22, 2026",
            "Sept. 3 2026",
            "december 1, 2026",
            "December 22nd, 2026",
        ] {
            for text in [
                format!("due {date}, then"),
                format!("1. {date}."),
                format!("({date})"),
            ] {
                assert_eq!(found(&text), [date], "{text}");
            }
        }
        assert_eq!(found("22.12.26-24.12.26"), ["22.12.26", "24.12.26"]);
        assert_eq!(found("ref 12-22-2026-5"), ["12-22-2026"]);
        assert_eq!(found("version 1.12.26"), ["1.12.26"]);
        assert_eq!(found("due 22. 12. 2026."), ["22. 12. 2026"]);
        assert_eq!(found("1. 22. 12. 2026."), ["1. 22. 12. 2026"]);
        for other in [
            "10.12.20.26",
            "192.168.10.12",
            "1.10.12.26",
            "1.12.26.2026",
            "kimoyo 0.7.31",
            "1.2.3",
            "32.1.2026",
            "13.13.2026",
            "45/60/2026",
            "1,234.56",
            "1.234,56",
            "12.500.000",
            "$22.12",
            "order 20261222",
        ] {
            assert!(found(other).is_empty(), "{other}: {:?}", found(other));
        }
    }

    #[test]
    fn dates_broken_over_two_lines_are_covered() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("in.pdf");
        let out = dir.path().join("out.pdf");
        lined(
            &input,
            &[&[
                (40.0, 250.0, "The contract ends on 22 December"),
                (40.0, 230.0, "2026 and not before."),
            ]],
            "",
        );
        let result = run(
            "pdf-redact",
            json!({
                "input": input.display().to_string(),
                "patterns": ["dates"],
                "output": out.display().to_string(),
            }),
        )
        .unwrap();
        assert_eq!(result.data["by_rule"]["dates"], 1);
        assert_eq!(result.data["verified"], true, "{}", result.text);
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
