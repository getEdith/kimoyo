use anyhow::Result;
use lopdf::{Dictionary, Document, Object, Stream, dictionary};

use super::common::real;
use super::draw::{Canvas, Rgb, TextRun, rect_object};
use super::font::{Face3, Fonts, key};

const INK: Rgb = [0.11, 0.11, 0.12];
const MUTED: Rgb = [0.38, 0.4, 0.44];
const LINK: Rgb = [0.04, 0.34, 0.82];
const RULE: Rgb = [0.82, 0.84, 0.87];
const CODE_BG: Rgb = [0.96, 0.965, 0.975];
const HEAD_BG: Rgb = [0.94, 0.95, 0.965];

#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Default)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub mono: bool,
    pub strike: bool,
    pub link: Option<String>,
}

impl Span {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone)]
pub enum Block {
    Heading(u8, Vec<Span>),
    Para(Vec<Span>, Align),
    Line(Vec<Span>),
    Item(usize, String, Vec<Span>),
    Quote(Vec<Span>),
    Code(String),
    Rule,
    Table(Vec<Vec<Vec<Span>>>, bool),
    Break,
    Gap(f64),
}

pub struct Setup {
    pub width: f64,
    pub height: f64,
    pub margin: f64,
    pub size: f32,
    pub mono: bool,
    pub page_numbers: bool,
    pub title: Option<String>,
}

#[derive(Clone)]
pub struct Word {
    pub text: String,
    face: Face3,
    italic: bool,
    strike: bool,
    size: f32,
    color: Rgb,
    link: Option<String>,
    width: f64,
}

pub struct Line {
    pub words: Vec<(Word, f64)>,
    pub width: f64,
    size: f32,
}

struct Page {
    width: f64,
    height: f64,
    canvas: Canvas,
    links: Vec<([f64; 4], String)>,
}

pub struct Flow {
    doc: Document,
    pub fonts: Fonts,
    pages: Vec<Page>,
    pub setup: Setup,
    y: f64,
    fresh: bool,
    headings: Vec<(u8, String, usize, f64)>,
}

impl Flow {
    pub fn new(setup: Setup) -> Result<Self> {
        let mut doc = Document::with_version("1.7");
        let fonts = Fonts::new(&mut doc)?;
        Ok(Self {
            doc,
            fonts,
            pages: Vec::new(),
            y: 0.0,
            fresh: true,
            headings: Vec::new(),
            setup,
        })
    }

    pub fn new_page(&mut self) {
        self.pages.push(Page {
            width: self.setup.width,
            height: self.setup.height,
            canvas: Canvas::default(),
            links: Vec::new(),
        });
        self.y = self.setup.height - self.setup.margin;
        self.fresh = true;
    }

    fn bottom(&self) -> f64 {
        self.setup.margin + if self.setup.page_numbers { 14.0 } else { 0.0 }
    }

    fn room(&self) -> f64 {
        self.y - self.bottom()
    }

    fn ensure(&mut self, height: f64) {
        if self.room() < height && !self.fresh {
            self.new_page();
        }
    }

    fn space(&mut self, amount: f64) {
        if !self.fresh {
            self.y -= amount;
        }
    }

    fn text_width(&self) -> f64 {
        self.setup.width - 2.0 * self.setup.margin
    }

    pub fn canvas(&mut self) -> &mut Canvas {
        if self.pages.is_empty() {
            self.new_page();
        }
        let last = self.pages.len() - 1;
        &mut self.pages[last].canvas
    }

    fn face_for(&self, span: &Span) -> Face3 {
        if span.mono || (self.setup.mono && !span.bold) {
            Face3::Mono
        } else if span.bold {
            Face3::Bold
        } else {
            Face3::Regular
        }
    }

    fn words(&self, spans: &[Span], size: f32, color: Rgb) -> Vec<Option<(Word, bool)>> {
        let mut out = Vec::new();
        let mut pending_space = false;
        for span in spans {
            let face = self.face_for(span);
            let span_size = if span.mono && !self.setup.mono {
                size * 0.92
            } else {
                size
            };
            let color = if span.link.is_some() { LINK } else { color };
            for (index, piece) in span.text.split('\n').enumerate() {
                if index > 0 {
                    out.push(None);
                    pending_space = false;
                }
                let mut word = String::new();
                for c in piece.chars() {
                    if c.is_whitespace() && c != '\u{a0}' {
                        if !word.is_empty() {
                            out.push(Some((
                                self.word(&word, face, span, span_size, color),
                                pending_space,
                            )));
                            word.clear();
                        }
                        pending_space = true;
                    } else {
                        word.push(c);
                    }
                }
                if !word.is_empty() {
                    out.push(Some((
                        self.word(&word, face, span, span_size, color),
                        pending_space,
                    )));
                    pending_space = false;
                }
            }
        }
        out
    }

    fn word(&self, text: &str, face: Face3, span: &Span, size: f32, color: Rgb) -> Word {
        Word {
            text: text.to_owned(),
            face,
            italic: span.italic,
            strike: span.strike,
            size,
            color,
            link: span.link.clone(),
            width: f64::from(self.fonts.get(face).width(text, size)),
        }
    }

    pub fn wrap(&self, spans: &[Span], size: f32, color: Rgb, max: f64) -> Vec<Line> {
        let mut lines = Vec::new();
        let mut current = Line {
            words: Vec::new(),
            width: 0.0,
            size,
        };
        for token in self.words(spans, size, color) {
            let Some((word, spaced)) = token else {
                lines.push(std::mem::replace(
                    &mut current,
                    Line {
                        words: Vec::new(),
                        width: 0.0,
                        size,
                    },
                ));
                continue;
            };
            let gap = if spaced && !current.words.is_empty() {
                f64::from(self.fonts.get(word.face).width(" ", word.size))
            } else {
                0.0
            };
            if !current.words.is_empty() && current.width + gap + word.width > max {
                lines.push(std::mem::replace(
                    &mut current,
                    Line {
                        words: Vec::new(),
                        width: 0.0,
                        size,
                    },
                ));
            }
            if current.words.is_empty() && word.width > max {
                for chunk in self.split_word(&word, max) {
                    if !current.words.is_empty() {
                        lines.push(std::mem::replace(
                            &mut current,
                            Line {
                                words: Vec::new(),
                                width: 0.0,
                                size,
                            },
                        ));
                    }
                    current.width = chunk.width;
                    current.size = current.size.max(chunk.size);
                    current.words.push((chunk, 0.0));
                }
                continue;
            }
            let gap = if current.words.is_empty() { 0.0 } else { gap };
            let x = current.width + gap;
            current.width = x + word.width;
            current.size = current.size.max(word.size);
            current.words.push((word, x));
        }
        if !current.words.is_empty() || lines.is_empty() {
            lines.push(current);
        }
        lines
    }

    fn split_word(&self, word: &Word, max: f64) -> Vec<Word> {
        let font = self.fonts.get(word.face);
        let mut chunks = Vec::new();
        let mut text = String::new();
        for c in word.text.chars() {
            text.push(c);
            if f64::from(font.width(&text, word.size)) > max && text.chars().count() > 1 {
                text.pop();
                chunks.push(Word {
                    width: f64::from(font.width(&text, word.size)),
                    text: std::mem::take(&mut text),
                    ..word.clone()
                });
                text.push(c);
            }
        }
        if !text.is_empty() {
            chunks.push(Word {
                width: f64::from(font.width(&text, word.size)),
                text,
                ..word.clone()
            });
        }
        chunks
    }

    pub fn draw_word(&mut self, word: &Word, x: f64, baseline: f64) {
        let face = word.face;
        let run = TextRun::new(key(face), word.size, word.color, x, baseline).italic(word.italic);
        let font = self.fonts.get_mut(face);
        let last = self.pages.len().saturating_sub(1);
        if let Some(page) = self.pages.get_mut(last) {
            page.canvas.text(&run, font, &word.text);
            if word.link.is_some() || word.strike {
                let offset = if word.strike {
                    f64::from(word.size) * 0.3
                } else {
                    -f64::from(word.size) * 0.12
                };
                page.canvas.line(
                    (x, baseline + offset),
                    (x + word.width, baseline + offset),
                    f64::from(word.size) * 0.06,
                    word.color,
                );
            }
            if let Some(link) = &word.link {
                let size = f64::from(word.size);
                page.links.push((
                    [
                        x,
                        baseline - size * 0.25,
                        x + word.width,
                        baseline + size * 0.9,
                    ],
                    link.clone(),
                ));
            }
        }
    }

    fn line_height(size: f32) -> f64 {
        f64::from(size) * 1.4
    }

    fn draw_lines(
        &mut self,
        lines: &[Line],
        x0: f64,
        max: f64,
        align: Align,
        decorate: Option<Rgb>,
    ) {
        for line in lines {
            let height = Self::line_height(line.size);
            self.ensure(height);
            let top = self.y;
            let baseline = top - f64::from(line.size) * 1.02;
            let shift = match align {
                Align::Left => 0.0,
                Align::Center => (max - line.width) / 2.0,
                Align::Right => max - line.width,
            };
            if let Some(color) = decorate {
                self.canvas()
                    .rect(x0 - 12.0, top - height, 2.5, height, color);
            }
            for (word, x) in &line.words {
                self.draw_word(word, x0 + shift + x, baseline);
            }
            self.y -= height;
            self.fresh = false;
        }
    }

    pub fn block(&mut self, block: &Block) {
        let base = self.setup.size;
        let left = self.setup.margin;
        let width = self.text_width();
        match block {
            Block::Heading(level, spans) => {
                let scale = match level {
                    1 => 1.9,
                    2 => 1.5,
                    3 => 1.25,
                    4 => 1.1,
                    _ => 1.0,
                };
                let size = base * scale;
                let spans: Vec<Span> = spans
                    .iter()
                    .map(|s| Span {
                        bold: true,
                        ..s.clone()
                    })
                    .collect();
                let lines = self.wrap(&spans, size, INK, width);
                let need =
                    Self::line_height(size) * lines.len() as f64 + Self::line_height(base) * 2.5;
                self.space(f64::from(size) * 0.8);
                self.ensure(need);
                let title: String = spans.iter().map(|s| s.text.as_str()).collect();
                let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
                if !title.is_empty() {
                    let page = self.pages.len().saturating_sub(1);
                    self.headings.push((*level, title, page, self.y));
                }
                self.draw_lines(&lines, left, width, Align::Left, None);
                if *level <= 2 {
                    let y = self.y + f64::from(size) * 0.1;
                    self.canvas().line((left, y), (left + width, y), 0.6, RULE);
                    self.y -= f64::from(size) * 0.25;
                }
                self.y -= f64::from(base) * 0.3;
            }
            Block::Para(spans, align) => {
                let lines = self.wrap(spans, base, INK, width);
                self.draw_lines(&lines, left, width, *align, None);
                self.y -= f64::from(base) * 0.55;
            }
            Block::Line(spans) => {
                let lines = self.wrap(spans, base, INK, width);
                self.draw_lines(&lines, left, width, Align::Left, None);
            }
            Block::Item(depth, marker, spans) => {
                let indent = 18.0 * (*depth as f64 + 1.0);
                let lines = self.wrap(spans, base, INK, width - indent);
                self.ensure(Self::line_height(base));
                if !marker.is_empty() {
                    let face = if self.setup.mono {
                        Face3::Mono
                    } else {
                        Face3::Regular
                    };
                    let marker_width = f64::from(self.fonts.get(face).width(marker, base));
                    let word = Word {
                        text: marker.clone(),
                        face,
                        italic: false,
                        strike: false,
                        size: base,
                        color: MUTED,
                        link: None,
                        width: marker_width,
                    };
                    let baseline = self.y - f64::from(base) * 1.02;
                    self.draw_word(&word, left + indent - 6.0 - marker_width, baseline);
                }
                self.draw_lines(&lines, left + indent, width - indent, Align::Left, None);
                self.y -= f64::from(base) * 0.2;
            }
            Block::Quote(spans) => {
                let lines = self.wrap(spans, base, MUTED, width - 16.0);
                self.draw_lines(&lines, left + 16.0, width - 16.0, Align::Left, Some(RULE));
                self.y -= f64::from(base) * 0.55;
            }
            Block::Code(text) => {
                let size = base * 0.88;
                let span = Span {
                    mono: true,
                    ..Span::plain(text.trim_end_matches('\n'))
                };
                let lines = self.wrap_code(&span, size, width - 16.0);
                self.space(f64::from(base) * 0.2);
                for (index, line) in lines.iter().enumerate() {
                    let height = Self::line_height(size);
                    self.ensure(height + 6.0);
                    let top = self.y;
                    let pad_top = if index == 0 || self.fresh { 6.0 } else { 0.0 };
                    let pad_bottom = if index + 1 == lines.len() { 6.0 } else { 0.0 };
                    self.canvas().rect(
                        left,
                        top - height - pad_top - pad_bottom,
                        width,
                        height + pad_top + pad_bottom,
                        CODE_BG,
                    );
                    let baseline = top - pad_top - f64::from(size) * 1.02;
                    for (word, x) in &line.words {
                        self.draw_word(word, left + 8.0 + x, baseline);
                    }
                    self.y -= height + pad_top + pad_bottom;
                    self.fresh = false;
                }
                self.y -= f64::from(base) * 0.6;
            }
            Block::Rule => {
                self.space(f64::from(base) * 0.4);
                self.ensure(f64::from(base));
                let y = self.y - f64::from(base) * 0.3;
                self.canvas().line((left, y), (left + width, y), 0.8, RULE);
                self.y -= f64::from(base) * 1.0;
                self.fresh = false;
            }
            Block::Table(rows, header) => self.table(rows, *header),
            Block::Break => {
                if !self.fresh {
                    self.new_page();
                }
            }
            Block::Gap(amount) => self.space(*amount),
        }
    }

    fn wrap_code(&self, span: &Span, size: f32, max: f64) -> Vec<Line> {
        let font = self.fonts.get(Face3::Mono);
        let mut lines = Vec::new();
        for raw in span.text.split('\n') {
            let mut text = String::new();
            let expanded = raw.replace('\t', "    ");
            let push = |text: &str, lines: &mut Vec<Line>| {
                let word = Word {
                    text: text.to_owned(),
                    face: Face3::Mono,
                    italic: false,
                    strike: false,
                    size,
                    color: INK,
                    link: None,
                    width: f64::from(font.width(text, size)),
                };
                lines.push(Line {
                    width: word.width,
                    words: vec![(word, 0.0)],
                    size,
                });
            };
            for c in expanded.chars() {
                text.push(c);
                if f64::from(font.width(&text, size)) > max {
                    text.pop();
                    push(&text, &mut lines);
                    text.clear();
                    text.push(c);
                }
            }
            push(&text, &mut lines);
        }
        lines
    }

    fn table(&mut self, rows: &[Vec<Vec<Span>>], header: bool) {
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0 {
            return;
        }
        let base = self.setup.size * 0.92;
        let pad: f64 = 5.0;
        let width = self.text_width();
        let mut natural: Vec<f64> = vec![2.0 * pad; columns];
        let mut minimum: Vec<f64> = vec![2.0 * pad; columns];
        for (row_index, row) in rows.iter().enumerate() {
            for (index, cell) in row.iter().enumerate() {
                let cell: Vec<Span> = cell
                    .iter()
                    .map(|s| Span {
                        bold: s.bold || (header && row_index == 0),
                        ..s.clone()
                    })
                    .collect();
                let words = self.words(&cell, base, INK);
                let mut total = 0.0;
                let mut longest: f64 = 0.0;
                for (word, spaced) in words.iter().flatten() {
                    let gap = if *spaced {
                        f64::from(self.fonts.get(word.face).width(" ", base))
                    } else {
                        0.0
                    };
                    total += word.width + gap;
                    longest = longest.max(word.width);
                }
                natural[index] = natural[index].max(total + 2.0 * pad);
                minimum[index] =
                    minimum[index].max(longest.min(width / columns as f64) + 2.0 * pad);
            }
        }
        let natural_sum: f64 = natural.iter().sum();
        let min_sum: f64 = minimum.iter().sum();
        let widths: Vec<f64> = if natural_sum <= width {
            natural
        } else if min_sum >= width {
            minimum.iter().map(|m| m * width / min_sum).collect()
        } else {
            let k = (width - min_sum) / (natural_sum - min_sum);
            minimum
                .iter()
                .zip(&natural)
                .map(|(m, n)| m + (n - m) * k)
                .collect()
        };
        self.space(f64::from(base) * 0.3);
        for (row_index, row) in rows.iter().enumerate() {
            let is_header = header && row_index == 0;
            let laid: Vec<Vec<Line>> = widths
                .iter()
                .enumerate()
                .map(|(index, w)| {
                    let cell: Vec<Span> = row
                        .get(index)
                        .map(|cell| {
                            cell.iter()
                                .map(|s| Span {
                                    bold: s.bold || is_header,
                                    ..s.clone()
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    self.wrap(&cell, base, INK, w - 2.0 * pad)
                })
                .collect();
            let lines = laid.iter().map(Vec::len).max().unwrap_or(1).max(1);
            let height = lines as f64 * Self::line_height(base) + 2.0 * pad;
            if self.room() < height && !self.fresh {
                self.new_page();
                if header && !is_header {
                    if let Some(head) = rows.first() {
                        self.table_row(head, &widths, base, pad, true);
                    }
                }
            }
            self.table_row_laid(&laid, &widths, base, pad, height, is_header);
        }
        self.y -= f64::from(self.setup.size) * 0.6;
    }

    fn table_row(
        &mut self,
        row: &[Vec<Span>],
        widths: &[f64],
        base: f32,
        pad: f64,
        is_header: bool,
    ) {
        let laid: Vec<Vec<Line>> = widths
            .iter()
            .enumerate()
            .map(|(index, w)| {
                let cell: Vec<Span> = row
                    .get(index)
                    .map(|cell| {
                        cell.iter()
                            .map(|s| Span {
                                bold: s.bold || is_header,
                                ..s.clone()
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                self.wrap(&cell, base, INK, w - 2.0 * pad)
            })
            .collect();
        let lines = laid.iter().map(Vec::len).max().unwrap_or(1).max(1);
        let height = lines as f64 * Self::line_height(base) + 2.0 * pad;
        self.table_row_laid(&laid, widths, base, pad, height, is_header);
    }

    fn table_row_laid(
        &mut self,
        laid: &[Vec<Line>],
        widths: &[f64],
        base: f32,
        pad: f64,
        height: f64,
        is_header: bool,
    ) {
        let top = self.y;
        let mut x = self.setup.margin;
        let total: f64 = widths.iter().sum();
        if is_header {
            self.canvas().rect(x, top - height, total, height, HEAD_BG);
        }
        for (lines, w) in laid.iter().zip(widths) {
            let mut y = top - pad;
            for line in lines {
                let baseline = y - f64::from(base) * 1.02;
                for (word, wx) in &line.words {
                    self.draw_word(word, x + pad + wx, baseline);
                }
                y -= Self::line_height(base);
            }
            self.canvas().frame(x, top - height, *w, height, 0.5, RULE);
            x += w;
        }
        self.y -= height;
        self.fresh = false;
    }

    pub fn finish(mut self) -> Result<(Document, usize)> {
        let total = self.pages.len();
        let pages_id = self.doc.new_object_id();
        let mut kids = Vec::with_capacity(total);
        let pages = std::mem::take(&mut self.pages);
        for (index, mut page) in pages.into_iter().enumerate() {
            if self.setup.page_numbers {
                let label = format!("{} / {total}", index + 1);
                let size = 8.0;
                let face = Face3::Regular;
                let w = f64::from(self.fonts.get(face).width(&label, size));
                let run = TextRun::new(
                    key(face),
                    size,
                    MUTED,
                    (page.width - w) / 2.0,
                    self.setup.margin * 0.5,
                );
                page.canvas.text(&run, self.fonts.get_mut(face), &label);
            }
            let content = self
                .doc
                .add_object(Stream::new(Dictionary::new(), page.canvas.into_bytes()));
            let mut annots = Vec::new();
            for (rect, uri) in page.links {
                let annot = self.doc.add_object(dictionary! {
                    "Type" => "Annot",
                    "Subtype" => "Link",
                    "Rect" => rect_object(rect),
                    "Border" => vec![0.into(), 0.into(), 0.into()],
                    "A" => dictionary! { "S" => "URI", "URI" => Object::string_literal(uri) },
                });
                annots.push(Object::Reference(annot));
            }
            let mut dict = dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => vec![0.into(), 0.into(), real(page.width), real(page.height)],
                "Contents" => content,
            };
            if !annots.is_empty() {
                dict.set("Annots", annots);
            }
            kids.push(Object::Reference(self.doc.add_object(dict)));
        }
        let resources = self
            .doc
            .add_object(dictionary! { "Font" => self.fonts.resource_dict() });
        let count = kids.len() as i64;
        self.doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => kids.clone(),
                "Count" => count,
                "Resources" => resources,
            }),
        );
        self.fonts.embed(&mut self.doc)?;
        let mut catalog = dictionary! { "Type" => "Catalog", "Pages" => pages_id };
        let page_ids: Vec<lopdf::ObjectId> = kids
            .iter()
            .filter_map(|kid| kid.as_reference().ok())
            .collect();
        if let Some(outlines) = self.outline(&page_ids) {
            catalog.set("Outlines", outlines);
            catalog.set("PageMode", "UseOutlines");
        }
        let catalog = self.doc.add_object(catalog);
        self.doc.trailer.set("Root", catalog);
        let mut info = dictionary! {
            "Producer" => Object::string_literal("Kimoyo"),
            "CreationDate" => Object::string_literal(super::common::pdf_now()),
        };
        if let Some(title) = &self.setup.title {
            info.set("Title", lopdf::text_string(title));
        }
        let info = self.doc.add_object(info);
        self.doc.trailer.set("Info", info);
        Ok((self.doc, total))
    }
}

impl Flow {
    fn outline(&mut self, pages: &[lopdf::ObjectId]) -> Option<lopdf::ObjectId> {
        let headings = std::mem::take(&mut self.headings);
        if headings.is_empty() {
            return None;
        }
        let root = self.doc.new_object_id();
        let ids: Vec<lopdf::ObjectId> = headings.iter().map(|_| self.doc.new_object_id()).collect();
        let mut parents: Vec<Option<usize>> = Vec::with_capacity(headings.len());
        let mut stack: Vec<(u8, usize)> = Vec::new();
        for (index, (level, ..)) in headings.iter().enumerate() {
            while stack.last().is_some_and(|(open, _)| open >= level) {
                stack.pop();
            }
            parents.push(stack.last().map(|(_, parent)| *parent));
            stack.push((*level, index));
        }
        let mut tree: std::collections::HashMap<Option<usize>, Vec<usize>> =
            std::collections::HashMap::new();
        for (index, parent) in parents.iter().enumerate() {
            tree.entry(*parent).or_default().push(index);
        }
        let children = |parent: Option<usize>| tree.get(&parent).cloned().unwrap_or_default();
        for (index, (_, title, page, y)) in headings.iter().enumerate() {
            let siblings = children(parents[index]);
            let position = siblings.iter().position(|i| *i == index).unwrap_or(0);
            let mut dict = dictionary! {
                "Title" => lopdf::text_string(title),
                "Parent" => parents[index].map_or(root, |p| ids[p]),
            };
            if let Some(page) = pages.get(*page) {
                dict.set(
                    "Dest",
                    vec![
                        Object::Reference(*page),
                        "XYZ".into(),
                        0.into(),
                        real(*y),
                        Object::Null,
                    ],
                );
            }
            if position > 0 {
                dict.set("Prev", ids[siblings[position - 1]]);
            }
            if let Some(next) = siblings.get(position + 1) {
                dict.set("Next", ids[*next]);
            }
            let kids = children(Some(index));
            if let (Some(first), Some(last)) = (kids.first(), kids.last()) {
                dict.set("First", ids[*first]);
                dict.set("Last", ids[*last]);
                dict.set("Count", kids.len() as i64);
            }
            self.doc
                .objects
                .insert(ids[index], Object::Dictionary(dict));
        }
        let top = children(None);
        let mut outlines = dictionary! { "Type" => "Outlines", "Count" => top.len() as i64 };
        if let (Some(first), Some(last)) = (top.first(), top.last()) {
            outlines.set("First", ids[*first]);
            outlines.set("Last", ids[*last]);
        }
        self.doc.objects.insert(root, Object::Dictionary(outlines));
        Some(root)
    }
}

pub fn typeset(blocks: &[Block], setup: Setup) -> Result<(Document, usize)> {
    let mut flow = Flow::new(setup)?;
    flow.new_page();
    for block in blocks {
        flow.block(block);
    }
    flow.finish()
}
