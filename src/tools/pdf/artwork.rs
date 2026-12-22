use std::collections::HashSet;

use hayro::hayro_interpret::pattern::Pattern;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{
    BlendMode, CacheKey, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, Paint, SoftMask, font::GlyphRun,
};
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::{BezPath, PathEl, Point, Rect, Shape};

use super::shared::{Shared, interpret};

const SMALLEST_PICTURE: f64 = 5.0;
const SMALLEST_LETTER: f64 = 3.0;
const LARGEST_LETTER: f64 = 250.0;
const JOINED: f64 = 1.5;
const FEWEST_SPECKS: usize = 30;
const MOST_PIECES: usize = 4000;

struct Drawn {
    bounds: Rect,
    plain: bool,
}

#[derive(Default)]
struct Artwork {
    pictures: Vec<Rect>,
    specks: Vec<Rect>,
    shapes: Vec<Drawn>,
    masks: HashSet<u128>,
    masked_words: bool,
    inside: bool,
}

impl Artwork {
    fn look_into(&mut self, mask: Option<&SoftMask<'_>>) {
        let Some(mask) = mask else {
            return;
        };
        if self.masks.insert(mask.cache_key()) {
            let outer = std::mem::replace(&mut self.inside, true);
            mask.interpret(&mut Shared(self));
            self.inside = outer;
        }
    }
}

impl<'a> Device<'a> for Artwork {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, _: &DrawMode) {
        self.look_into(props.soft_mask.as_ref());
        let path = props.transform * path;
        if let Paint::Pattern(pattern) = &props.paint
            && matches!(**pattern, Pattern::Tiling(_))
        {
            self.pictures.push(path.bounding_box());
        }
        for part in path
            .elements()
            .chunk_by(|_, next| !matches!(next, PathEl::MoveTo(_)))
        {
            let bounds = BezPath::from_vec(part.to_vec()).bounding_box();
            let size = bounds.height().max(bounds.width());
            if size < SMALLEST_LETTER {
                self.specks.push(bounds);
            } else if size <= LARGEST_LETTER {
                self.shapes.push(Drawn {
                    bounds,
                    plain: is_plain(part),
                });
            }
        }
    }
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, mask: Option<SoftMask<'a>>, _: BlendMode) {
        self.look_into(mask.as_ref());
    }
    fn draw_glyph_run(&mut self, _: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        self.masked_words |= self.inside;
        self.look_into(props.soft_mask.as_ref());
    }
    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        self.look_into(props.soft_mask.as_ref());
        let area = Rect::new(
            0.0,
            0.0,
            f64::from(image.width()),
            f64::from(image.height()),
        );
        self.pictures
            .push(props.transform.transform_rect_bbox(area));
    }
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

fn is_plain(part: &[PathEl]) -> bool {
    let mut points: Vec<Point> = Vec::new();
    for step in part {
        match step {
            PathEl::MoveTo(point) | PathEl::LineTo(point) => {
                if points
                    .last()
                    .is_none_or(|last| last.distance(*point) > 0.01)
                {
                    points.push(*point);
                }
            }
            PathEl::ClosePath => {}
            PathEl::QuadTo(..) | PathEl::CurveTo(..) => return false,
        }
    }
    if points.len() > 1 && points[0].distance(points[points.len() - 1]) <= 0.01 {
        points.pop();
    }
    let square = |a: Point, b: Point| (a.x - b.x).abs() < 0.01 || (a.y - b.y).abs() < 0.01;
    points.len() <= 2
        || (points.len() == 4 && (0..4).all(|at| square(points[at], points[(at + 1) % 4])))
}

fn apart(a: Rect, b: Rect) -> f64 {
    let across = (a.x0.max(b.x0) - a.x1.min(b.x1)).max(0.0);
    let down = (a.y0.max(b.y0) - a.y1.min(b.y1)).max(0.0);
    across.max(down)
}

fn fills_a_picture(pieces: &[Rect], fewest: usize) -> bool {
    let large = |area: Rect| area.width().min(area.height()) >= SMALLEST_PICTURE;
    if fewest <= 1 && pieces.iter().any(|piece| large(*piece)) {
        return true;
    }
    if pieces.len() > MOST_PIECES {
        return true;
    }
    let mut left: Vec<Rect> = pieces.to_vec();
    while let Some(first) = left.pop() {
        let mut waiting = vec![first];
        let mut whole = first;
        let mut count = 0;
        while let Some(piece) = waiting.pop() {
            count += 1;
            whole = whole.union(piece);
            let mut at = 0;
            while at < left.len() {
                if apart(piece, left[at]) <= JOINED {
                    waiting.push(left.swap_remove(at));
                } else {
                    at += 1;
                }
            }
        }
        if count >= fewest && large(whole) {
            return true;
        }
    }
    false
}

fn neighbours(a: &Drawn, b: &Drawn) -> bool {
    let size = |shape: &Drawn| shape.bounds.width().max(shape.bounds.height());
    let (large, small) = (size(a).max(size(b)), size(a).min(size(b)));
    small >= 0.3 * large
        && a.bounds.center().distance(b.bounds.center()) >= 0.2 * large
        && apart(a.bounds, b.bounds) <= 0.6 * large
}

fn spells(shapes: &[Drawn]) -> bool {
    if shapes.len() > MOST_PIECES {
        return true;
    }
    shapes.iter().any(|middle| {
        let beside: Vec<&Drawn> = shapes
            .iter()
            .filter(|other| neighbours(middle, other))
            .collect();
        beside.iter().any(|first| {
            let to_first = first.bounds.center() - middle.bounds.center();
            beside.iter().any(|last| {
                let to_last = last.bounds.center() - middle.bounds.center();
                let opposite = to_first.dot(to_last) <= -0.7 * to_first.hypot() * to_last.hypot();
                opposite && !(middle.plain && first.plain && last.plain)
            })
        })
    })
}

pub fn needs_review(page: &Page<'_>) -> bool {
    let (width, height) = page.render_dimensions();
    let cache = InterpreterCache::new();
    let mut context = Context::new(
        page.initial_transform(true).to_kurbo(),
        Rect::new(0.0, 0.0, f64::from(width), f64::from(height)),
        &cache,
        page.xref(),
        InterpreterSettings::default(),
    );
    let mut artwork = Artwork::default();
    interpret(page, &mut context, &mut artwork);
    artwork.masked_words
        || fills_a_picture(&artwork.pictures, 1)
        || fills_a_picture(&artwork.specks, FEWEST_SPECKS)
        || spells(&artwork.shapes)
}

#[cfg(test)]
mod tests {
    use hayro::kurbo::Rect;

    use super::{Drawn, fills_a_picture, spells};

    fn row(count: usize, step: f64, rise: f64, plain: bool) -> Vec<Drawn> {
        (0..count)
            .map(|index| {
                let (x, y) = (step * index as f64, rise * index as f64);
                Drawn {
                    bounds: Rect::new(x, y, x + 6.0, y + 10.0),
                    plain,
                }
            })
            .collect()
    }

    #[test]
    fn rows_of_shapes_may_be_words() {
        assert!(spells(&row(4, 7.0, 0.0, false)));
        assert!(spells(&row(4, 6.0, 5.0, false)));
        assert!(!spells(&row(4, 7.0, 0.0, true)));
        assert!(!spells(&row(4, 40.0, 0.0, false)));
        assert!(!spells(&row(2, 7.0, 0.0, false)));
    }

    #[test]
    fn pieces_are_joined_before_they_are_measured() {
        let strips = |count: usize, step: f64| -> Vec<Rect> {
            (0..count)
                .map(|index| {
                    let y = step * index as f64;
                    Rect::new(0.0, y, 60.0, y + 3.0)
                })
                .collect()
        };
        assert!(fills_a_picture(&strips(4, 3.0), 1));
        assert!(fills_a_picture(&strips(4, 4.0), 1));
        assert!(!fills_a_picture(&strips(4, 30.0), 1));
        assert!(!fills_a_picture(&strips(1, 3.0), 1));
        assert!(!fills_a_picture(&strips(4, 3.0), 5));
    }
}
