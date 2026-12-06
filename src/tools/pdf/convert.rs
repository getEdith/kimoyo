use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use anyhow::{Context, Result};
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use roxmltree::{Document as Xml, Node};
use serde_json::json;

use super::common::{invalid, paper_size, save, unsupported};
use super::flow::{Align, Block, Setup, Span, typeset};
use crate::output::{self, Output};
use crate::spec::Args;

fn setup(args: &Args, title: Option<String>) -> Result<Setup> {
    let (short, long) = paper_size(args.str("page_size")?).context("unknown page size")?;
    let (width, height) = if args.bool("landscape") {
        (long, short)
    } else {
        (short, long)
    };
    Ok(Setup {
        width,
        height,
        margin: args.f64("margin")?,
        size: args.int("font_size")? as f32,
        mono: args.opt_str("font") == Some("mono"),
        page_numbers: args.bool("page_numbers"),
        title,
    })
}

fn finish(
    args: &Args,
    blocks: &[Block],
    setup: Setup,
    input: Option<&Path>,
    base: &str,
) -> Result<Output> {
    if blocks.is_empty() {
        return Err(invalid("there is no text to put in the PDF"));
    }
    let (mut doc, pages) = typeset(blocks, setup)?;
    let path = output::target(args, input, base, "", "pdf");
    save(&mut doc, &path)?;
    Ok(Output::written(&[path], json!({ "pages": pages })))
}

pub fn text_to_pdf(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let size = f64::from(args.int("font_size")? as i32);
    let mut blocks = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            blocks.push(Block::Gap(size * 1.4));
            continue;
        }
        let indent = line
            .chars()
            .take_while(|c| c.is_whitespace())
            .map(|c| if c == '\t' { 4 } else { 1 })
            .sum::<usize>();
        let spans = vec![Span::plain(format!(
            "{}{}",
            "\u{a0}".repeat(indent),
            line.trim_start()
        ))];
        blocks.push(Block::Line(spans));
    }
    let setup = setup(args, args.opt_str("title").map(str::to_owned))?;
    finish(args, &blocks, setup, None, "text")
}

#[derive(Default)]
struct Inline {
    bold: usize,
    italic: usize,
    strike: usize,
    links: Vec<String>,
}

impl Inline {
    fn span(&self, text: &str, mono: bool) -> Span {
        Span {
            text: text.to_owned(),
            bold: self.bold > 0,
            italic: self.italic > 0,
            mono,
            strike: self.strike > 0,
            link: self.links.last().cloned(),
        }
    }
}

pub fn markdown_blocks(markdown: &str) -> Vec<Block> {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_FOOTNOTES);
    let mut blocks = Vec::new();
    let mut spans: Vec<Span> = Vec::new();
    let mut inline = Inline::default();
    let mut lists: Vec<Option<u64>> = Vec::new();
    let mut marker: Option<String> = None;
    let mut quote = 0usize;
    let mut code: Option<String> = None;
    let mut table: Option<(Vec<Vec<Vec<Span>>>, bool)> = None;
    let mut row: Vec<Vec<Span>> = Vec::new();
    let mut heading: Option<u8> = None;
    let flush = |spans: &mut Vec<Span>,
                 blocks: &mut Vec<Block>,
                 lists: &[Option<u64>],
                 marker: &mut Option<String>,
                 quote: usize| {
        if spans.iter().all(|s| s.text.trim().is_empty()) {
            spans.clear();
            return;
        }
        let taken = std::mem::take(spans);
        if !lists.is_empty() {
            blocks.push(Block::Item(
                lists.len() - 1,
                marker.take().unwrap_or_default(),
                taken,
            ));
        } else if quote > 0 {
            blocks.push(Block::Quote(taken));
        } else {
            blocks.push(Block::Para(taken, Align::Left));
        }
    };
    for event in Parser::new_ext(markdown, options) {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                flush(&mut spans, &mut blocks, &lists, &mut marker, quote);
                heading = Some(match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    HeadingLevel::H3 => 3,
                    HeadingLevel::H4 => 4,
                    HeadingLevel::H5 => 5,
                    HeadingLevel::H6 => 6,
                });
            }
            Event::End(TagEnd::Heading(_)) => {
                blocks.push(Block::Heading(
                    heading.take().unwrap_or(1),
                    std::mem::take(&mut spans),
                ));
            }
            Event::End(TagEnd::Paragraph) => {
                if table.is_none() {
                    flush(&mut spans, &mut blocks, &lists, &mut marker, quote);
                }
            }
            Event::Start(Tag::BlockQuote(_)) => {
                flush(&mut spans, &mut blocks, &lists, &mut marker, quote);
                quote += 1;
            }
            Event::End(TagEnd::BlockQuote(_)) => {
                flush(&mut spans, &mut blocks, &lists, &mut marker, quote);
                quote = quote.saturating_sub(1);
            }
            Event::Start(Tag::CodeBlock(_)) => {
                flush(&mut spans, &mut blocks, &lists, &mut marker, quote);
                code = Some(String::new());
            }
            Event::End(TagEnd::CodeBlock) => {
                if let Some(text) = code.take() {
                    blocks.push(Block::Code(text));
                }
            }
            Event::Start(Tag::List(start)) => {
                flush(&mut spans, &mut blocks, &lists, &mut marker, quote);
                lists.push(start);
            }
            Event::End(TagEnd::List(_)) => {
                flush(&mut spans, &mut blocks, &lists, &mut marker, quote);
                lists.pop();
            }
            Event::Start(Tag::Item) => {
                flush(&mut spans, &mut blocks, &lists, &mut marker, quote);
                let depth = lists.len().saturating_sub(1);
                marker = Some(match lists.last_mut() {
                    Some(Some(number)) => {
                        let label = format!("{number}.");
                        *number += 1;
                        label
                    }
                    _ => {
                        if depth.is_multiple_of(2) {
                            "\u{2022}".to_owned()
                        } else {
                            "\u{2013}".to_owned()
                        }
                    }
                });
            }
            Event::End(TagEnd::Item) => flush(&mut spans, &mut blocks, &lists, &mut marker, quote),
            Event::Start(Tag::Table(_)) => {
                flush(&mut spans, &mut blocks, &lists, &mut marker, quote);
                table = Some((Vec::new(), true));
            }
            Event::End(TagEnd::Table) => {
                if let Some((rows, header)) = table.take() {
                    blocks.push(Block::Table(rows, header));
                }
            }
            Event::Start(Tag::TableHead | Tag::TableRow) => row.clear(),
            Event::End(TagEnd::TableHead | TagEnd::TableRow) => {
                if let Some((rows, _)) = table.as_mut() {
                    rows.push(std::mem::take(&mut row));
                }
            }
            Event::Start(Tag::TableCell) => spans.clear(),
            Event::End(TagEnd::TableCell) => row.push(std::mem::take(&mut spans)),
            Event::Start(Tag::Strong) => inline.bold += 1,
            Event::End(TagEnd::Strong) => inline.bold = inline.bold.saturating_sub(1),
            Event::Start(Tag::Emphasis) => inline.italic += 1,
            Event::End(TagEnd::Emphasis) => inline.italic = inline.italic.saturating_sub(1),
            Event::Start(Tag::Strikethrough) => inline.strike += 1,
            Event::End(TagEnd::Strikethrough) => inline.strike = inline.strike.saturating_sub(1),
            Event::Start(Tag::Link { dest_url, .. }) => inline.links.push(dest_url.to_string()),
            Event::End(TagEnd::Link) => drop(inline.links.pop()),
            Event::Start(Tag::Image { .. }) => spans.push(inline.span("[image: ", false)),
            Event::End(TagEnd::Image) => spans.push(inline.span("]", false)),
            Event::Text(text) => match code.as_mut() {
                Some(buffer) => buffer.push_str(&text),
                None => spans.push(inline.span(&text, false)),
            },
            Event::Code(text) => spans.push(inline.span(&text, true)),
            Event::SoftBreak => spans.push(inline.span(" ", false)),
            Event::HardBreak => spans.push(inline.span("\n", false)),
            Event::Rule => {
                flush(&mut spans, &mut blocks, &lists, &mut marker, quote);
                blocks.push(Block::Rule);
            }
            Event::TaskListMarker(done) => {
                spans.push(inline.span(if done { "[x] " } else { "[ ] " }, true));
            }
            Event::FootnoteReference(label) => {
                spans.push(inline.span(&format!("[{label}]"), false));
            }
            Event::Start(Tag::FootnoteDefinition(label)) => {
                flush(&mut spans, &mut blocks, &lists, &mut marker, quote);
                spans.push(inline.span(&format!("[{label}] "), false));
            }
            _ => {}
        }
    }
    flush(&mut spans, &mut blocks, &lists, &mut marker, quote);
    blocks
}

pub fn markdown_to_pdf(args: &Args) -> Result<Output> {
    let blocks = markdown_blocks(args.str("text")?);
    let title = blocks.iter().find_map(|block| match block {
        Block::Heading(_, spans) => Some(spans.iter().map(|s| s.text.as_str()).collect::<String>()),
        _ => None,
    });
    let setup = setup(args, args.opt_str("title").map(str::to_owned).or(title))?;
    finish(args, &blocks, setup, None, "markdown")
}

pub fn html_to_pdf(args: &Args) -> Result<Output> {
    let markdown = htmd::HtmlToMarkdown::builder()
        .skip_tags(vec!["script", "style", "noscript", "template", "head"])
        .build()
        .convert(args.str("text")?)
        .context("failed to convert the HTML")?;
    let blocks = markdown_blocks(&markdown);
    let title = html_title(args.str("text")?).or_else(|| {
        blocks.iter().find_map(|block| match block {
            Block::Heading(_, spans) => {
                Some(spans.iter().map(|s| s.text.as_str()).collect::<String>())
            }
            _ => None,
        })
    });
    let setup = setup(args, args.opt_str("title").map(str::to_owned).or(title))?;
    finish(args, &blocks, setup, None, "page")
}

fn html_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<title")?;
    let open_end = lower[start..].find('>')? + start + 1;
    let close = lower[open_end..].find("</title")? + open_end;
    let title = html
        .get(open_end..close)?
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let title = title
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");
    (!title.is_empty()).then_some(title)
}

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";

struct Package {
    archive: zip::ZipArchive<File>,
    label: String,
}

impl Package {
    fn open(path: &Path) -> Result<Self> {
        let file =
            File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
        let archive = zip::ZipArchive::new(file).map_err(|_| {
            unsupported(format!(
                "{} is not an Office document (not a zip archive)",
                path.display()
            ))
        })?;
        Ok(Self {
            archive,
            label: path.display().to_string(),
        })
    }

    fn read(&mut self, name: &str) -> Result<Option<String>> {
        let Ok(mut entry) = self.archive.by_name(name) else {
            return Ok(None);
        };
        if entry.size() > 200 * 1024 * 1024 {
            return Err(unsupported(format!(
                "{name} inside {} is too large",
                self.label
            )));
        }
        let mut text = String::new();
        entry
            .read_to_string(&mut text)
            .with_context(|| format!("failed to read {name} from {}", self.label))?;
        Ok(Some(text))
    }

    fn require(&mut self, name: &str, kind: &str) -> Result<String> {
        self.read(name)?.ok_or_else(|| {
            unsupported(format!(
                "{} is not a {kind} file ({name} is missing)",
                self.label
            ))
        })
    }
}

fn parse_xml<'a>(text: &'a str, label: &str) -> Result<Xml<'a>> {
    Xml::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            allow_dtd: false,
            ..Default::default()
        },
    )
    .map_err(|error| unsupported(format!("{label} has broken XML: {error}")))
}

fn rels(text: Option<String>) -> HashMap<String, String> {
    let Some(text) = text else {
        return HashMap::new();
    };
    let Ok(xml) = Xml::parse(&text) else {
        return HashMap::new();
    };
    xml.descendants()
        .filter(|n| n.tag_name().name() == "Relationship")
        .filter_map(|n| {
            Some((
                n.attribute("Id")?.to_owned(),
                n.attribute("Target")?.to_owned(),
            ))
        })
        .collect()
}

fn child<'a, 'b>(node: Node<'a, 'b>, name: &str) -> Option<Node<'a, 'b>> {
    node.children()
        .find(|c| c.is_element() && c.tag_name().name() == name)
}

fn flag_on(node: Option<Node<'_, '_>>) -> bool {
    node.is_some_and(|n| {
        !matches!(
            n.attribute((W, "val")),
            Some("0" | "false" | "off" | "none")
        )
    })
}

#[derive(Default)]
struct RunState {
    page_break: bool,
    size: u32,
}

fn word_runs(
    node: Node<'_, '_>,
    links: &HashMap<String, String>,
    link: Option<&str>,
    out: &mut Vec<Span>,
    state: &mut RunState,
) {
    for item in node.children().filter(Node::is_element) {
        match item.tag_name().name() {
            "r" => {
                let props = child(item, "rPr");
                let bold = flag_on(props.and_then(|p| child(p, "b")));
                let italic = flag_on(props.and_then(|p| child(p, "i")));
                let strike = flag_on(props.and_then(|p| child(p, "strike")));
                if let Some(size) = props
                    .and_then(|p| child(p, "sz"))
                    .and_then(|s| s.attribute((W, "val")))
                    .and_then(|v| v.parse::<u32>().ok())
                {
                    state.size = state.size.max(size);
                }
                let mut text = String::new();
                for part in item.children().filter(Node::is_element) {
                    match part.tag_name().name() {
                        "t" => text.push_str(part.text().unwrap_or_default()),
                        "tab" => text.push_str("    "),
                        "br" | "cr" => {
                            if part.attribute((W, "type")) == Some("page") {
                                state.page_break = true;
                            } else {
                                text.push('\n');
                            }
                        }
                        "noBreakHyphen" => text.push('-'),
                        _ => {}
                    }
                }
                if !text.is_empty() {
                    out.push(Span {
                        text,
                        bold,
                        italic,
                        strike,
                        mono: false,
                        link: link.map(str::to_owned),
                    });
                }
            }
            "hyperlink" => {
                let target = item
                    .attribute((R, "id"))
                    .and_then(|id| links.get(id))
                    .map(String::as_str)
                    .or(link);
                word_runs(item, links, target, out, state);
            }
            "del" | "pPr" | "rPr" | "commentRangeStart" | "commentRangeEnd" | "bookmarkStart"
            | "bookmarkEnd" => {}
            _ => word_runs(item, links, link, out, state),
        }
    }
}

struct Numbering {
    nums: HashMap<String, String>,
    levels: HashMap<(String, u32), (String, String, u32)>,
    counters: HashMap<String, Vec<u32>>,
}

impl Numbering {
    fn parse(text: Option<String>) -> Self {
        let mut numbering = Self {
            nums: HashMap::new(),
            levels: HashMap::new(),
            counters: HashMap::new(),
        };
        let Some(text) = text else {
            return numbering;
        };
        let Ok(xml) = Xml::parse(&text) else {
            return numbering;
        };
        for node in xml.descendants().filter(Node::is_element) {
            match node.tag_name().name() {
                "num" => {
                    if let (Some(id), Some(abs)) = (
                        node.attribute((W, "numId")),
                        child(node, "abstractNumId").and_then(|a| a.attribute((W, "val"))),
                    ) {
                        drop(numbering.nums.insert(id.to_owned(), abs.to_owned()));
                    }
                }
                "abstractNum" => {
                    let Some(abs) = node.attribute((W, "abstractNumId")) else {
                        continue;
                    };
                    for level in node.children().filter(|c| c.tag_name().name() == "lvl") {
                        let ilvl = level
                            .attribute((W, "ilvl"))
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(0);
                        let format = child(level, "numFmt")
                            .and_then(|f| f.attribute((W, "val")))
                            .unwrap_or("decimal");
                        let text = child(level, "lvlText")
                            .and_then(|f| f.attribute((W, "val")))
                            .unwrap_or("%1.");
                        let start = child(level, "start")
                            .and_then(|f| f.attribute((W, "val")))
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(1);
                        drop(numbering.levels.insert(
                            (abs.to_owned(), ilvl),
                            (format.to_owned(), text.to_owned(), start),
                        ));
                    }
                }
                _ => {}
            }
        }
        numbering
    }

    fn marker(&mut self, num: &str, ilvl: u32) -> String {
        let abs = self.nums.get(num).cloned().unwrap_or_default();
        let level = |l: u32| {
            self.levels
                .get(&(abs.clone(), l))
                .cloned()
                .unwrap_or_else(|| ("bullet".to_owned(), "\u{2022}".to_owned(), 1))
        };
        let (format, template, _) = level(ilvl);
        let starts: Vec<u32> = (0..9).map(|l| level(l).2).collect();
        let counters = self
            .counters
            .entry(num.to_owned())
            .or_insert_with(|| starts.iter().map(|s| s.saturating_sub(1)).collect());
        if let Some(value) = counters.get_mut(ilvl as usize) {
            *value += 1;
        }
        for (deeper, slot) in counters.iter_mut().enumerate().skip(ilvl as usize + 1) {
            *slot = starts.get(deeper).copied().unwrap_or(1).saturating_sub(1);
        }
        if format == "bullet" || format == "none" {
            return if ilvl.is_multiple_of(2) {
                "\u{2022}".to_owned()
            } else {
                "\u{2013}".to_owned()
            };
        }
        let snapshot = counters.clone();
        let mut text = template;
        for l in 0..9u32 {
            let value = snapshot.get(l as usize).copied().unwrap_or(1).max(1);
            let fmt = level(l).0;
            text = text.replace(&format!("%{}", l + 1), &format_number(value, &fmt));
        }
        text
    }
}

fn format_number(value: u32, format: &str) -> String {
    let letters = |upper: bool| {
        let mut n = value;
        let mut out = Vec::new();
        while n > 0 {
            n -= 1;
            out.push(char::from(if upper { b'A' } else { b'a' } + (n % 26) as u8));
            n /= 26;
        }
        out.iter().rev().collect::<String>()
    };
    let roman = |upper: bool| {
        let table = [
            (1000, "m"),
            (900, "cm"),
            (500, "d"),
            (400, "cd"),
            (100, "c"),
            (90, "xc"),
            (50, "l"),
            (40, "xl"),
            (10, "x"),
            (9, "ix"),
            (5, "v"),
            (4, "iv"),
            (1, "i"),
        ];
        let mut n = value;
        let mut out = String::new();
        for (amount, digits) in table {
            while n >= amount {
                out.push_str(digits);
                n -= amount;
            }
        }
        if upper { out.to_uppercase() } else { out }
    };
    match format {
        "lowerLetter" => letters(false),
        "upperLetter" => letters(true),
        "lowerRoman" => roman(false),
        "upperRoman" => roman(true),
        _ => value.to_string(),
    }
}

fn heading_level(style: &str) -> Option<u8> {
    let lower = style.to_lowercase();
    if lower == "title" {
        return Some(1);
    }
    if lower == "subtitle" {
        return Some(3);
    }
    let rest = lower.strip_prefix("heading")?.trim();
    rest.parse::<u8>().ok().map(|level| level.clamp(1, 6))
}

pub fn docx_blocks(path: &Path) -> Result<Vec<Block>> {
    let mut package = Package::open(path)?;
    let document = package.require("word/document.xml", "Word (.docx)")?;
    let links = rels(package.read("word/_rels/document.xml.rels")?);
    let mut numbering = Numbering::parse(package.read("word/numbering.xml")?);
    let styles: HashMap<String, String> = package
        .read("word/styles.xml")?
        .and_then(|text| {
            let xml = Xml::parse(&text).ok()?;
            Some(
                xml.descendants()
                    .filter(|n| n.tag_name().name() == "style")
                    .filter_map(|n| {
                        Some((
                            n.attribute((W, "styleId"))?.to_owned(),
                            child(n, "name")
                                .and_then(|c| c.attribute((W, "val")))
                                .unwrap_or_default()
                                .to_owned(),
                        ))
                    })
                    .collect(),
            )
        })
        .unwrap_or_default();
    let xml = parse_xml(&document, &package.label)?;
    let body = xml
        .descendants()
        .find(|n| n.tag_name().name() == "body" && n.tag_name().namespace() == Some(W))
        .ok_or_else(|| unsupported(format!("{} has no document body", package.label)))?;
    let mut blocks = Vec::new();
    let mut stack: Vec<Node<'_, '_>> = body.children().filter(Node::is_element).collect();
    stack.reverse();
    while let Some(node) = stack.pop() {
        match node.tag_name().name() {
            "p" => {
                let mut spans = Vec::new();
                let mut state = RunState::default();
                word_runs(node, &links, None, &mut spans, &mut state);
                let page_break = state.page_break;
                let props = child(node, "pPr");
                if page_break || props.and_then(|p| child(p, "pageBreakBefore")).is_some() {
                    blocks.push(Block::Break);
                }
                let style = props
                    .and_then(|p| child(p, "pStyle"))
                    .and_then(|s| s.attribute((W, "val")))
                    .map(|id| styles.get(id).cloned().unwrap_or_else(|| id.to_owned()))
                    .unwrap_or_default();
                let align = match props
                    .and_then(|p| child(p, "jc"))
                    .and_then(|j| j.attribute((W, "val")))
                {
                    Some("center") => Align::Center,
                    Some("right" | "end") => Align::Right,
                    _ => Align::Left,
                };
                let list = props.and_then(|p| child(p, "numPr")).and_then(|n| {
                    let id = child(n, "numId")?.attribute((W, "val"))?.to_owned();
                    let level = child(n, "ilvl")
                        .and_then(|l| l.attribute((W, "val")))
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0);
                    (id != "0").then_some((id, level))
                });
                if spans.iter().all(|s| s.text.trim().is_empty()) {
                    if !blocks.is_empty() && !page_break {
                        blocks.push(Block::Gap(6.0));
                    }
                    continue;
                }
                let length: usize = spans.iter().map(|s| s.text.chars().count()).sum();
                let bold = spans
                    .iter()
                    .filter(|s| !s.text.trim().is_empty())
                    .all(|s| s.bold);
                let sized = match state.size {
                    40.. if length < 150 => Some(1),
                    32.. if length < 150 => Some(2),
                    28.. if length < 150 && bold => Some(3),
                    _ => None,
                };
                if let Some(level) =
                    heading_level(&style).or(if list.is_none() { sized } else { None })
                {
                    blocks.push(Block::Heading(level, spans));
                } else if let Some((id, level)) = list {
                    let marker = numbering.marker(&id, level);
                    blocks.push(Block::Item(level as usize, marker, spans));
                } else {
                    blocks.push(Block::Para(spans, align));
                }
            }
            "tbl" => {
                let mut rows = Vec::new();
                for tr in node.children().filter(|c| c.tag_name().name() == "tr") {
                    let mut cells = Vec::new();
                    for tc in tr.children().filter(|c| c.tag_name().name() == "tc") {
                        let mut spans: Vec<Span> = Vec::new();
                        for p in tc.descendants().filter(|c| {
                            c.tag_name().name() == "p" && c.tag_name().namespace() == Some(W)
                        }) {
                            if !spans.is_empty() {
                                spans.push(Span::plain("\n"));
                            }
                            let mut ignored = RunState::default();
                            word_runs(p, &links, None, &mut spans, &mut ignored);
                        }
                        cells.push(spans);
                    }
                    rows.push(cells);
                }
                if !rows.is_empty() {
                    blocks.push(Block::Table(rows, false));
                }
            }
            "sdt" | "sdtContent" | "customXml" => {
                let mut children: Vec<Node<'_, '_>> =
                    node.children().filter(Node::is_element).collect();
                children.reverse();
                stack.extend(children);
            }
            _ => {}
        }
    }
    while matches!(blocks.last(), Some(Block::Gap(_) | Block::Break)) {
        drop(blocks.pop());
    }
    Ok(blocks)
}

pub fn docx_to_pdf(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let blocks = docx_blocks(&input)?;
    let title = input.file_stem().map(|s| s.to_string_lossy().into_owned());
    let setup = setup(args, title)?;
    finish(args, &blocks, setup, Some(&input), "document")
}

fn slide_paragraphs(body: Node<'_, '_>) -> Vec<(u32, Vec<Span>)> {
    body.children()
        .filter(|n| n.tag_name().name() == "p" && n.tag_name().namespace() == Some(A))
        .map(|p| {
            let level = child(p, "pPr")
                .and_then(|pp| pp.attribute("lvl"))
                .and_then(|l| l.parse().ok())
                .unwrap_or(0);
            let mut spans = Vec::new();
            for part in p.children().filter(Node::is_element) {
                match part.tag_name().name() {
                    "r" | "fld" => {
                        let props = child(part, "rPr");
                        let on = |key: &str| {
                            props
                                .and_then(|p| p.attribute(key))
                                .is_some_and(|v| v == "1" || v == "true")
                        };
                        let text: String = part
                            .children()
                            .filter(|t| t.tag_name().name() == "t")
                            .filter_map(|t| t.text())
                            .collect();
                        if !text.is_empty() {
                            spans.push(Span {
                                text,
                                bold: on("b"),
                                italic: on("i"),
                                ..Span::default()
                            });
                        }
                    }
                    "br" => spans.push(Span::plain("\n")),
                    _ => {}
                }
            }
            (level, spans)
        })
        .collect()
}

fn offset(node: Node<'_, '_>) -> (i64, i64) {
    node.descendants()
        .find(|n| n.tag_name().name() == "off")
        .map_or((0, 0), |off| {
            (
                off.attribute("y").and_then(|v| v.parse().ok()).unwrap_or(0),
                off.attribute("x").and_then(|v| v.parse().ok()).unwrap_or(0),
            )
        })
}

fn slide_blocks(xml: &Xml<'_>) -> Vec<Block> {
    let mut shapes: Vec<((i64, i64), Node<'_, '_>)> = xml
        .descendants()
        .filter(|n| {
            n.tag_name().namespace() == Some(P)
                && matches!(n.tag_name().name(), "sp" | "graphicFrame")
        })
        .map(|n| (offset(n), n))
        .collect();
    let kind = |n: Node<'_, '_>| {
        n.descendants()
            .find(|d| d.tag_name().name() == "ph")
            .map(|ph| ph.attribute("type").unwrap_or("body").to_owned())
    };
    shapes.sort_by_key(|(position, n)| {
        let title = matches!(kind(*n).as_deref(), Some("title" | "ctrTitle"));
        (!title, *position)
    });
    let mut blocks = Vec::new();
    for (_, shape) in shapes {
        if shape.tag_name().name() == "graphicFrame" {
            let Some(table) = shape
                .descendants()
                .find(|d| d.tag_name().name() == "tbl" && d.tag_name().namespace() == Some(A))
            else {
                continue;
            };
            let rows: Vec<Vec<Vec<Span>>> = table
                .children()
                .filter(|r| r.tag_name().name() == "tr")
                .map(|tr| {
                    tr.children()
                        .filter(|c| c.tag_name().name() == "tc")
                        .map(|tc| {
                            let mut spans = Vec::new();
                            if let Some(body) = child(tc, "txBody") {
                                for (_, mut line) in slide_paragraphs(body) {
                                    if !spans.is_empty() {
                                        spans.push(Span::plain("\n"));
                                    }
                                    spans.append(&mut line);
                                }
                            }
                            spans
                        })
                        .collect()
                })
                .collect();
            if !rows.is_empty() {
                blocks.push(Block::Table(rows, true));
            }
            continue;
        }
        let Some(body) = child(shape, "txBody") else {
            continue;
        };
        let paragraphs: Vec<(u32, Vec<Span>)> = slide_paragraphs(body)
            .into_iter()
            .filter(|(_, spans)| spans.iter().any(|s| !s.text.trim().is_empty()))
            .collect();
        if paragraphs.is_empty() {
            continue;
        }
        match kind(shape).as_deref() {
            Some("title" | "ctrTitle") => {
                let mut spans = Vec::new();
                for (_, mut line) in paragraphs {
                    if !spans.is_empty() {
                        spans.push(Span::plain(" "));
                    }
                    spans.append(&mut line);
                }
                blocks.push(Block::Heading(1, spans));
            }
            Some("subTitle") => {
                for (_, spans) in paragraphs {
                    blocks.push(Block::Heading(3, spans));
                }
            }
            Some("body" | "obj") if paragraphs.len() > 1 => {
                for (level, spans) in paragraphs {
                    let marker = if level % 2 == 0 {
                        "\u{2022}"
                    } else {
                        "\u{2013}"
                    };
                    blocks.push(Block::Item(level as usize, marker.to_owned(), spans));
                }
            }
            _ => {
                for (_, spans) in paragraphs {
                    blocks.push(Block::Para(spans, Align::Left));
                }
            }
        }
    }
    blocks
}

pub fn pptx_to_pdf(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mut package = Package::open(&input)?;
    let presentation = package.require("ppt/presentation.xml", "PowerPoint (.pptx)")?;
    let links = rels(package.read("ppt/_rels/presentation.xml.rels")?);
    let xml = parse_xml(&presentation, &package.label)?;
    let size = xml.descendants().find(|n| n.tag_name().name() == "sldSz");
    let emu = |key: &str, fallback: f64| {
        size.and_then(|s| s.attribute(key))
            .and_then(|v| v.parse::<f64>().ok())
            .map_or(fallback, |v| v / 12_700.0)
    };
    let (width, height) = (emu("cx", 720.0), emu("cy", 405.0));
    let targets: Vec<String> = xml
        .descendants()
        .filter(|n| n.tag_name().name() == "sldId")
        .filter_map(|n| n.attribute((R, "id")))
        .filter_map(|id| links.get(id))
        .map(|target| {
            format!(
                "ppt/{}",
                target
                    .trim_start_matches("../")
                    .trim_start_matches('/')
                    .trim_start_matches("ppt/")
            )
        })
        .collect();
    if targets.is_empty() {
        return Err(unsupported(format!("{} has no slides", package.label)));
    }
    let mut blocks = Vec::new();
    for (index, target) in targets.iter().enumerate() {
        let Some(text) = package.read(target)? else {
            continue;
        };
        let slide = parse_xml(&text, target)?;
        if index > 0 {
            blocks.push(Block::Break);
        }
        let mut content = slide_blocks(&slide);
        if content.is_empty() {
            content.push(Block::Para(
                vec![Span::plain(format!("Slide {}", index + 1))],
                Align::Center,
            ));
        }
        blocks.extend(content);
    }
    let setup = Setup {
        width,
        height,
        margin: (width.min(height) * 0.07).max(18.0),
        size: args.int("font_size")? as f32,
        mono: false,
        page_numbers: true,
        title: input.file_stem().map(|s| s.to_string_lossy().into_owned()),
    };
    let (mut doc, pages) = typeset(&blocks, setup)?;
    let path = output::target(args, Some(&input), "slides", "", "pdf");
    save(&mut doc, &path)?;
    Ok(Output::written(
        &[path],
        json!({ "pages": pages, "slides": targets.len() }),
    ))
}
