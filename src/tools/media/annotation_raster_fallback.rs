use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use anyhow::Result;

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

fn font() -> Result<FontRef<'static>> {
    Face::Bold.font()
}

fn scale_of(font: &FontRef<'_>, size: f64) -> PxScale {
    font.pt_to_px_scale(size as f32)
        .unwrap_or_else(|| PxScale::from(size as f32))
}

fn advance(font: &FontRef<'_>, scale: PxScale, text: &[char]) -> f32 {
    let scaled = font.as_scaled(scale);
    let mut width = 0.0;
    let mut previous = None;
    for c in text {
        let id = scaled.glyph_id(*c);
        if let Some(prev) = previous {
            width += scaled.kern(prev, id);
        }
        width += scaled.h_advance(id);
        previous = Some(id);
    }
    width
}

fn wrap(
    font: &FontRef<'_>,
    scale: PxScale,
    text: &[(usize, char)],
    limit: f32,
) -> Vec<Vec<(usize, char)>> {
    let mut lines = Vec::new();
    let mut current: Vec<(usize, char)> = Vec::new();
    let mut word: Vec<(usize, char)> = Vec::new();
    let fits = |line: &[(usize, char)]| {
        let chars: Vec<char> = line.iter().map(|(_, c)| *c).collect();
        advance(font, scale, &chars) <= limit
    };
    for &(index, c) in text.iter().chain(std::iter::once(&(usize::MAX, ' '))) {
        if c == '\n' || c == ' ' {
            let mut candidate = current.clone();
            candidate.extend(word.iter().copied());
            if current.is_empty() || fits(&candidate) {
                current = candidate;
            } else {
                lines.push(std::mem::take(&mut current));
                current = std::mem::take(&mut word);
            }
            word.clear();
            if c == '\n' {
                lines.push(std::mem::take(&mut current));
            } else if index != usize::MAX {
                current.push((index, c));
            }
        } else {
            word.push((index, c));
        }
    }
    while current.last().is_some_and(|(_, c)| *c == ' ') {
        current.pop();
    }
    if !current.is_empty() || lines.is_empty() {
        lines.push(current);
    }
    lines
}

fn draw_line(
    font: &FontRef<'_>,
    scale: PxScale,
    line: &[(usize, char)],
    (x, baseline): (f32, f32),
    mut draw: impl FnMut(usize, i64, i64, f32),
) {
    let scaled = font.as_scaled(scale);
    let mut pen = x;
    let mut previous = None;
    for &(index, c) in line {
        let id = scaled.glyph_id(c);
        if let Some(prev) = previous {
            pen += scaled.kern(prev, id);
        }
        let glyph = id.with_scale_and_position(scale, point(pen, baseline));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, coverage| {
                draw(
                    index,
                    bounds.min.x as i64 + i64::from(gx),
                    bounds.min.y as i64 + i64::from(gy),
                    coverage,
                );
            });
        }
        pen += scaled.h_advance(id);
        previous = Some(id);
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
    let font = font()?;
    let scale = scale_of(&font, job.font_size);
    let chars: Vec<(usize, char)> = job.text.chars().enumerate().collect();
    let lines = wrap(&font, scale, &chars, width as f32 - 12.0);
    let scaled = font.as_scaled(scale);
    let marked = job
        .highlight
        .map(|range| utf16_to_chars(&job.text, range))
        .unwrap_or(0..0);
    let step = scaled.ascent() - scaled.descent() + scaled.line_gap();
    for (row, line) in lines.iter().enumerate() {
        let baseline = 2.0 + scaled.ascent() + step * row as f32;
        if baseline - scaled.ascent() + step > height as f32 - 2.0 + 0.01 && row > 0 {
            break;
        }
        draw_line(
            &font,
            scale,
            line,
            (6.0, baseline),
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

type PlacedLine = (Vec<(usize, char)>, (f32, f32));

struct Placed {
    lines: Vec<PlacedLine>,
    scale: PxScale,
}

fn place(
    text: &str,
    style: &CaptionStyle,
    size: (usize, usize),
) -> Result<(FontRef<'static>, Placed)> {
    let font = font()?;
    let reference = scale_of(&font, style.font_size);
    let scaled = font.as_scaled(reference);
    let mut lines = Vec::new();
    let mut offset = 0;
    for paragraph in text.split('\n') {
        let chars: Vec<(usize, char)> = paragraph
            .chars()
            .enumerate()
            .map(|(index, c)| (index + offset, c))
            .collect();
        offset += chars.len() + 1;
        lines.extend(wrap(&font, reference, &chars, style.width as f32));
    }
    let rise = f64::from(scaled.ascent());
    let height = rise
        + f64::from(-scaled.descent())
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
    let scale = PxScale {
        x: (f64::from(reference.x) * sx) as f32,
        y: (f64::from(reference.y) * sy) as f32,
    };
    let placed = lines
        .into_iter()
        .enumerate()
        .map(|(index, line)| {
            let chars: Vec<char> = line.iter().map(|(_, c)| *c).collect();
            let width = f64::from(advance(&font, reference, &chars));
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
        font,
        Placed {
            lines: placed,
            scale,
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

fn coverage(font: &FontRef<'_>, placed: &Placed, size: (usize, usize)) -> Mask {
    let mut mask = Mask::new(size.0 as u32, size.1 as u32);
    for (line, origin) in &placed.lines {
        draw_line(font, placed.scale, line, *origin, |_, x, y, value| {
            if x >= 0 && y >= 0 && (x as usize) < size.0 && (y as usize) < size.1 {
                let cell = &mut mask.data[y as usize * size.0 + x as usize];
                *cell = cell.max(value.clamp(0.0, 1.0));
            }
        });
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
    let (font, placed) = place(text, style, size)?;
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
    let fill = coverage(&font, &placed, size);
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
