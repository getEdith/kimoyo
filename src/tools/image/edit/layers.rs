use anyhow::{Context, Result};
use image::{Rgba, RgbaImage};
use resvg::tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Path, PathBuilder, Pixmap, PixmapPaint, Rect, Stroke,
    Transform,
};

use super::blur;
use super::plan::{
    Area, Content, Drawing, Layer, Point, ShapeKind, ShapeStyle, TextAlign, TextStyle,
};
use crate::tools::image::typeset::{self, Align, FontSet, Outline, TextPaint, solid};

pub struct Assets {
    pub fonts: Vec<Option<FontSet>>,
    pub sticker: Option<FontSet>,
    pub images: Vec<Option<Pixmap>>,
}

pub fn color(rgba: Rgba<u8>) -> Color {
    Color::from_rgba8(rgba.0[0], rgba.0[1], rgba.0[2], rgba.0[3])
}

const KAPPA: f32 = 0.552_284_8;

pub fn rounded_rect(rect: Rect, radius: f32) -> Option<Path> {
    let r = radius
        .max(0.0)
        .min(rect.width() / 2.0)
        .min(rect.height() / 2.0);
    if r <= 0.0 {
        return Some(PathBuilder::from_rect(rect));
    }
    let (l, t, rt, b) = (rect.left(), rect.top(), rect.right(), rect.bottom());
    let k = r * KAPPA;
    let mut builder = PathBuilder::new();
    builder.move_to(l + r, t);
    builder.line_to(rt - r, t);
    builder.cubic_to(rt - r + k, t, rt, t + r - k, rt, t + r);
    builder.line_to(rt, b - r);
    builder.cubic_to(rt, b - r + k, rt - r + k, b, rt - r, b);
    builder.line_to(l + r, b);
    builder.cubic_to(l + r - k, b, l, b - r + k, l, b - r);
    builder.line_to(l, t + r);
    builder.cubic_to(l, t + r - k, l + r - k, t, l + r, t);
    builder.close();
    builder.finish()
}

fn frame_rect(frame: Area, width: f32, height: f32) -> Option<Rect> {
    Rect::from_xywh(
        frame.x as f32 * width,
        frame.y as f32 * height,
        frame.width as f32 * width,
        frame.height as f32 * height,
    )
}

fn point(unit: Point, rect: Rect) -> (f32, f32) {
    (
        rect.left() + unit.x as f32 * rect.width(),
        rect.top() + unit.y as f32 * rect.height(),
    )
}

pub fn shadow_under(target: &mut Pixmap, art: &Pixmap, dx: f32, dy: f32, sigma: f32, alpha: f32) {
    let full_width = art.width() as usize;
    let pixels = art.data().as_chunks::<4>().0;
    let mut bounds: Option<(usize, usize, usize, usize)> = None;
    for (index, pixel) in pixels.iter().enumerate() {
        if pixel[3] > 0 {
            let (x, y) = (index % full_width, index / full_width);
            bounds = Some(bounds.map_or((x, y, x, y), |(left, top, right, bottom)| {
                (left.min(x), top.min(y), right.max(x), bottom.max(y))
            }));
        }
    }
    let Some((left, top, right, bottom)) = bounds else {
        return;
    };
    let (width, height) = (right - left + 1, bottom - top + 1);
    let mut plane = Vec::with_capacity(width * height);
    for y in top..=bottom {
        for x in left..=right {
            plane.push(f32::from(pixels[y * full_width + x][3]) / 255.0);
        }
    }
    let pad = (sigma * 3.0).ceil() as usize + 1;
    let (blurred, bw, bh) = blur::gaussian_padded(&plane, width, height, sigma, pad);
    let Some(mut shadow) = Pixmap::new(bw as u32, bh as u32) else {
        return;
    };
    for (pixel, value) in shadow
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(&blurred)
    {
        pixel[3] = (value * alpha * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    target.draw_pixmap(
        0,
        0,
        shadow.as_ref(),
        &PixmapPaint::default(),
        Transform::from_translate(dx + left as f32 - pad as f32, dy + top as f32 - pad as f32),
        None,
    );
}

pub fn draw_layers(canvas: &mut Pixmap, layers: &[(usize, &Layer)], assets: &Assets) -> Result<()> {
    for (index, layer) in layers {
        let mut alpha = layer.opacity.clamp(0.0, 1.0) as f32;
        if let Content::Drawing(drawing) = &layer.content {
            if drawing.highlighter {
                alpha *= 0.4;
            }
        }
        if alpha <= 0.0 {
            continue;
        }
        let needs_group =
            alpha < 0.999 || matches!(&layer.content, Content::Text(style) if style.shadow);
        if needs_group {
            let mut group = Pixmap::new(canvas.width(), canvas.height())
                .context("not enough memory to draw a layer")?;
            draw_content(&mut group, *index, layer, assets);
            canvas.draw_pixmap(
                0,
                0,
                group.as_ref(),
                &PixmapPaint {
                    opacity: alpha,
                    ..PixmapPaint::default()
                },
                Transform::identity(),
                None,
            );
        } else {
            draw_content(canvas, *index, layer, assets);
        }
    }
    Ok(())
}

fn draw_content(target: &mut Pixmap, index: usize, layer: &Layer, assets: &Assets) {
    let (width, height) = (target.width() as f32, target.height() as f32);
    let Some(rect) = frame_rect(layer.frame, width, height) else {
        return;
    };
    let base = width.min(height);
    let transform = if layer.rotation.abs() > 0.001 {
        Transform::from_rotate_at(
            layer.rotation as f32,
            rect.left() + rect.width() / 2.0,
            rect.top() + rect.height() / 2.0,
        )
    } else {
        Transform::identity()
    };
    match &layer.content {
        Content::Text(style) => {
            if let Some(Some(fonts)) = assets.fonts.get(index) {
                draw_text(target, style, fonts, rect, height, transform);
            }
        }
        Content::Shape(style) => draw_shape(target, style, rect, base, transform),
        Content::Drawing(drawing) => draw_strokes(target, drawing, rect, base, transform),
        Content::Sticker(text) => {
            if let Some(fonts) = &assets.sticker {
                draw_sticker(target, text, fonts, rect, transform);
            }
        }
        Content::Image(_) => {
            if let Some(Some(image)) = assets.images.get(index) {
                let (iw, ih) = (image.width() as f32, image.height() as f32);
                let scale = (rect.width() / iw).min(rect.height() / ih);
                let (fw, fh) = (iw * scale, ih * scale);
                if let Some(fitted) = Rect::from_xywh(
                    rect.left() + (rect.width() - fw) / 2.0,
                    rect.top() + (rect.height() - fh) / 2.0,
                    fw,
                    fh,
                ) {
                    typeset::draw_image(target, image, fitted, transform, 1.0);
                }
            }
        }
        Content::Redact { .. } => {}
    }
}

pub fn text_box(
    style: &TextStyle,
    fonts: &FontSet,
    rect: Rect,
    canvas_height: f32,
) -> (typeset::Block, Option<Rect>) {
    let size = (style.size as f32 * canvas_height).max(1.0);
    let block = fonts.layout(&style.text, size, Some(rect.width()));
    let height = block.height().max(size * 1.2);
    let top = rect.top() + rect.height() / 2.0 - height / 2.0;
    (
        block,
        Rect::from_xywh(rect.left(), top, rect.width(), height),
    )
}

fn draw_text(
    target: &mut Pixmap,
    style: &TextStyle,
    fonts: &FontSet,
    rect: Rect,
    canvas_height: f32,
    transform: Transform,
) {
    let size = (style.size as f32 * canvas_height).max(1.0);
    if let Some(background) = style.background {
        let radius = (rect.height() / 2.0).min(size * 0.3);
        if let Some(path) = rounded_rect(rect, radius) {
            target.fill_path(
                &path,
                &solid(color(background)),
                FillRule::Winding,
                transform,
                None,
            );
        }
    }
    let (block, area) = text_box(style, fonts, rect, canvas_height);
    let Some(area) = area else {
        return;
    };
    let align = match style.align {
        TextAlign::Left => Align::Left,
        TextAlign::Center => Align::Center,
        TextAlign::Right => Align::Right,
    };
    let paint = TextPaint {
        fill: color(style.color),
        outline: style
            .stroke_color
            .filter(|_| style.stroke_width > 0.0)
            .map(|stroke| Outline {
                color: color(stroke),
                width: style.stroke_width as f32 * size,
                under: false,
            }),
    };
    if style.shadow {
        let passes = match paint.outline {
            Some(outline) => vec![
                TextPaint {
                    fill: paint.fill,
                    outline: None,
                },
                TextPaint {
                    fill: Color::TRANSPARENT,
                    outline: Some(outline),
                },
            ],
            None => vec![paint],
        };
        for pass in passes {
            let Some(mut art) = Pixmap::new(target.width(), target.height()) else {
                return;
            };
            fonts.draw_block(&mut art, &block, area, align, pass, transform);
            shadow_under(target, &art, 0.0, size * 0.04, size * 0.14 / 2.0, 0.55);
            target.draw_pixmap(
                0,
                0,
                art.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
    } else {
        fonts.draw_block(target, &block, area, align, paint, transform);
    }
}

fn draw_shape(
    target: &mut Pixmap,
    style: &ShapeStyle,
    rect: Rect,
    base: f32,
    transform: Transform,
) {
    let line_width = (style.stroke_width as f32 * base).max(1.0);
    let stroke_color = color(style.stroke_color);
    let stroke = Stroke {
        width: line_width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    match style.shape {
        ShapeKind::Rectangle | ShapeKind::Ellipse => {
            let half = line_width / 2.0;
            let Some(inset) = Rect::from_xywh(
                rect.left() + half,
                rect.top() + half,
                rect.width() - line_width,
                rect.height() - line_width,
            ) else {
                return;
            };
            let path = if style.shape == ShapeKind::Ellipse {
                PathBuilder::from_oval(inset)
            } else {
                let shorter = inset.width().min(inset.height());
                rounded_rect(
                    inset,
                    (style.corner_radius as f32 * shorter).min(shorter / 2.0),
                )
            };
            let Some(path) = path else {
                return;
            };
            if let Some(fill) = style.fill {
                target.fill_path(
                    &path,
                    &solid(color(fill)),
                    FillRule::Winding,
                    transform,
                    None,
                );
            }
            target.stroke_path(&path, &solid(stroke_color), &stroke, transform, None);
        }
        ShapeKind::Line | ShapeKind::Arrow => {
            let start = point(style.start, rect);
            let end = point(style.end, rect);
            let mut builder = PathBuilder::new();
            builder.move_to(start.0, start.1);
            builder.line_to(end.0, end.1);
            if let Some(path) = builder.finish() {
                target.stroke_path(&path, &solid(stroke_color), &stroke, transform, None);
            }
            if style.shape != ShapeKind::Arrow {
                return;
            }
            let angle = (end.1 - start.1).atan2(end.0 - start.0);
            let length = (line_width * 4.0).max(10.0);
            let spread = std::f32::consts::PI / 7.0;
            let mut head = PathBuilder::new();
            head.move_to(end.0, end.1);
            head.line_to(
                end.0 - length * (angle - spread).cos(),
                end.1 - length * (angle - spread).sin(),
            );
            head.line_to(
                end.0 - length * (angle + spread).cos(),
                end.1 - length * (angle + spread).sin(),
            );
            head.close();
            if let Some(path) = head.finish() {
                target.fill_path(
                    &path,
                    &solid(stroke_color),
                    FillRule::Winding,
                    transform,
                    None,
                );
            }
        }
    }
}

fn draw_strokes(
    target: &mut Pixmap,
    drawing: &Drawing,
    rect: Rect,
    base: f32,
    transform: Transform,
) {
    let paint = solid(color(drawing.color));
    let width =
        (drawing.width as f32 * base * if drawing.highlighter { 2.5 } else { 1.0 }).max(1.0);
    let stroke = Stroke {
        width,
        line_cap: if drawing.highlighter {
            LineCap::Square
        } else {
            LineCap::Round
        },
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    for points in &drawing.strokes {
        let Some(first) = points.first() else {
            continue;
        };
        let (x, y) = point(*first, rect);
        if points.len() == 1 {
            if let Some(path) = PathBuilder::from_circle(x, y, width / 2.0) {
                target.fill_path(&path, &paint, FillRule::Winding, transform, None);
            }
            continue;
        }
        let mut builder = PathBuilder::new();
        builder.move_to(x, y);
        for next in &points[1..] {
            let (nx, ny) = point(*next, rect);
            builder.line_to(nx, ny);
        }
        if let Some(path) = builder.finish() {
            target.stroke_path(&path, &paint, &stroke, transform, None);
        }
    }
}

fn draw_sticker(
    target: &mut Pixmap,
    text: &str,
    fonts: &FontSet,
    rect: Rect,
    transform: Transform,
) {
    let size = (rect.height() * 0.82).max(1.0);
    let line = fonts.shape(text, size);
    let Some(bounds) = fonts.ink_bounds(&line, size) else {
        return;
    };
    let width = bounds.width().max(1.0);
    let scale = (rect.width() / width).min(1.0);
    let placed = transform
        .pre_translate(
            rect.left() + rect.width() / 2.0,
            rect.top() + rect.height() / 2.0,
        )
        .pre_scale(scale, scale)
        .pre_translate(
            -(bounds.left() + bounds.width() / 2.0),
            -(bounds.top() + bounds.height() / 2.0),
        );
    fonts.draw_line(
        target,
        &line,
        0.0,
        0.0,
        size,
        TextPaint {
            fill: Color::BLACK,
            outline: None,
        },
        placed,
    );
}

pub fn to_canvas(image: &RgbaImage) -> Result<Pixmap> {
    typeset::to_pixmap(image).context("not enough memory for the canvas")
}
