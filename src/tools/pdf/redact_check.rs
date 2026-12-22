use std::collections::{BTreeSet, HashMap, HashSet};

use anyhow::{Context, Result};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context as Interpreter, Device, DrawMode, DrawProps, Image,
    ImageDrawProps, InterpreterCache, InterpreterSettings, SoftMask, font::Glyph, font::GlyphId,
    font::GlyphRun, interpret_page,
};
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::{BezPath, Point, Rect};
use lopdf::content::Content;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};
use regex::Regex;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use super::common::{page_ids, resolve};
use super::draw::{Rgb, inherited};
use super::render::{Renderer, open_pdf_bytes};

const NEAR: f64 = 0.18;
const STILL_STORED: &str = "is still stored in";
const UNKNOWN: char = '\u{fffd}';
const BLANK: char = '\u{fdd0}';
const MOST_LETTERS_IN_ONE: u8 = 3;

pub struct Literal {
    pub text: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
}

pub enum Wanted<'a> {
    Literal(&'a Literal),
    Pattern {
        regex: &'a Regex,
        min_digits: usize,
        custom: bool,
    },
}

pub struct Term<'a> {
    pub label: &'a str,
    pub wanted: Wanted<'a>,
}

pub struct Covered<'a> {
    pub boxes: &'a [(u32, [f64; 4])],
    pub color: Rgb,
}

pub struct Report {
    pub problems: Vec<String>,
    pub pages_with_pictures: Vec<u32>,
}

pub fn check(
    bytes: &[u8],
    terms: &[Term<'_>],
    selected: &[bool],
    covered: &Covered<'_>,
    label: &str,
) -> Result<Report> {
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
    let mut pictures = Vec::new();
    for (index, page) in pdf.pages().iter().enumerate() {
        let number = index as u32 + 1;
        let wanted = selected.get(index).copied().unwrap_or(false);
        let sheet = if wanted {
            Sheet::read(page)
        } else {
            Sheet::default()
        };
        if sheet.pictures && !covered.boxes.iter().any(|(on, _)| *on == number) {
            pictures.push(number);
        }
        sheets.push(sheet);
    }
    let place = |index: usize| format!("page {}", index + 1);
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
    let finished = open_pdf_bytes(bytes.to_vec(), None, label)?;
    check_boxes(&finished, covered, &mut problems)?;
    Ok(Report {
        problems: problems.into_iter().collect(),
        pages_with_pictures: pictures,
    })
}

fn check_boxes(
    pdf: &hayro::hayro_syntax::Pdf,
    covered: &Covered<'_>,
    problems: &mut BTreeSet<String>,
) -> Result<()> {
    let color = covered.color.map(|part| (part * 255.0).round() as i32);
    let renderer = Renderer::new();
    let mut current: Option<(u32, image::RgbaImage)> = None;
    for (number, [x, y, w, h]) in covered.boxes {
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
        let span = |from: f64, length: f64, limit: u32| {
            let start = (from + 1.0).ceil().clamp(0.0, f64::from(limit)) as u32;
            let end = (from + length - 1.0).floor().clamp(0.0, f64::from(limit)) as u32;
            start..end
        };
        let bare = span(*y, *h, image.height()).any(|row| {
            span(*x, *w, image.width()).any(|column| {
                let pixel = image.get_pixel(column, row).0;
                (0..3).any(|part| (i32::from(pixel[part]) - color[part]).abs() > 48)
            })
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
        .filter(|c| !is_combining_mark(*c) && *c != '\u{ad}')
        .collect()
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
            regex, min_digits, ..
        } => regex.find_iter(text).any(|found| {
            let digits = found.as_str().chars().filter(char::is_ascii_digit).count();
            !found.as_str().trim().is_empty() && digits >= *min_digits
        }),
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

#[derive(Clone)]
struct Atom {
    c: char,
    sure: bool,
    x: f64,
    y: f64,
    width: f64,
    size: f64,
    angle: i32,
}

impl Atom {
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
    atoms: Vec<Atom>,
    order: Vec<usize>,
    pictures: bool,
}

impl<'a> Device<'a> for Sheet {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode) {}
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for glyph in run.glyphs() {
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
            let letters: Vec<(char, bool)> = text
                .nfkd()
                .filter(|c| !is_combining_mark(*c) && !c.is_whitespace())
                .map(|c| match c {
                    BLANK => (BLANK, false),
                    c if symbol(c) != c => (symbol(c), false),
                    '\u{e000}'..='\u{f8ff}' => (UNKNOWN, false),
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
            let along = matrix * Point::new(advance, 0.0) - origin;
            let direction = matrix * Point::new(1000.0, 0.0) - origin;
            let up = matrix * Point::new(0.0, 1000.0) - origin;
            let angle = direction.y.atan2(direction.x).to_degrees().round() as i32;
            let (sin, cos) = f64::from(angle).to_radians().sin_cos();
            let width = along.hypot() / letters.len() as f64;
            let (x, y) = (
                origin.x * cos + origin.y * sin,
                origin.y * cos - origin.x * sin,
            );
            for (index, (c, sure)) in letters.into_iter().enumerate() {
                self.atoms.push(Atom {
                    c,
                    sure,
                    x: x + width * index as f64,
                    y,
                    width,
                    size: up.hypot().max(0.1),
                    angle: angle.rem_euclid(360),
                });
            }
        }
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {
        self.pictures = true;
    }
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
        interpret_page(page, &mut context, &mut sheet);
        Self::arranged(sheet.atoms, sheet.pictures)
    }

    fn arranged(atoms: Vec<Atom>, pictures: bool) -> Self {
        let mut order: Vec<usize> = (0..atoms.len()).collect();
        order.sort_by(|a, b| {
            let (a, b) = (&atoms[*a], &atoms[*b]);
            a.angle.cmp(&b.angle).then(a.y.total_cmp(&b.y))
        });
        Self {
            atoms,
            order,
            pictures,
        }
    }

    fn seen_only(&self) -> Self {
        let atoms = self.atoms.iter().filter(|atom| atom.c != BLANK);
        Self::arranged(atoms.cloned().collect(), self.pictures)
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
            self.level(other).any(|third| {
                third != at
                    && distance(other, third) > 0.0
                    && (distance(other, third) - gap).abs() <= 0.15
            })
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
                !loose && self.bounded(spot, false)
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
        Atom, BLANK, Literal, Outline, Sheet, Step, Term, UNKNOWN, Wanted, check_sheets, plain,
        steps, stored,
    };

    fn sheet(lines: &[(f64, f64, f64, &str)]) -> Sheet {
        let mut sheet = Sheet::default();
        for (x, y, spacing, text) in lines {
            for (index, c) in text.chars().enumerate() {
                if c != ' ' {
                    sheet.atoms.push(Atom {
                        c,
                        sure: c != UNKNOWN && c != BLANK,
                        x: x + index as f64 * (6.0 + spacing),
                        y: *y,
                        width: 6.0,
                        size: 10.0,
                        angle: 0,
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

    fn flagged(sheets: &[Sheet], text: &str) -> bool {
        let wanted = literal(text);
        let terms = [Term {
            label: "term",
            wanted: Wanted::Literal(&wanted),
        }];
        let mut problems = std::collections::BTreeSet::new();
        check_sheets(sheets, &terms, &|_| "page".to_owned(), &mut problems);
        !problems.is_empty()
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
        for term in ["ei", "diana", "agent smith", "smithson"] {
            assert!(!flagged(&page, term), "{term}");
        }
        assert_eq!(Outline::of(&page[0]).starts.len(), 2);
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
        assert!(!flagged(&page("\u{fffd}\u{fffd}\u{fffd}"), "agent"));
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
    fn patterns_stop_at_letters_that_could_belong_to_a_match() {
        let regex = regex::Regex::new(r"\w+@\w+").unwrap();
        let stops = |text: &str, spacing: f64, custom: bool| {
            let terms = [Term {
                label: "pattern",
                wanted: Wanted::Pattern {
                    regex: &regex,
                    min_digits: 0,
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
