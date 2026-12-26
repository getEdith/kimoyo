use anyhow::Result;
use harfrust::{Buffer, ShapeOptions, ShaperFont};
use image::RgbaImage;
use resvg::tiny_skia::{
    Color, FillRule, FilterQuality, LineCap, LineJoin, Paint, PathBuilder, Pixmap, PixmapPaint,
    Rect, Stroke, Transform,
};
use skrifa::GlyphId;
use skrifa::font::glyph::bitmap::{Origin, Pixels};
use skrifa::font::glyph::outline::{DrawMemory, DrawOptions, PathSink};
use unicode_segmentation::UnicodeSegmentation as _;

use crate::tools::fonts::{self, Face};

pub const SLANT: f32 = 0.2;
const EMBOLDEN: f32 = 1.0 / 24.0;

pub struct FontSet {
    faces: Vec<Face>,
    emoji: Option<usize>,
}

#[derive(Debug, Clone, Copy)]
pub struct Glyph {
    pub face: usize,
    pub id: u32,
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Default)]
pub struct Line {
    pub glyphs: Vec<Glyph>,
    pub width: f32,
}

#[derive(Debug, Clone)]
pub struct Block {
    pub lines: Vec<Line>,
    pub size: f32,
    pub ascent: f32,
    pub descent: f32,
    pub leading: f32,
}

impl Block {
    pub fn line_height(&self) -> f32 {
        self.ascent + self.descent + self.leading
    }

    pub fn height(&self) -> f32 {
        self.line_height() * self.lines.len() as f32
    }

    pub fn width(&self) -> f32 {
        self.lines.iter().map(|line| line.width).fold(0.0, f32::max)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy)]
pub struct Outline {
    pub color: Color,
    pub width: f32,
    pub under: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct TextPaint {
    pub fill: Color,
    pub outline: Option<Outline>,
}

fn is_emoji_scalar(c: char) -> bool {
    let code = c as u32;
    matches!(code,
        0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0x2300..=0x23FF
            | 0xFE0F | 0x200D | 0x20E3 | 0xE0020..=0xE007F)
}

fn ignorable(c: char) -> bool {
    matches!(
        c as u32,
        0x200D | 0xFE0E | 0xFE0F | 0x20E3 | 0xE0020..=0xE007F
    ) || (0x1F3FB..=0x1F3FF).contains(&(c as u32))
}

impl FontSet {
    pub fn new(primary: Face) -> Result<Self> {
        let bold = primary.embolden || primary.font.default_attributes().weight.value() >= 600.0;
        let mut faces = vec![primary];
        let emoji = fonts::emoji().map(|face| {
            faces.push(face.clone());
            faces.len() - 1
        });
        faces.push(fonts::fallback(bold)?);
        Ok(Self { faces, emoji })
    }

    pub fn emoji_only() -> Result<Self> {
        let mut set = Self::new(fonts::fallback(false)?)?;
        if let Some(index) = set.emoji {
            set.faces.swap(0, index);
            set.emoji = Some(0);
        }
        Ok(set)
    }

    fn covers(&self, face: usize, grapheme: &str) -> bool {
        let charmap = self.faces[face].font.charmap();
        grapheme
            .chars()
            .filter(|c| !ignorable(*c) || face == self.emoji.unwrap_or(usize::MAX))
            .all(|c| charmap.map_unicode(c).is_some())
    }

    fn pick(&self, grapheme: &str) -> usize {
        if let Some(emoji) = self.emoji {
            let wants = grapheme.chars().any(|c| c == '\u{FE0F}' || c == '\u{200D}')
                || grapheme.chars().any(is_emoji_scalar) && !self.covers(0, grapheme);
            if wants && self.covers(emoji, grapheme) {
                return emoji;
            }
        }
        (0..self.faces.len())
            .find(|index| self.covers(*index, grapheme))
            .unwrap_or(0)
    }

    fn scale(&self, face: usize, size: f32) -> f32 {
        size / f32::from(self.faces[face].font.units_per_em().max(1))
    }

    fn shape_run(&self, face: usize, text: &str, size: f32, pen: &mut f32, out: &mut Vec<Glyph>) {
        let font = &self.faces[face].font;
        let shaper = ShaperFont::new(font);
        let mut buffer = Buffer::new();
        buffer.push_str(text);
        buffer.guess_segment_properties();
        if harfrust::shape(&shaper, &mut buffer, ShapeOptions::new()).is_err() {
            return;
        }
        let scale = self.scale(face, size);
        for (info, position) in buffer.glyph_infos().iter().zip(buffer.glyph_positions()) {
            out.push(Glyph {
                face,
                id: info.glyph_id,
                x: *pen + position.x_offset as f32 * scale,
                y: -(position.y_offset as f32) * scale,
            });
            *pen += position.x_advance as f32 * scale;
        }
    }

    pub fn shape(&self, text: &str, size: f32) -> Line {
        let mut glyphs = Vec::new();
        let mut pen = 0.0;
        let mut run = String::new();
        let mut run_face = None;
        for grapheme in text.graphemes(true) {
            let face = self.pick(grapheme);
            if run_face.is_some_and(|current| current != face) {
                if let Some(current) = run_face {
                    self.shape_run(current, &run, size, &mut pen, &mut glyphs);
                }
                run.clear();
            }
            run_face = Some(face);
            run.push_str(grapheme);
        }
        if let Some(current) = run_face {
            self.shape_run(current, &run, size, &mut pen, &mut glyphs);
        }
        Line { glyphs, width: pen }
    }

    pub fn metrics(&self, size: f32) -> (f32, f32, f32) {
        let font = &self.faces[0].font;
        let metrics = font.metrics();
        let line = metrics
            .hhea_line
            .filter(|line| line.ascender.to_f32() > 0.0)
            .or(metrics.typo_line);
        let scale = self.scale(0, size);
        line.map_or((size * 0.9, size * 0.25, 0.0), |line| {
            (
                line.ascender.to_f32() * scale,
                -line.descender.to_f32() * scale,
                line.line_gap.to_f32().max(0.0) * scale,
            )
        })
    }

    fn append(line: &mut Line, piece: &Line) {
        let offset = line.width;
        line.glyphs.extend(piece.glyphs.iter().map(|glyph| Glyph {
            x: glyph.x + offset,
            ..*glyph
        }));
        line.width += piece.width;
    }

    pub fn layout(&self, text: &str, size: f32, max_width: Option<f32>) -> Block {
        let (ascent, descent, leading) = self.metrics(size);
        let mut lines = Vec::new();
        for paragraph in text.split('\n') {
            let Some(limit) = max_width else {
                lines.push(self.shape(paragraph.trim_end(), size));
                continue;
            };
            let mut current = Line::default();
            let mut pending_space = 0.0;
            let mut has_word = false;
            for word in paragraph.split(' ') {
                if word.is_empty() {
                    pending_space += self.shape(" ", size).width;
                    continue;
                }
                let shaped = self.shape(word, size);
                let space = if has_word {
                    pending_space + self.shape(" ", size).width
                } else {
                    pending_space
                };
                if has_word && current.width + space + shaped.width > limit + 0.01 {
                    lines.push(std::mem::take(&mut current));
                    pending_space = 0.0;
                } else {
                    current.width += space;
                    pending_space = 0.0;
                }
                if shaped.width > limit + 0.01 {
                    for grapheme in word.graphemes(true) {
                        let piece = self.shape(grapheme, size);
                        if current.width > 0.0 && current.width + piece.width > limit + 0.01 {
                            lines.push(std::mem::take(&mut current));
                        }
                        Self::append(&mut current, &piece);
                    }
                } else {
                    Self::append(&mut current, &shaped);
                }
                has_word = true;
            }
            lines.push(current);
        }
        Block {
            lines,
            size,
            ascent,
            descent,
            leading,
        }
    }

    fn outline_path(
        &self,
        glyph: &Glyph,
        origin_x: f32,
        baseline: f32,
        size: f32,
        builder: &mut PathBuilder,
    ) -> bool {
        let face = &self.faces[glyph.face];
        let Some(outline) = face.font.outline_glyphs().get(GlyphId::new(glyph.id)) else {
            return false;
        };
        let mut sink = Sink {
            builder,
            scale: self.scale(glyph.face, size),
            x: origin_x + glyph.x,
            y: baseline + glyph.y,
            slant: if face.slant { SLANT } else { 0.0 },
        };
        outline
            .draw(&DrawOptions::new(), DrawMemory::Scratch, &mut sink)
            .is_ok()
    }

    fn bitmap(
        &self,
        glyph: &Glyph,
        origin_x: f32,
        baseline: f32,
        size: f32,
    ) -> Option<(Pixmap, Rect)> {
        let face = &self.faces[glyph.face];
        let strikes = face.font.bitmap_strikes();
        let image = strikes.select_bitmap(GlyphId::new(glyph.id), Some(size))?;
        let rgba = match image.pixels() {
            Pixels::Png(data) => super::common::decode_bytes(data, super::common::Format::Png)
                .ok()?
                .to_rgba8(),
            Pixels::Bgra(data) => RgbaImage::from_fn(image.width(), image.height(), |x, y| {
                let [blue, green, red, alpha] = data.pixel(x, y).unwrap_or([0; 4]);
                let un = |v: u8| {
                    if alpha == 0 {
                        0
                    } else {
                        ((u32::from(v) * 255 + u32::from(alpha) / 2) / u32::from(alpha)).min(255)
                            as u8
                    }
                };
                image::Rgba([un(red), un(green), un(blue), alpha])
            }),
            Pixels::Mask(_) => return None,
        };
        let pixmap = to_pixmap(&rgba)?;
        let units = self.scale(glyph.face, size);
        let px = size / f32::from(image.ppem().max(1));
        let top_px = match image.origin() {
            Origin::TopLeft => image.inner_y_bearing(),
            Origin::BottomLeft => image.inner_y_bearing() + image.height() as i32,
        };
        let left = origin_x
            + glyph.x
            + image.x_bearing() as f32 * units
            + image.inner_x_bearing() as f32 * px;
        let top = baseline + glyph.y - image.y_bearing() as f32 * units - top_px as f32 * px;
        let rect = Rect::from_xywh(
            left,
            top,
            image.width() as f32 * px,
            image.height() as f32 * px,
        )?;
        Some((pixmap, rect))
    }

    pub fn ink_bounds(&self, line: &Line, size: f32) -> Option<Rect> {
        let mut bounds: Option<Rect> = None;
        let mut join = |rect: Rect| {
            bounds = Some(match bounds {
                Some(current) => Rect::from_ltrb(
                    current.left().min(rect.left()),
                    current.top().min(rect.top()),
                    current.right().max(rect.right()),
                    current.bottom().max(rect.bottom()),
                )
                .unwrap_or(current),
                None => rect,
            });
        };
        for glyph in &line.glyphs {
            if let Some((_, rect)) = self.bitmap(glyph, 0.0, 0.0, size) {
                join(rect);
                continue;
            }
            let mut builder = PathBuilder::new();
            if self.outline_path(glyph, 0.0, 0.0, size, &mut builder) {
                if let Some(path) = builder.finish() {
                    join(path.bounds());
                }
            }
        }
        bounds
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_line(
        &self,
        target: &mut Pixmap,
        line: &Line,
        origin_x: f32,
        baseline: f32,
        size: f32,
        paint: TextPaint,
        transform: Transform,
    ) {
        let mut builder = PathBuilder::new();
        let mut bold = PathBuilder::new();
        let mut images = Vec::new();
        for glyph in &line.glyphs {
            if let Some(found) = self.bitmap(glyph, origin_x, baseline, size) {
                images.push(found);
                continue;
            }
            if self.faces[glyph.face].embolden {
                self.outline_path(glyph, origin_x, baseline, size, &mut bold);
            }
            self.outline_path(glyph, origin_x, baseline, size, &mut builder);
        }
        let path = builder.finish();
        let bold_path = bold.finish();
        let fill = solid(paint.fill);
        let outline = paint.outline.filter(|outline| outline.width > 0.0);
        let stroke_with = |target: &mut Pixmap, outline: Outline| {
            let mut stroke = Stroke {
                width: outline.width,
                line_join: LineJoin::Round,
                line_cap: LineCap::Round,
                ..Stroke::default()
            };
            stroke.miter_limit = 4.0;
            if let Some(path) = &path {
                target.stroke_path(path, &solid(outline.color), &stroke, transform, None);
            }
            if let Some(path) = &bold_path {
                stroke.width = outline.width + size * EMBOLDEN;
                target.stroke_path(path, &solid(outline.color), &stroke, transform, None);
            }
        };
        if let Some(outline) = outline.filter(|outline| outline.under) {
            stroke_with(target, outline);
        }
        if let Some(path) = &path {
            target.fill_path(path, &fill, FillRule::Winding, transform, None);
        }
        if let Some(path) = &bold_path {
            let stroke = Stroke {
                width: size * EMBOLDEN,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            target.stroke_path(path, &fill, &stroke, transform, None);
        }
        if let Some(outline) = outline.filter(|outline| !outline.under) {
            stroke_with(target, outline);
        }
        for (pixmap, rect) in images {
            draw_image(target, &pixmap, rect, transform, 1.0);
        }
    }

    pub fn draw_block(
        &self,
        target: &mut Pixmap,
        block: &Block,
        rect: Rect,
        align: Align,
        paint: TextPaint,
        transform: Transform,
    ) {
        let height = block.line_height();
        for (index, line) in block.lines.iter().enumerate() {
            let x = match align {
                Align::Left => rect.left(),
                Align::Center => rect.left() + (rect.width() - line.width) / 2.0,
                Align::Right => rect.right() - line.width,
            };
            let baseline = rect.top() + block.ascent + height * index as f32;
            self.draw_line(target, line, x, baseline, block.size, paint, transform);
        }
    }
}

pub fn solid(color: Color) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    paint
}

pub fn draw_image(
    target: &mut Pixmap,
    image: &Pixmap,
    rect: Rect,
    transform: Transform,
    opacity: f32,
) {
    let sx = rect.width() / image.width() as f32;
    let sy = rect.height() / image.height() as f32;
    let placed = transform.pre_concat(Transform::from_row(
        sx,
        0.0,
        0.0,
        sy,
        rect.left(),
        rect.top(),
    ));
    let paint = PixmapPaint {
        opacity,
        quality: if (sx - 1.0).abs() < 1e-4 && (sy - 1.0).abs() < 1e-4 {
            FilterQuality::Nearest
        } else {
            FilterQuality::Bicubic
        },
        ..PixmapPaint::default()
    };
    target.draw_pixmap(0, 0, image.as_ref(), &paint, placed, None);
}

pub fn to_pixmap(image: &RgbaImage) -> Option<Pixmap> {
    let mut data = image.as_raw().clone();
    for pixel in data.as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
        }
    }
    Pixmap::from_vec(
        data,
        resvg::tiny_skia::IntSize::from_wh(image.width().max(1), image.height().max(1))?,
    )
}

pub fn from_pixmap(pixmap: &Pixmap) -> RgbaImage {
    let mut data = pixmap.data().to_vec();
    for pixel in data.as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]);
        if alpha == 0 {
            pixel[..3].fill(0);
            continue;
        }
        if alpha < 255 {
            for channel in &mut pixel[..3] {
                *channel = ((u16::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }
    RgbaImage::from_raw(pixmap.width(), pixmap.height(), data).unwrap_or_default()
}

struct Sink<'a> {
    builder: &'a mut PathBuilder,
    scale: f32,
    x: f32,
    y: f32,
    slant: f32,
}

impl Sink<'_> {
    fn map(&self, x: f32, y: f32) -> (f32, f32) {
        (
            self.x + (x + y * self.slant) * self.scale,
            self.y - y * self.scale,
        )
    }
}

impl PathSink for Sink<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.map(x, y);
        self.builder.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.map(x, y);
        self.builder.line_to(x, y);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        let (cx0, cy0) = self.map(cx0, cy0);
        let (x, y) = self.map(x, y);
        self.builder.quad_to(cx0, cy0, x, y);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let (cx0, cy0) = self.map(cx0, cy0);
        let (cx1, cy1) = self.map(cx1, cy1);
        let (x, y) = self.map(x, y);
        self.builder.cubic_to(cx0, cy0, cx1, cy1, x, y);
    }

    fn close(&mut self) {
        self.builder.close();
    }
}

pub fn font_for(name: &str, bold: bool, italic: bool) -> Result<FontSet> {
    FontSet::new(fonts::resolve(name, bold, italic)?)
}

pub fn rgba(color: image::Rgba<u8>) -> Color {
    Color::from_rgba8(color.0[0], color.0[1], color.0[2], color.0[3])
}

pub fn text_image(
    fonts: &FontSet,
    block: &Block,
    align: Align,
    fill: image::Rgba<u8>,
    outline: Option<(image::Rgba<u8>, f32)>,
) -> RgbaImage {
    let radius = outline.map_or(0.0, |(_, radius)| radius);
    let pad = (block.size * 0.1).ceil() + 2.0 + radius.ceil();
    let width = (block.width() + pad * 2.0).ceil().max(1.0);
    let height = (block.height() + pad * 2.0).ceil().max(1.0);
    let Some(mut pixmap) = Pixmap::new(width as u32, height as u32) else {
        return RgbaImage::new(1, 1);
    };
    let Some(rect) = Rect::from_xywh(pad, pad, block.width().max(1.0), block.height().max(1.0))
    else {
        return RgbaImage::new(1, 1);
    };
    let paint = TextPaint {
        fill: rgba(fill),
        outline: outline
            .filter(|(_, radius)| *radius > 0.0)
            .map(|(color, radius)| Outline {
                color: rgba(color),
                width: radius * 2.0,
                under: true,
            }),
    };
    fonts.draw_block(
        &mut pixmap,
        block,
        rect,
        align,
        paint,
        Transform::identity(),
    );
    from_pixmap(&pixmap)
}

pub fn fit(
    fonts: &FontSet,
    text: &str,
    (max_width, max_height): (f32, f32),
    largest: f32,
    max_lines: Option<usize>,
) -> Block {
    let mut size = largest.max(6.0);
    loop {
        let block = fonts.layout(text, size, Some(max_width));
        let fits = block.width() <= max_width
            && block.height() <= max_height
            && max_lines.is_none_or(|limit| block.lines.len() <= limit);
        if fits || size <= 6.0 {
            return block;
        }
        size = (size * 0.92).max(6.0);
    }
}
