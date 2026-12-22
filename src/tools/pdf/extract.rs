use std::path::Path;

use anyhow::Result;
use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask,
};
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::{BezPath, Point, Rect};
use image::Rgba;
use serde_json::{Value, json};
use similar::{ChangeTag, TextDiff};

use super::common::{file_name, multi_targets, parse_pages, password};
use super::render::{Renderer, open_pdf};
use super::shared::interpret;
use crate::output::{self, Output};
use crate::spec::Args;

struct Piece {
    x: f64,
    y: f64,
    size: f64,
    advance: f64,
    angle: i32,
    text: String,
}

#[derive(Default)]
struct Collector {
    pieces: Vec<Piece>,
}

impl<'a> Device<'a> for Collector {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode) {}
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for glyph in run.glyphs() {
            let text = match glyph.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(text)) => text,
                None => continue,
            };
            if text.chars().all(char::is_control) {
                continue;
            }
            let matrix = props.transform * glyph.transform();
            let origin = matrix * Point::ORIGIN;
            let up = matrix * Point::new(0.0, 1000.0) - origin;
            let width = match &**glyph {
                Glyph::Outline(outline) => outline.advance_width(),
                Glyph::Type3(glyph) => glyph.advance_width(),
            }
            .map_or(500.0, f64::from);
            let along = matrix * Point::new(width, 0.0) - origin;
            let direction = matrix * Point::new(1000.0, 0.0) - origin;
            self.pieces.push(Piece {
                x: origin.x,
                y: origin.y,
                size: up.hypot().max(0.1),
                advance: along.hypot(),
                angle: direction.y.atan2(direction.x).to_degrees().round() as i32,
                text,
            });
        }
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

#[derive(Debug, Clone)]
pub struct Line {
    pub y: f64,
    pub size: f64,
    pub text: String,
}

pub fn page_lines(page: &Page<'_>) -> Vec<Line> {
    let (width, height) = page.render_dimensions();
    let cache = InterpreterCache::new();
    let mut context = Context::new(
        page.initial_transform(true).to_kurbo(),
        Rect::new(0.0, 0.0, f64::from(width), f64::from(height)),
        &cache,
        page.xref(),
        InterpreterSettings::default(),
    );
    let mut collector = Collector::default();
    interpret(page, &mut context, &mut collector);
    group(collector.pieces)
}

fn group(pieces: Vec<Piece>) -> Vec<Line> {
    let mut by_angle: std::collections::BTreeMap<i32, Vec<Piece>> =
        std::collections::BTreeMap::new();
    for mut piece in pieces {
        let angle = piece.angle.rem_euclid(360);
        if angle != 0 {
            let (sin, cos) = f64::from(angle).to_radians().sin_cos();
            let (x, y) = (piece.x, piece.y);
            piece.x = x * cos + y * sin;
            piece.y = -x * sin + y * cos;
        }
        by_angle.entry(angle).or_default().push(piece);
    }
    by_angle.into_values().flat_map(group_row).collect()
}

fn group_row(mut pieces: Vec<Piece>) -> Vec<Line> {
    pieces.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    let mut rows: Vec<Vec<Piece>> = Vec::new();
    for piece in pieces {
        let joins = rows
            .last()
            .and_then(|row| row.first())
            .is_some_and(|first| {
                (piece.y - first.y).abs() <= 0.45 * first.size.max(piece.size).max(1.0)
            });
        if joins {
            if let Some(row) = rows.last_mut() {
                row.push(piece);
            }
        } else {
            rows.push(vec![piece]);
        }
    }
    rows.into_iter()
        .filter_map(|mut row| {
            row.sort_by(|a, b| a.x.total_cmp(&b.x));
            let first = row.first()?;
            let y = first.y;
            let size = row.iter().map(|p| p.size).fold(0.0, f64::max);
            let mut text = String::new();
            let mut previous: Option<&Piece> = None;
            for piece in &row {
                if let Some(prev) = previous {
                    if prev.text == piece.text && (piece.x - prev.x).abs() < 0.1 * piece.size {
                        continue;
                    }
                    let gap = piece.x - (prev.x + prev.advance);
                    let spaced = text.ends_with(char::is_whitespace)
                        || piece.text.starts_with(char::is_whitespace);
                    if !spaced && (gap > 0.18 * piece.size.min(prev.size) || gap < -piece.size) {
                        text.push(' ');
                    }
                }
                text.push_str(&piece.text);
                previous = Some(piece);
            }
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            (!text.is_empty()).then_some(Line { y, size, text })
        })
        .collect()
}

pub fn lines_to_text(lines: &[Line]) -> String {
    let mut text = String::new();
    let mut previous: Option<&Line> = None;
    for line in lines {
        if let Some(prev) = previous {
            text.push('\n');
            if line.y - prev.y > 1.75 * prev.size.max(line.size) {
                text.push('\n');
            }
        }
        text.push_str(&line.text);
        previous = Some(line);
    }
    text
}

pub fn document_lines(
    path: &Path,
    password: Option<&str>,
    spec: &str,
) -> Result<Vec<(u32, Vec<Line>)>> {
    let pdf = open_pdf(path, password)?;
    let pages = pdf.pages();
    let selection = parse_pages(spec, pages.len() as u32)?;
    Ok(selection
        .into_iter()
        .filter_map(|number| {
            pages
                .get(number as usize - 1)
                .map(|page| (number, page_lines(page)))
        })
        .collect())
}

pub fn to_text(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let pages = document_lines(&input, args.opt_str("password"), args.str("pages")?)?;
    let markers = args.bool("page_markers");
    let mut parts = Vec::new();
    let mut per_page = Vec::new();
    for (number, lines) in &pages {
        let text = lines_to_text(lines);
        per_page.push(json!({ "page": number, "characters": text.chars().count() }));
        if markers {
            parts.push(format!("--- Page {number} ---\n{text}"));
        } else {
            parts.push(text);
        }
    }
    let text = parts.join(if markers { "\n\n" } else { "\n\n\u{c}" });
    let empty = per_page.iter().all(|p| p["characters"] == 0);
    if let Some(path) = args.opt_path("output") {
        let path = if path.is_dir() {
            output::target(args, Some(&input), "output", "", "txt")
        } else {
            path
        };
        output::write(&path, text.as_bytes())?;
        return Ok(Output::written(
            &[path],
            json!({ "pages": pages.len(), "characters": text.chars().count(), "no_text_layer": empty }),
        ));
    }
    let mut data = json!({ "text": text, "pages": per_page });
    if empty {
        data["note"] =
            json!("no extractable text found; the PDF may be scanned images without OCR");
    }
    Ok(Output::with(text, data))
}

pub fn word_count(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let pages = document_lines(&input, args.opt_str("password"), args.str("pages")?)?;
    let mut total_words = 0;
    let mut total_chars = 0;
    let mut total_nospace = 0;
    let mut per_page = Vec::new();
    for (number, lines) in &pages {
        let text = lines_to_text(lines);
        let words = text.split_whitespace().count();
        let chars = text.chars().filter(|c| *c != '\n').count();
        let nospace = text.chars().filter(|c| !c.is_whitespace()).count();
        total_words += words;
        total_chars += chars;
        total_nospace += nospace;
        per_page.push(json!({ "page": number, "words": words, "characters": chars }));
    }
    let minutes = total_words as f64 / 238.0;
    let text = format!(
        "Words: {total_words}\nCharacters: {total_chars}\nCharacters without spaces: {total_nospace}\nPages: {}\nReading time: {:.0} min",
        pages.len(),
        minutes.ceil()
    );
    Ok(Output::with(
        text,
        json!({
            "words": total_words,
            "characters": total_chars,
            "characters_no_spaces": total_nospace,
            "pages": pages.len(),
            "reading_minutes": (minutes * 10.0).round() / 10.0,
            "per_page": per_page,
        }),
    ))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn to_html(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let pages = document_lines(&input, args.opt_str("password"), args.str("pages")?)?;
    let mut sizes: Vec<f64> = pages
        .iter()
        .flat_map(|(_, lines)| lines.iter().map(|line| line.size))
        .collect();
    sizes.sort_by(f64::total_cmp);
    let body = sizes.get(sizes.len() / 2).copied().unwrap_or(12.0);
    let title = escape(
        input
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
            .as_str(),
    );
    let mut html = format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{title}</title>\n<style>body{{max-width:48rem;margin:2rem auto;padding:0 1rem;font:16px/1.6 system-ui,sans-serif;color:#1d1d1f}}section{{border-bottom:1px solid #ddd;padding-bottom:1.5rem;margin-bottom:1.5rem}}.page-label{{color:#888;font-size:.8rem;text-transform:uppercase;letter-spacing:.05em}}</style>\n</head>\n<body>\n"
    );
    let mut headings = 0;
    for (number, lines) in &pages {
        html.push_str(&format!(
            "<section id=\"page-{number}\">\n<p class=\"page-label\">Page {number}</p>\n"
        ));
        let mut paragraph: Vec<String> = Vec::new();
        let mut previous: Option<&Line> = None;
        let flush = |paragraph: &mut Vec<String>, html: &mut String| {
            if !paragraph.is_empty() {
                html.push_str(&format!("<p>{}</p>\n", paragraph.join(" ")));
                paragraph.clear();
            }
        };
        for line in lines {
            let heading = line.size >= body * 1.3 && line.text.chars().count() < 120;
            let gap =
                previous.is_some_and(|prev| line.y - prev.y > 1.75 * prev.size.max(line.size));
            if heading {
                flush(&mut paragraph, &mut html);
                let level = if line.size >= body * 1.8 { 1 } else { 2 };
                html.push_str(&format!("<h{level}>{}</h{level}>\n", escape(&line.text)));
                headings += 1;
            } else {
                if gap {
                    flush(&mut paragraph, &mut html);
                }
                paragraph.push(escape(&line.text));
            }
            previous = Some(line);
        }
        flush(&mut paragraph, &mut html);
        html.push_str("</section>\n");
    }
    html.push_str("</body>\n</html>\n");
    let path = output::target(args, Some(&input), "output", "", "html");
    output::write(&path, html.as_bytes())?;
    Ok(Output::written(
        &[path],
        json!({ "pages": pages.len(), "headings": headings }),
    ))
}

fn markdown_item(text: &str) -> Option<String> {
    let trimmed = text.trim_start();
    for bullet in [
        "\u{2022} ",
        "\u{25aa} ",
        "\u{25cf} ",
        "\u{2013} ",
        "- ",
        "* ",
        "\u{2022}",
    ] {
        if let Some(rest) = trimmed.strip_prefix(bullet) {
            return Some(format!("- {}", rest.trim_start()));
        }
    }
    let digits: String = trimmed.chars().take_while(char::is_ascii_digit).collect();
    if !digits.is_empty() && digits.len() <= 3 {
        let rest = &trimmed[digits.len()..];
        if let Some(rest) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return Some(format!("{digits}. {}", rest.trim_start()));
        }
    }
    None
}

fn join_wrapped(paragraph: &[String]) -> String {
    let mut out = String::new();
    for line in paragraph {
        if out.is_empty() {
            out.push_str(line);
        } else if out.ends_with('-')
            && !out.ends_with(" -")
            && line.chars().next().is_some_and(char::is_lowercase)
        {
            out.pop();
            out.push_str(line);
        } else {
            out.push(' ');
            out.push_str(line);
        }
    }
    out
}

pub fn pages_to_markdown(pages: &[(u32, Vec<Line>)]) -> (String, usize) {
    let mut sizes: Vec<f64> = pages
        .iter()
        .flat_map(|(_, lines)| lines.iter().map(|line| line.size))
        .collect();
    sizes.sort_by(f64::total_cmp);
    let body = sizes.get(sizes.len() / 2).copied().unwrap_or(12.0).max(1.0);
    let mut blocks: Vec<String> = Vec::new();
    let mut headings = 0;
    for (_, lines) in pages {
        let mut paragraph: Vec<String> = Vec::new();
        let mut previous: Option<&Line> = None;
        let flush = |paragraph: &mut Vec<String>, blocks: &mut Vec<String>| {
            if !paragraph.is_empty() {
                blocks.push(join_wrapped(paragraph));
                paragraph.clear();
            }
        };
        for line in lines {
            let ratio = line.size / body;
            let short = line.text.chars().count() < 120;
            let gap =
                previous.is_some_and(|prev| line.y - prev.y > 1.75 * prev.size.max(line.size));
            if ratio >= 1.12 && short {
                flush(&mut paragraph, &mut blocks);
                let level = if ratio >= 1.8 {
                    1
                } else if ratio >= 1.35 {
                    2
                } else {
                    3
                };
                blocks.push(format!("{} {}", "#".repeat(level), line.text));
                headings += 1;
            } else if let Some(item) = markdown_item(&line.text) {
                flush(&mut paragraph, &mut blocks);
                blocks.push(item);
            } else {
                let continues_item = !gap
                    && paragraph.is_empty()
                    && previous.is_some_and(|prev| markdown_item(&prev.text).is_some());
                if continues_item {
                    if let Some(last) = blocks.last_mut() {
                        last.push(' ');
                        last.push_str(&line.text);
                        previous = Some(line);
                        continue;
                    }
                }
                if gap {
                    flush(&mut paragraph, &mut blocks);
                }
                paragraph.push(line.text.clone());
            }
            previous = Some(line);
        }
        flush(&mut paragraph, &mut blocks);
    }
    let mut markdown = String::new();
    let mut previous_item = false;
    for block in &blocks {
        let item = markdown_item(block).is_some() && !block.starts_with('#');
        if !markdown.is_empty() {
            markdown.push_str(if item && previous_item { "\n" } else { "\n\n" });
        }
        markdown.push_str(block);
        previous_item = item;
    }
    if !markdown.is_empty() {
        markdown.push('\n');
    }
    (markdown, headings)
}

pub fn to_markdown(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let pages = document_lines(&input, args.opt_str("password"), args.str("pages")?)?;
    let (markdown, headings) = pages_to_markdown(&pages);
    let empty = markdown.trim().is_empty();
    if let Some(path) = args.opt_path("output") {
        let path = if path.is_dir() {
            output::target(args, Some(&input), "output", "", "md")
        } else {
            path
        };
        output::write(&path, markdown.as_bytes())?;
        return Ok(Output::written(
            &[path],
            json!({ "pages": pages.len(), "headings": headings, "no_text_layer": empty }),
        ));
    }
    let mut data = json!({ "markdown": markdown, "pages": pages.len(), "headings": headings });
    if empty {
        data["note"] =
            json!("no extractable text found; the PDF may be scanned images without OCR");
    }
    Ok(Output::with(markdown, data))
}

pub fn compare(args: &Args) -> Result<Output> {
    let first = args.path("input")?;
    let second = args.path("second")?;
    let a = document_lines(&first, password(args), "all")?;
    let b = document_lines(&second, password(args), "all")?;
    let count = a.len().max(b.len());
    let mut report = Vec::new();
    let mut lines_out = Vec::new();
    let mut changed_pages = 0;
    for index in 0..count {
        let left = a
            .get(index)
            .map(|(_, l)| lines_to_text(l))
            .unwrap_or_default();
        let right = b
            .get(index)
            .map(|(_, l)| lines_to_text(l))
            .unwrap_or_default();
        let diff = TextDiff::from_lines(&left, &right);
        let mut added = 0;
        let mut removed = 0;
        for change in diff.iter_all_changes() {
            match change.tag() {
                ChangeTag::Insert => added += 1,
                ChangeTag::Delete => removed += 1,
                ChangeTag::Equal => {}
            }
        }
        let identical = added == 0 && removed == 0;
        if identical {
            report.push(json!({ "page": index + 1, "identical": true }));
        } else {
            changed_pages += 1;
            let unified = diff
                .unified_diff()
                .context_radius(1)
                .header(
                    &format!("{} p{}", file_name(&first), index + 1),
                    &format!("{} p{}", file_name(&second), index + 1),
                )
                .to_string();
            lines_out.push(unified.clone());
            report.push(json!({ "page": index + 1, "identical": false, "added_lines": added, "removed_lines": removed, "diff": unified }));
        }
    }
    let mut data = json!({
        "pages_first": a.len(),
        "pages_second": b.len(),
        "changed_pages": changed_pages,
        "identical_text": changed_pages == 0 && a.len() == b.len(),
        "pages": report,
    });
    let mut written = Vec::new();
    if args.bool("visual") {
        let visual = visual_diff(args, &first, &second, count)?;
        written = visual.1;
        data["visual"] = Value::Array(visual.0);
    }
    let mut text = format!(
        "{} page(s) vs {} page(s); text differs on {changed_pages} page(s)",
        a.len(),
        b.len()
    );
    if let Some(visual) = data["visual"].as_array() {
        let differing = visual
            .iter()
            .filter(|v| v["changed_percent"].as_f64().unwrap_or(0.0) > 0.0)
            .count();
        text.push_str(&format!("; pixels differ on {differing} page(s)"));
    }
    for diff in &lines_out {
        text.push('\n');
        text.push_str(diff);
    }
    if written.is_empty() {
        Ok(Output::with(text, data))
    } else {
        let mut output = Output::written(&written, data);
        output.text = format!("{text}\n{}", output.text);
        Ok(output)
    }
}

fn visual_diff(
    args: &Args,
    first: &Path,
    second: &Path,
    count: usize,
) -> Result<(Vec<Value>, Vec<std::path::PathBuf>)> {
    let a = open_pdf(first, password(args))?;
    let b = open_pdf(second, password(args))?;
    let renderer_a = Renderer::new();
    let renderer_b = Renderer::new();
    let scale = args.int("dpi")? as f64 / 72.0;
    let mut results = Vec::new();
    let mut images = Vec::new();
    for index in 0..count {
        let (Some(pa), Some(pb)) = (a.pages().get(index), b.pages().get(index)) else {
            results.push(json!({ "page": index + 1, "changed_percent": 100.0, "note": "page exists in only one file" }));
            continue;
        };
        let ia = renderer_a.page(pa, scale)?;
        let ib = renderer_b.page(pb, scale)?;
        let width = ia.width().max(ib.width());
        let height = ia.height().max(ib.height());
        let mut diff = image::RgbaImage::new(width, height);
        let mut changed = 0u64;
        for y in 0..height {
            for x in 0..width {
                let pa = ia
                    .get_pixel_checked(x, y)
                    .copied()
                    .unwrap_or(Rgba([255, 255, 255, 255]));
                let pb = ib
                    .get_pixel_checked(x, y)
                    .copied()
                    .unwrap_or(Rgba([255, 255, 255, 255]));
                let delta =
                    pa.0.iter()
                        .zip(pb.0.iter())
                        .take(3)
                        .map(|(p, q)| p.abs_diff(*q))
                        .max()
                        .unwrap_or(0);
                if delta > 12 {
                    changed += 1;
                    diff.put_pixel(x, y, Rgba([230, 30, 30, 255]));
                } else {
                    let gray =
                        ((u16::from(pa.0[0]) + u16::from(pa.0[1]) + u16::from(pa.0[2])) / 3) as u8;
                    let faded = 255 - (255 - gray) / 4;
                    diff.put_pixel(x, y, Rgba([faded, faded, faded, 255]));
                }
            }
        }
        let percent = changed as f64 * 100.0 / f64::from(width * height).max(1.0);
        results.push(
            json!({ "page": index + 1, "changed_percent": (percent * 1000.0).round() / 1000.0 }),
        );
        if changed > 0 {
            images.push((index + 1, diff));
        }
    }
    let mut paths = Vec::new();
    if args.opt_str("output").is_some() && !images.is_empty() {
        let suffixes: Vec<String> = images
            .iter()
            .map(|(page, _)| format!("diff-page-{page}"))
            .collect();
        let format = args.str("format")?;
        paths = multi_targets(args, first, &suffixes, super::render::format_ext(format))?;
        for ((_, image), path) in images.iter().zip(&paths) {
            output::write(path, &super::render::encode(image, format, 90)?)?;
        }
    }
    Ok((results, paths))
}
