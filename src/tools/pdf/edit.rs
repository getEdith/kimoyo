use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::{Context, Result};
use lopdf::{Document, Object, ObjectId, dictionary};
use serde_json::{Value, json};

use super::annotate::{ellipse_path, wrap};
use super::common::{PAPERS, invalid, load, page_ids, paper_size, pdf_target, save, unsupported};
use super::draw::{
    Canvas, Geometry, Rgb, TextRun, add_resource, fmt, opacity_state, overlay, rect_object,
    rotation,
};
use super::font::{Face3, Fonts};
use super::images::{Embedded, embed_image};
use super::ops::{COORD_MAX, Obj, check_point};
use crate::output::Output;
use crate::spec::Args;

pub const OPS: &[&str] = &[
    "text", "image", "rect", "ellipse", "line", "whiteout", "rotate", "delete", "blank",
];

const TEXT_KEYS: &[&str] = &[
    "op",
    "page",
    "x",
    "y",
    "text",
    "font_size",
    "font",
    "color",
    "align",
    "rotate",
    "opacity",
    "line_height",
    "width",
];
const IMAGE_KEYS: &[&str] = &[
    "op", "page", "path", "x", "y", "width", "height", "opacity", "rotate",
];
const SHAPE_KEYS: &[&str] = &[
    "op",
    "page",
    "x",
    "y",
    "width",
    "height",
    "fill",
    "stroke",
    "stroke_width",
    "opacity",
];
const WHITEOUT_KEYS: &[&str] = &["op", "page", "x", "y", "width", "height", "color"];
const LINE_KEYS: &[&str] = &[
    "op", "page", "x1", "y1", "x2", "y2", "color", "width", "opacity",
];
const ROTATE_KEYS: &[&str] = &["op", "page", "angle"];
const DELETE_KEYS: &[&str] = &["op", "page"];
const BLANK_KEYS: &[&str] = &["op", "after", "size", "landscape", "count"];

#[derive(Default)]
struct Editor {
    fonts: Option<Fonts>,
    canvases: Vec<(ObjectId, Canvas)>,
    resource_names: HashMap<(ObjectId, String), String>,
    states: HashMap<i64, ObjectId>,
    images: HashMap<PathBuf, Embedded>,
}

impl Editor {
    fn canvas(&mut self, page: ObjectId) -> &mut Canvas {
        let index = self
            .canvases
            .iter()
            .position(|(id, _)| *id == page)
            .unwrap_or_else(|| {
                self.canvases.push((page, Canvas::default()));
                self.canvases.len() - 1
            });
        &mut self.canvases[index].1
    }

    fn resource(
        &mut self,
        doc: &mut Document,
        page: ObjectId,
        category: &str,
        prefix: &str,
        target: ObjectId,
    ) -> Result<String> {
        let key = (page, format!("{category}:{}:{}", target.0, target.1));
        if let Some(name) = self.resource_names.get(&key) {
            return Ok(name.clone());
        }
        let name = add_resource(doc, page, category, prefix, Object::Reference(target))?;
        self.resource_names.insert(key, name.clone());
        Ok(name)
    }

    fn opacity(
        &mut self,
        doc: &mut Document,
        page: ObjectId,
        opacity: f64,
    ) -> Result<Option<String>> {
        if opacity >= 1.0 {
            return Ok(None);
        }
        let key = (opacity * 1000.0).round() as i64;
        let state = *self
            .states
            .entry(key)
            .or_insert_with(|| opacity_state(doc, opacity));
        self.resource(doc, page, "ExtGState", "KmGs", state)
            .map(Some)
    }

    fn font_id(&mut self, doc: &mut Document, face: Face3) -> Result<ObjectId> {
        if self.fonts.is_none() {
            self.fonts = Some(Fonts::new(doc)?);
        }
        Ok(self
            .fonts
            .as_ref()
            .context("fonts are missing")?
            .get(face)
            .id)
    }
}

fn targets(obj: &Obj<'_>, doc: &Document) -> Result<Vec<(u32, ObjectId)>> {
    let ids = page_ids(doc);
    let pages = obj.need_pages("page", ids.len() as u32)?;
    pages
        .into_iter()
        .map(|page| {
            ids.get(page as usize - 1)
                .map(|id| (page, *id))
                .context("page out of range")
        })
        .collect()
}

fn opacity(obj: &Obj<'_>) -> Result<f64> {
    Ok(obj.num("opacity", 0.0, 1.0)?.unwrap_or(1.0))
}

pub fn edit(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let items = args
        .json("operations")?
        .as_array()
        .ok_or_else(|| invalid("`operations` must be a JSON array of operation objects"))?;
    if items.is_empty() || items.len() > 2000 {
        return Err(invalid(format!(
            "`operations` must hold 1 to 2000 items, got {}",
            items.len()
        )));
    }
    let mut doc = load(args, &input)?;
    let mut editor = Editor::default();
    let mut applied = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let label = format!("operations[{index}]");
        let kind = item
            .get("op")
            .and_then(Value::as_str)
            .map(str::to_ascii_lowercase)
            .ok_or_else(|| invalid(format!("{label} needs an `op`: one of {}", OPS.join(", "))))?;
        let pages = match kind.as_str() {
            "text" => text(&mut doc, &mut editor, item, &label)?,
            "image" => image(&mut doc, &mut editor, item, &label)?,
            "rect" | "ellipse" => shape(&mut doc, &mut editor, item, &label, &kind)?,
            "whiteout" => whiteout(&mut doc, &mut editor, item, &label)?,
            "line" => line(&mut doc, &mut editor, item, &label)?,
            "rotate" => rotate(&mut doc, item, &label)?,
            "delete" => delete(&mut doc, item, &label)?,
            "blank" => blank(&mut doc, item, &label)?,
            other => {
                return Err(invalid(format!(
                    "{label}: unknown op `{other}`; use one of {}",
                    OPS.join(", ")
                )));
            }
        };
        applied.push(json!({ "op": kind, "pages": pages }));
    }
    let live: std::collections::HashSet<ObjectId> = page_ids(&doc).into_iter().collect();
    for (page, canvas) in std::mem::take(&mut editor.canvases) {
        if live.contains(&page) && !canvas.ops.is_empty() {
            overlay(&mut doc, page, canvas, false)?;
        }
    }
    if let Some(fonts) = &editor.fonts {
        fonts.embed(&mut doc)?;
    }
    let path = pdf_target(args, &input, "edited");
    save(&mut doc, &path)?;
    Ok(Output::written(
        &[path],
        json!({ "operations": applied.len(), "pages": live.len(), "applied": applied }),
    ))
}

fn rotated_point(ax: f64, ay: f64, angle: f64, dx: f64, dy: f64) -> (f64, f64) {
    let (sin, cos) = angle.to_radians().sin_cos();
    (ax + dx * cos - dy * sin, ay + dx * sin + dy * cos)
}

fn text(doc: &mut Document, editor: &mut Editor, item: &Value, label: &str) -> Result<Vec<u32>> {
    let obj = Obj::new(item, label, TEXT_KEYS)?;
    let pages = targets(&obj, doc)?;
    let x = obj.need_num("x", -COORD_MAX, COORD_MAX)?;
    let y = obj.need_num("y", -COORD_MAX, COORD_MAX)?;
    let value = obj.need_text("text", 20_000)?;
    let size = obj.num("font_size", 1.0, 500.0)?.unwrap_or(12.0) as f32;
    let face = match obj.choice("font", &["regular", "bold", "mono"])? {
        Some("bold") => Face3::Bold,
        Some("mono") => Face3::Mono,
        _ => Face3::Regular,
    };
    let color = obj.color("color")?.unwrap_or([0.0, 0.0, 0.0]);
    let align = obj
        .choice("align", &["left", "center", "right"])?
        .unwrap_or("left");
    let angle = obj.num("rotate", -360.0, 360.0)?.unwrap_or(0.0);
    let alpha = opacity(&obj)?;
    let leading = f64::from(size) * obj.num("line_height", 0.5, 5.0)?.unwrap_or(1.2);
    let width = obj.num("width", 1.0, COORD_MAX)?;
    let font_id = editor.font_id(doc, face)?;
    let mut done = Vec::new();
    for (page, id) in pages {
        let g = Geometry::of(doc, id);
        check_point(label, &g, page, x, y)?;
        let key = editor.resource(doc, id, "Font", "KmF", font_id)?;
        let gs = editor.opacity(doc, id, alpha)?;
        let fonts = editor.fonts.as_mut().context("fonts are missing")?;
        let font = fonts.get_mut(face);
        let lines = wrap(font, value, size, width);
        let cap = f64::from(font.cap_height(size));
        let mut ops = Canvas::default();
        ops.save();
        ops.transform(g.to_user());
        if let Some(gs) = &gs {
            ops.gs(gs);
        }
        let (ax, ay) = (x, g.height - y);
        for (index, line) in lines.iter().enumerate() {
            if line.is_empty() {
                continue;
            }
            let line_width = f64::from(font.width(line, size));
            let box_width = width.unwrap_or(0.0);
            let dx = match align {
                "center" => (box_width - line_width) / 2.0,
                "right" => box_width - line_width,
                _ => 0.0,
            };
            let dy = -(cap + index as f64 * leading);
            let (px, py) = rotated_point(ax, ay, angle, dx, dy);
            let run = TextRun::new(&key, size, color, px, py).rotated(angle);
            ops.text(&run, font, line);
        }
        ops.restore();
        editor.canvas(id).ops.push_str(&ops.ops);
        done.push(page);
    }
    Ok(done)
}

fn image(doc: &mut Document, editor: &mut Editor, item: &Value, label: &str) -> Result<Vec<u32>> {
    let obj = Obj::new(item, label, IMAGE_KEYS)?;
    let pages = targets(&obj, doc)?;
    let path = PathBuf::from(obj.need_text("path", 4096)?);
    let x = obj.need_num("x", -COORD_MAX, COORD_MAX)?;
    let y = obj.need_num("y", -COORD_MAX, COORD_MAX)?;
    let width = obj.num("width", 0.5, COORD_MAX)?;
    let height = obj.num("height", 0.5, COORD_MAX)?;
    let angle = obj.num("rotate", -360.0, 360.0)?.unwrap_or(0.0);
    let alpha = opacity(&obj)?;
    if !editor.images.contains_key(&path) {
        let bytes = std::fs::read(&path).map_err(|error| {
            invalid(format!("{label}: cannot read {}: {error}", path.display()))
        })?;
        let embedded = embed_image(doc, &bytes, &path.display().to_string())
            .map_err(|error| unsupported(format!("{label}: {error:#}")))?;
        editor.images.insert(path.clone(), embedded);
    }
    let (image_id, natural) = {
        let embedded = editor.images.get(&path).context("image is missing")?;
        (embedded.id, embedded.display_size())
    };
    let (w, h) = match (width, height) {
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => (w, w * natural.1 / natural.0),
        (None, Some(h)) => (h * natural.0 / natural.1, h),
        (None, None) => (natural.0 * 0.75, natural.1 * 0.75),
    };
    let mut done = Vec::new();
    for (page, id) in pages {
        let g = Geometry::of(doc, id);
        check_point(label, &g, page, x, y)?;
        let name = editor.resource(doc, id, "XObject", "KmIm", image_id)?;
        let gs = editor.opacity(doc, id, alpha)?;
        let embedded = editor.images.get(&path).context("image is missing")?;
        let mut ops = Canvas::default();
        ops.save();
        ops.transform(g.to_user());
        if let Some(gs) = &gs {
            ops.gs(gs);
        }
        let (sin, cos) = angle.to_radians().sin_cos();
        ops.transform([cos, sin, -sin, cos, x, g.height - y]);
        embedded.draw(&mut ops, &name, 0.0, -h, w, h);
        ops.restore();
        editor.canvas(id).ops.push_str(&ops.ops);
        done.push(page);
    }
    Ok(done)
}

struct Paint {
    fill: Option<Rgb>,
    stroke: Option<Rgb>,
    stroke_width: f64,
    opacity: f64,
}

fn place_box(
    doc: &mut Document,
    editor: &mut Editor,
    obj: &Obj<'_>,
    paint: &Paint,
    ellipse: bool,
) -> Result<Vec<u32>> {
    let pages = targets(obj, doc)?;
    let x = obj.need_num("x", -COORD_MAX, COORD_MAX)?;
    let y = obj.need_num("y", -COORD_MAX, COORD_MAX)?;
    let w = obj.need_num("width", 0.1, COORD_MAX)?;
    let h = obj.need_num("height", 0.1, COORD_MAX)?;
    let mut done = Vec::new();
    for (page, id) in pages {
        let g = Geometry::of(doc, id);
        check_point(obj.label(), &g, page, x, y)?;
        let gs = editor.opacity(doc, id, paint.opacity)?;
        let mut ops = Canvas::default();
        ops.save();
        ops.transform(g.to_user());
        if let Some(gs) = &gs {
            ops.gs(gs);
        }
        let bottom = g.height - y - h;
        if let Some(fill) = paint.fill {
            ops.fill(fill);
        }
        if let Some(stroke) = paint.stroke {
            ops.stroke(stroke);
            ops.raw(&format!("{} w", fmt(paint.stroke_width)));
        }
        let operator = match (paint.fill.is_some(), paint.stroke.is_some()) {
            (true, true) => "B",
            (true, false) => "f",
            _ => "S",
        };
        if ellipse {
            ops.raw(&format!(
                "{}{operator}",
                ellipse_path(x, bottom, x + w, bottom + h)
            ));
        } else {
            ops.raw(&format!(
                "{} {} {} {} re {operator}",
                fmt(x),
                fmt(bottom),
                fmt(w),
                fmt(h)
            ));
        }
        ops.restore();
        editor.canvas(id).ops.push_str(&ops.ops);
        done.push(page);
    }
    Ok(done)
}

fn shape(
    doc: &mut Document,
    editor: &mut Editor,
    item: &Value,
    label: &str,
    kind: &str,
) -> Result<Vec<u32>> {
    let obj = Obj::new(item, label, SHAPE_KEYS)?;
    let fill = obj.color("fill")?;
    let mut stroke = obj.color("stroke")?;
    if fill.is_none() && stroke.is_none() {
        stroke = Some([0.0, 0.0, 0.0]);
    }
    let paint = Paint {
        fill,
        stroke,
        stroke_width: obj.num("stroke_width", 0.1, 100.0)?.unwrap_or(1.0),
        opacity: opacity(&obj)?,
    };
    place_box(doc, editor, &obj, &paint, kind == "ellipse")
}

fn whiteout(
    doc: &mut Document,
    editor: &mut Editor,
    item: &Value,
    label: &str,
) -> Result<Vec<u32>> {
    let obj = Obj::new(item, label, WHITEOUT_KEYS)?;
    let paint = Paint {
        fill: Some(obj.color("color")?.unwrap_or([1.0, 1.0, 1.0])),
        stroke: None,
        stroke_width: 0.0,
        opacity: 1.0,
    };
    place_box(doc, editor, &obj, &paint, false)
}

fn line(doc: &mut Document, editor: &mut Editor, item: &Value, label: &str) -> Result<Vec<u32>> {
    let obj = Obj::new(item, label, LINE_KEYS)?;
    let pages = targets(&obj, doc)?;
    let from = (
        obj.need_num("x1", -COORD_MAX, COORD_MAX)?,
        obj.need_num("y1", -COORD_MAX, COORD_MAX)?,
    );
    let to = (
        obj.need_num("x2", -COORD_MAX, COORD_MAX)?,
        obj.need_num("y2", -COORD_MAX, COORD_MAX)?,
    );
    let color = obj.color("color")?.unwrap_or([0.0, 0.0, 0.0]);
    let width = obj.num("width", 0.1, 100.0)?.unwrap_or(1.0);
    let alpha = opacity(&obj)?;
    let mut done = Vec::new();
    for (page, id) in pages {
        let g = Geometry::of(doc, id);
        check_point(label, &g, page, from.0, from.1)?;
        check_point(label, &g, page, to.0, to.1)?;
        let gs = editor.opacity(doc, id, alpha)?;
        let mut ops = Canvas::default();
        ops.save();
        ops.transform(g.to_user());
        if let Some(gs) = &gs {
            ops.gs(gs);
        }
        ops.raw("1 J");
        ops.line(
            (from.0, g.height - from.1),
            (to.0, g.height - to.1),
            width,
            color,
        );
        ops.restore();
        editor.canvas(id).ops.push_str(&ops.ops);
        done.push(page);
    }
    Ok(done)
}

fn rotate(doc: &mut Document, item: &Value, label: &str) -> Result<Vec<u32>> {
    let obj = Obj::new(item, label, ROTATE_KEYS)?;
    let pages = targets(&obj, doc)?;
    let angle = obj
        .int("angle", -270, 270)?
        .ok_or_else(|| invalid(format!("{label} is missing `angle`: 90, 180, 270 or -90")))?;
    if angle == 0 || angle % 90 != 0 {
        return Err(invalid(format!(
            "{label}.angle must be 90, 180, 270, -90, -180 or -270, got {angle}"
        )));
    }
    let mut done = Vec::new();
    for (page, id) in pages {
        let next = (rotation(doc, id) + angle).rem_euclid(360);
        doc.get_dictionary_mut(id)
            .context("page object is not a dictionary")?
            .set("Rotate", Object::Integer(next));
        done.push(page);
    }
    Ok(done)
}

fn delete(doc: &mut Document, item: &Value, label: &str) -> Result<Vec<u32>> {
    let obj = Obj::new(item, label, DELETE_KEYS)?;
    let count = page_ids(doc).len() as u32;
    let mut pages = obj.need_pages("page", count)?;
    pages.sort_unstable();
    pages.dedup();
    if pages.len() as u32 >= count {
        return Err(invalid(format!(
            "{label} would delete every page; a PDF needs at least one page"
        )));
    }
    doc.delete_pages(&pages);
    Ok(pages)
}

fn blank(doc: &mut Document, item: &Value, label: &str) -> Result<Vec<u32>> {
    let obj = Obj::new(item, label, BLANK_KEYS)?;
    let ids = page_ids(doc);
    let count = ids.len() as u32;
    let after = obj.int("after", 0, i64::from(count))?.ok_or_else(|| {
        invalid(format!(
            "{label} is missing `after`, the page to insert after (0 for the front)"
        ))
    })?;
    let copies = obj.int("count", 1, 100)?.unwrap_or(1);
    let neighbor_index = usize::try_from(after.max(1) - 1).unwrap_or(0);
    let neighbor = *ids.get(neighbor_index).context("page out of range")?;
    let (mut width, mut height) = if let Some(name) = obj.choice("size", PAPERS)? {
        paper_size(name).context("unknown paper size")?
    } else {
        let g = Geometry::of(doc, neighbor);
        (g.width, g.height)
    };
    if obj.flag("landscape")? == (width < height) {
        std::mem::swap(&mut width, &mut height);
    }
    let parent = doc
        .get_dictionary(neighbor)
        .ok()
        .and_then(|dict| dict.get(b"Parent").ok())
        .and_then(|parent| parent.as_reference().ok())
        .context("the page has no parent page tree")?;
    let mut new_ids = Vec::new();
    for _ in 0..copies {
        let content = doc.add_object(lopdf::Stream::new(lopdf::Dictionary::new(), Vec::new()));
        new_ids.push(Object::Reference(doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => parent,
            "MediaBox" => rect_object([0.0, 0.0, width, height]),
            "Resources" => lopdf::Dictionary::new(),
            "Contents" => content,
        })));
    }
    let tree = doc
        .get_dictionary_mut(parent)
        .context("the page tree is not a dictionary")?;
    let mut kids = match tree.get(b"Kids") {
        Ok(Object::Array(kids)) => kids.clone(),
        _ => return Err(unsupported("the page tree has no Kids array")),
    };
    let position = kids
        .iter()
        .position(|kid| kid.as_reference().ok() == Some(neighbor))
        .context("the page is missing from its page tree")?;
    let at = if after == 0 { position } else { position + 1 };
    for (offset, id) in new_ids.into_iter().enumerate() {
        kids.insert(at + offset, id);
    }
    tree.set("Kids", Object::Array(kids));
    let mut cursor = Some(parent);
    let mut depth = 0;
    while let Some(id) = cursor {
        depth += 1;
        if depth > 64 {
            break;
        }
        let node = doc
            .get_dictionary_mut(id)
            .context("the page tree is not a dictionary")?;
        let current = node.get(b"Count").and_then(Object::as_i64).unwrap_or(0);
        node.set("Count", Object::Integer(current + copies));
        cursor = node.get(b"Parent").and_then(Object::as_reference).ok();
    }
    let first = u32::try_from(after).unwrap_or(0) + 1;
    Ok((first..first + u32::try_from(copies).unwrap_or(1)).collect())
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::path::Path;

    use serde_json::{Map, json};

    use super::*;
    use crate::tools::pdf::locate::page_text;
    use crate::tools::pdf::render::open_pdf;

    fn run(name: &str, args: Value) -> Result<Output> {
        let found = crate::registry::find(name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        crate::cli::run_tool(&found, map)
    }

    fn sample(dir: &Path) -> PathBuf {
        let path = dir.join("sample.pdf");
        let text = (1..=150).fold(String::new(), |mut text, line| {
            let _ = writeln!(text, "Body line {line}");
            text
        });
        run(
            "text-to-pdf",
            json!({ "text": text, "output": path.display().to_string() }),
        )
        .unwrap();
        path
    }

    #[test]
    fn applies_every_operation() {
        let dir = tempfile::tempdir().unwrap();
        let input = sample(dir.path());
        let logo = dir.path().join("logo.png");
        image::RgbaImage::from_fn(40, 20, |x, _| {
            image::Rgba([200, 30, 30, if x < 20 { 255 } else { 0 }])
        })
        .save(&logo)
        .unwrap();
        let out = dir.path().join("edited.pdf");
        let pages_before = Document::load(&input).unwrap().get_pages().len();
        let result = run(
            "pdf-edit",
            json!({
                "input": input.display().to_string(),
                "operations": [
                    { "op": "whiteout", "page": 1, "x": 50, "y": 50, "width": 200, "height": 30 },
                    { "op": "text", "page": "all", "x": 300, "y": 100, "text": "APPROVED\nby Ada", "font_size": 20, "font": "bold", "color": "#c00000", "align": "center", "width": 200 },
                    { "op": "text", "page": 1, "x": 100, "y": 600, "text": "Rotated", "rotate": 45, "opacity": 0.5 },
                    { "op": "image", "page": 1, "path": logo.display().to_string(), "x": 400, "y": 600, "width": 80, "opacity": 0.8 },
                    { "op": "rect", "page": 1, "x": 50, "y": 700, "width": 100, "height": 40, "fill": "#eeeeee", "stroke": "#333333" },
                    { "op": "ellipse", "page": 1, "x": 200, "y": 700, "width": 100, "height": 40 },
                    { "op": "line", "page": 1, "x1": 50, "y1": 760, "x2": 500, "y2": 760, "width": 2 },
                    { "op": "rotate", "page": 2, "angle": 90 },
                    { "op": "blank", "after": 0, "size": "letter" },
                    { "op": "delete", "page": "last" }
                ],
                "output": out.display().to_string(),
            }),
        )
        .unwrap();
        assert_eq!(result.data["operations"], 10);
        let doc = Document::load(&out).unwrap();
        assert_eq!(doc.get_pages().len(), pages_before);
        let pdf = open_pdf(&out, None).unwrap();
        let first = page_text(&pdf.pages()[1], false).text;
        assert!(
            first.contains("APPROVED") && first.contains("by Ada"),
            "{first}"
        );
        assert!(first.contains("Rotated"), "{first}");
        assert_eq!(page_text(&pdf.pages()[0], false).text, "");
        let ids = page_ids(&doc);
        assert_eq!(rotation(&doc, ids[2]), 90);
    }

    #[test]
    fn rejects_bad_operations() {
        let dir = tempfile::tempdir().unwrap();
        let input = sample(dir.path()).display().to_string();
        let bad = [
            json!([{ "op": "paint", "page": 1 }]),
            json!([{ "page": 1 }]),
            json!([{ "op": "text", "page": 1, "x": 1, "y": 1, "text": "x", "size": 4 }]),
            json!([{ "op": "text", "page": 9, "x": 1, "y": 1, "text": "x" }]),
            json!([{ "op": "text", "page": 1, "x": -5, "y": 1, "text": "x" }]),
            json!([{ "op": "text", "page": 1, "x": 1, "y": 1, "text": "" }]),
            json!([{ "op": "text", "page": 1, "x": 1, "y": 1, "text": "x", "font_size": 0 }]),
            json!([{ "op": "image", "page": 1, "x": 1, "y": 1, "path": "/missing.png" }]),
            json!([{ "op": "rotate", "page": 1, "angle": 45 }]),
            json!([{ "op": "delete", "page": "all" }]),
            json!([{ "op": "blank", "after": 99 }]),
            json!([{ "op": "rect", "page": 1, "x": 1, "y": 1, "width": 5, "height": 5, "fill": "red" }]),
            json!({ "op": "text" }),
            json!([]),
        ];
        for operations in bad {
            let error = run(
                "pdf-edit",
                json!({ "input": input, "operations": operations }),
            )
            .unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{operations}: {error:#}"
            );
        }
    }
}
