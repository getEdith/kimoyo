use std::io::{self, IsTerminal as _};

use anyhow::Result;
use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Parser, Tag, TagEnd};
use serde_json::json;
use unicode_width::{UnicodeWidthChar as _, UnicodeWidthStr as _};

use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, int, text};
use crate::tools::design::code::{self, Kind};
use crate::tools::text::markdown_options;
use crate::{aliases, examples, params};

const DEFAULT_WIDTH: usize = 100;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "markdown-view",
            Category::Text,
            "Render Markdown for the terminal: styled headings, lists, quotes, tables, links and highlighted code blocks",
            params![
                text("text", "Markdown to show").pos(),
                int("width", "Wrap at this many columns; defaults to the terminal width, at most 100", 20, 400).optional(),
                choice("color", "Colors and styles: auto uses them only when printing to a terminal", &["auto", "always", "never"]).default("auto"),
            ],
            markdown_view,
        )
        .aliases(aliases![
            alias("markdown-editor", "Preview Markdown, rendered in the terminal"),
            alias("markdown-viewer", "Read Markdown files in the terminal"),
        ])
        .examples(examples![
            example("Render a file", r##"{"text_file":"{md}"}"##).expect("Release notes"),
            example(
                "Plain text at 60 columns",
                r##"{"text":"# Plan\n\n- **Ship** it\n- [x] Test\n\n| Step | Owner |\n| --- | :-: |\n| Build | Ada |","width":60,"color":"never"}"##
            )
            .expect("\u{2502} Build \u{2502}"),
        ]),
    ]
}

#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Style {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    link: bool,
    dim: bool,
    heading: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Piece {
    text: String,
    style: Style,
    url: Option<String>,
}

type Line = Vec<Piece>;

enum Token {
    Space(Piece),
    Word(Vec<Piece>),
    Break,
}

enum Frame {
    Quote,
    Item {
        marker: String,
        width: usize,
        fresh: bool,
    },
}

#[derive(Default)]
struct Table {
    alignments: Vec<Alignment>,
    rows: Vec<Vec<Line>>,
}

struct Writer {
    width: usize,
    color: bool,
    out: Vec<String>,
    frames: Vec<Frame>,
    lists: Vec<Option<u64>>,
    inline: Vec<Piece>,
    style: Style,
    links: Vec<(String, usize)>,
    code: Option<(String, String)>,
    html: bool,
    table: Option<Table>,
    need_gap: bool,
    headings: Vec<String>,
    found_links: Vec<String>,
}

fn sgr(style: Style) -> String {
    let mut codes: Vec<&str> = Vec::new();
    match style.heading {
        1 => codes.extend(["1", "38;5;213"]),
        2 => codes.extend(["1", "38;5;81"]),
        3 => codes.extend(["1", "38;5;221"]),
        4..=6 => codes.push("1"),
        _ => {}
    }
    if style.bold {
        codes.push("1");
    }
    if style.dim {
        codes.push("2");
    }
    if style.italic {
        codes.push("3");
    }
    if style.link {
        codes.extend(["4", "38;5;75"]);
    }
    if style.strike {
        codes.push("9");
    }
    if style.code {
        codes.extend(["38;5;215", "48;5;236"]);
    }
    if codes.is_empty() {
        String::new()
    } else {
        format!("\x1b[{}m", codes.join(";"))
    }
}

fn paint(text: &str, style: Style, url: Option<&str>, color: bool) -> String {
    if !color {
        return text.to_owned();
    }
    let codes = sgr(style);
    let body = if codes.is_empty() {
        text.to_owned()
    } else {
        format!("{codes}{text}\x1b[0m")
    };
    match url {
        Some(url) => format!("\x1b]8;;{url}\x1b\\{body}\x1b]8;;\x1b\\"),
        None => body,
    }
}

fn render_line(line: &[Piece], color: bool) -> String {
    let mut out = String::new();
    let mut index = 0;
    while index < line.len() {
        let first = &line[index];
        let mut text = first.text.clone();
        let mut next = index + 1;
        while next < line.len() && line[next].style == first.style && line[next].url == first.url {
            text.push_str(&line[next].text);
            next += 1;
        }
        out.push_str(&paint(&text, first.style, first.url.as_deref(), color));
        index = next;
    }
    out
}

fn line_width(line: &[Piece]) -> usize {
    line.iter().map(|piece| piece.text.width()).sum()
}

fn plain(pieces: &[Piece]) -> String {
    pieces.iter().map(|piece| piece.text.as_str()).collect()
}

fn tokens(pieces: &[Piece]) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut word: Vec<Piece> = Vec::new();
    for piece in pieces {
        let mut current = String::new();
        for c in piece.text.chars() {
            if c == '\n' || c.is_whitespace() {
                if !current.is_empty() {
                    word.push(Piece {
                        text: std::mem::take(&mut current),
                        ..piece.clone()
                    });
                }
                if !word.is_empty() {
                    tokens.push(Token::Word(std::mem::take(&mut word)));
                }
                tokens.push(if c == '\n' {
                    Token::Break
                } else {
                    Token::Space(Piece {
                        text: " ".to_owned(),
                        ..piece.clone()
                    })
                });
            } else {
                current.push(c);
            }
        }
        if !current.is_empty() {
            word.push(Piece {
                text: current,
                ..piece.clone()
            });
        }
    }
    if !word.is_empty() {
        tokens.push(Token::Word(word));
    }
    tokens
}

fn split_word(word: Vec<Piece>, width: usize) -> Vec<Vec<Piece>> {
    let mut chunks = Vec::new();
    let mut chunk: Vec<Piece> = Vec::new();
    let mut used = 0;
    for piece in word {
        let mut text = String::new();
        for c in piece.text.chars() {
            let w = c.width().unwrap_or(0);
            if used + w > width && used > 0 {
                if !text.is_empty() {
                    chunk.push(Piece {
                        text: std::mem::take(&mut text),
                        ..piece.clone()
                    });
                }
                chunks.push(std::mem::take(&mut chunk));
                used = 0;
            }
            text.push(c);
            used += w;
        }
        if !text.is_empty() {
            chunk.push(Piece { text, ..piece });
        }
    }
    if !chunk.is_empty() {
        chunks.push(chunk);
    }
    chunks
}

fn wrap(pieces: &[Piece], width: usize) -> Vec<Line> {
    let width = width.max(1);
    let mut lines = Vec::new();
    let mut line: Line = Vec::new();
    let mut used = 0;
    let mut space: Option<Piece> = None;
    for token in tokens(pieces) {
        match token {
            Token::Break => {
                lines.push(std::mem::take(&mut line));
                used = 0;
                space = None;
            }
            Token::Space(piece) => {
                if used > 0 {
                    space = Some(piece);
                }
            }
            Token::Word(word) => {
                let w = line_width(&word);
                let gap = usize::from(space.is_some());
                if used > 0 && used + gap + w > width {
                    lines.push(std::mem::take(&mut line));
                    used = 0;
                    space = None;
                }
                if let Some(piece) = space.take() {
                    if used > 0 {
                        line.push(piece);
                        used += 1;
                    }
                }
                if w > width {
                    let mut chunks = split_word(word, width);
                    let last = chunks.pop().unwrap_or_default();
                    for chunk in chunks {
                        line.extend(chunk);
                        lines.push(std::mem::take(&mut line));
                    }
                    used = line_width(&last);
                    line.extend(last);
                } else {
                    used += w;
                    line.extend(word);
                }
            }
        }
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    lines
}

fn language_for(info: &str, body: &str) -> &'static str {
    match info.to_ascii_lowercase().as_str() {
        "rust" | "rs" => "rust",
        "javascript" | "js" | "jsx" | "mjs" | "cjs" | "node" => "javascript",
        "typescript" | "ts" | "tsx" => "typescript",
        "python" | "py" | "python3" => "python",
        "go" | "golang" => "go",
        "c" | "h" => "c",
        "cpp" | "c++" | "cc" | "hpp" | "cxx" => "cpp",
        "java" => "java",
        "kotlin" | "kt" | "kts" => "kotlin",
        "swift" => "swift",
        "ruby" | "rb" => "ruby",
        "php" => "php",
        "shell" | "sh" | "bash" | "zsh" | "fish" | "console" | "shellsession" => "shell",
        "sql" => "sql",
        "json" | "jsonc" | "json5" => "json",
        "yaml" | "yml" => "yaml",
        "toml" => "toml",
        "html" | "xml" | "svg" | "htm" => "html",
        "css" | "scss" | "less" => "css",
        "" => code::detect(body),
        _ => "plain",
    }
}

const fn token_style(kind: Kind) -> &'static str {
    match kind {
        Kind::Plain => "",
        Kind::Comment => "\x1b[3;38;5;245m",
        Kind::Keyword => "\x1b[38;5;176m",
        Kind::Str => "\x1b[38;5;114m",
        Kind::Number => "\x1b[38;5;215m",
        Kind::Function => "\x1b[38;5;75m",
        Kind::Type => "\x1b[38;5;222m",
    }
}

impl Writer {
    fn new(width: usize, color: bool) -> Self {
        Self {
            width,
            color,
            out: Vec::new(),
            frames: Vec::new(),
            lists: Vec::new(),
            inline: Vec::new(),
            style: Style::default(),
            links: Vec::new(),
            code: None,
            html: false,
            table: None,
            need_gap: false,
            headings: Vec::new(),
            found_links: Vec::new(),
        }
    }

    fn dim(&self, text: &str) -> String {
        paint(
            text,
            Style {
                dim: true,
                ..Style::default()
            },
            None,
            self.color,
        )
    }

    fn prefix_width(&self) -> usize {
        self.frames
            .iter()
            .map(|frame| match frame {
                Frame::Quote => 2,
                Frame::Item { width, .. } => *width,
            })
            .sum()
    }

    fn available(&self) -> usize {
        self.width.saturating_sub(self.prefix_width()).max(10)
    }

    fn prefix(&mut self) -> String {
        let color = self.color;
        let mut out = String::new();
        for frame in &mut self.frames {
            match frame {
                Frame::Quote => out.push_str(&paint(
                    "\u{2502} ",
                    Style {
                        dim: true,
                        ..Style::default()
                    },
                    None,
                    color,
                )),
                Frame::Item {
                    marker,
                    width,
                    fresh,
                } => {
                    if *fresh {
                        let pad = width.saturating_sub(marker.width());
                        out.push_str(&paint(
                            marker,
                            Style {
                                bold: true,
                                ..Style::default()
                            },
                            None,
                            color,
                        ));
                        out.push_str(&" ".repeat(pad));
                        *fresh = false;
                    } else {
                        out.push_str(&" ".repeat(*width));
                    }
                }
            }
        }
        out
    }

    fn push(&mut self, body: &str) {
        let prefix = self.prefix();
        self.out
            .push(format!("{prefix}{body}").trim_end().to_owned());
    }

    fn gap(&mut self) {
        if self.need_gap && !self.out.is_empty() {
            let bars: String = self
                .frames
                .iter()
                .map(|frame| match frame {
                    Frame::Quote => self.dim("\u{2502}"),
                    Frame::Item { width, .. } => " ".repeat(*width),
                })
                .collect();
            self.out.push(bars.trim_end().to_owned());
        }
        self.need_gap = false;
    }

    fn text(&mut self, text: &str, style: Style) {
        let url = if style.link {
            self.links.last().map(|(url, _)| url.clone())
        } else {
            None
        };
        self.inline.push(Piece {
            text: text.to_owned(),
            style,
            url,
        });
    }

    fn flush(&mut self) {
        if self.inline.iter().all(|piece| piece.text.trim().is_empty()) {
            self.inline.clear();
            return;
        }
        let pieces = std::mem::take(&mut self.inline);
        let lines = wrap(&pieces, self.available());
        for line in lines {
            let body = render_line(&line, self.color);
            self.push(&body);
        }
    }

    fn start_block(&mut self) {
        self.flush();
        self.gap();
    }

    fn end_block(&mut self) {
        self.flush();
        self.need_gap = true;
    }

    fn heading_end(&mut self, level: u8) {
        let title = plain(&self.inline).trim().to_owned();
        let pieces = std::mem::take(&mut self.inline);
        let lines = wrap(&pieces, self.available());
        let widest = lines.iter().map(|line| line_width(line)).max().unwrap_or(0);
        let plain_marker = !self.color && level >= 3;
        for line in lines {
            let mut body = render_line(&line, self.color);
            if plain_marker {
                body = format!("{} {body}", "#".repeat(level as usize));
            }
            self.push(&body);
        }
        let rule = match (level, self.color) {
            (1, true) => Some("\u{2501}"),
            (2, true) => Some("\u{2500}"),
            (1, false) => Some("="),
            (2, false) => Some("-"),
            _ => None,
        };
        if let Some(rule) = rule {
            let line = rule.repeat(widest.max(1));
            let body = if self.color {
                paint(
                    &line,
                    Style {
                        heading: level,
                        ..Style::default()
                    },
                    None,
                    true,
                )
            } else {
                line
            };
            self.push(&body);
        }
        self.headings.push(title);
        self.need_gap = true;
    }

    fn code_block(&mut self, info: &str, body: &str) {
        let language = language_for(info, body);
        let body = body.strip_suffix('\n').unwrap_or(body);
        if !self.color {
            for line in body.split('\n') {
                self.push(&format!("    {line}"));
            }
            self.need_gap = true;
            return;
        }
        let label = if info.is_empty() {
            String::new()
        } else {
            format!(" {info} ")
        };
        let header = self.dim(&format!("\u{256d}\u{2500}{label}"));
        self.push(&header);
        let mut lines: Vec<String> = vec![String::new()];
        for (kind, text) in code::tokenize(body, language) {
            let style = token_style(kind);
            for (index, part) in text.split('\n').enumerate() {
                if index > 0 {
                    lines.push(String::new());
                }
                if part.is_empty() {
                    continue;
                }
                if let Some(line) = lines.last_mut() {
                    if style.is_empty() {
                        line.push_str(part);
                    } else {
                        line.push_str(&format!("{style}{part}\x1b[0m"));
                    }
                }
            }
        }
        let bar = self.dim("\u{2502}");
        for line in lines {
            self.push(&format!("{bar} {line}"));
        }
        let footer = self.dim("\u{2570}\u{2500}");
        self.push(&footer);
        self.need_gap = true;
    }

    fn rule(&mut self) {
        self.start_block();
        let line = "\u{2500}".repeat(self.available());
        let body = self.dim(&line);
        self.push(&body);
        self.need_gap = true;
    }

    fn table_end(&mut self) {
        let Some(table) = self.table.take() else {
            return;
        };
        let columns = table.rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0 {
            return;
        }
        let mut widths = vec![1usize; columns];
        for row in &table.rows {
            for (index, cell) in row.iter().enumerate() {
                widths[index] = widths[index].max(line_width(cell).max(1));
            }
        }
        let room = self
            .available()
            .saturating_sub(columns * 3 + 1)
            .max(columns * 3);
        while widths.iter().sum::<usize>() > room {
            let Some((widest, value)) = widths
                .iter()
                .copied()
                .enumerate()
                .max_by_key(|(_, value)| *value)
            else {
                break;
            };
            if value <= 3 {
                break;
            }
            widths[widest] -= 1;
        }
        let border = |left: &str, middle: &str, right: &str| -> String {
            let parts: Vec<String> = widths.iter().map(|w| "\u{2500}".repeat(w + 2)).collect();
            format!("{left}{}{right}", parts.join(middle))
        };
        let top = self.dim(&border("\u{250c}", "\u{252c}", "\u{2510}"));
        self.push(&top);
        let bar = self.dim("\u{2502}");
        for (row_index, row) in table.rows.iter().enumerate() {
            let header = row_index == 0;
            let wrapped: Vec<Vec<Line>> = (0..columns)
                .map(|index| {
                    let mut cell = row.get(index).cloned().unwrap_or_default();
                    if header {
                        for piece in &mut cell {
                            piece.style.bold = true;
                        }
                    }
                    wrap(&cell, widths[index])
                })
                .collect();
            let height = wrapped.iter().map(Vec::len).max().unwrap_or(1);
            for line_index in 0..height {
                let mut body = bar.clone();
                for (index, lines) in wrapped.iter().enumerate() {
                    let line = lines.get(line_index).cloned().unwrap_or_default();
                    let used = line_width(&line);
                    let spare = widths[index].saturating_sub(used);
                    let (before, after) = match table.alignments.get(index) {
                        Some(Alignment::Right) => (spare, 0),
                        Some(Alignment::Center) => (spare / 2, spare - spare / 2),
                        _ => (0, spare),
                    };
                    body.push(' ');
                    body.push_str(&" ".repeat(before));
                    body.push_str(&render_line(&line, self.color));
                    body.push_str(&" ".repeat(after));
                    body.push(' ');
                    body.push_str(&bar);
                }
                self.push(&body);
            }
            if header && table.rows.len() > 1 {
                let middle = self.dim(&border("\u{251c}", "\u{253c}", "\u{2524}"));
                self.push(&middle);
            }
        }
        let bottom = self.dim(&border("\u{2514}", "\u{2534}", "\u{2518}"));
        self.push(&bottom);
        self.need_gap = true;
    }

    fn item_start(&mut self) {
        self.flush();
        let depth = self.lists.len().saturating_sub(1);
        let marker = match self.lists.last_mut() {
            Some(Some(number)) => {
                let marker = format!("{number}.");
                *number += 1;
                marker
            }
            _ => ["\u{2022}", "\u{25e6}", "\u{25aa}"][depth % 3].to_owned(),
        };
        let width = marker.width() + 1;
        self.frames.push(Frame::Item {
            marker,
            width,
            fresh: true,
        });
        self.need_gap = false;
    }

    fn task(&mut self, checked: bool) {
        let color = self.color;
        if let Some(Frame::Item { marker, width, .. }) = self.frames.last_mut() {
            match (checked, color) {
                (true, true) => "\u{2611}",
                (false, true) => "\u{2610}",
                (true, false) => "[x]",
                (false, false) => "[ ]",
            }
            .clone_into(marker);
            *width = marker.width() + 1;
        }
    }

    fn link_end(&mut self) {
        let Some((url, start)) = self.links.pop() else {
            return;
        };
        let label = plain(self.inline.get(start..).unwrap_or_default());
        let shown = url.strip_prefix("mailto:").unwrap_or(&url);
        if !url.starts_with('#') && label.trim() != shown && !url.is_empty() {
            self.text(
                &format!(" ({shown})"),
                Style {
                    dim: true,
                    ..self.style
                },
            );
        }
        self.found_links.push(url);
    }

    fn event(&mut self, event: Event<'_>) {
        if let Some((_, body)) = self.code.as_mut() {
            match event {
                Event::Text(text) => body.push_str(&text),
                Event::End(TagEnd::CodeBlock) => {
                    if let Some((info, body)) = self.code.take() {
                        self.code_block(&info, &body);
                    }
                }
                _ => {}
            }
            return;
        }
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => self.text(&text, self.style),
            Event::Code(text) | Event::InlineMath(text) | Event::DisplayMath(text) => {
                let shown = if self.color {
                    text.to_string()
                } else {
                    format!("`{text}`")
                };
                self.text(
                    &shown,
                    Style {
                        code: true,
                        ..self.style
                    },
                );
            }
            Event::Html(text) | Event::InlineHtml(text) => {
                let style = Style {
                    dim: true,
                    ..self.style
                };
                if self.html {
                    for line in text.lines() {
                        let body = paint(line, style, None, self.color);
                        self.push(&body);
                    }
                } else {
                    self.text(&text, style);
                }
            }
            Event::FootnoteReference(label) => self.text(
                &format!("[{label}]"),
                Style {
                    dim: true,
                    ..self.style
                },
            ),
            Event::SoftBreak => self.text(" ", self.style),
            Event::HardBreak => self.text("\n", self.style),
            Event::Rule => self.rule(),
            Event::TaskListMarker(checked) => self.task(checked),
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Paragraph => self.start_block(),
            Tag::Heading { level, .. } => {
                self.start_block();
                self.style.heading = match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    HeadingLevel::H3 => 3,
                    HeadingLevel::H4 => 4,
                    HeadingLevel::H5 => 5,
                    HeadingLevel::H6 => 6,
                };
            }
            Tag::BlockQuote(_) => {
                self.start_block();
                self.frames.push(Frame::Quote);
            }
            Tag::CodeBlock(kind) => {
                self.start_block();
                let info = match kind {
                    CodeBlockKind::Fenced(info) => info
                        .split_whitespace()
                        .next()
                        .unwrap_or_default()
                        .to_owned(),
                    CodeBlockKind::Indented => String::new(),
                };
                self.code = Some((info, String::new()));
            }
            Tag::HtmlBlock => {
                self.start_block();
                self.html = true;
            }
            Tag::List(start) => {
                self.flush();
                if self.lists.is_empty() {
                    self.gap();
                }
                self.lists.push(start);
            }
            Tag::Item => self.item_start(),
            Tag::FootnoteDefinition(label) => {
                self.start_block();
                let marker = format!("[{label}]");
                let width = marker.width() + 1;
                self.frames.push(Frame::Item {
                    marker,
                    width,
                    fresh: true,
                });
            }
            Tag::Table(alignments) => {
                self.start_block();
                self.table = Some(Table {
                    alignments,
                    rows: Vec::new(),
                });
            }
            Tag::TableHead | Tag::TableRow => {
                if let Some(table) = self.table.as_mut() {
                    table.rows.push(Vec::new());
                }
            }
            Tag::TableCell => self.inline.clear(),
            Tag::Emphasis => self.style.italic = true,
            Tag::Strong => self.style.bold = true,
            Tag::Strikethrough => self.style.strike = true,
            Tag::Link { dest_url, .. } => {
                self.links.push((dest_url.to_string(), self.inline.len()));
                self.style.link = true;
            }
            Tag::Image { dest_url, .. } => {
                self.links.push((dest_url.to_string(), self.inline.len()));
                self.style.dim = true;
                self.style.italic = true;
                self.text("[image: ", self.style);
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph | TagEnd::HtmlBlock => {
                self.html = false;
                self.end_block();
            }
            TagEnd::Heading(level) => {
                self.style.heading = 0;
                self.heading_end(level as u8);
            }
            TagEnd::BlockQuote(_) | TagEnd::FootnoteDefinition => {
                self.flush();
                self.frames.pop();
                self.need_gap = true;
            }
            TagEnd::List(_) => {
                self.flush();
                self.lists.pop();
                self.need_gap = true;
            }
            TagEnd::Item => {
                self.flush();
                self.frames.pop();
                self.need_gap = false;
            }
            TagEnd::TableCell => {
                let cell = std::mem::take(&mut self.inline);
                if let Some(row) = self.table.as_mut().and_then(|table| table.rows.last_mut()) {
                    row.push(cell);
                }
            }
            TagEnd::Table => self.table_end(),
            TagEnd::Emphasis => self.style.italic = false,
            TagEnd::Strong => self.style.bold = false,
            TagEnd::Strikethrough => self.style.strike = false,
            TagEnd::Link => {
                self.style.link = false;
                self.link_end();
            }
            TagEnd::Image => {
                self.text("]", self.style);
                self.style.dim = false;
                self.style.italic = false;
                self.link_end();
            }
            _ => {}
        }
    }

    fn finish(mut self) -> (String, Vec<String>, Vec<String>) {
        self.flush();
        while self.out.last().is_some_and(String::is_empty) {
            self.out.pop();
        }
        (self.out.join("\n"), self.headings, self.found_links)
    }
}

pub fn render(markdown: &str, width: usize, color: bool) -> (String, Vec<String>, Vec<String>) {
    let mut writer = Writer::new(width, color);
    for event in Parser::new_ext(markdown, markdown_options()) {
        writer.event(event);
    }
    writer.finish()
}

fn use_color(choice: &str) -> bool {
    match choice {
        "always" => true,
        "never" => false,
        _ => {
            io::stdout().is_terminal()
                && std::env::var_os("NO_COLOR").is_none()
                && std::env::var("TERM").map_or(true, |term| term != "dumb")
        }
    }
}

fn markdown_view(args: &Args) -> Result<Output> {
    let width = match args.opt_int("width") {
        Some(width) => width as usize,
        None if io::stdout().is_terminal() => super::graphics::terminal_size()
            .map_or(DEFAULT_WIDTH, |(cols, _)| usize::from(cols))
            .clamp(20, DEFAULT_WIDTH),
        None => DEFAULT_WIDTH,
    };
    let color = use_color(args.str("color")?);
    let (text, headings, links) = render(args.str("text")?, width, color);
    let lines = text.lines().count();
    Ok(Output::with(
        text,
        json!({
            "width": width,
            "color": color,
            "lines": lines,
            "headings": headings,
            "links": links,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_blocks_without_color() {
        let (text, headings, links) = render(
            "# Title\n\nSome **bold** and `code` with a [link](https://example.com).\n\n## Next\n\n> quoted\n> text\n\n1. one\n2. two\n   - nested\n\n- [ ] todo\n- [x] done\n\n```rust\nfn main() {}\n```\n\n---\n",
            40,
            false,
        );
        assert_eq!(headings, vec!["Title", "Next"]);
        assert_eq!(links, vec!["https://example.com"]);
        let expected = "Title\n=====\n\nSome bold and `code` with a link\n(https://example.com).\n\nNext\n----\n\n\u{2502} quoted text\n\n1. one\n2. two\n   \u{25e6} nested\n\n[ ] todo\n[x] done\n\n    fn main() {}\n\n\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}";
        assert_eq!(text, expected);
    }

    #[test]
    fn tables_align_and_wrap() {
        let (text, _, _) = render(
            "| Name | Score |\n| :-- | --: |\n| Ada | 9 |\n| Grace Hopper | 10 |\n",
            80,
            false,
        );
        let expected = "\u{250c}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{252c}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2510}\n\u{2502} Name         \u{2502} Score \u{2502}\n\u{251c}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{253c}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2524}\n\u{2502} Ada          \u{2502}     9 \u{2502}\n\u{2502} Grace Hopper \u{2502}    10 \u{2502}\n\u{2514}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2534}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2518}";
        assert_eq!(text, expected);
        let (narrow, _, _) = render(
            "| Name | Notes |\n| --- | --- |\n| Ada | a very long note that wraps |\n",
            24,
            false,
        );
        assert!(narrow.lines().all(|line| line.width() <= 24), "{narrow}");
        assert!(narrow.lines().count() > 5, "{narrow}");
    }

    #[test]
    fn colors_and_hyperlinks() {
        let (text, _, _) = render(
            "# Hi\n\nSee [docs](https://kimoyo.pulkit.page) and `x`.\n\n```rust\nlet n = 1;\n```\n",
            60,
            true,
        );
        assert!(text.contains("\x1b[1;38;5;213mHi\x1b[0m"), "{text:?}");
        assert!(
            text.contains("\x1b]8;;https://kimoyo.pulkit.page\x1b\\"),
            "{text:?}"
        );
        assert!(text.contains("\x1b[38;5;215;48;5;236mx\x1b[0m"), "{text:?}");
        assert!(text.contains("\x1b[38;5;176mlet\x1b[0m"), "{text:?}");
    }

    #[test]
    fn long_words_are_split() {
        let lines = wrap(
            &[Piece {
                text: "abcdefghijklmnopqrstuvwxyz".to_owned(),
                style: Style::default(),
                url: None,
            }],
            10,
        );
        let texts: Vec<String> = lines.iter().map(|line| plain(line)).collect();
        assert_eq!(texts, vec!["abcdefghij", "klmnopqrst", "uvwxyz"]);
    }
}
