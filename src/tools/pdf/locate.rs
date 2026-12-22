use std::collections::BTreeMap;

use anyhow::Result;
use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, RenderContent, SoftMask, interpret_page,
};
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::{Affine, BezPath, Point, Rect};
use regex::{Regex, RegexBuilder};

use super::common::invalid;

const ASCENT: f64 = 0.9;
const DESCENT: f64 = 0.24;

pub type Quad = [(f64, f64); 4];

pub(super) struct Piece {
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) size: f64,
    pub(super) advance: f64,
    pub(super) angle: i32,
    pub(super) text: String,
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
            let along = matrix * Point::new(width, 0.0) - origin;
            let direction = matrix * Point::new(1000.0, 0.0) - origin;
            let angle = direction.y.atan2(direction.x).to_degrees().round() as i32;
            let (sin, cos) = f64::from(angle).to_radians().sin_cos();
            self.pieces.push(Piece {
                x: origin.x * cos + origin.y * sin,
                y: -origin.x * sin + origin.y * cos,
                size: up.hypot().max(0.1),
                advance: along.hypot(),
                angle: angle.rem_euclid(360),
                text,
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
}

#[derive(Debug, Clone)]
pub struct Hit {
    pub text: String,
    pub quads: Vec<Quad>,
}

impl Hit {
    pub fn bounds(&self) -> [f64; 4] {
        bounds(&self.quads)
    }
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
    interpret_page(page, &mut context, &mut collector);
    build(collector.pieces, initial.inverse())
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
        let (sin, cos) = f64::from(first.angle).to_radians().sin_cos();
        let corner = |x: f64, y: f64| {
            let device = Point::new(x * cos - y * sin, x * sin + y * cos);
            let user = self.to_user * device;
            (user.x, user.y)
        };
        Some([
            corner(x0, y0),
            corner(x1, y0),
            corner(x0, y1),
            corner(x1, y1),
        ])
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
        let [x0, y0, x1, y1] = hits[0].bounds();
        assert!((x0 - 10.0).abs() < 1e-9 && x1 > 70.0 && y0 < 91.01 && y1 > 122.0);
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
