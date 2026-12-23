use std::collections::{BTreeMap, HashMap};

use anyhow::Result;
use hayro::hayro_interpret::font::{Glyph, GlyphRun, PositionedGlyph};
use hayro::hayro_interpret::hayro_cmap::{BfString, WritingMode};
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, RenderContent, SoftMask,
};
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::{Affine, BezPath, Point, Rect, Vec2};
use regex::{Regex, RegexBuilder};

use super::common::invalid;
use super::ink::ink;
use super::shared::interpret;

const ASCENT: f64 = 0.9;
const DESCENT: f64 = 0.24;
const FULL_ASCENT: f64 = 1.2;
const FULL_DESCENT: f64 = 0.4;
const INK_MARGIN: f64 = 1.0;

pub type Quad = [(f64, f64); 4];

pub(super) struct Piece {
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) size: f64,
    pub(super) advance: f64,
    pub(super) angle: i32,
    pub(super) text: String,
    pub(super) ink: Option<Rect>,
    font: Option<usize>,
}

fn glyph_axis(glyph: &PositionedGlyph<'_>) -> Vec2 {
    let [a, b, ..] = glyph.transform().as_coeffs();
    let axis = Vec2::new(a, b);
    axis / axis.hypot().max(f64::MIN_POSITIVE)
}

fn fitted_scale(run: &GlyphRun<'_, '_>) -> Option<f64> {
    let glyphs = run.glyphs();
    let embedded = |glyph: &PositionedGlyph<'_>| match &**glyph {
        Glyph::Outline(outline) => outline.font_data().is_some(),
        Glyph::Type3(_) => true,
    };
    if glyphs.first().is_none_or(embedded) {
        return None;
    }
    let mut steps: Vec<f64> = glyphs
        .windows(2)
        .filter_map(|pair| {
            let Glyph::Outline(outline) = &*pair[0] else {
                return None;
            };
            let width = f64::from(outline.advance_width()?);
            let from = pair[0].transform() * Point::ORIGIN;
            let to = pair[1].transform() * Point::ORIGIN;
            (width > 0.0).then(|| (to - from).hypot() / width)
        })
        .collect();
    steps.sort_by(f64::total_cmp);
    steps
        .get(steps.len() / 2)
        .copied()
        .filter(|scale| *scale > 0.0)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontStyle {
    pub name: String,
    pub bold: bool,
    pub italic: bool,
}

impl FontStyle {
    fn of(name: Option<&str>, weight: Option<u32>, italic: bool) -> Self {
        let name = name.unwrap_or_default();
        let plain = name.rsplit('+').next().unwrap_or(name).to_owned();
        let lower = plain.to_lowercase();
        Self {
            bold: weight.is_some_and(|weight| weight >= 600)
                || ["bold", "black", "heavy", "semibold", "demi"]
                    .iter()
                    .any(|word| lower.contains(word)),
            italic: italic || lower.contains("italic") || lower.contains("oblique"),
            name: plain,
        }
    }
}

#[derive(Default)]
struct Collector {
    pieces: Vec<Piece>,
    fonts: Vec<FontStyle>,
    known: HashMap<u128, usize>,
}

impl Collector {
    fn font(&mut self, glyph: &Glyph<'_>) -> Option<usize> {
        let Glyph::Outline(outline) = glyph else {
            return None;
        };
        let data = outline.font_data()?;
        if let Some(index) = self.known.get(&data.cache_key) {
            return Some(*index);
        }
        let style = FontStyle::of(data.postscript_name.as_deref(), data.weight, data.is_italic);
        let index = self
            .fonts
            .iter()
            .position(|known| *known == style)
            .unwrap_or_else(|| {
                self.fonts.push(style);
                self.fonts.len() - 1
            });
        self.known.insert(data.cache_key, index);
        Some(index)
    }
}

impl<'a> Device<'a> for Collector {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode) {}
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, mode: &DrawMode) {
        let vertical = run.writing_mode() == WritingMode::Vertical;
        let scale = if vertical { None } else { fitted_scale(run) };
        for glyph in run.glyphs() {
            let text = match glyph.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(text)) => text,
                None => continue,
            };
            if text.is_empty() || text.chars().all(char::is_control) {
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
            let (along, direction) = if vertical {
                (-up, -up)
            } else {
                (
                    matrix * Point::new(width, 0.0) - origin,
                    matrix * Point::new(1000.0, 0.0) - origin,
                )
            };
            let angle = direction.y.atan2(direction.x).to_degrees().round() as i32;
            let (sin, cos) = f64::from(angle).to_radians().sin_cos();
            let ink = ink(
                glyph,
                glyph.transform(),
                &props,
                mode,
                Affine::rotate(-f64::from(angle).to_radians()),
            );
            let mut size = up.hypot().max(0.1);
            let advance = scale.map_or_else(
                || along.hypot(),
                |scale| {
                    let step = glyph_axis(glyph) * scale * width;
                    (props.transform * step.to_point() - props.transform * Point::ORIGIN).hypot()
                },
            );
            if matches!(&**glyph, Glyph::Type3(_)) {
                let drawn = ink.map_or(0.0, |ink| ink.height());
                let real = drawn.max(1.6 * along.hypot());
                if real > 1.5 * size {
                    size = real;
                }
            }
            let font = self.font(glyph);
            self.pieces.push(Piece {
                x: origin.x * cos + origin.y * sin,
                y: -origin.x * sin + origin.y * cos,
                size,
                advance,
                angle: angle.rem_euclid(360),
                text,
                ink,
                font,
            });
        }
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

pub struct PageText {
    pub text: String,
    pub(super) owners: Vec<Option<usize>>,
    pub(super) pieces: Vec<Piece>,
    pub(super) line_of: Vec<usize>,
    to_user: Affine,
    fonts: Vec<FontStyle>,
    size: (f64, f64),
}

#[derive(Debug, Clone)]
pub struct Hit {
    pub text: String,
    pub quads: Vec<Quad>,
}

pub fn bounds(quads: &[Quad]) -> [f64; 4] {
    let mut rect = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for point in quads.iter().flatten() {
        rect[0] = rect[0].min(point.0);
        rect[1] = rect[1].min(point.1);
        rect[2] = rect[2].max(point.0);
        rect[3] = rect[3].max(point.1);
    }
    rect
}

pub fn page_text(page: &Page<'_>, annotations: bool) -> PageText {
    let (width, height) = page.render_dimensions();
    let cache = InterpreterCache::new();
    let initial = page.initial_transform(true).to_kurbo();
    let mut settings = InterpreterSettings::default();
    if !annotations {
        settings.render_content = RenderContent::PAGE;
    }
    let mut context = Context::new(
        initial,
        Rect::new(0.0, 0.0, f64::from(width), f64::from(height)),
        &cache,
        page.xref(),
        settings,
    );
    let mut collector = Collector::default();
    interpret(page, &mut context, &mut collector);
    let mut text = build(collector.pieces, initial.inverse());
    text.fonts = collector.fonts;
    text.size = (f64::from(width), f64::from(height));
    text
}

fn build(pieces: Vec<Piece>, to_user: Affine) -> PageText {
    let mut by_angle: BTreeMap<i32, Vec<usize>> = BTreeMap::new();
    for (index, piece) in pieces.iter().enumerate() {
        by_angle.entry(piece.angle).or_default().push(index);
    }
    let mut lines: Vec<Vec<usize>> = Vec::new();
    for mut members in by_angle.into_values() {
        members.sort_by(|a, b| {
            let (a, b) = (&pieces[*a], &pieces[*b]);
            a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x))
        });
        let mut rows: Vec<Vec<usize>> = Vec::new();
        for index in members {
            let piece = &pieces[index];
            let joins = rows
                .last()
                .and_then(|row| row.first())
                .map(|first| &pieces[*first])
                .is_some_and(|first| {
                    (piece.y - first.y).abs() <= 0.45 * first.size.max(piece.size).max(1.0)
                });
            match rows.last_mut() {
                Some(row) if joins => row.push(index),
                _ => rows.push(vec![index]),
            }
        }
        for mut row in rows {
            row.sort_by(|a, b| pieces[*a].x.total_cmp(&pieces[*b].x));
            lines.push(row);
        }
    }
    let mut text = String::new();
    let mut owners: Vec<Option<usize>> = Vec::new();
    let mut line_of = vec![0; pieces.len()];
    let push = |text: &mut String, owners: &mut Vec<Option<usize>>, c: char, owner| {
        text.push(c);
        owners.extend(std::iter::repeat_n(owner, c.len_utf8()));
    };
    for (line_index, row) in lines.iter().enumerate() {
        if !text.is_empty() && !text.ends_with(' ') {
            push(&mut text, &mut owners, ' ', None);
        }
        let mut previous: Option<&Piece> = None;
        for index in row {
            let piece = &pieces[*index];
            line_of[*index] = line_index;
            if let Some(prev) = previous {
                let gap = piece.x - (prev.x + prev.advance);
                let spaced = text.ends_with(' ') || piece.text.starts_with(char::is_whitespace);
                if !spaced && (gap > 0.18 * piece.size.min(prev.size) || gap < -piece.size) {
                    push(&mut text, &mut owners, ' ', None);
                }
            }
            for c in piece.text.chars() {
                if c.is_whitespace() {
                    if !text.ends_with(' ') && !text.is_empty() {
                        push(&mut text, &mut owners, ' ', Some(*index));
                    }
                } else if !c.is_control() {
                    push(&mut text, &mut owners, c, Some(*index));
                }
            }
            previous = Some(piece);
        }
    }
    PageText {
        text,
        owners,
        pieces,
        line_of,
        to_user,
        fonts: Vec::new(),
        size: (0.0, 0.0),
    }
}

impl PageText {
    pub fn find(&self, matcher: &Regex) -> Vec<Hit> {
        let mut hits = Vec::new();
        for found in matcher.find_iter(&self.text) {
            if found.as_str().trim().is_empty() {
                continue;
            }
            let mut by_line: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
            let mut last = None;
            for owner in self.owners[found.start()..found.end()].iter().flatten() {
                if last == Some(*owner) {
                    continue;
                }
                last = Some(*owner);
                if self.pieces[*owner].text.trim().is_empty() {
                    continue;
                }
                let members = by_line.entry(self.line_of[*owner]).or_default();
                if !members.contains(owner) {
                    members.push(*owner);
                }
            }
            let quads: Vec<Quad> = by_line
                .values()
                .filter_map(|members| self.quad(members))
                .collect();
            if !quads.is_empty() {
                hits.push(Hit {
                    text: found.as_str().to_owned(),
                    quads,
                });
            }
        }
        hits
    }

    pub(super) fn quad(&self, members: &[usize]) -> Option<Quad> {
        let first = self.pieces.get(*members.first()?)?;
        let (mut x0, mut y0, mut x1, mut y1) = (
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        );
        for index in members {
            let piece = self.pieces.get(*index)?;
            x0 = x0.min(piece.x);
            x1 = x1.max(piece.x + piece.advance);
            y0 = y0.min(piece.y - ASCENT * piece.size);
            y1 = y1.max(piece.y + DESCENT * piece.size);
        }
        Some(self.corners(first.angle, Rect::new(x0, y0, x1, y1)))
    }

    pub(super) fn cover(&self, members: &[usize]) -> Option<Quad> {
        let first = self.pieces.get(*members.first()?)?;
        let mut whole: Option<Rect> = None;
        for index in members {
            let piece = self.pieces.get(*index)?;
            let (above, below) = if piece.ink.is_some() {
                (ASCENT, DESCENT)
            } else {
                (FULL_ASCENT, FULL_DESCENT)
            };
            let line = Rect::new(
                piece.x,
                piece.y - above * piece.size,
                piece.x + piece.advance,
                piece.y + below * piece.size,
            );
            let area = piece
                .ink
                .map_or(line, |ink| line.union(ink.inflate(INK_MARGIN, INK_MARGIN)));
            whole = Some(whole.map_or(area, |all| all.union(area)));
        }
        whole.map(|area| self.corners(first.angle, area))
    }

    fn corners(&self, angle: i32, area: Rect) -> Quad {
        let (sin, cos) = f64::from(angle).to_radians().sin_cos();
        let corner = |x: f64, y: f64| {
            let device = Point::new(x * cos - y * sin, x * sin + y * cos);
            let user = self.to_user * device;
            (user.x, user.y)
        };
        [
            corner(area.x0, area.y0),
            corner(area.x1, area.y0),
            corner(area.x0, area.y1),
            corner(area.x1, area.y1),
        ]
    }
}

pub type Box2 = [f64; 4];

#[derive(Debug, Clone)]
pub struct LaidWord {
    pub text: String,
    pub chars: Vec<Box2>,
    pub size: f64,
    pub font: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct LaidLine {
    pub angle: i32,
    pub words: Vec<LaidWord>,
}

pub fn union(boxes: &[Box2]) -> Box2 {
    let mut edges = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for [x, y, width, height] in boxes {
        edges[0] = edges[0].min(*x);
        edges[1] = edges[1].min(*y);
        edges[2] = edges[2].max(x + width);
        edges[3] = edges[3].max(y + height);
    }
    [edges[0], edges[1], edges[2] - edges[0], edges[3] - edges[1]]
}

impl PageText {
    pub fn size(&self) -> (f64, f64) {
        self.size
    }

    pub fn fonts(&self) -> &[FontStyle] {
        &self.fonts
    }

    pub fn layout(&self) -> Vec<LaidLine> {
        let mut lines: Vec<LaidLine> = Vec::new();
        let mut word: Option<LaidWord> = None;
        let mut current_line = None;
        let mut last_owner = None;
        let mut within = 0usize;
        let finish = |lines: &mut Vec<LaidLine>, word: &mut Option<LaidWord>| {
            if let (Some(done), Some(line)) = (word.take(), lines.last_mut()) {
                line.words.push(done);
            }
        };
        for (offset, c) in self.text.char_indices() {
            let owner = self.owners.get(offset).copied().flatten();
            if owner == last_owner {
                within += 1;
            } else {
                within = 0;
                last_owner = owner;
            }
            let Some(owner) = owner else {
                finish(&mut lines, &mut word);
                continue;
            };
            let piece = &self.pieces[owner];
            if current_line != Some(self.line_of[owner]) {
                finish(&mut lines, &mut word);
                current_line = Some(self.line_of[owner]);
                lines.push(LaidLine {
                    angle: piece.angle,
                    words: Vec::new(),
                });
            }
            if c.is_whitespace() {
                finish(&mut lines, &mut word);
                continue;
            }
            let count = piece.text.chars().count().max(1) as f64;
            let share = piece.advance / count;
            let start = piece.x + share * within.min(count as usize - 1) as f64;
            let target = word.get_or_insert_with(|| LaidWord {
                text: String::new(),
                chars: Vec::new(),
                size: piece.size,
                font: piece.font,
            });
            target.text.push(c);
            target
                .chars
                .push(self.display_box(piece, start, start + share));
            target.size = target.size.max(piece.size);
        }
        finish(&mut lines, &mut word);
        lines.retain(|line| !line.words.is_empty());
        lines
    }

    fn display_box(&self, piece: &Piece, x0: f64, x1: f64) -> Box2 {
        let (sin, cos) = f64::from(piece.angle).to_radians().sin_cos();
        let y0 = piece.y - ASCENT * piece.size;
        let y1 = piece.y + DESCENT * piece.size;
        let corners = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)]
            .map(|(x, y)| (x * cos - y * sin, x * sin + y * cos));
        let left = corners.iter().map(|c| c.0).fold(f64::INFINITY, f64::min);
        let top = corners.iter().map(|c| c.1).fold(f64::INFINITY, f64::min);
        let right = corners
            .iter()
            .map(|c| c.0)
            .fold(f64::NEG_INFINITY, f64::max);
        let bottom = corners
            .iter()
            .map(|c| c.1)
            .fold(f64::NEG_INFINITY, f64::max);
        [left, top, right - left, bottom - top]
    }
}

pub struct Query<'a> {
    pub text: &'a str,
    pub regex: bool,
    pub case_sensitive: bool,
    pub whole_word: bool,
}

pub fn matcher(query: &Query<'_>) -> Result<Regex> {
    let base = if query.regex {
        query.text.to_owned()
    } else {
        let words: Vec<String> = query.text.split_whitespace().map(regex::escape).collect();
        if words.is_empty() {
            return Err(invalid("search text must not be blank"));
        }
        words.join(r"\s+")
    };
    let pattern = if query.whole_word {
        format!(r"\b(?:{base})\b")
    } else {
        base
    };
    let built = RegexBuilder::new(&pattern)
        .case_insensitive(!query.case_sensitive)
        .size_limit(1 << 20)
        .build()
        .map_err(|error| {
            invalid(format!(
                "`{}` is not a valid regular expression: {error}",
                query.text
            ))
        })?;
    if built.is_match("") {
        return Err(invalid(format!(
            "the pattern `{}` matches empty text; make it more specific",
            query.text
        )));
    }
    Ok(built)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(x: f64, y: f64, text: &str) -> Piece {
        Piece {
            x,
            y,
            size: 10.0,
            advance: 6.0,
            angle: 0,
            text: text.to_owned(),
            ink: None,
            font: None,
        }
    }

    #[test]
    fn finds_words_across_lines_with_quads_per_line() {
        let mut pieces = Vec::new();
        for (index, c) in "Hello world".chars().enumerate() {
            pieces.push(piece(10.0 + index as f64 * 6.0, 100.0, &c.to_string()));
        }
        for (index, c) in "again".chars().enumerate() {
            pieces.push(piece(10.0 + index as f64 * 6.0, 120.0, &c.to_string()));
        }
        let page = build(pieces, Affine::IDENTITY);
        assert_eq!(page.text, "Hello world again");
        let query = Query {
            text: "world again",
            regex: false,
            case_sensitive: false,
            whole_word: true,
        };
        let hits = page.find(&matcher(&query).unwrap());
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].quads.len(), 2);
        let [x0, y0, x1, y1] = super::bounds(&hits[0].quads);
        assert!((x0 - 10.0).abs() < 1e-9 && x1 > 70.0 && y0 < 91.01 && y1 > 122.0);
    }

    #[test]
    fn lays_out_words_with_a_box_per_character() {
        let mut pieces = Vec::new();
        for (index, c) in "ab cd".chars().enumerate() {
            pieces.push(piece(10.0 + index as f64 * 6.0, 100.0, &c.to_string()));
        }
        pieces.push(piece(10.0, 120.0, "fi"));
        let page = build(pieces, Affine::IDENTITY);
        let lines = page.layout();
        assert_eq!(lines.len(), 2);
        let words: Vec<&str> = lines[0].words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(words, ["ab", "cd"]);
        let round = |b: Box2| b.map(|v| (v * 100.0).round() / 100.0);
        assert_eq!(round(lines[0].words[1].chars[0]), [28.0, 91.0, 6.0, 11.4]);
        let ligature = &lines[1].words[0];
        assert_eq!(ligature.text, "fi");
        assert_eq!(ligature.chars[0][2], 3.0);
        assert_eq!(ligature.chars[1][0], 13.0);
        assert_eq!(round(union(&ligature.chars)), [10.0, 111.0, 6.0, 11.4]);
    }

    #[test]
    fn reads_bold_and_italic_from_font_names() {
        let style = FontStyle::of(Some("ABCDEF+Helvetica-BoldOblique"), None, false);
        assert_eq!(style.name, "Helvetica-BoldOblique");
        assert!(style.bold && style.italic);
        assert!(FontStyle::of(Some("Inter"), Some(700), false).bold);
        assert!(!FontStyle::of(None, Some(400), false).bold);
    }

    #[test]
    fn rejects_empty_and_broken_patterns() {
        let empty = Query {
            text: "a*",
            regex: true,
            case_sensitive: false,
            whole_word: false,
        };
        assert!(matcher(&empty).is_err());
        let broken = Query { text: "(", ..empty };
        assert!(matcher(&broken).is_err());
    }
}
