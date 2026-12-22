use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Device, DrawMode, DrawProps, Image, ImageDrawProps, SoftMask,
};
use hayro::kurbo::{Affine, BezPath, Rect, Shape, Stroke, StrokeOpts, stroke};

use super::shared::Shared;

struct Ink {
    turn: Affine,
    bounds: Option<Rect>,
}

impl Ink {
    fn add(&mut self, area: Rect) {
        if area.is_finite() {
            self.bounds = Some(self.bounds.map_or(area, |all| all.union(area)));
        }
    }

    fn glyph<'a>(
        &mut self,
        glyph: &Glyph<'a>,
        placed: Affine,
        props: &DrawProps<'a>,
        mode: &DrawMode,
    ) {
        match glyph {
            Glyph::Outline(outline) => {
                let path = placed * outline.outline();
                self.draw_path(&path, props.clone(), mode);
            }
            Glyph::Type3(glyph) => {
                glyph.interpret(&mut Shared(self), props.transform, placed, &props.paint);
            }
        }
    }
}

fn stroked(path: &BezPath, mode: &DrawMode) -> Option<BezPath> {
    let (DrawMode::Stroke(line) | DrawMode::FillAndStroke(_, line)) = mode else {
        return None;
    };
    let style = Stroke::new(f64::from(line.line_width))
        .with_caps(line.line_cap)
        .with_join(line.line_join)
        .with_miter_limit(f64::from(line.miter_limit));
    Some(stroke(path, &style, &StrokeOpts::default(), 0.1))
}

impl<'a> Device<'a> for Ink {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, mode: &DrawMode) {
        let transform = self.turn * props.transform;
        for path in std::iter::once(path.clone()).chain(stroked(path, mode)) {
            if !path.elements().is_empty() {
                self.add((transform * path).bounding_box());
            }
        }
    }
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode) {}
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, mode: &DrawMode) {
        for glyph in run.glyphs() {
            self.glyph(glyph, glyph.transform(), &props, mode);
        }
    }
    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        let area = Rect::new(
            0.0,
            0.0,
            f64::from(image.width()),
            f64::from(image.height()),
        );
        self.add((self.turn * props.transform).transform_rect_bbox(area));
    }
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

pub fn ink<'a>(
    glyph: &Glyph<'a>,
    placed: Affine,
    props: &DrawProps<'a>,
    mode: &DrawMode,
    turn: Affine,
) -> Option<Rect> {
    let mut ink = Ink { turn, bounds: None };
    ink.glyph(glyph, placed, props, mode);
    ink.bounds
}
