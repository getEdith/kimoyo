use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;

use anyhow::{Context, Result};
use hayro::hayro_interpret::hayro_cmap::{BfString, WritingMode};
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context as Interpreter, Device, DrawMode, DrawProps, Image,
    ImageDrawProps, InterpreterCache, InterpreterSettings, SoftMask, font::Glyph, font::GlyphId,
    font::GlyphRun,
};
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::{Affine, BezPath, Point, Rect, Stroke};
use hayro::vello_cpu::color::palette::css::BLACK;
use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources};
use image::{GrayImage, Luma, RgbaImage};
use lopdf::content::Content;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};
use regex::Regex;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use super::common::{page_ids, resolve};
use super::draw::{Rgb, inherited};
use super::ink::ink;
use super::render::{Renderer, open_pdf_bytes};
use super::shared::{Shared, interpret};

const NEAR: f64 = 0.18;
const STILL_STORED: &str = "is still stored in";
const UNKNOWN: char = '\u{fffd}';
const BLANK: char = '\u{fdd0}';
const MOST_LETTERS_IN_ONE: u8 = 3;
const FAINT: u8 = 64;
const FEWEST_LOOSE_LETTERS: usize = 5;

pub struct Literal {
    pub text: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
}

pub enum Wanted<'a> {
    Literal(&'a Literal),
    Pattern {
        regex: &'a Regex,
        folded: Option<&'a Regex>,
        limits: Limits,
        custom: bool,
    },
}

#[derive(Clone, Copy, Default)]
pub struct Limits {
    pub min_digits: usize,
    pub standalone: bool,
}

impl Limits {
    pub fn spans(self, regex: &Regex, text: &str) -> Vec<Range<usize>> {
        let mut spans = Vec::new();
        let mut from = 0;
        while let Some(found) = (from <= text.len())
            .then(|| regex.find_at(text, from))
            .flatten()
        {
            let step = text[found.start()..]
                .chars()
                .next()
                .map_or(1, char::len_utf8);
            if self.standalone && inside_dotted_number(text, &found.range()) {
                from = found.start() + step;
                continue;
            }
            from = if found.is_empty() {
                found.start() + step
            } else {
                found.end()
            };
            let digits = found.as_str().chars().filter(char::is_ascii_digit).count();
            if !found.as_str().trim().is_empty() && digits >= self.min_digits {
                spans.push(found.range());
            }
        }
        spans
    }
}

fn inside_dotted_number(text: &str, range: &Range<usize>) -> bool {
    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    let mut before = text[..range.start].chars().rev();
    let mut after = text[range.end..].chars();
    (before.next() == Some('.') && digit(before.next()))
        || (after.next() == Some('.') && digit(after.next()))
}

pub struct Term<'a> {
    pub label: &'a str,
    pub wanted: Wanted<'a>,
}

pub struct Covered<'a> {
    pub before: &'a Pdf,
    pub pages: &'a [u32],
    pub boxes: &'a [(u32, Rect)],
    pub color: Rgb,
    pub scale: f64,
}

pub fn check(
    bytes: &[u8],
    terms: &[Term<'_>],
    selected: &[bool],
    covered: &Covered<'_>,
    label: &str,
) -> Result<Vec<String>> {
    let doc = Document::load_mem(bytes).context("the redacted PDF could not be read back")?;
    let mut problems = BTreeSet::new();
    if bytes.windows(9).filter(|w| w == b"startxref").count() > 1 {
        problems.insert("the file still holds an earlier revision".to_owned());
    }
    let outside = drawn_by(&doc, |index| !selected.get(index).copied().unwrap_or(false));
    let homes = homes(&doc);
    check_objects(&doc, terms, &outside, &homes, &mut problems);
    let pdf = open_pdf_bytes(all_layers(&doc)?, None, label)?;
    let mut sheets = Vec::new();
    for (index, page) in pdf.pages().iter().enumerate() {
        let wanted = selected.get(index).copied().unwrap_or(false);
        let sheet = if wanted {
            Sheet::read(page)
        } else {
            Sheet::default()
        };
        sheets.push(sheet);
    }
    let finished = open_pdf_bytes(bytes.to_vec(), None, label)?;
    let place = |index: usize| format!("page {}", index + 1);
    let kept_text = covered.pages.iter().any(|number| {
        sheets
            .get(*number as usize - 1)
            .is_some_and(|sheet| !sheet.atoms.is_empty())
    });
    if kept_text {
        check_sheets(&sheets, terms, &place, &mut problems);
    }
    for number in covered.pages {
        let index = *number as usize - 1;
        let (Some(before), Some(after), Some(sheet)) = (
            covered.before.pages().get(index),
            finished.pages().get(index),
            sheets.get_mut(index),
        ) else {
            problems.insert(format!("page {number} is missing from the redacted PDF"));
            continue;
        };
        *sheet = still_visible(before, after, *number, covered, &mut problems)?;
    }
    check_sheets(&sheets, terms, &place, &mut problems);
    let hidden = drawings(&doc)
        .into_iter()
        .filter(|id| !outside.contains(id))
        .collect::<Vec<_>>();
    if !hidden.is_empty() {
        let pdf = open_pdf_bytes(drawings_as_pages(&doc, &hidden)?, None, label)?;
        for (id, page) in hidden.iter().zip(pdf.pages().iter()) {
            let place = |_: usize| format!("{}, in a stored drawing", home(&homes, *id));
            check_sheets(&[Sheet::read(page)], terms, &place, &mut problems);
        }
    }
    check_boxes(&finished, covered, &mut problems)?;
    Ok(problems.into_iter().collect())
}

fn still_visible(
    before: &Page<'_>,
    after: &Page<'_>,
    number: u32,
    covered: &Covered<'_>,
    problems: &mut BTreeSet<String>,
) -> Result<Sheet> {
    let boxes: Vec<Rect> = covered
        .boxes
        .iter()
        .filter(|(page, _)| *page == number)
        .map(|(_, area)| area.inflate(0.01, 0.01))
        .collect();
    let kept = Sheet::read(after).atoms;
    if kept
        .iter()
        .any(|atom| boxes.iter().any(|area| area.contains(atom.middle())))
    {
        problems.insert(format!("page {number} still has text under a box"));
    }
    let (under, open): (Vec<Atom>, Vec<Atom>) =
        Sheet::read(before).atoms.into_iter().partition(|atom| {
            boxes.iter().any(|area| {
                atom.ink.map_or_else(
                    || area.contains(atom.middle()),
                    |ink| area.contains_rect(ink.inflate(1.0, 1.0)),
                )
            })
        });
    if !under.is_empty() {
        let letters: HashSet<usize> = under.iter().map(|atom| atom.glyph).collect();
        let (across, down) = Renderer::check(after, covered.scale)?;
        let (width, height) = after.render_dimensions();
        let exact = Affine::scale_non_uniform(
            f64::from(across) / f64::from(width),
            f64::from(down) / f64::from(height),
        ) * after.initial_transform(true).to_kurbo();
        let image = Renderer::new().region(after, across, down, exact)?;
        let mask = Letters::mask(before, letters, covered.scale, &image);
        if shows(&image, &mask, covered.color) {
            problems.insert(format!(
                "page {number} has a matched word that is not fully covered"
            ));
        }
    }
    Ok(Sheet::arranged(open))
}

fn is_color(pixel: [u8; 4], color: Rgb) -> bool {
    (0..3).all(|part| (f32::from(pixel[part]) - color[part] * 255.0).abs() <= 48.0)
}

fn shows(image: &RgbaImage, mask: &GrayImage, color: Rgb) -> bool {
    let (width, height) = image.dimensions();
    mask.enumerate_pixels()
        .filter(|(_, _, pixel)| pixel.0[0] > FAINT)
        .any(|(x, y, _)| {
            (x.saturating_sub(1)..=(x + 1).min(width - 1)).any(|x| {
                (y.saturating_sub(1)..=(y + 1).min(height - 1))
                    .any(|y| !is_color(image.get_pixel(x, y).0, color))
            })
        })
}

struct Letters {
    context: RenderContext,
    wanted: HashSet<usize>,
    count: usize,
    inside: bool,
}

impl Letters {
    fn mask(before: &Page<'_>, wanted: HashSet<usize>, scale: f64, size: &RgbaImage) -> GrayImage {
        let (width, height) = (size.width() as u16, size.height() as u16);
        let mut context = RenderContext::new(width, height);
        context.set_paint(BLACK);
        let cache = InterpreterCache::new();
        let area = Rect::new(0.0, 0.0, f64::from(width), f64::from(height));
        let mut interpreter = Interpreter::new(
            Affine::scale(scale) * before.initial_transform(true).to_kurbo(),
            area,
            &cache,
            before.xref(),
            InterpreterSettings::default(),
        );
        let mut letters = Self {
            context,
            wanted,
            count: 0,
            inside: false,
        };
        interpret(before, &mut interpreter, &mut letters);
        letters.context.flush();
        let mut pixels = Pixmap::new(width, height);
        letters.context.render_with(
            &mut pixels,
            &mut Resources::default(),
            RasterizerSettings::default(),
        );
        let alpha = pixels.data_as_u8_slice().as_chunks::<4>().0;
        GrayImage::from_fn(size.width(), size.height(), |x, y| {
            Luma([alpha[(y * size.width() + x) as usize][3]])
        })
    }

    fn letter<'a>(
        &mut self,
        glyph: &Glyph<'a>,
        placed: Affine,
        props: &DrawProps<'a>,
        mode: &DrawMode,
    ) {
        match glyph {
            Glyph::Outline(outline) => {
                self.draw_path(&(placed * outline.outline()), props.clone(), mode);
            }
            Glyph::Type3(glyph) => {
                glyph.interpret(&mut Shared(self), props.transform, placed, &props.paint);
            }
        }
    }
}

impl<'a> Device<'a> for Letters {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, mode: &DrawMode) {
        if !self.inside {
            return;
        }
        self.context.set_transform(props.transform);
        self.context.fill_path(path);
        if let DrawMode::Stroke(line) | DrawMode::FillAndStroke(_, line) = mode {
            self.context.set_stroke(
                Stroke::new(f64::from(line.line_width))
                    .with_caps(line.line_cap)
                    .with_join(line.line_join)
                    .with_miter_limit(f64::from(line.miter_limit)),
            );
            self.context.stroke_path(path);
        }
    }
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode) {}
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, mode: &DrawMode) {
        let nested = self.inside;
        for glyph in run.glyphs() {
            if !nested {
                self.inside = self.wanted.contains(&self.count);
                self.count += 1;
            }
            if self.inside {
                self.letter(glyph, glyph.transform(), &props, mode);
            }
        }
        self.inside = nested;
    }
    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        if self.inside {
            self.context.set_transform(props.transform);
            self.context.fill_rect(&Rect::new(
                0.0,
                0.0,
                f64::from(image.width()),
                f64::from(image.height()),
            ));
        }
    }
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

fn check_boxes(pdf: &Pdf, covered: &Covered<'_>, problems: &mut BTreeSet<String>) -> Result<()> {
    let renderer = Renderer::new();
    let mut current: Option<(u32, image::RgbaImage)> = None;
    for (number, area) in covered.boxes {
        if current.as_ref().is_none_or(|(page, _)| page != number) {
            let page = pdf
                .pages()
                .get(*number as usize - 1)
                .with_context(|| format!("page {number} is missing from the redacted PDF"))?;
            current = Some((*number, renderer.page(page, 1.0)?));
        }
        let Some((_, image)) = &current else {
            continue;
        };
        let span = |from: f64, to: f64, limit: u32| {
            let start = (from + 1.0).ceil().clamp(0.0, f64::from(limit)) as u32;
            let end = (to - 1.0).floor().clamp(0.0, f64::from(limit)) as u32;
            start..end
        };
        let bare = span(area.y0, area.y1, image.height()).any(|row| {
            span(area.x0, area.x1, image.width())
                .any(|column| !is_color(image.get_pixel(column, row).0, covered.color))
        });
        if bare {
            problems.insert(format!("page {number} has a box that is not fully covered"));
        }
    }
    Ok(())
}

pub fn stores_any(doc: &Document, terms: &[Term<'_>]) -> bool {
    let mut problems = BTreeSet::new();
    let (outside, homes) = (HashSet::new(), HashMap::new());
    check_objects(doc, terms, &outside, &homes, &mut problems);
    problems
        .iter()
        .any(|problem| problem.contains(STILL_STORED))
}

pub fn all_layers(doc: &Document) -> Result<Vec<u8>> {
    let mut copy = doc.clone();
    if let Ok(catalog) = copy.catalog_mut() {
        drop(catalog.remove(b"OCProperties"));
    }
    let mut bytes = Vec::new();
    copy.save_to(&mut bytes)
        .context("failed to prepare the PDF for scanning")?;
    Ok(bytes)
}

pub fn drawn_by(doc: &Document, wanted: impl Fn(usize) -> bool) -> HashSet<ObjectId> {
    page_ids(doc)
        .into_iter()
        .enumerate()
        .filter(|(index, _)| wanted(*index))
        .flat_map(|(_, page)| reached_from(doc, page))
        .collect()
}

fn reached_from(doc: &Document, page: ObjectId) -> HashSet<ObjectId> {
    let mut seen = HashSet::new();
    for key in [&b"Contents"[..], b"Resources", b"Annots"] {
        if let Some(value) = inherited(doc, page, key) {
            follow(doc, &value, &mut seen);
        }
    }
    seen
}

fn homes(doc: &Document) -> HashMap<ObjectId, usize> {
    let mut homes = HashMap::new();
    for (index, page) in page_ids(doc).into_iter().enumerate() {
        homes.insert(page, index + 1);
        for id in reached_from(doc, page) {
            homes.entry(id).or_insert(index + 1);
        }
    }
    homes
}

fn home(homes: &HashMap<ObjectId, usize>, id: ObjectId) -> String {
    homes.get(&id).map_or_else(
        || format!("the document itself (object {})", id.0),
        |page| format!("page {page} (object {})", id.0),
    )
}

pub fn follow(doc: &Document, object: &Object, seen: &mut HashSet<ObjectId>) {
    let mut waiting = vec![object];
    while let Some(object) = waiting.pop() {
        let dict = match object {
            Object::Reference(id) => {
                if let Ok(target) = doc.get_object(*id)
                    && !target.as_dict().is_ok_and(|dict| dict.has_type(b"Page"))
                    && seen.insert(*id)
                {
                    waiting.push(target);
                }
                continue;
            }
            Object::Array(items) => {
                waiting.extend(items);
                continue;
            }
            Object::Dictionary(dict) => dict,
            Object::Stream(stream) => &stream.dict,
            _ => continue,
        };
        waiting.extend(
            dict.iter()
                .filter(|(key, _)| {
                    !matches!(
                        key.as_slice(),
                        b"Parent" | b"P" | b"Dest" | b"Popup" | b"IRT" | b"StructParent"
                    )
                })
                .map(|(_, value)| value),
        );
    }
}

pub fn is_drawing(stream: &Stream) -> bool {
    let form = stream
        .dict
        .get(b"Subtype")
        .and_then(Object::as_name)
        .is_ok_and(|name| name == b"Form");
    let tile = stream
        .dict
        .get(b"PatternType")
        .and_then(Object::as_i64)
        .is_ok_and(|kind| kind == 1);
    form || tile
}

pub fn drawings(doc: &Document) -> Vec<ObjectId> {
    doc.objects
        .iter()
        .filter_map(|(id, object)| match object {
            Object::Stream(stream) if is_drawing(stream) => Some(*id),
            _ => None,
        })
        .collect()
}

pub fn drawings_as_pages(doc: &Document, ids: &[ObjectId]) -> Result<Vec<u8>> {
    let mut copy = doc.clone();
    let tree = copy.new_object_id();
    let mut kids = Vec::new();
    for id in ids {
        let Ok(Object::Stream(source)) = copy.get_object(*id).cloned() else {
            continue;
        };
        let mut form = source;
        for key in [&b"Matrix"[..], b"OC", b"PatternType", b"Group"] {
            drop(form.dict.remove(key));
        }
        form.dict.set("Type", "XObject");
        form.dict.set("Subtype", "Form");
        let frame = form
            .dict
            .get(b"BBox")
            .cloned()
            .unwrap_or_else(|_| vec![0.into(), 0.into(), 612.into(), 792.into()].into());
        let form = copy.add_object(form);
        let contents = copy.add_object(Stream::new(Dictionary::new(), b"/Stored Do".to_vec()));
        let page = copy.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => tree,
            "MediaBox" => frame,
            "Resources" => dictionary! { "XObject" => dictionary! { "Stored" => form } },
            "Contents" => contents,
        });
        kids.push(Object::Reference(page));
    }
    let count = kids.len() as i64;
    copy.objects.insert(
        tree,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }),
    );
    let catalog = copy.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree });
    copy.trailer.set("Root", catalog);
    drop(copy.prune_objects());
    all_layers(&copy)
}

fn plain(text: &str) -> Vec<char> {
    text.nfkd()
        .filter(|c| !is_combining_mark(*c) && !unseen(*c) && !lone_accent(*c))
        .map(alike)
        .collect()
}

fn unseen(c: char) -> bool {
    matches!(u32::from(c), 0xAD | 0x200B..=0x200D | 0x2060 | 0xFEFF)
}

fn lone_accent(c: char) -> bool {
    matches!(u32::from(c), 0x2C6 | 0x2C7 | 0x2C9)
}

fn alike(c: char) -> char {
    match u32::from(c) {
        0x60 | 0x2B9 | 0x2BB..=0x2BD | 0x2018 | 0x2019 | 0x201B | 0x2032 => '\'',
        0x201C | 0x201D | 0x201F => '"',
        0x2010..=0x2015 | 0x2043 | 0x2212 => '-',
        0x131 => 'i',
        0x237 => 'j',
        _ => c,
    }
}

fn mark(c: char) -> bool {
    matches!(c, '\'' | '"' | '-' | '^' | '~' | '\u{ad}')
}

fn same(a: char, b: char, case_sensitive: bool) -> bool {
    a == b || (!case_sensitive && a.to_lowercase().eq(b.to_lowercase()))
}

fn wordy(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn dash(c: char) -> bool {
    matches!(c, '-' | '\u{2010}')
}

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Letter(char),
    Break,
}

fn steps(literal: &Literal) -> Vec<Step> {
    let mut steps = Vec::new();
    for c in plain(literal.text.trim()) {
        if !c.is_whitespace() {
            steps.push(Step::Letter(c));
        } else if steps.last() != Some(&Step::Break) {
            steps.push(Step::Break);
        }
    }
    steps
}

fn stored(text: &[char], literal: &Literal) -> bool {
    let steps = steps(literal);
    let edge = |at: Option<usize>| {
        !literal.whole_word || at.and_then(|at| text.get(at)).is_none_or(|c| !wordy(*c))
    };
    !steps.is_empty()
        && (0..text.len()).any(|start| {
            edge(start.checked_sub(1))
                && stored_at(text, &steps, start, literal.case_sensitive)
                    .is_some_and(|end| edge(Some(end)))
        })
}

fn stored_at(text: &[char], steps: &[Step], start: usize, case_sensitive: bool) -> Option<usize> {
    let mut at = start;
    for (index, step) in steps.iter().enumerate() {
        match step {
            Step::Break => {
                while text
                    .get(at)
                    .is_some_and(|c| c.is_whitespace() || matches!(c, '+' | '_' | '-'))
                {
                    at += 1;
                }
            }
            Step::Letter(wanted) => {
                if index > 0
                    && !text
                        .get(at)
                        .is_some_and(|c| same(*c, *wanted, case_sensitive))
                    && text.get(at).is_some_and(|c| dash(*c))
                    && text.get(at + 1).is_some_and(|c| c.is_whitespace())
                {
                    at += 1;
                    while text.get(at).is_some_and(|c| c.is_whitespace()) {
                        at += 1;
                    }
                }
                if !text
                    .get(at)
                    .is_some_and(|c| same(*c, *wanted, case_sensitive))
                {
                    return None;
                }
                at += 1;
            }
        }
    }
    Some(at)
}

fn matched(text: &str, wanted: &Wanted<'_>) -> bool {
    match wanted {
        Wanted::Literal(literal) => stored(&plain(text), literal),
        Wanted::Pattern {
            regex,
            folded,
            limits,
            ..
        } => {
            let common: String = plain(text).into_iter().collect();
            [text, &common].into_iter().any(|text| {
                std::iter::once(*regex)
                    .chain(*folded)
                    .any(|regex| !limits.spans(regex, text).is_empty())
            })
        }
    }
}

fn unescaped(bytes: &[u8]) -> Vec<u8> {
    let digit = |at: usize| {
        bytes
            .get(at)
            .and_then(|b| char::from(*b).to_digit(16))
            .map(|value| value as u8)
    };
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        if let (b'%', Some(high), Some(low)) = (*byte, digit(at + 1), digit(at + 2)) {
            out.push(high * 16 + low);
            at += 3;
        } else {
            out.push(*byte);
            at += 1;
        }
    }
    out
}

fn guises(bytes: &[u8]) -> Vec<String> {
    let wide = |bytes: &[u8]| {
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes(*pair))
            .collect();
        String::from_utf16_lossy(&units)
    };
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return vec![wide(rest)];
    }
    let mut all = Vec::new();
    for bytes in [bytes.to_vec(), unescaped(bytes)] {
        all.push(bytes.iter().map(|b| char::from(*b)).collect());
        if !bytes.is_ascii() {
            all.push(String::from_utf8_lossy(&bytes).into_owned());
        }
    }
    all
}

fn holds(bytes: &[u8], term: &Term<'_>) -> bool {
    guises(bytes).iter().any(|text| matched(text, &term.wanted))
}

fn strings<'a>(object: &'a Object, names: bool, out: &mut Vec<&'a [u8]>) {
    match object {
        Object::String(bytes, _) => out.push(bytes),
        Object::Name(name) if names => out.push(name),
        Object::Array(items) => {
            for item in items {
                strings(item, false, out);
            }
        }
        Object::Dictionary(dict) => dictionary_strings(dict, out),
        Object::Stream(stream) => dictionary_strings(&stream.dict, out),
        _ => {}
    }
}

fn dictionary_strings<'a>(dict: &'a Dictionary, out: &mut Vec<&'a [u8]>) {
    for (key, value) in dict {
        let names = matches!(key.as_slice(), b"V" | b"DV" | b"AS" | b"D" | b"Dest");
        strings(value, names, out);
        if key == b"AP"
            && let Object::Dictionary(looks) = value
        {
            for (_, look) in looks {
                if let Object::Dictionary(states) = look {
                    out.extend(states.iter().map(|(state, _)| state.as_slice()));
                }
            }
        }
    }
}

fn skipped_streams(doc: &Document) -> HashSet<ObjectId> {
    let mut skipped = HashSet::new();
    let mut waiting: Vec<&Object> = doc.objects.values().collect();
    while let Some(object) = waiting.pop() {
        let dict = match object {
            Object::Array(items) => {
                if let [Object::Name(kind), Object::Reference(id), ..] = items.as_slice()
                    && kind == b"ICCBased"
                {
                    skipped.insert(*id);
                }
                waiting.extend(items);
                continue;
            }
            Object::Dictionary(dict) => dict,
            Object::Stream(stream) => &stream.dict,
            _ => continue,
        };
        for (key, value) in dict {
            let binary = matches!(
                key.as_slice(),
                b"FontFile"
                    | b"FontFile2"
                    | b"FontFile3"
                    | b"ToUnicode"
                    | b"CIDToGIDMap"
                    | b"CIDSet"
                    | b"Encoding"
                    | b"DestOutputProfile"
            );
            match value {
                Object::Reference(id) if binary => {
                    skipped.insert(*id);
                }
                other => waiting.push(other),
            }
        }
    }
    skipped
}

fn check_objects(
    doc: &Document,
    terms: &[Term<'_>],
    outside: &HashSet<ObjectId>,
    homes: &HashMap<ObjectId, usize>,
    problems: &mut BTreeSet<String>,
) {
    if terms.is_empty() {
        return;
    }
    let skipped = skipped_streams(doc);
    let destinations = doc
        .catalog()
        .ok()
        .and_then(|catalog| catalog.get(b"Dests").ok())
        .map(|dests| resolve(doc, dests));
    let mut content = HashSet::new();
    for page in page_ids(doc) {
        match inherited(doc, page, b"Contents") {
            Some(Object::Reference(id)) => {
                content.insert(id);
                if let Ok(Object::Array(parts)) = doc.get_object(id) {
                    content.extend(parts.iter().filter_map(|part| part.as_reference().ok()));
                }
            }
            Some(Object::Array(parts)) => {
                content.extend(parts.iter().filter_map(|part| part.as_reference().ok()));
            }
            _ => {}
        }
    }
    let report = |problems: &mut BTreeSet<String>, bytes: &[u8], place: &str| {
        for term in terms.iter().filter(|term| holds(bytes, term)) {
            problems.insert(format!("{} {STILL_STORED} {place}", term.label));
        }
    };
    if let Some(Object::Dictionary(entries)) = destinations {
        for (key, _) in entries {
            report(problems, key, "the document itself, in a destination name");
        }
    }
    for (id, object) in &doc.objects {
        let mut found = Vec::new();
        strings(object, false, &mut found);
        let place = home(homes, *id);
        for bytes in found {
            report(problems, bytes, &place);
        }
        let Object::Stream(stream) = object else {
            continue;
        };
        let picture = stream
            .dict
            .get(b"Subtype")
            .and_then(Object::as_name)
            .is_ok_and(|name| name == b"Image");
        let numeric = [&b"FunctionType"[..], b"ShadingType"]
            .iter()
            .any(|key| stream.dict.has(key));
        let internal = stream.dict.has_type(b"ObjStm") || stream.dict.has_type(b"XRef");
        if picture || numeric || internal || skipped.contains(id) || outside.contains(id) {
            continue;
        }
        let Ok(data) = stream.decompressed_content() else {
            problems.insert(format!("{place} has data that could not be decompressed"));
            continue;
        };
        if !content.contains(id) && !is_drawing(stream) {
            report(problems, &data, &place);
            continue;
        }
        let Ok(decoded) = Content::decode(&data) else {
            problems.insert(format!(
                "{place} has drawing instructions that could not be read"
            ));
            continue;
        };
        for operation in &decoded.operations {
            let mut found = Vec::new();
            for operand in &operation.operands {
                if matches!(operand, Object::Dictionary(_)) {
                    strings(operand, false, &mut found);
                }
            }
            for bytes in found {
                report(
                    problems,
                    bytes,
                    &format!("{place}, in text that is not drawn"),
                );
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Typeface {
    Known(u128),
    Unnamed(usize),
}

#[derive(Clone)]
struct Atom {
    c: char,
    sure: bool,
    font: Typeface,
    x: f64,
    y: f64,
    width: f64,
    size: f64,
    angle: i32,
    glyph: usize,
    ink: Option<Rect>,
}

impl Atom {
    fn middle(&self) -> Point {
        let (sin, cos) = f64::from(self.angle).to_radians().sin_cos();
        let (x, y) = (self.x + 0.5 * self.width, self.y - 0.3 * self.size);
        Point::new(x * cos - y * sin, x * sin + y * cos)
    }

    fn source(&self, sheet: usize) -> (usize, Typeface) {
        match self.font {
            Typeface::Known(_) => (0, self.font),
            Typeface::Unnamed(_) => (sheet, self.font),
        }
    }

    fn end(&self) -> f64 {
        self.x + self.width
    }
}

fn meaningless(c: char) -> bool {
    c.is_control()
        || c.is_whitespace()
        || c == UNKNOWN
        || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}')
}

fn replaced(glyph: &Glyph<'_>) -> bool {
    match glyph {
        Glyph::Outline(outline) => outline.font_data().is_none(),
        Glyph::Type3(_) => false,
    }
}

fn draws_nothing(glyph: &Glyph<'_>) -> bool {
    match glyph {
        Glyph::Outline(outline) => {
            outline.glyph_id() != GlyphId::NOTDEF && outline.outline().elements().is_empty()
        }
        Glyph::Type3(_) => false,
    }
}

fn symbol(c: char) -> char {
    match u32::from(c) {
        code @ (0xF020..=0xF07E | 0xF0A0..=0xF0FF | 0xF720..=0xF77E | 0xF7A0..=0xF7FF) => {
            char::from((code & 0xFF) as u8)
        }
        _ => c,
    }
}

#[derive(Default)]
struct Sheet {
    runs: usize,
    glyphs: usize,
    atoms: Vec<Atom>,
    order: Vec<usize>,
}

impl<'a> Device<'a> for Sheet {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode) {}
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, mode: &DrawMode) {
        self.runs += 1;
        let font = run
            .glyphs()
            .first()
            .and_then(|glyph| match &**glyph {
                Glyph::Outline(outline) => outline.font_data(),
                Glyph::Type3(_) => None,
            })
            .map_or(Typeface::Unnamed(self.runs), |data| {
                Typeface::Known(data.cache_key)
            });
        let downward = run.writing_mode() == WritingMode::Vertical;
        for glyph in run.glyphs() {
            let number = self.glyphs;
            self.glyphs += 1;
            let text = match glyph.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(text)) => text,
                None => String::new(),
            };
            let space = !text.is_empty() && text.chars().all(char::is_whitespace);
            let known = !text.chars().all(meaningless);
            let empty = draws_nothing(glyph);
            if space && (empty || matches!(&**glyph, Glyph::Type3(_))) {
                continue;
            }
            let text = match (known, empty) {
                (true, _) => text,
                (false, true) => BLANK.to_string(),
                (false, false) => UNKNOWN.to_string(),
            };
            let after_digit = self
                .atoms
                .last()
                .is_some_and(|atom| atom.c.is_ascii_digit());
            let letters: Vec<(char, bool)> = text
                .nfkd()
                .filter(|c| !is_combining_mark(*c) && !c.is_whitespace() && !lone_accent(*c))
                .map(alike)
                .map(|c| match c {
                    '\u{ad}' if after_digit => ('-', true),
                    BLANK => (BLANK, false),
                    c if symbol(c) != c => (symbol(c), false),
                    '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..='\u{10ffff}' => (UNKNOWN, false),
                    c if meaningless(c) => (UNKNOWN, false),
                    c => (c, true),
                })
                .collect();
            if letters.is_empty() {
                continue;
            }
            let matrix = props.transform * glyph.transform();
            let origin = matrix * Point::ORIGIN;
            let advance = match &**glyph {
                Glyph::Outline(outline) => outline.advance_width(),
                Glyph::Type3(glyph) => glyph.advance_width(),
            }
            .map_or(500.0, f64::from);
            let up = matrix * Point::new(0.0, 1000.0) - origin;
            let mut along = matrix * Point::new(advance, 0.0) - origin;
            let mut direction = matrix * Point::new(1000.0, 0.0) - origin;
            if downward {
                (along, direction) = (-up, -up);
            }
            let ink = ink(glyph, glyph.transform(), &props, mode, Affine::IDENTITY);
            let mut size = up.hypot().max(0.1);
            if matches!(&**glyph, Glyph::Type3(_)) {
                let drawn = ink.map_or(0.0, |ink| ink.width().max(ink.height()));
                let likely = drawn.max(1.5 * along.hypot());
                if likely > 1.5 * size {
                    size = likely;
                }
            }
            let angle = direction.y.atan2(direction.x).to_degrees().round() as i32;
            let (sin, cos) = f64::from(angle).to_radians().sin_cos();
            let (x, y) = (
                origin.x * cos + origin.y * sin,
                origin.y * cos - origin.x * sin,
            );
            let mut reach = along.hypot();
            let ratio = direction.hypot() / up.hypot();
            if !downward && replaced(glyph) && (ratio - 1.0).abs() > 0.01 {
                let upright = Affine::rotate(-f64::from(angle).to_radians());
                let right = ink.map_or(0.0, |ink| upright.transform_rect_bbox(ink).x1 - x);
                let plain = advance / 1000.0 * up.hypot();
                reach = if ratio > 1.0 {
                    plain.max(right)
                } else {
                    reach.max(right.min(plain))
                };
            }
            let width = reach / letters.len() as f64;
            for (index, (c, sure)) in letters.into_iter().enumerate() {
                self.atoms.push(Atom {
                    c,
                    sure,
                    font,
                    x: x + width * index as f64,
                    y,
                    width,
                    size,
                    angle: angle.rem_euclid(360),
                    glyph: number,
                    ink,
                });
            }
        }
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

impl Sheet {
    fn read(page: &Page<'_>) -> Self {
        let (width, height) = page.render_dimensions();
        let cache = InterpreterCache::new();
        let mut context = Interpreter::new(
            page.initial_transform(true).to_kurbo(),
            Rect::new(0.0, 0.0, f64::from(width), f64::from(height)),
            &cache,
            page.xref(),
            InterpreterSettings::default(),
        );
        let mut sheet = Self::default();
        interpret(page, &mut context, &mut sheet);
        Self::arranged(sheet.atoms)
    }

    fn arranged(atoms: Vec<Atom>) -> Self {
        let mut order: Vec<usize> = (0..atoms.len()).collect();
        order.sort_by(|a, b| {
            let (a, b) = (&atoms[*a], &atoms[*b]);
            a.angle.cmp(&b.angle).then(a.y.total_cmp(&b.y))
        });
        Self {
            runs: 0,
            glyphs: 0,
            atoms,
            order,
        }
    }

    fn seen_only(&self) -> Self {
        let atoms = self.atoms.iter().filter(|atom| atom.c != BLANK);
        Self::arranged(atoms.cloned().collect())
    }

    fn level(&self, at: usize) -> impl Iterator<Item = usize> + '_ {
        let from = &self.atoms[at];
        let reach = 0.45 * from.size;
        let key = |other: &usize| {
            let other = &self.atoms[*other];
            (other.angle, other.y)
        };
        let start = self
            .order
            .partition_point(|other| key(other) < (from.angle, from.y - reach));
        self.order[start..]
            .iter()
            .copied()
            .take_while(move |other| key(other) <= (from.angle, from.y + reach))
            .filter(move |other| *other != at)
    }

    fn gap(&self, from: usize, to: usize) -> f64 {
        let (from, to) = (&self.atoms[from], &self.atoms[to]);
        (to.x - from.end()) / from.size.min(to.size)
    }

    fn after(&self, at: usize, most: f64) -> Vec<(usize, f64)> {
        let mut next: Vec<(usize, f64)> = self
            .level(at)
            .map(|other| (other, self.gap(at, other)))
            .filter(|(_, gap)| (-0.25..=most).contains(gap))
            .collect();
        next.sort_by(|a, b| a.1.total_cmp(&b.1));
        let clear = next
            .iter()
            .filter(|(_, gap)| *gap >= -0.1)
            .map(|(other, _)| self.atoms[*other].end())
            .fold(f64::INFINITY, f64::min);
        let size = self.atoms[at].size;
        next.retain(|(other, _)| self.atoms[*other].x <= clear - 0.1 * size);
        next
    }

    fn ends_line(&self, at: usize) -> bool {
        !self
            .level(at)
            .any(|other| (-0.15..=1.2).contains(&self.gap(at, other)))
    }

    fn starts_line(&self, at: usize) -> bool {
        !self
            .level(at)
            .any(|other| (-0.15..=1.2).contains(&self.gap(other, at)))
    }

    fn starts(&self) -> Vec<usize> {
        self.order
            .iter()
            .copied()
            .filter(|at| self.starts_line(*at))
            .collect()
    }

    fn line_from(&self, start: usize) -> String {
        let mut text = String::new();
        let mut at = start;
        let mut before = None;
        let mut used = HashSet::new();
        while used.insert(at) {
            text.push(self.atoms[at].c);
            let next = self.after(at, 3.0).into_iter().min_by(|a, b| {
                a.1.abs()
                    .total_cmp(&b.1.abs())
                    .then(a.0.abs_diff(at).cmp(&b.0.abs_diff(at)))
            });
            let Some((next, gap)) = next else {
                break;
            };
            let paced = before.is_some_and(|before: f64| (before - gap).abs() < 0.1);
            if gap > NEAR && !paced {
                text.push(' ');
            }
            before = Some(gap);
            at = next;
        }
        text
    }

    fn spells_loosely(&self, literal: &Literal) -> bool {
        let wanted: Vec<char> = steps(literal)
            .into_iter()
            .filter_map(|step| match step {
                Step::Letter(c) => Some(c),
                Step::Break => None,
            })
            .filter(|c| !mark(*c))
            .collect();
        let edges = literal.whole_word || wanted.len() < FEWEST_LOOSE_LETTERS;
        let as_drawn: Vec<usize> = (0..self.atoms.len()).collect();
        let letters = |mut order: Vec<usize>| {
            order.retain(|index| !mark(self.atoms[*index].c));
            order
        };
        wanted.len() > 1
            && [letters(as_drawn), letters(self.as_read())]
                .iter()
                .any(|order| {
                    order.windows(wanted.len()).enumerate().any(|(at, group)| {
                        let spelled = group.iter().zip(&wanted).all(|(index, c)| {
                            same(self.atoms[*index].c, *c, literal.case_sensitive)
                        });
                        let clear = |next: Option<usize>| {
                            next.is_none_or(|next| {
                                next == 0 || self.parted(order[next - 1], order[next])
                            })
                        };
                        let end = at + group.len();
                        spelled
                            && (!edges
                                || (clear(Some(at)) && clear((end < order.len()).then_some(end))))
                    })
                })
    }

    fn as_read(&self) -> Vec<usize> {
        let mut lines: Vec<Vec<usize>> = Vec::new();
        for at in &self.order {
            let atom = &self.atoms[*at];
            let joins = lines
                .last()
                .and_then(|line| line.first())
                .map(|first| &self.atoms[*first])
                .is_some_and(|first| {
                    first.angle == atom.angle
                        && atom.y - first.y <= 0.45 * first.size.max(atom.size)
                });
            match lines.last_mut() {
                Some(line) if joins => line.push(*at),
                _ => lines.push(vec![*at]),
            }
        }
        for line in &mut lines {
            line.sort_by(|a, b| self.atoms[*a].x.total_cmp(&self.atoms[*b].x));
        }
        lines.concat()
    }

    fn parted(&self, from: usize, to: usize) -> bool {
        let (before, after) = (&self.atoms[from], &self.atoms[to]);
        before.angle != after.angle
            || (before.y - after.y).abs() > 0.45 * before.size
            || !(-0.5..=NEAR).contains(&self.gap(from, to))
    }

    fn distrust(&self, index: usize, fonts: &HashSet<(usize, Typeface)>) -> Self {
        let atoms = self.atoms.iter().cloned().map(|mut atom| {
            atom.sure &= !fonts.contains(&atom.source(index));
            atom
        });
        Self::arranged(atoms.collect())
    }

    fn unreadable(&self, custom: bool) -> bool {
        (0..self.atoms.len())
            .filter(|at| !self.atoms[*at].sure)
            .any(|at| {
                let blank = self.atoms[at].c == BLANK;
                (custom && !blank) || self.level(at).any(|other| self.may_join(at, other, blank))
            })
    }

    fn may_join(&self, at: usize, other: usize, blank: bool) -> bool {
        let after = self.gap(at, other) >= self.gap(other, at);
        let distance = |from: usize, to: usize| {
            if after {
                self.gap(from, to)
            } else {
                self.gap(to, from)
            }
        };
        let gap = distance(at, other);
        let next = &self.atoms[other];
        if !(-0.25..=1.2).contains(&gap) {
            return false;
        }
        if blank || next.c == BLANK {
            return !next.sure;
        }
        let paced = || {
            self.level(other)
                .filter(|third| *third != at)
                .map(|third| distance(other, third))
                .filter(|next| *next >= -0.25)
                .min_by(f64::total_cmp)
                .is_some_and(|next| (next - gap).abs() <= 0.15)
        };
        !next.sure || gap <= NEAR || paced()
    }
}

struct Outline {
    starts: Vec<usize>,
    top: HashSet<usize>,
}

impl Outline {
    fn of(sheet: &Sheet) -> Self {
        let starts = sheet.starts();
        let top = starts
            .iter()
            .copied()
            .filter(|at| {
                let from = &sheet.atoms[*at];
                let mut above: Vec<f64> = starts
                    .iter()
                    .map(|other| &sheet.atoms[*other])
                    .filter(|other| {
                        other.angle == from.angle
                            && other.y < from.y - 0.5 * from.size
                            && (other.x - from.x).abs() <= 3.0 * from.size
                    })
                    .map(|other| other.y)
                    .collect();
                above.sort_by(f64::total_cmp);
                above.dedup_by(|a, b| (*a - *b).abs() < 0.5 * from.size);
                above.len() < 4
            })
            .collect();
        Self { starts, top }
    }
}

type Spot = (usize, usize);

struct Walk<'a> {
    sheets: &'a [Sheet],
    outlines: &'a [Outline],
    steps: Vec<Step>,
    literal: &'a Literal,
    guess: bool,
    seen: HashSet<(Spot, usize, i32, u8)>,
}

impl Walk<'_> {
    fn atom(&self, (sheet, at): Spot) -> &Atom {
        &self.sheets[sheet].atoms[at]
    }

    fn wraps(&self, (sheet, at): Spot) -> Vec<Spot> {
        if !self.sheets[sheet].ends_line(at) {
            return Vec::new();
        }
        let from = self.atom((sheet, at));
        let mut next = Vec::new();
        for on in [sheet, sheet + 1] {
            let Some(outline) = self.outlines.get(on) else {
                continue;
            };
            next.extend(outline.starts.iter().copied().filter_map(|start| {
                let to = self.atom((on, start));
                let below = to.y - from.y;
                let line = on == sheet
                    && to.angle == from.angle
                    && to.x <= from.x
                    && below > 0.5 * from.size
                    && below <= 2.6 * from.size;
                let column = on == sheet && to.x > from.x + from.size && below < 0.0;
                let page = on != sheet;
                (line || ((column || page) && outline.top.contains(&start))).then_some((on, start))
            }));
        }
        next
    }

    fn bounded(&self, (sheet, at): Spot, before: bool) -> bool {
        if !self.literal.whole_word {
            return true;
        }
        let sheet = &self.sheets[sheet];
        !sheet.level(at).any(|other| {
            let gap = if before {
                sheet.gap(other, at)
            } else {
                sheet.gap(at, other)
            };
            let next = &sheet.atoms[other];
            (-0.15..=NEAR).contains(&gap) && next.sure && wordy(next.c)
        })
    }

    fn onward(&mut self, spot: Spot, step: usize, pace: Option<f64>, held: u8) -> bool {
        let bucket = pace.map_or(-1000, |pace| (pace * 10.0).round() as i32);
        if !self.seen.insert((spot, step, bucket, held)) {
            return false;
        }
        let (sheet, at) = spot;
        let joined = self.guess
            && !self.atom(spot).sure
            && held < MOST_LETTERS_IN_ONE
            && matches!(self.steps.get(step + 1), Some(Step::Letter(_)));
        if joined && self.onward(spot, step + 1, pace, held + 1) {
            return true;
        }
        match self.steps.get(step + 1).copied() {
            None => {
                let letters = self
                    .steps
                    .iter()
                    .filter(|step| matches!(step, Step::Letter(_)))
                    .count();
                let loose = letters == 2 && pace.is_some_and(|pace| pace > NEAR);
                let lone = letters > 1 && usize::from(held) >= letters;
                !loose && !lone && self.bounded(spot, false)
            }
            Some(Step::Break) => {
                let Some(Step::Letter(wanted)) = self.steps.get(step + 2).copied() else {
                    return false;
                };
                let mut next: Vec<Spot> = self.sheets[sheet]
                    .after(at, 4.0)
                    .into_iter()
                    .map(|(other, _)| (sheet, other))
                    .collect();
                next.extend(self.wraps(spot));
                next.into_iter()
                    .any(|spot| self.fits(spot, wanted) && self.onward(spot, step + 2, pace, 1))
            }
            Some(Step::Letter(wanted)) => {
                for (other, gap) in self.sheets[sheet].after(at, 1.2) {
                    let steady = match pace {
                        None => true,
                        Some(pace) if pace <= NEAR => gap <= NEAR,
                        Some(pace) => (gap - pace).abs() <= 0.15,
                    };
                    let spot = (sheet, other);
                    if steady
                        && self.fits(spot, wanted)
                        && self.onward(spot, step + 1, pace.or(Some(gap)), 1)
                    {
                        return true;
                    }
                    let c = self.atom(spot).c;
                    if (dash(c) || c == '\u{ad}') && gap <= 1.0 {
                        for spot in self.wraps(spot) {
                            if self.fits(spot, wanted) && self.onward(spot, step + 1, pace, 1) {
                                return true;
                            }
                        }
                    }
                }
                false
            }
        }
    }

    fn fits(&self, spot: Spot, wanted: char) -> bool {
        let c = self.atom(spot).c;
        (self.guess && !self.atom(spot).sure) || same(c, wanted, self.literal.case_sensitive)
    }

    fn found_on(&mut self) -> Vec<usize> {
        let Some(Step::Letter(first)) = self.steps.first().copied() else {
            return Vec::new();
        };
        self.seen.clear();
        (0..self.sheets.len())
            .filter(|sheet| {
                (0..self.sheets[*sheet].atoms.len()).any(|at| {
                    let spot = (*sheet, at);
                    self.fits(spot, first)
                        && self.bounded(spot, true)
                        && self.onward(spot, 0, None, 1)
                })
            })
            .collect()
    }
}

fn check_sheets(
    sheets: &[Sheet],
    terms: &[Term<'_>],
    place: &dyn Fn(usize) -> String,
    problems: &mut BTreeSet<String>,
) {
    if terms.is_empty() {
        return;
    }
    let doubtful: HashSet<(usize, Typeface)> = sheets
        .iter()
        .enumerate()
        .flat_map(|(index, sheet)| {
            sheet
                .atoms
                .iter()
                .filter(|atom| !atom.sure && atom.c != BLANK)
                .map(move |atom| atom.source(index))
        })
        .collect();
    let sheets: Vec<Sheet> = sheets
        .iter()
        .enumerate()
        .map(|(index, sheet)| sheet.distrust(index, &doubtful))
        .collect();
    let sheets = sheets.as_slice();
    let undecided = |index: usize| format!("{} has text that cannot be decoded", place(index));
    let custom = terms
        .iter()
        .filter_map(|term| match term.wanted {
            Wanted::Pattern { custom, .. } => Some(custom),
            Wanted::Literal(_) => None,
        })
        .max();
    if let Some(custom) = custom {
        for (index, _) in sheets
            .iter()
            .enumerate()
            .filter(|(_, sheet)| sheet.unreadable(custom))
        {
            problems.insert(undecided(index));
        }
    }
    let all = sheets;
    let sheets: Vec<Sheet> = all.iter().map(Sheet::seen_only).collect();
    let sheets = sheets.as_slice();
    let outlines: Vec<Outline> = sheets.iter().map(Outline::of).collect();
    let blanks = all
        .iter()
        .any(|sheet| sheet.atoms.iter().any(|atom| atom.c == BLANK));
    let all_outlines: Vec<Outline> = if blanks {
        all.iter().map(Outline::of).collect()
    } else {
        Vec::new()
    };
    let mut lines: HashMap<usize, Vec<String>> = HashMap::new();
    for term in terms {
        match &term.wanted {
            Wanted::Literal(literal) => {
                let mut walk = Walk {
                    sheets,
                    outlines: &outlines,
                    steps: steps(literal),
                    literal,
                    guess: false,
                    seen: HashSet::new(),
                };
                let found = walk.found_on();
                walk.guess = true;
                let mut unsure = walk.found_on();
                if blanks {
                    walk.sheets = all;
                    walk.outlines = &all_outlines;
                    unsure.extend(walk.found_on());
                }
                for index in &found {
                    problems.insert(format!("{} is still on {}", term.label, place(*index)));
                }
                for index in unsure.into_iter().filter(|index| !found.contains(index)) {
                    problems.insert(undecided(index));
                }
                for (index, _) in sheets
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| !found.contains(index))
                    .filter(|(_, sheet)| sheet.spells_loosely(literal))
                {
                    problems.insert(format!(
                        "look at {}: it has the letters of {} in order with gaps or marks between them; if that is the term, cover it with `areas`, and only if it is not, pass `allow_unverified`",
                        place(index),
                        term.label
                    ));
                }
            }
            Wanted::Pattern { .. } => {
                for (index, sheet) in sheets.iter().enumerate() {
                    let lines = lines.entry(index).or_insert_with(|| {
                        outlines[index]
                            .starts
                            .iter()
                            .map(|start| sheet.line_from(*start))
                            .collect()
                    });
                    if lines.iter().any(|line| matched(line, &term.wanted)) {
                        problems.insert(format!("{} is still on {}", term.label, place(index)));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Atom, BLANK, Limits, Literal, Outline, Sheet, Step, Term, Typeface, UNKNOWN, Wanted,
        check_sheets, plain, steps, stored,
    };

    fn sheet(lines: &[(f64, f64, f64, &str)]) -> Sheet {
        let mut sheet = Sheet::default();
        for (x, y, spacing, text) in lines {
            for (index, c) in text.chars().enumerate() {
                if c != ' ' {
                    sheet.atoms.push(Atom {
                        c,
                        sure: c != UNKNOWN && c != BLANK,
                        font: Typeface::Unnamed(index),
                        x: x + index as f64 * (6.0 + spacing),
                        y: *y,
                        width: 6.0,
                        size: 10.0,
                        angle: 0,
                        glyph: index,
                        ink: None,
                    });
                }
            }
        }
        let atoms = &sheet.atoms;
        let mut order: Vec<usize> = (0..atoms.len()).collect();
        order.sort_by(|a, b| atoms[*a].y.total_cmp(&atoms[*b].y));
        sheet.order = order;
        sheet
    }

    fn literal(text: &str) -> Literal {
        Literal {
            text: text.to_owned(),
            case_sensitive: false,
            whole_word: false,
        }
    }

    fn problems(sheets: &[Sheet], text: &str) -> std::collections::BTreeSet<String> {
        let wanted = literal(text);
        let terms = [Term {
            label: "term",
            wanted: Wanted::Literal(&wanted),
        }];
        let mut problems = std::collections::BTreeSet::new();
        check_sheets(sheets, &terms, &|_| "page".to_owned(), &mut problems);
        problems
    }

    fn flagged(sheets: &[Sheet], text: &str) -> bool {
        !problems(sheets, text).is_empty()
    }

    #[test]
    fn walks_doubled_spaced_wrapped_and_split_words() {
        let cases = [
            vec![sheet(&[(10.0, 10.0, 0.0, "met Agent Smith today")])],
            vec![sheet(&[
                (10.0, 10.0, 0.0, "Agent Smith"),
                (11.0, 11.0, 0.0, "Agent Smith"),
            ])],
            vec![sheet(&[
                (10.0, 10.0, 0.0, "Agent Smith"),
                (10.0, 10.0, 0.0, "DRAFT COPY"),
            ])],
            vec![sheet(&[(10.0, 10.0, 5.0, "Agent Smith")])],
            vec![sheet(&[
                (10.0, 10.0, 0.0, "met Agent Smi-"),
                (10.0, 22.0, 0.0, "th today"),
            ])],
            vec![sheet(&[
                (10.0, 10.0, 0.0, "we met Agent"),
                (10.0, 22.0, 0.0, "Smith today"),
            ])],
            vec![sheet(&[
                (10.0, 500.0, 0.0, "we met Agent"),
                (300.0, 10.0, 0.0, "Smith today"),
            ])],
            vec![
                sheet(&[(10.0, 700.0, 0.0, "we met Agent")]),
                sheet(&[(10.0, 10.0, 0.0, "Smith today")]),
            ],
        ];
        for (index, sheets) in cases.iter().enumerate() {
            assert!(flagged(sheets, "agent smith"), "case {index}");
        }
    }

    #[test]
    fn leaves_other_text_alone() {
        let page = [sheet(&[
            (10.0, 10.0, 0.0, "hi there in dia navy"),
            (10.0, 22.0, 0.0, "Agent X Smith"),
        ])];
        for term in ["ei", "agent smith", "smithson"] {
            assert!(!flagged(&page, term), "{term}");
        }
        assert_eq!(Outline::of(&page[0]).starts.len(), 2);
    }

    #[test]
    fn letters_that_meet_across_gaps_are_reported_apart_from_matches() {
        let page = [sheet(&[(10.0, 10.0, 0.0, "hi there in dia navy")])];
        let found = problems(&page, "diana");
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found
                .iter()
                .all(|problem| problem.contains("it has the letters of")),
            "{found:?}"
        );
        assert!(!flagged(&page, "iana"));
    }

    #[test]
    fn unreadable_letters_count_only_where_the_term_could_be() {
        let page = |text: &str| [sheet(&[(10.0, 10.0, 0.0, text)])];
        assert!(flagged(&page("met Ag\u{fffd}nt Smith"), "agent smith"));
        assert!(flagged(&page(&"\u{fffd}".repeat(20)), "agent"));
        assert!(!flagged(
            &page("\u{fffd}First \u{fffd} point"),
            "agent smith"
        ));
        assert!(!flagged(&page("\u{fffd}"), "bob"));
        assert!(!flagged(&page("\u{fffd}"), "agent"));
    }

    #[test]
    fn unreadable_letters_count_doubled_spaced_split_and_joined() {
        let gone = |count: usize| UNKNOWN.to_string().repeat(count);
        let half = format!("Agent {}", gone(5));
        let cases = [
            vec![sheet(&[(10.0, 10.0, 0.0, &half), (11.0, 11.0, 0.0, &half)])],
            vec![sheet(&[(10.0, 10.0, 5.0, &half)])],
            vec![sheet(&[(10.0, 10.0, 5.0, &gone(10))])],
            vec![sheet(&[
                (10.0, 10.0, 0.0, "met Agent"),
                (10.0, 22.0, 0.0, &gone(5)),
            ])],
            vec![sheet(&[
                (10.0, 10.0, 0.0, &gone(5)),
                (10.0, 22.0, 0.0, "Smith met"),
            ])],
            vec![sheet(&[
                (10.0, 10.0, 0.0, &format!("met Agent {}-", gone(3))),
                (10.0, 22.0, 0.0, "th today"),
            ])],
            vec![
                sheet(&[(10.0, 10.0, 0.0, "met Agent")]),
                sheet(&[(10.0, 10.0, 0.0, &gone(5))]),
            ],
            vec![sheet(&[(10.0, 10.0, 0.0, "Ag\u{fffd}t Smith")])],
            vec![sheet(&[(10.0, 10.0, 0.0, &BLANK.to_string().repeat(10))])],
        ];
        for (index, sheets) in cases.iter().enumerate() {
            assert!(flagged(sheets, "agent smith"), "case {index}");
        }
        let blank = format!("First{BLANK}point{BLANK}here");
        assert!(!flagged(
            &[sheet(&[(10.0, 10.0, 0.0, &blank)])],
            "agent smith"
        ));
    }

    #[test]
    fn a_font_with_unreadable_letters_is_not_trusted_elsewhere() {
        let mut page = sheet(&[
            (10.0, 10.0, 0.0, "XXXXXXXXXXX"),
            (10.0, 60.0, 0.0, "\u{fffd}"),
        ]);
        assert!(!flagged(std::slice::from_ref(&page), "agent smith"));
        for atom in &mut page.atoms {
            atom.font = Typeface::Known(7);
        }
        assert!(flagged(&[page], "agent smith"));
    }

    #[test]
    fn patterns_stop_at_letters_that_could_belong_to_a_match() {
        let regex = regex::Regex::new(r"\w+@\w+").unwrap();
        let stops = |text: &str, spacing: f64, custom: bool| {
            let terms = [Term {
                label: "pattern",
                wanted: Wanted::Pattern {
                    regex: &regex,
                    folded: None,
                    limits: Limits::default(),
                    custom,
                },
            }];
            let mut problems = std::collections::BTreeSet::new();
            let sheets = [sheet(&[(10.0, 10.0, spacing, text)])];
            check_sheets(&sheets, &terms, &|_| "page".to_owned(), &mut problems);
            !problems.is_empty()
        };
        for custom in [false, true] {
            for text in [
                "ann\u{fffd}corp",
                "ann\u{fffd}",
                "\u{fffd}\u{fffd}\u{fffd}",
                "a\u{fdd0}\u{fdd0}b",
            ] {
                assert!(stops(text, 0.0, custom), "{text:?}");
            }
            assert!(stops("ann\u{fffd}corp", 5.0, custom));
            assert!(!stops("ann\u{fdd0}met joe", 0.0, custom));
        }
        assert!(!stops("\u{fffd} First point", 0.0, false));
        assert!(stops("\u{fffd} First point", 0.0, true));
    }

    #[test]
    fn finds_terms_in_stored_text() {
        for text in [
            "x Agent Smith y",
            "q=Agent+Smith",
            "agent_smith",
            "Agent Smi-\nth",
            "AGENT\u{a0}SMITH",
        ] {
            assert!(stored(&plain(text), &literal("Agent Smith")), "{text}");
        }
        assert!(!stored(&plain("Agent X Smith"), &literal("Agent Smith")));
        assert_eq!(steps(&literal(" a  b ")).len(), 3);
        assert!(steps(&literal("a b"))[1] == Step::Break);
    }
}
