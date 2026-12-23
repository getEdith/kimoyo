use ab_glyph::{Font, FontRef, GlyphId, PxScale, point};
use anyhow::{Context, Result};

use super::annotation_raster::{
    Align, Anchor, Arrow, CaptionRasters, CaptionStyle, HIGHLIGHT, PlainText, Raster,
};
use super::common::invalid;
use crate::tools::image::text_draw::{Face, Mask, dilate};

struct Paint {
    width: usize,
    height: usize,
    pixels: Vec<[f32; 4]>,
}

impl Paint {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![[0.0; 4]; width * height],
        }
    }

    fn over(&mut self, x: i64, y: i64, color: [f64; 4], coverage: f32, copy: bool) {
        if coverage <= 0.0 || x < 0 || y < 0 || x >= self.width as i64 || y >= self.height as i64 {
            return;
        }
        let alpha = color[3] as f32 * coverage.min(1.0);
        let source = [
            color[0] as f32 * alpha,
            color[1] as f32 * alpha,
            color[2] as f32 * alpha,
            alpha,
        ];
        let pixel = &mut self.pixels[y as usize * self.width + x as usize];
        let keep = if copy {
            1.0 - coverage.min(1.0)
        } else {
            1.0 - alpha
        };
        for (under, value) in pixel.iter_mut().zip(source) {
            *under = value + *under * keep;
        }
    }

    fn mask(&mut self, mask: &Mask, origin: (i64, i64), color: [f64; 4], copy: bool) {
        for y in 0..mask.height {
            for x in 0..mask.width {
                let coverage = mask.get(x, y);
                self.over(
                    origin.0 + i64::from(x),
                    origin.1 + i64::from(y),
                    color,
                    coverage,
                    copy,
                );
            }
        }
    }

    fn raster(&self) -> Raster {
        Raster {
            width: self.width,
            height: self.height,
            rgba: self
                .pixels
                .iter()
                .flat_map(|pixel| pixel.map(|value| (value.clamp(0.0, 1.0) * 255.0).round() as u8))
                .collect(),
        }
    }
}

pub struct Typeface {
    outlines: FontRef<'static>,
    shaping: harfrust::Font,
    units: f32,
    font_bounds: bool,
}

struct Glyph {
    id: GlyphId,
    index: usize,
    advance: f32,
    rise: f32,
    shift: f32,
}

impl Typeface {
    pub fn bold(font_bounds: bool) -> Result<Self> {
        let outlines = Face::Bold.font()?;
        let shaping = harfrust::Font::new(crate::tools::fonts::SANS_BOLD, 0)
            .context("the embedded font could not be read")?;
        let units = outlines
            .units_per_em()
            .context("the embedded font has no size")?;
        Ok(Self {
            outlines,
            shaping,
            units,
            font_bounds,
        })
    }

    fn px_scale(&self, size: f32) -> f32 {
        size * self.outlines.height_unscaled() / self.units
    }

    fn ascent(&self, size: f32) -> f32 {
        self.outlines.ascent_unscaled() / self.units * size
    }

    fn descent(&self, size: f32) -> f32 {
        -self.outlines.descent_unscaled() / self.units * size
    }

    fn leading(&self, size: f32) -> f32 {
        self.outlines.line_gap_unscaled() / self.units * size
    }

    fn glyphs(&self, line: &[(usize, char)]) -> Vec<Glyph> {
        let mut buffer = harfrust::Buffer::new();
        for (index, c) in line {
            buffer.push(u32::from(*c), *index as u32);
        }
        buffer.guess_segment_properties();
        let off = |tag| harfrust::Feature::new(harfrust::Tag::new(tag), 0, ..);
        let features = if self.font_bounds {
            vec![off(b"kern"), off(b"liga"), off(b"clig")]
        } else {
            Vec::new()
        };
        let options = harfrust::ShapeOptions::new().features(&features);
        let shaper = harfrust::ShaperFont::new(&self.shaping);
        if harfrust::shape(&shaper, &mut buffer, options).is_err() {
            return Vec::new();
        }
        buffer
            .glyph_infos()
            .iter()
            .zip(buffer.glyph_positions())
            .map(|(info, position)| Glyph {
                id: GlyphId(info.glyph_id as u16),
                index: info.cluster as usize,
                advance: position.x_advance as f32 / self.units,
                shift: position.x_offset as f32 / self.units,
                rise: position.y_offset as f32 / self.units,
            })
            .collect()
    }

    pub fn width(&self, size: f32, line: &[(usize, char)]) -> f32 {
        self.glyphs(line)
            .iter()
            .map(|glyph| glyph.advance)
            .sum::<f32>()
            * size
    }

    fn pen_step(&self, size: f32, glyph: &Glyph) -> f32 {
        let step = glyph.advance * size;
        if self.font_bounds { step.round() } else { step }
    }

    fn drawn_width(&self, size: f32, line: &[(usize, char)]) -> f32 {
        if !self.font_bounds {
            return self.width(size, without_trailing_spaces(line));
        }
        let (mut pen, mut left, mut right) = (0.0f32, 0.0f32, 0.0f32);
        for glyph in self.glyphs(line) {
            if let Some(outline) = self.outlines.outline(glyph.id) {
                left = left.min(pen + outline.bounds.min.x / self.units * size);
                right = right.max(pen + outline.bounds.max.x / self.units * size);
            }
            pen += self.pen_step(size, &glyph);
        }
        pen.max(right).ceil() - left.floor()
    }
}

pub struct PlainLine {
    pub text: Vec<(usize, char)>,
    pub baseline: f32,
}

pub fn plain_lines(
    face: &Typeface,
    size: f32,
    text: &str,
    (width, height): (f32, f32),
) -> Vec<PlainLine> {
    let chars: Vec<(usize, char)> = text.chars().enumerate().collect();
    let (ascent, descent) = (face.ascent(size), face.descent(size));
    let step = ascent.round() + descent.round() + face.leading(size).round();
    let line_box = (ascent.round() + descent.round()).max(ascent + descent);
    wrap(face, size, &chars, width)
        .into_iter()
        .enumerate()
        .map(|(row, text)| (step * row as f32, text))
        .take_while(|(top, _)| *top <= 0.0 || top + line_box <= height + 0.01)
        .map(|(top, text)| PlainLine {
            text,
            baseline: top + ascent.round(),
        })
        .collect()
}

fn may_break(line: &[(usize, char)], at: usize) -> bool {
    let next = line.get(at).map(|(_, c)| *c);
    match line[at - 1].1 {
        ' ' => next != Some(' '),
        '-' | '/' => next.is_some_and(char::is_alphabetic),
        _ => next.is_none(),
    }
}

fn without_trailing_spaces(line: &[(usize, char)]) -> &[(usize, char)] {
    let kept = line
        .iter()
        .rposition(|(_, c)| *c != ' ')
        .map_or(0, |last| last + 1);
    &line[..kept]
}

fn line_end(face: &Typeface, size: f32, text: &[(usize, char)], limit: f32) -> usize {
    let fits = |end: usize| face.width(size, without_trailing_spaces(&text[..end])) <= limit;
    let mut words = (1..=text.len()).filter(|at| may_break(text, *at));
    let first = words.next().unwrap_or(text.len());
    if fits(first) {
        return words.take_while(|at| fits(*at)).last().unwrap_or(first);
    }
    let starts: std::collections::BTreeSet<usize> = face
        .glyphs(&text[..first])
        .iter()
        .map(|glyph| glyph.index - text[0].0)
        .collect();
    let mut clusters = starts.into_iter().filter(|at| *at > 0);
    let smallest = clusters.next().unwrap_or(first);
    clusters
        .take_while(|at| fits(*at))
        .last()
        .unwrap_or(smallest)
}

fn wrap(face: &Typeface, size: f32, text: &[(usize, char)], limit: f32) -> Vec<Vec<(usize, char)>> {
    let mut lines = Vec::new();
    for paragraph in text.split(|(_, c)| *c == '\n') {
        let mut rest = paragraph;
        if rest.is_empty() {
            lines.push(Vec::new());
        }
        while !rest.is_empty() {
            let (line, after) = rest.split_at(line_end(face, size, rest, limit));
            lines.push(line.to_vec());
            rest = after;
        }
    }
    if lines.len() > 1 && lines.last().is_some_and(Vec::is_empty) {
        lines.pop();
    }
    lines
}

fn draw_line(
    face: &Typeface,
    size: f32,
    (stretch_x, stretch_y): (f32, f32),
    line: &[(usize, char)],
    (x, baseline): (f32, f32),
    mut draw: impl FnMut(usize, i64, i64, f32),
) {
    let scale = PxScale {
        x: face.px_scale(size) * stretch_x,
        y: face.px_scale(size) * stretch_y,
    };
    let mut pen = 0.0;
    for glyph in face.glyphs(line) {
        let at = point(
            x + (pen + glyph.shift * size) * stretch_x,
            baseline - glyph.rise * size * stretch_y,
        );
        let placed = glyph.id.with_scale_and_position(scale, at);
        if let Some(outlined) = face.outlines.outline_glyph(placed) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, coverage| {
                draw(
                    glyph.index,
                    bounds.min.x as i64 + i64::from(gx),
                    bounds.min.y as i64 + i64::from(gy),
                    coverage,
                );
            });
        }
        pen += face.pen_step(size, &glyph);
    }
}

fn utf16_to_chars(text: &str, (offset, length): (usize, usize)) -> std::ops::Range<usize> {
    let mut units = 0;
    let mut start = None;
    let mut end = None;
    for (index, c) in text.chars().enumerate() {
        if units == offset {
            start = Some(index);
        }
        if units == offset + length {
            end = Some(index);
        }
        units += c.len_utf16();
    }
    let total = text.chars().count();
    start.unwrap_or(total)..end.unwrap_or(total)
}

pub fn plain_text(job: &PlainText) -> Result<Raster> {
    let (width, height) = job.size;
    let mut paint = Paint::new(width, height);
    if let Some([red, green, blue]) = job.plate {
        for y in 0..height as i64 {
            for x in 0..width as i64 {
                paint.over(x, y, [red, green, blue, 1.0], 1.0, false);
            }
        }
    }
    let face = Typeface::bold(false)?;
    let size = job.font_size as f32;
    let marked = job
        .highlight
        .map(|range| utf16_to_chars(&job.text, range))
        .unwrap_or(0..0);
    let area = (width as f32 - 12.0, height as f32 - 4.0);
    for line in plain_lines(&face, size, &job.text, area) {
        draw_line(
            &face,
            size,
            (1.0, 1.0),
            &line.text,
            (6.0, 2.0 + line.baseline),
            |index, x, y, coverage| {
                let [red, green, blue] = if marked.contains(&index) {
                    HIGHLIGHT
                } else {
                    job.color
                };
                paint.over(x, y, [red, green, blue, 1.0], coverage, false);
            },
        );
    }
    Ok(paint.raster())
}

fn segment_coverage(point: (f64, f64), from: (f64, f64), to: (f64, f64), half: f64) -> f32 {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = dx.hypot(dy);
    if length <= 0.0 {
        return 0.0;
    }
    let (ux, uy) = (dx / length, dy / length);
    let (px, py) = (point.0 - from.0, point.1 - from.1);
    let along = px * ux + py * uy;
    let across = (px * uy - py * ux).abs();
    let side = (half + 0.5 - across).clamp(0.0, 1.0);
    let ends = (along + 0.5).clamp(0.0, 1.0) * (length - along + 0.5).clamp(0.0, 1.0);
    (side * ends) as f32
}

pub fn arrow(job: &Arrow) -> Raster {
    let (width, height) = job.canvas;
    let [x, y, w, h] = job.region;
    let flip = |(px, py): (f64, f64)| (px, height as f64 - py);
    let (right, middle) = (x + w, y + h / 2.0);
    let segments = [
        ((x, middle), (right, middle)),
        ((right - w * 0.22, middle + h * 0.3), (right, middle)),
        ((right, middle), (right - w * 0.22, middle - h * 0.3)),
    ]
    .map(|(from, to)| (flip(from), flip(to)));
    let half = job.line_width / 2.0;
    let mut paint = Paint::new(width, height);
    let [red, green, blue] = job.color;
    for row in 0..height {
        for column in 0..width {
            let centre = (column as f64 + 0.5, row as f64 + 0.5);
            let coverage = segments
                .iter()
                .map(|(from, to)| segment_coverage(centre, *from, *to, half))
                .fold(0.0f32, f32::max);
            paint.over(
                column as i64,
                row as i64,
                [red, green, blue, 1.0],
                coverage,
                false,
            );
        }
    }
    paint.raster()
}

pub type PlacedLine = (Vec<(usize, char)>, (f32, f32));

pub struct Placed {
    pub lines: Vec<PlacedLine>,
    size: f32,
    stretch: (f32, f32),
}

pub fn place(text: &str, style: &CaptionStyle, size: (usize, usize)) -> Result<(Typeface, Placed)> {
    let face = Typeface::bold(style.font_bounds)?;
    let reference = style.font_size as f32;
    let mut lines = Vec::new();
    let mut offset = 0;
    for paragraph in text.split('\n') {
        let chars: Vec<(usize, char)> = paragraph
            .chars()
            .enumerate()
            .map(|(index, c)| (index + offset, c))
            .collect();
        offset += chars.len() + 1;
        lines.extend(wrap(&face, reference, &chars, style.width as f32));
    }
    let whole = |value: f32| {
        f64::from(if style.font_bounds {
            value.ceil()
        } else {
            value
        })
    };
    let rise = whole(face.ascent(reference));
    let height = rise
        + whole(face.descent(reference))
        + lines.len().saturating_sub(1) as f64 * style.line_advance;
    let left = style.x
        - match style.alignment {
            Align::Center => style.width / 2.0,
            Align::Right => style.width,
            Align::Left => 0.0,
        };
    let top = style.y
        - match style.anchor {
            Anchor::Center => height / 2.0,
            Anchor::Bottom => height,
            Anchor::Top => 0.0,
        };
    if !(left >= 0.0
        && left + style.width <= style.canvas.0
        && top >= 0.0
        && top + height <= style.canvas.1)
    {
        return Err(invalid(
            "the caption does not fit its reference canvas; adjust its position, width, size or line advance",
        ));
    }
    let (sx, sy) = (
        size.0 as f64 / style.canvas.0,
        size.1 as f64 / style.canvas.1,
    );
    let placed = lines
        .into_iter()
        .enumerate()
        .map(|(index, line)| {
            let width = f64::from(face.drawn_width(reference, &line));
            let x = left
                + match style.alignment {
                    Align::Center => (style.width - width) / 2.0,
                    Align::Right => style.width - width,
                    Align::Left => 0.0,
                };
            let baseline = top + rise + index as f64 * style.line_advance;
            (line, ((x * sx) as f32, (baseline * sy) as f32))
        })
        .collect();
    Ok((
        face,
        Placed {
            lines: placed,
            size: reference,
            stretch: (sx as f32, sy as f32),
        },
    ))
}

pub fn check_caption(text: &str, style: &CaptionStyle) -> Result<()> {
    place(
        text,
        style,
        (style.canvas.0 as usize, style.canvas.1 as usize),
    )
    .map(drop)
}

fn coverage(face: &Typeface, placed: &Placed, size: (usize, usize)) -> Mask {
    let mut mask = Mask::new(size.0 as u32, size.1 as u32);
    for (line, origin) in &placed.lines {
        draw_line(
            face,
            placed.size,
            placed.stretch,
            line,
            *origin,
            |_, x, y, value| {
                if x >= 0 && y >= 0 && (x as usize) < size.0 && (y as usize) < size.1 {
                    let cell = &mut mask.data[y as usize * size.0 + x as usize];
                    *cell = cell.max(value.clamp(0.0, 1.0));
                }
            },
        );
    }
    mask
}

fn mix(stops: &[(f64, [f64; 4])], at: f64) -> [f64; 4] {
    let Some(first) = stops.first() else {
        return [0.0; 4];
    };
    if at <= first.0 {
        return first.1;
    }
    for pair in stops.windows(2) {
        let ((low, from), (high, to)) = (pair[0], pair[1]);
        if at <= high {
            let t = if high > low {
                (at - low) / (high - low)
            } else {
                1.0
            };
            return [0, 1, 2, 3].map(|channel| from[channel] + (to[channel] - from[channel]) * t);
        }
    }
    stops.last().map_or([0.0; 4], |last| last.1)
}

pub fn caption(text: &str, style: &CaptionStyle, size: (usize, usize)) -> Result<CaptionRasters> {
    let (face, placed) = place(text, style, size)?;
    let sy = size.1 as f64 / style.canvas.1;
    let mut gradient = Paint::new(size.0, size.1);
    if let Some(ramp) = &style.gradient {
        for row in 0..size.1 {
            let reference = (row as f64 + 0.5) / sy;
            let at = (reference - ramp.start_y) / (ramp.end_y - ramp.start_y);
            let color = mix(&ramp.stops, at.clamp(0.0, 1.0));
            for column in 0..size.0 {
                gradient.over(column as i64, row as i64, color, 1.0, true);
            }
        }
    }
    let fill = coverage(&face, &placed, size);
    let scale_x = size.0 as f64 / style.canvas.0;
    let shadow = style.shadow.map(|shadow| {
        let mut paint = Paint::new(size.0, size.1);
        if shadow.stroke_width > 0.0 {
            let reach = (shadow.stroke_width * scale_x).round() as u32;
            let ring = dilate(&fill, reach);
            paint.mask(
                &ring,
                (-i64::from(reach), -i64::from(reach)),
                shadow.stroke_color.unwrap_or(shadow.color),
                true,
            );
        }
        paint.mask(&fill, (0, 0), shadow.color, true);
        paint.raster()
    });
    let mut text_paint = Paint::new(size.0, size.1);
    if let Some(outline) = style.outline.filter(|outline| outline.width > 0.0) {
        let reach = (outline.width * scale_x).round() as u32;
        let ring = dilate(&fill, reach);
        text_paint.mask(
            &ring,
            (-i64::from(reach), -i64::from(reach)),
            outline.color,
            false,
        );
    }
    text_paint.mask(&fill, (0, 0), style.fill, false);
    Ok(CaptionRasters {
        gradient: gradient.raster(),
        shadow,
        text: text_paint.raster(),
    })
}
