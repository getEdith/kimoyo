use anyhow::{Context, Result};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};
use serde_json::json;

use super::assemble::{Pick, assemble};
use super::common::{
    get_dict, invalid, load, name_of, number, page_ids, paper_size, password, pdf_target, resolve,
    round2, save, selected, text_of,
};
use super::draw::{
    Canvas, Geometry, add_resource, fmt, multiply, overlay, page_content, page_resources,
    rect_object, transform_page, transform_page_within,
};
use super::render::{Renderer, content_bounds, ink_ratio, open_pdf};
use crate::output::Output;
use crate::spec::Args;

fn page_form(doc: &mut Document, page: ObjectId) -> (ObjectId, Geometry) {
    let geometry = Geometry::of(doc, page);
    let content = page_content(doc, page);
    let resources = page_resources(doc, page);
    let mut stream = Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Form",
            "BBox" => rect_object(geometry.rect),
            "Resources" => resources,
        },
        content,
    );
    drop(stream.compress());
    (doc.add_object(stream), geometry)
}

fn place(geometry: &Geometry, x: f64, y: f64, w: f64, h: f64) -> [f64; 6] {
    let scale = (w / geometry.width).min(h / geometry.height);
    let dx = x + (w - geometry.width * scale) / 2.0;
    let dy = y + (h - geometry.height * scale) / 2.0;
    multiply(geometry.to_visual(), [scale, 0.0, 0.0, scale, dx, dy])
}

fn replace_pages(
    doc: &mut Document,
    sheets: Vec<(f64, f64, Vec<u8>, Dictionary)>,
) -> Result<usize> {
    let pages_id = doc.new_object_id();
    let mut kids = Vec::with_capacity(sheets.len());
    for (width, height, content, xobjects) in sheets {
        let content = doc.add_object(Stream::new(Dictionary::new(), content));
        let page = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => rect_object([0.0, 0.0, width, height]),
            "Contents" => content,
            "Resources" => dictionary! { "XObject" => xobjects },
        });
        kids.push(Object::Reference(page));
    }
    let count = kids.len();
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => count as i64,
        }),
    );
    let catalog = doc.catalog_mut().context("the PDF has no catalog")?;
    catalog.set("Pages", Object::Reference(pages_id));
    for key in [
        &b"Outlines"[..],
        b"Dests",
        b"StructTreeRoot",
        b"AcroForm",
        b"PageLabels",
        b"OpenAction",
        b"MarkInfo",
    ] {
        drop(catalog.remove(key));
    }
    Ok(count)
}

fn sheet_size(args: &Args, first: &Geometry) -> (f64, f64) {
    args.opt_str("paper")
        .and_then(paper_size)
        .unwrap_or((first.width.min(first.height), first.width.max(first.height)))
}

pub fn n_up(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mut doc = load(args, &input)?;
    let per: usize = args
        .str("per_sheet")?
        .parse()
        .map_err(|_| invalid("`per_sheet` must be 2, 4, 6, 8, 9 or 16"))?;
    let (a, b) = match per {
        2 => (2, 1),
        4 => (2, 2),
        6 => (3, 2),
        8 => (4, 2),
        9 => (3, 3),
        _ => (4, 4),
    };
    let margin = args.f64("margin")?;
    let gap = args.f64("gap")?;
    let border = args.bool("border");
    let ids = page_ids(&doc);
    let forms: Vec<(ObjectId, Geometry)> = ids.iter().map(|id| page_form(&mut doc, *id)).collect();
    let first = forms.first().map(|f| f.1).context("no pages")?;
    let (short, long) = sheet_size(args, &first);
    let mut best = (0.0, short, long, a, b);
    for (w, h) in [(short, long), (long, short)] {
        for (cols, rows) in [(a, b), (b, a)] {
            let cell_w = (w - 2.0 * margin - gap * (cols as f64 - 1.0)) / cols as f64;
            let cell_h = (h - 2.0 * margin - gap * (rows as f64 - 1.0)) / rows as f64;
            let scale = (cell_w / first.width).min(cell_h / first.height);
            if scale > best.0 + 1e-6 {
                best = (scale, w, h, cols, rows);
            }
        }
    }
    let (scale, width, height, cols, rows) = best;
    if scale <= 0.0 {
        return Err(invalid("the margin and gap leave no room for the pages"));
    }
    let cell_w = (width - 2.0 * margin - gap * (cols as f64 - 1.0)) / cols as f64;
    let cell_h = (height - 2.0 * margin - gap * (rows as f64 - 1.0)) / rows as f64;
    let mut sheets = Vec::new();
    for chunk in forms.chunks(per) {
        let mut canvas = Canvas::default();
        let mut xobjects = Dictionary::new();
        for (index, (form, geometry)) in chunk.iter().enumerate() {
            let col = index % cols;
            let row = index / cols;
            let x = margin + col as f64 * (cell_w + gap);
            let y = height - margin - (row as f64 + 1.0) * cell_h - row as f64 * gap;
            let name = format!("P{}", index + 1);
            xobjects.set(name.clone(), Object::Reference(*form));
            canvas.save();
            canvas.transform(place(geometry, x, y, cell_w, cell_h));
            canvas.raw(&format!("/{name} Do"));
            canvas.restore();
            if border {
                let s = (cell_w / geometry.width).min(cell_h / geometry.height);
                let (w, h) = (geometry.width * s, geometry.height * s);
                canvas.frame(
                    x + (cell_w - w) / 2.0,
                    y + (cell_h - h) / 2.0,
                    w,
                    h,
                    0.5,
                    [0.6, 0.6, 0.6],
                );
            }
        }
        sheets.push((width, height, canvas.into_bytes(), xobjects));
    }
    let count = replace_pages(&mut doc, sheets)?;
    let path = pdf_target(args, &input, &format!("{per}up"));
    save(&mut doc, &path)?;
    Ok(Output::written(
        &[path],
        json!({ "sheets": count, "source_pages": ids.len(), "grid": format!("{cols}x{rows}"), "sheet_size_pt": [round2(width), round2(height)] }),
    ))
}

pub fn booklet(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mut doc = load(args, &input)?;
    let ids = page_ids(&doc);
    let forms: Vec<(ObjectId, Geometry)> = ids.iter().map(|id| page_form(&mut doc, *id)).collect();
    let first = forms.first().map(|f| f.1).context("no pages")?;
    let (width, height) = match args.opt_str("paper").and_then(paper_size) {
        Some((short, long)) => (long, short),
        None => (first.width * 2.0, first.height),
    };
    let total = forms.len().div_ceil(4) * 4;
    let slot = |number: usize| forms.get(number - 1);
    let mut sheets = Vec::new();
    for sheet in 0..total / 4 {
        let sides = [
            (total - 2 * sheet, 2 * sheet + 1),
            (2 * sheet + 2, total - 2 * sheet - 1),
        ];
        for (left, right) in sides {
            let mut canvas = Canvas::default();
            let mut xobjects = Dictionary::new();
            for (index, number) in [left, right].into_iter().enumerate() {
                let Some((form, geometry)) = slot(number) else {
                    continue;
                };
                let name = format!("P{}", index + 1);
                xobjects.set(name.clone(), Object::Reference(*form));
                canvas.save();
                canvas.transform(place(
                    geometry,
                    index as f64 * width / 2.0,
                    0.0,
                    width / 2.0,
                    height,
                ));
                canvas.raw(&format!("/{name} Do"));
                canvas.restore();
            }
            sheets.push((width, height, canvas.into_bytes(), xobjects));
        }
    }
    let count = replace_pages(&mut doc, sheets)?;
    let path = pdf_target(args, &input, "booklet");
    save(&mut doc, &path)?;
    Ok(Output::written(
        &[path],
        json!({
            "sheet_sides": count,
            "paper_sheets": count / 2,
            "source_pages": ids.len(),
            "blank_pages_added": total - ids.len(),
        }),
    ))
}

fn unit_factor(unit: &str) -> f64 {
    match unit {
        "mm" => 72.0 / 25.4,
        "cm" => 72.0 / 2.54,
        "in" => 72.0,
        _ => 1.0,
    }
}

fn sides(args: &Args) -> Result<[f64; 4]> {
    let factor = unit_factor(args.str("unit")?);
    Ok([
        args.f64("top")? * factor,
        args.f64("right")? * factor,
        args.f64("bottom")? * factor,
        args.f64("left")? * factor,
    ])
}

fn set_box(doc: &mut Document, page: ObjectId, rect: [f64; 4]) -> Result<()> {
    let dict = doc
        .get_dictionary_mut(page)
        .context("page object is not a dictionary")?;
    dict.set("MediaBox", rect_object(rect));
    dict.set("CropBox", rect_object(rect));
    for key in [&b"TrimBox"[..], b"BleedBox", b"ArtBox"] {
        drop(dict.remove(key));
    }
    Ok(())
}

pub fn crop(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mut doc = load(args, &input)?;
    let ids = page_ids(&doc);
    let mask = selected(args, "pages", ids.len() as u32)?;
    let [top, right, bottom, left] = sides(args)?;
    let auto = args.bool("auto");
    if !auto && top + right + bottom + left <= 0.0 {
        return Err(invalid(
            "pass margins to cut (top, right, bottom, left) or `auto` to trim white space",
        ));
    }
    let padding = args.f64("padding")? * unit_factor(args.str("unit")?);
    let pdf = if auto {
        Some(open_pdf(&input, password(args))?)
    } else {
        None
    };
    let renderer = Renderer::new();
    let mut cropped = Vec::new();
    for (index, (id, chosen)) in ids.iter().zip(&mask).enumerate() {
        if !chosen {
            continue;
        }
        let g = Geometry::of(&doc, *id);
        let visual = if let Some(pdf) = &pdf {
            let page = pdf.pages().get(index).context("page count mismatch")?;
            let scale = (100.0 / 72.0_f64).min(4000.0 / g.width.max(g.height));
            let image = renderer.page(page, scale)?;
            let Some((x0, y0, x1, y1)) = content_bounds(&image, 245) else {
                continue;
            };
            let sx = g.width / f64::from(image.width());
            let sy = g.height / f64::from(image.height());
            let x = (f64::from(x0) * sx - padding).max(0.0);
            let y_top = (f64::from(y0) * sy - padding).max(0.0);
            let w = (f64::from(x1) * sx + padding).min(g.width) - x;
            let h = (f64::from(y1) * sy + padding).min(g.height) - y_top;
            [x, g.height - y_top - h, w, h]
        } else {
            [
                left,
                bottom,
                g.width - left - right,
                g.height - top - bottom,
            ]
        };
        if visual[2] < 1.0 || visual[3] < 1.0 {
            return Err(invalid(format!(
                "page {} is {:.0} x {:.0} pt; the margins remove all of it",
                index + 1,
                g.width,
                g.height
            )));
        }
        let rect = g.visual_rect_to_user(visual[0], visual[1], visual[2], visual[3]);
        set_box(&mut doc, *id, rect)?;
        cropped.push(json!({ "page": index + 1, "width_pt": round2(visual[2]), "height_pt": round2(visual[3]) }));
    }
    let path = pdf_target(args, &input, "cropped");
    save(&mut doc, &path)?;
    Ok(Output::written(
        &[path],
        json!({ "pages_cropped": cropped.len(), "pages": cropped }),
    ))
}

pub fn resize(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mut doc = load(args, &input)?;
    let ids = page_ids(&doc);
    let mask = selected(args, "pages", ids.len() as u32)?;
    let (short, long) = paper_size(args.str("size")?).context("unknown paper size")?;
    let orientation = args.str("orientation")?;
    let margin = args.f64("margin")?;
    let fill = args.str("fit")? == "fill";
    let mut resized = 0;
    for (id, chosen) in ids.iter().zip(&mask) {
        if !chosen {
            continue;
        }
        let g = Geometry::of(&doc, *id);
        let landscape = match orientation {
            "landscape" => true,
            "portrait" => false,
            _ => g.width > g.height,
        };
        let (w, h) = if landscape {
            (long, short)
        } else {
            (short, long)
        };
        let avail_w = w - 2.0 * margin;
        let avail_h = h - 2.0 * margin;
        if avail_w <= 1.0 || avail_h <= 1.0 {
            return Err(invalid("the margin leaves no room on the page"));
        }
        let scale = if fill {
            (avail_w / g.width).max(avail_h / g.height)
        } else {
            (avail_w / g.width).min(avail_h / g.height)
        };
        let dx = margin + (avail_w - g.width * scale) / 2.0;
        let dy = margin + (avail_h - g.height * scale) / 2.0;
        let matrix = multiply(g.to_visual(), [scale, 0.0, 0.0, scale, dx, dy]);
        let clip = fill.then_some([margin, margin, avail_w, avail_h]);
        transform_page_within(&mut doc, *id, matrix, w, h, clip)?;
        resized += 1;
    }
    let path = pdf_target(args, &input, args.str("size")?);
    save(&mut doc, &path)?;
    Ok(Output::written(
        &[path],
        json!({ "pages_resized": resized, "size": args.str("size")? }),
    ))
}

pub fn margins(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mut doc = load(args, &input)?;
    let ids = page_ids(&doc);
    let mask = selected(args, "pages", ids.len() as u32)?;
    let [top, right, bottom, left] = sides(args)?;
    if top + right + bottom + left <= 0.0 {
        return Err(invalid(
            "pass at least one margin (top, right, bottom or left)",
        ));
    }
    let shrink = args.str("mode")? == "shrink";
    let mut changed = 0;
    for (id, chosen) in ids.iter().zip(&mask) {
        if !chosen {
            continue;
        }
        let g = Geometry::of(&doc, *id);
        let (matrix, w, h) = if shrink {
            let avail_w = g.width - left - right;
            let avail_h = g.height - top - bottom;
            if avail_w <= 1.0 || avail_h <= 1.0 {
                return Err(invalid("the margins are larger than the page"));
            }
            let scale = (avail_w / g.width).min(avail_h / g.height);
            let dx = left + (avail_w - g.width * scale) / 2.0;
            let dy = bottom + (avail_h - g.height * scale) / 2.0;
            (
                multiply(g.to_visual(), [scale, 0.0, 0.0, scale, dx, dy]),
                g.width,
                g.height,
            )
        } else {
            (
                multiply(g.to_visual(), [1.0, 0.0, 0.0, 1.0, left, bottom]),
                g.width + left + right,
                g.height + top + bottom,
            )
        };
        transform_page(&mut doc, *id, matrix, w, h)?;
        changed += 1;
    }
    let path = pdf_target(args, &input, "margins");
    save(&mut doc, &path)?;
    Ok(Output::written(
        &[path],
        json!({ "pages_changed": changed }),
    ))
}

fn appearance(doc: &Document, annot: &Dictionary) -> Option<ObjectId> {
    let ap = annot.get(b"AP").ok().and_then(|ap| get_dict(doc, ap))?;
    let normal = ap.get(b"N").ok()?;
    match normal {
        Object::Reference(id) => match doc.get_object(*id).ok()? {
            Object::Stream(_) => Some(*id),
            Object::Dictionary(states) => {
                let state = annot.get(b"AS").ok().and_then(name_of)?;
                states.get(state.as_bytes()).ok()?.as_reference().ok()
            }
            _ => None,
        },
        Object::Dictionary(states) => {
            let state = annot.get(b"AS").ok().and_then(name_of)?;
            states.get(state.as_bytes()).ok()?.as_reference().ok()
        }
        _ => None,
    }
}

fn numbers(doc: &Document, object: Option<&Object>, fallback: &[f64]) -> Vec<f64> {
    match object.map(|o| resolve(doc, o)) {
        Some(Object::Array(items)) => items.iter().filter_map(|i| number(doc, i)).collect(),
        _ => fallback.to_vec(),
    }
}

pub struct Flattened {
    pub count: usize,
    pub dropped: Vec<serde_json::Value>,
    pub had_form: bool,
}

pub fn flatten_annotations(doc: &mut Document) -> Result<Flattened> {
    let mut flattened = 0;
    let mut dropped = Vec::new();
    for (page_index, id) in page_ids(doc).into_iter().enumerate() {
        let annots: Vec<Object> = doc
            .get_dictionary(id)
            .ok()
            .and_then(|page| page.get(b"Annots").ok())
            .map(|annots| match resolve(doc, annots) {
                Object::Array(items) => items.clone(),
                _ => Vec::new(),
            })
            .unwrap_or_default();
        if annots.is_empty() {
            continue;
        }
        let mut keep = Vec::new();
        let mut canvas = Canvas::default();
        let mut placed = Vec::new();
        for annot_ref in annots {
            let Some(annot) = get_dict(doc, &annot_ref).cloned() else {
                continue;
            };
            let subtype = annot
                .get(b"Subtype")
                .ok()
                .and_then(name_of)
                .unwrap_or_default();
            let describe = || dropped_annotation(doc, &annot, page_index + 1, &subtype);
            if subtype == "Link" {
                keep.push(annot_ref);
                continue;
            }
            if subtype == "Popup" {
                continue;
            }
            let flags = annot
                .get(b"F")
                .ok()
                .and_then(|f| number(doc, f))
                .unwrap_or(0.0) as i64;
            let hidden = flags & 2 != 0 || flags & 32 != 0;
            let Some(stream_id) = appearance(doc, &annot).filter(|_| !hidden) else {
                dropped.push(describe());
                continue;
            };
            let rect = numbers(doc, annot.get(b"Rect").ok(), &[]);
            let Ok(Object::Stream(form)) = doc.get_object(stream_id) else {
                dropped.push(describe());
                continue;
            };
            let bbox = numbers(doc, form.dict.get(b"BBox").ok(), &[0.0, 0.0, 1.0, 1.0]);
            let matrix = numbers(
                doc,
                form.dict.get(b"Matrix").ok(),
                &[1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            );
            if rect.len() != 4 || bbox.len() != 4 || matrix.len() != 6 {
                dropped.push(describe());
                continue;
            }
            let m = [
                matrix[0], matrix[1], matrix[2], matrix[3], matrix[4], matrix[5],
            ];
            let corners = [
                super::draw::apply(m, bbox[0], bbox[1]),
                super::draw::apply(m, bbox[2], bbox[1]),
                super::draw::apply(m, bbox[0], bbox[3]),
                super::draw::apply(m, bbox[2], bbox[3]),
            ];
            let bx0 = corners.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
            let by0 = corners.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
            let bx1 = corners
                .iter()
                .map(|p| p.0)
                .fold(f64::NEG_INFINITY, f64::max);
            let by1 = corners
                .iter()
                .map(|p| p.1)
                .fold(f64::NEG_INFINITY, f64::max);
            let (rx0, ry0) = (rect[0].min(rect[2]), rect[1].min(rect[3]));
            let (rx1, ry1) = (rect[0].max(rect[2]), rect[1].max(rect[3]));
            if bx1 - bx0 <= 0.0 || by1 - by0 <= 0.0 {
                dropped.push(describe());
                continue;
            }
            let sx = (rx1 - rx0) / (bx1 - bx0);
            let sy = (ry1 - ry0) / (by1 - by0);
            placed.push((
                stream_id,
                [sx, 0.0, 0.0, sy, rx0 - bx0 * sx, ry0 - by0 * sy],
            ));
        }
        for (stream_id, matrix) in placed {
            if let Ok(Object::Stream(form)) = doc.get_object_mut(stream_id) {
                form.dict.set("Type", "XObject");
                form.dict.set("Subtype", "Form");
            }
            let name = add_resource(doc, id, "XObject", "KmAp", Object::Reference(stream_id))?;
            canvas.raw(&format!(
                "q {} {} {} {} {} {} cm /{name} Do Q",
                fmt(matrix[0]),
                fmt(matrix[1]),
                fmt(matrix[2]),
                fmt(matrix[3]),
                fmt(matrix[4]),
                fmt(matrix[5])
            ));
            flattened += 1;
        }
        if !canvas.ops.is_empty() {
            overlay(doc, id, canvas, false)?;
        }
        let page = doc
            .get_dictionary_mut(id)
            .context("page object is not a dictionary")?;
        if keep.is_empty() {
            drop(page.remove(b"Annots"));
        } else {
            page.set("Annots", Object::Array(keep));
        }
    }
    let had_form = doc
        .catalog_mut()
        .is_ok_and(|catalog| catalog.remove(b"AcroForm").is_some());
    Ok(Flattened {
        count: flattened,
        dropped,
        had_form,
    })
}

pub fn flatten(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mut doc = load(args, &input)?;
    let flattened = flatten_annotations(&mut doc)?;
    let path = pdf_target(args, &input, "flattened");
    save(&mut doc, &path)?;
    Ok(Output::written(
        &[path],
        json!({ "annotations_flattened": flattened.count, "dropped_without_appearance": flattened.dropped, "form_removed": flattened.had_form }),
    ))
}

fn dropped_annotation(
    doc: &Document,
    annot: &Dictionary,
    page: usize,
    subtype: &str,
) -> serde_json::Value {
    let mut names = Vec::new();
    let mut current = Some(annot);
    let mut depth = 0;
    while let Some(dict) = current {
        if let Some(name) = dict.get(b"T").ok().and_then(|t| text_of(doc, t)) {
            names.push(name);
        }
        depth += 1;
        current = dict
            .get(b"Parent")
            .ok()
            .and_then(|parent| get_dict(doc, parent))
            .filter(|_| depth < 32);
    }
    names.reverse();
    let mut item = json!({ "page": page, "subtype": subtype });
    if !names.is_empty() {
        item["field"] = json!(names.join("."));
    }
    if let Some(contents) = annot.get(b"Contents").ok().and_then(|c| text_of(doc, c)) {
        item["contents"] = json!(contents);
    }
    item
}

pub fn delete_blank(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let doc = load(args, &input)?;
    let pdf = open_pdf(&input, password(args))?;
    let threshold = args.f64("threshold")? / 100.0;
    let renderer = Renderer::new();
    let mut blank = Vec::new();
    let mut keep = Vec::new();
    for (index, page) in pdf.pages().iter().enumerate() {
        let (w, h) = page.render_dimensions();
        let scale = (40.0 / 72.0_f64).min(2000.0 / f64::from(w.max(h)).max(1.0));
        let image = renderer.page(page, scale)?;
        let ratio = ink_ratio(&image, 200);
        if ratio <= threshold {
            blank.push(index + 1);
        } else {
            keep.push(Pick::new(0, index as u32 + 1));
        }
    }
    if keep.is_empty() {
        return Err(anyhow::anyhow!(
            "every page looks blank, so nothing would be left; nothing was written"
        ));
    }
    let path = pdf_target(args, &input, "no-blanks");
    let mut out = assemble(std::slice::from_ref(&doc), &keep)?;
    save(&mut out, &path)?;
    Ok(Output::written(
        &[path],
        json!({ "pages": keep.len(), "blank_pages_removed": blank }),
    ))
}
