use anyhow::{Context, Result};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

use super::common::{get_dict, number};
use super::font::Font;

pub type Rgb = [f32; 3];

pub fn fmt(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    if rounded == rounded.trunc() {
        format!("{}", rounded as i64)
    } else {
        let text = format!("{rounded:.3}");
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

#[derive(Default)]
pub struct Canvas {
    pub ops: String,
}

impl Canvas {
    pub fn raw(&mut self, text: &str) {
        self.ops.push_str(text);
        self.ops.push('\n');
    }

    pub fn save(&mut self) {
        self.raw("q");
    }

    pub fn restore(&mut self) {
        self.raw("Q");
    }

    pub fn transform(&mut self, m: [f64; 6]) {
        let parts: Vec<String> = m.iter().map(|value| fmt(*value)).collect();
        self.raw(&format!("{} cm", parts.join(" ")));
    }

    pub fn fill(&mut self, color: Rgb) {
        self.raw(&format!(
            "{} {} {} rg",
            fmt(f64::from(color[0])),
            fmt(f64::from(color[1])),
            fmt(f64::from(color[2]))
        ));
    }

    pub fn stroke(&mut self, color: Rgb) {
        self.raw(&format!(
            "{} {} {} RG",
            fmt(f64::from(color[0])),
            fmt(f64::from(color[1])),
            fmt(f64::from(color[2]))
        ));
    }

    pub fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, color: Rgb) {
        self.fill(color);
        self.raw(&format!("{} {} {} {} re f", fmt(x), fmt(y), fmt(w), fmt(h)));
    }

    pub fn frame(&mut self, x: f64, y: f64, w: f64, h: f64, width: f64, color: Rgb) {
        self.stroke(color);
        self.raw(&format!(
            "{} w {} {} {} {} re S",
            fmt(width),
            fmt(x),
            fmt(y),
            fmt(w),
            fmt(h)
        ));
    }

    pub fn line(&mut self, from: (f64, f64), to: (f64, f64), width: f64, color: Rgb) {
        self.stroke(color);
        self.raw(&format!(
            "{} w {} {} m {} {} l S",
            fmt(width),
            fmt(from.0),
            fmt(from.1),
            fmt(to.0),
            fmt(to.1)
        ));
    }

    pub fn gs(&mut self, name: &str) {
        self.raw(&format!("/{name} gs"));
    }

    pub fn text(&mut self, run: &TextRun<'_>, font: &mut Font, value: &str) {
        let hex = font.encode(value);
        let [a, b, c, d] = run.matrix;
        self.raw(&format!(
            "BT /{} {} Tf {} {} {} rg {} {} {} {} {} {} Tm {hex} Tj ET",
            run.key,
            fmt(f64::from(run.size)),
            fmt(f64::from(run.color[0])),
            fmt(f64::from(run.color[1])),
            fmt(f64::from(run.color[2])),
            fmt(a),
            fmt(b),
            fmt(c),
            fmt(d),
            fmt(run.x),
            fmt(run.y)
        ));
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.ops.into_bytes()
    }
}

pub struct TextRun<'a> {
    pub key: &'a str,
    pub size: f32,
    pub color: Rgb,
    pub x: f64,
    pub y: f64,
    pub matrix: [f64; 4],
}

impl<'a> TextRun<'a> {
    pub fn new(key: &'a str, size: f32, color: Rgb, x: f64, y: f64) -> Self {
        Self {
            key,
            size,
            color,
            x,
            y,
            matrix: [1.0, 0.0, 0.0, 1.0],
        }
    }

    pub fn italic(mut self, on: bool) -> Self {
        if on {
            self.matrix = [1.0, 0.0, 0.2, 1.0];
        }
        self
    }

    pub fn rotated(mut self, degrees: f64) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        self.matrix = [cos, sin, -sin, cos];
        self
    }
}

pub fn inherited(doc: &Document, page: ObjectId, key: &[u8]) -> Option<Object> {
    let mut current = doc.get_dictionary(page).ok()?;
    for _ in 0..64 {
        if let Ok(value) = current.get(key) {
            return Some(value.clone());
        }
        let parent = current.get(b"Parent").and_then(Object::as_reference).ok()?;
        current = doc.get_dictionary(parent).ok()?;
    }
    None
}

pub fn rect_of(doc: &Document, object: &Object) -> Option<[f64; 4]> {
    let Object::Array(array) = super::common::resolve(doc, object) else {
        return None;
    };
    if array.len() != 4 {
        return None;
    }
    let mut values = [0.0; 4];
    for (slot, item) in values.iter_mut().zip(array) {
        *slot = number(doc, item)?;
    }
    Some([
        values[0].min(values[2]),
        values[1].min(values[3]),
        values[0].max(values[2]),
        values[1].max(values[3]),
    ])
}

pub fn media_box(doc: &Document, page: ObjectId) -> [f64; 4] {
    inherited(doc, page, b"MediaBox")
        .and_then(|object| rect_of(doc, &object))
        .filter(|r| r[2] - r[0] > 0.0 && r[3] - r[1] > 0.0)
        .unwrap_or([0.0, 0.0, 612.0, 792.0])
}

pub fn visible_box(doc: &Document, page: ObjectId) -> [f64; 4] {
    let media = media_box(doc, page);
    let Some(crop) = inherited(doc, page, b"CropBox").and_then(|object| rect_of(doc, &object))
    else {
        return media;
    };
    let clipped = [
        crop[0].max(media[0]),
        crop[1].max(media[1]),
        crop[2].min(media[2]),
        crop[3].min(media[3]),
    ];
    if clipped[2] - clipped[0] > 1.0 && clipped[3] - clipped[1] > 1.0 {
        clipped
    } else {
        media
    }
}

pub fn rotation(doc: &Document, page: ObjectId) -> i64 {
    let raw = inherited(doc, page, b"Rotate")
        .and_then(|object| number(doc, &object))
        .unwrap_or(0.0) as i64;
    let normalized = raw.rem_euclid(360);
    if normalized % 90 == 0 { normalized } else { 0 }
}

#[derive(Debug, Clone, Copy)]
pub struct Geometry {
    pub rect: [f64; 4],
    pub rotate: i64,
    pub width: f64,
    pub height: f64,
}

impl Geometry {
    pub fn of(doc: &Document, page: ObjectId) -> Self {
        Self::new(visible_box(doc, page), rotation(doc, page))
    }

    pub fn new(rect: [f64; 4], rotate: i64) -> Self {
        let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
        let (width, height) = if rotate % 180 == 0 { (w, h) } else { (h, w) };
        Self {
            rect,
            rotate,
            width,
            height,
        }
    }

    pub fn to_user(self) -> [f64; 6] {
        let [x0, y0, x1, y1] = self.rect;
        match self.rotate {
            90 => [0.0, 1.0, -1.0, 0.0, x1, y0],
            180 => [-1.0, 0.0, 0.0, -1.0, x1, y1],
            270 => [0.0, -1.0, 1.0, 0.0, x0, y1],
            _ => [1.0, 0.0, 0.0, 1.0, x0, y0],
        }
    }

    pub fn to_visual(self) -> [f64; 6] {
        invert(self.to_user())
    }

    pub fn visual_rect_to_user(&self, x: f64, y: f64, w: f64, h: f64) -> [f64; 4] {
        let m = self.to_user();
        let corners = [(x, y), (x + w, y), (x, y + h), (x + w, y + h)];
        let points: Vec<(f64, f64)> = corners.iter().map(|&(u, v)| apply(m, u, v)).collect();
        let xs = points.iter().map(|p| p.0);
        let ys = points.iter().map(|p| p.1);
        [
            xs.clone().fold(f64::INFINITY, f64::min),
            ys.clone().fold(f64::INFINITY, f64::min),
            xs.fold(f64::NEG_INFINITY, f64::max),
            ys.fold(f64::NEG_INFINITY, f64::max),
        ]
    }
}

pub fn annotation_pages(doc: &Document) -> std::collections::HashMap<ObjectId, (u32, ObjectId)> {
    let mut found = std::collections::HashMap::new();
    for (number, page) in doc.get_pages() {
        let Some(Object::Array(items)) = doc
            .get_dictionary(page)
            .ok()
            .and_then(|dict| dict.get(b"Annots").ok())
            .map(|object| super::common::resolve(doc, object))
        else {
            continue;
        };
        for item in items {
            if let Ok(id) = item.as_reference() {
                found.insert(id, (number, page));
            }
        }
    }
    found
}

pub fn multiply(a: [f64; 6], b: [f64; 6]) -> [f64; 6] {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

pub fn invert(m: [f64; 6]) -> [f64; 6] {
    let det = m[0] * m[3] - m[1] * m[2];
    if det.abs() < 1e-12 {
        return [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    }
    let a = m[3] / det;
    let b = -m[1] / det;
    let c = -m[2] / det;
    let d = m[0] / det;
    [a, b, c, d, -(m[4] * a + m[5] * c), -(m[4] * b + m[5] * d)]
}

pub fn apply(m: [f64; 6], x: f64, y: f64) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

pub fn rect_object(rect: [f64; 4]) -> Object {
    Object::Array(
        rect.iter()
            .map(|value| super::common::real(*value))
            .collect(),
    )
}

pub fn page_resources(doc: &Document, page: ObjectId) -> Dictionary {
    inherited(doc, page, b"Resources")
        .and_then(|object| get_dict(doc, &object).cloned())
        .unwrap_or_default()
}

pub fn add_resource(
    doc: &mut Document,
    page: ObjectId,
    category: &str,
    prefix: &str,
    value: Object,
) -> Result<String> {
    let mut resources = page_resources(doc, page);
    let mut entries = resources
        .get(category.as_bytes())
        .ok()
        .and_then(|object| get_dict(doc, object).cloned())
        .unwrap_or_default();
    let name = (1..100_000)
        .map(|index| format!("{prefix}{index}"))
        .find(|candidate| !entries.has(candidate.as_bytes()))
        .unwrap_or_else(|| prefix.to_owned());
    entries.set(name.clone(), value);
    resources.set(category, Object::Dictionary(entries));
    doc.get_dictionary_mut(page)
        .context("page object is not a dictionary")?
        .set("Resources", Object::Dictionary(resources));
    Ok(name)
}

pub fn content_refs(doc: &Document, page: ObjectId) -> Vec<Object> {
    let Ok(dict) = doc.get_dictionary(page) else {
        return Vec::new();
    };
    match dict.get(b"Contents") {
        Ok(Object::Reference(id)) => match doc.get_object(*id) {
            Ok(Object::Array(items)) => items.clone(),
            _ => vec![Object::Reference(*id)],
        },
        Ok(Object::Array(items)) => items.clone(),
        _ => Vec::new(),
    }
}

pub fn page_content(doc: &Document, page: ObjectId) -> Vec<u8> {
    let mut bytes = Vec::new();
    for item in content_refs(doc, page) {
        let Ok(id) = item.as_reference() else {
            continue;
        };
        if let Ok(Object::Stream(stream)) = doc.get_object(id) {
            let data = stream
                .decompressed_content()
                .unwrap_or_else(|_| stream.content.clone());
            bytes.extend_from_slice(&data);
            bytes.push(b'\n');
        }
    }
    bytes
}

pub fn wrap_content(
    doc: &mut Document,
    page: ObjectId,
    before: Vec<u8>,
    after: Vec<u8>,
    isolate: bool,
) -> Result<()> {
    let mut contents = content_refs(doc, page);
    let mut prefix = before;
    let mut suffix = Vec::new();
    if isolate {
        prefix.extend_from_slice(b"\nq\n");
        suffix.extend_from_slice(b"\nQ\n");
    }
    suffix.extend_from_slice(&after);
    if !prefix.is_empty() {
        let id = doc.add_object(Stream::new(Dictionary::new(), prefix));
        contents.insert(0, Object::Reference(id));
    }
    if !suffix.is_empty() {
        let id = doc.add_object(Stream::new(Dictionary::new(), suffix));
        contents.push(Object::Reference(id));
    }
    doc.get_dictionary_mut(page)
        .context("page object is not a dictionary")?
        .set("Contents", Object::Array(contents));
    Ok(())
}

pub fn overlay(doc: &mut Document, page: ObjectId, canvas: Canvas, behind: bool) -> Result<()> {
    let mut ops = b"q\n".to_vec();
    ops.extend_from_slice(&canvas.into_bytes());
    ops.extend_from_slice(b"Q\n");
    if behind {
        wrap_content(doc, page, ops, Vec::new(), true)
    } else {
        wrap_content(doc, page, Vec::new(), ops, true)
    }
}

pub fn opacity_state(doc: &mut Document, opacity: f64) -> ObjectId {
    let mut state = Dictionary::new();
    state.set("Type", Object::Name(b"ExtGState".to_vec()));
    state.set("ca", super::common::real(opacity));
    state.set("CA", super::common::real(opacity));
    doc.add_object(state)
}

pub fn transform_page(
    doc: &mut Document,
    page: ObjectId,
    matrix: [f64; 6],
    width: f64,
    height: f64,
) -> Result<()> {
    transform_page_within(doc, page, matrix, width, height, None)
}

pub fn transform_page_within(
    doc: &mut Document,
    page: ObjectId,
    matrix: [f64; 6],
    width: f64,
    height: f64,
    clip: Option<[f64; 4]>,
) -> Result<()> {
    let resources = page_resources(doc, page);
    let mut canvas = Canvas::default();
    canvas.save();
    if let Some([x, y, w, h]) = clip {
        canvas.raw(&format!(
            "{} {} {} {} re W n",
            fmt(x),
            fmt(y),
            fmt(w),
            fmt(h)
        ));
    }
    canvas.transform(matrix);
    wrap_content(doc, page, canvas.into_bytes(), b"\nQ\n".to_vec(), false)?;
    let annotations = doc
        .get_dictionary(page)
        .ok()
        .and_then(|dict| dict.get(b"Annots").ok())
        .map(|object| match super::common::resolve(doc, object) {
            Object::Array(items) => items.clone(),
            _ => Vec::new(),
        })
        .unwrap_or_default();
    for annotation in annotations {
        let Ok(id) = annotation.as_reference() else {
            continue;
        };
        let rect = doc
            .get_dictionary(id)
            .ok()
            .and_then(|dict| dict.get(b"Rect").ok())
            .and_then(|object| rect_of(doc, object));
        move_annotation(doc, id, matrix);
        if let (Some(rect), Ok(dict)) = (rect, doc.get_dictionary_mut(id)) {
            let corners = [
                apply(matrix, rect[0], rect[1]),
                apply(matrix, rect[2], rect[3]),
                apply(matrix, rect[0], rect[3]),
                apply(matrix, rect[2], rect[1]),
            ];
            let xs = corners.iter().map(|p| p.0);
            let ys = corners.iter().map(|p| p.1);
            dict.set(
                "Rect",
                rect_object([
                    xs.clone().fold(f64::INFINITY, f64::min),
                    ys.clone().fold(f64::INFINITY, f64::min),
                    xs.fold(f64::NEG_INFINITY, f64::max),
                    ys.fold(f64::NEG_INFINITY, f64::max),
                ]),
            );
        }
    }
    let dict = doc
        .get_dictionary_mut(page)
        .context("page object is not a dictionary")?;
    dict.set("Resources", Object::Dictionary(resources));
    set_upright_page(dict, width, height);
    Ok(())
}

fn moved_points(doc: &Document, object: &Object, matrix: [f64; 6]) -> Option<Object> {
    let Object::Array(items) = super::common::resolve(doc, object) else {
        return None;
    };
    let values: Option<Vec<f64>> = items.iter().map(|item| number(doc, item)).collect();
    Some(match values {
        Some(values) => Object::Array(
            values
                .as_chunks::<2>()
                .0
                .iter()
                .map(|[x, y]| apply(matrix, *x, *y))
                .flat_map(|(x, y)| [x, y])
                .map(super::common::real)
                .collect(),
        ),
        None => Object::Array(
            items
                .iter()
                .filter_map(|item| moved_points(doc, item, matrix))
                .collect(),
        ),
    })
}

fn turned_look(doc: &mut Document, look: &Object, turn: [f64; 6], depth: usize) -> Object {
    match super::common::resolve(doc, look).clone() {
        Object::Stream(mut stream) => {
            let own: Vec<f64> = match stream.dict.get(b"Matrix") {
                Ok(Object::Array(items)) => {
                    items.iter().filter_map(|item| number(doc, item)).collect()
                }
                _ => Vec::new(),
            };
            let own = own.try_into().unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
            stream.dict.set(
                "Matrix",
                multiply(own, turn).map(super::common::real).to_vec(),
            );
            Object::Reference(doc.add_object(stream))
        }
        Object::Dictionary(looks) if depth > 0 => {
            let mut turned = Dictionary::new();
            for (state, look) in &looks {
                turned.set(state.clone(), turned_look(doc, look, turn, depth - 1));
            }
            Object::Dictionary(turned)
        }
        _ => look.clone(),
    }
}

fn move_annotation(doc: &mut Document, id: ObjectId, matrix: [f64; 6]) {
    let Ok(annotation) = doc.get_dictionary(id).cloned() else {
        return;
    };
    let mut changes = Vec::new();
    for key in [&b"QuadPoints"[..], b"L", b"Vertices", b"CL", b"InkList"] {
        let points = annotation.get(key).ok();
        if let Some(moved) = points.and_then(|points| moved_points(doc, points, matrix)) {
            changes.push((key, moved));
        }
    }
    let turn = matrix[1].atan2(matrix[0]).to_degrees().round() as i64;
    if turn != 0 {
        let (sin, cos) = (turn as f64).to_radians().sin_cos();
        if let Ok(look) = annotation.get(b"AP") {
            let look = turned_look(doc, look, [cos, sin, -sin, cos, 0.0, 0.0], 2);
            changes.push((b"AP", look));
        }
        let widget = annotation
            .get(b"Subtype")
            .and_then(Object::as_name)
            .is_ok_and(|name| name == b"Widget");
        if widget {
            let mut style = annotation
                .get(b"MK")
                .ok()
                .and_then(|style| get_dict(doc, style))
                .cloned()
                .unwrap_or_default();
            let own = style.get(b"R").and_then(Object::as_i64).unwrap_or(0);
            style.set("R", (own + turn).rem_euclid(360));
            changes.push((b"MK", Object::Dictionary(style)));
        }
    }
    if let Ok(annotation) = doc.get_dictionary_mut(id) {
        for (key, value) in changes {
            annotation.set(key.to_vec(), value);
        }
    }
}

pub fn set_upright_page(page: &mut Dictionary, width: f64, height: f64) {
    for key in ["MediaBox", "CropBox"] {
        page.set(key, rect_object([0.0, 0.0, width, height]));
    }
    for key in [&b"TrimBox"[..], b"BleedBox", b"ArtBox"] {
        drop(page.remove(key));
    }
    page.set("Rotate", Object::Integer(0));
}

pub fn set_inherited_basics(doc: &mut Document, page: ObjectId) -> Result<()> {
    let mut values = Vec::new();
    for key in [&b"Resources"[..], b"MediaBox", b"CropBox", b"Rotate"] {
        let own = doc.get_dictionary(page).is_ok_and(|dict| dict.has(key));
        if !own {
            if let Some(value) = inherited(doc, page, key) {
                values.push((key.to_vec(), value));
            }
        }
    }
    let dict = doc
        .get_dictionary_mut(page)
        .context("page object is not a dictionary")?;
    for (key, value) in values {
        dict.set(key, value);
    }
    if !dict.has(b"MediaBox") {
        dict.set("MediaBox", rect_object([0.0, 0.0, 612.0, 792.0]));
    }
    Ok(())
}
