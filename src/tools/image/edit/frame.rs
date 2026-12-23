use anyhow::{Context, Result};
use resvg::tiny_skia::{FillRule, Mask, Pixmap, PixmapPaint, Rect, Transform};

use super::layers::{color, rounded_rect, shadow_under};
use super::plan::{Frame, FrameKind};
use crate::tools::image::typeset::solid;

fn canvas(width: f32, height: f32) -> Result<Pixmap> {
    Pixmap::new(width.max(1.0) as u32, height.max(1.0) as u32)
        .context("not enough memory to draw the frame")
}

pub fn apply(frame: &Frame, image: &Pixmap) -> Result<Pixmap> {
    let width = image.width() as f32;
    let height = image.height() as f32;
    let base = width.min(height);
    let border = (frame.width as f32 * base).max(0.0).round();
    let fill = color(frame.color);
    match frame.kind {
        FrameKind::Solid | FrameKind::Polaroid => {
            let polaroid = frame.kind == FrameKind::Polaroid;
            let bottom = if polaroid {
                (border * 3.5).max(base * 0.12).round()
            } else {
                border
            };
            let side = if polaroid {
                border.max(base * 0.035).round()
            } else {
                border
            };
            let mut out = canvas(width + side * 2.0, height + side + bottom)?;
            let opaque = fill.to_color_u8();
            let alpha = f32::from(opaque.alpha()) / 255.0;
            let mut background = solid(
                resvg::tiny_skia::Color::from_rgba(
                    fill.red() * alpha,
                    fill.green() * alpha,
                    fill.blue() * alpha,
                    1.0,
                )
                .unwrap_or(resvg::tiny_skia::Color::BLACK),
            );
            background.anti_alias = false;
            out.fill_rect(
                Rect::from_xywh(0.0, 0.0, out.width() as f32, out.height() as f32)
                    .context("the frame has no area")?,
                &background,
                Transform::identity(),
                None,
            );
            out.draw_pixmap(
                side as i32,
                side as i32,
                image.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
            for pixel in out.data_mut().as_chunks_mut::<4>().0 {
                pixel[3] = 255;
            }
            Ok(out)
        }
        FrameKind::Rounded => {
            let (cw, ch) = (width + border * 2.0, height + border * 2.0);
            let mut out = canvas(cw, ch)?;
            let radius = frame.radius as f32 * cw.min(ch);
            let outer = Rect::from_xywh(0.0, 0.0, cw, ch).context("the frame has no area")?;
            if border > 0.0 {
                if let Some(path) = rounded_rect(outer, radius) {
                    out.fill_path(
                        &path,
                        &solid(fill),
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
            }
            let inner =
                Rect::from_xywh(border, border, width, height).context("the frame has no area")?;
            let mut mask =
                Mask::new(out.width(), out.height()).context("not enough memory for the frame")?;
            if let Some(path) = rounded_rect(inner, (radius - border).max(0.0)) {
                mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
            }
            out.draw_pixmap(
                border as i32,
                border as i32,
                image.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                Some(&mask),
            );
            Ok(out)
        }
        FrameKind::Shadow => {
            let padding = border.max(base * 0.05).round();
            let mut out = canvas(width + padding * 2.0, height + padding * 2.0)?;
            let mut placed = canvas(width + padding * 2.0, height + padding * 2.0)?;
            placed.draw_pixmap(
                padding as i32,
                padding as i32,
                image.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
            shadow_under(
                &mut out,
                &placed,
                0.0,
                padding * 0.25,
                padding * 0.7 / 2.0,
                0.5,
            );
            out.draw_pixmap(
                0,
                0,
                placed.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
            Ok(out)
        }
    }
}
