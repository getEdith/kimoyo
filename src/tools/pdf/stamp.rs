use anyhow::{Context, Result};
use lopdf::{Document, Object};
use serde_json::json;

use super::common::{
    file_name, invalid, load, page_ids, parse_color, parse_pages, pdf_target, save, selected, today,
};
use super::draw::{Canvas, Geometry, Rgb, TextRun, add_resource, opacity_state, overlay};
use super::font::{Face3, Font};
use super::images::embed_image;
use crate::output::Output;
use crate::spec::Args;

pub struct Spot<'a> {
    pub canvas: &'a mut Canvas,
    pub font: &'a mut Font,
    pub key: &'a str,
    pub names: &'a [String],
    pub geometry: Geometry,
    pub ordinal: usize,
    pub count: usize,
}

pub fn stamp_pages(
    doc: &mut Document,
    mask: &[bool],
    face: Face3,
    behind: bool,
    resources: &[(&str, &str, Object)],
    mut paint: impl FnMut(&mut Spot<'_>) -> Result<()>,
) -> Result<usize> {
    let mut font = Font::new(doc, face)?;
    let ids = page_ids(doc);
    let count = mask.iter().filter(|chosen| **chosen).count();
    let mut ordinal = 0;
    for (id, chosen) in ids.iter().zip(mask) {
        if !chosen {
            continue;
        }
        let geometry = Geometry::of(doc, *id);
        let key = add_resource(doc, *id, "Font", "KmF", Object::Reference(font.id))?;
        let mut names = Vec::new();
        for (category, prefix, object) in resources {
            names.push(add_resource(doc, *id, category, prefix, object.clone())?);
        }
        let mut canvas = Canvas::default();
        canvas.transform(geometry.to_user());
        paint(&mut Spot {
            canvas: &mut canvas,
            font: &mut font,
            key: &key,
            names: &names,
            geometry,
            ordinal,
            count,
        })?;
        overlay(doc, *id, canvas, behind)?;
        ordinal += 1;
    }
    font.embed(doc)?;
    Ok(ordinal)
}

pub const POSITIONS: &[&str] = &[
    "bottom-center",
    "bottom-right",
    "bottom-left",
    "top-center",
    "top-right",
    "top-left",
];

fn anchor(position: &str, geometry: &Geometry, width: f64, height: f64, margin: f64) -> (f64, f64) {
    let x = if position.ends_with("left") {
        margin
    } else if position.ends_with("right") {
        geometry.width - margin - width
    } else {
        (geometry.width - width) / 2.0
    };
    let y = if position.starts_with("top") {
        geometry.height - margin - height
    } else {
        margin
    };
    (x, y)
}

fn line_text(spot: &mut Spot<'_>, text: &str, position: &str, size: f32, margin: f64, color: Rgb) {
    let width = f64::from(spot.font.width(text, size));
    let cap = f64::from(spot.font.cap_height(size));
    let (x, y) = anchor(position, &spot.geometry, width, cap, margin);
    let run = TextRun::new(spot.key, size, color, x, y);
    spot.canvas.text(&run, spot.font, text);
}

pub fn watermark(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let text = args.opt_str("text");
    let image_path = args.opt_path("image");
    if text.is_none() == image_path.is_none() {
        return Err(invalid("pass either `text` or `image` for the watermark"));
    }
    let mut doc = load(args, &input)?;
    let mask = selected(args, "pages", page_ids(&doc).len() as u32)?;
    let opacity = args.f64("opacity")?;
    let angle = args.f64("angle")?;
    let color = parse_color(args.str("color")?)?;
    let layout = args.str("layout")?;
    let behind = args.bool("behind");
    let fixed = args.opt_int("font_size").map(|s| s as f32);
    let relative = args.opt_f64("size").map(|percent| percent / 100.0);
    let face = if args.str("weight")? == "regular" {
        Face3::Regular
    } else {
        Face3::Bold
    };
    let gs = opacity_state(&mut doc, opacity);
    let mut resources = vec![("ExtGState", "KmGs", Object::Reference(gs))];
    let image = match &image_path {
        Some(path) => {
            let bytes = std::fs::read(path)
                .with_context(|| format!("failed to read {}", path.display()))?;
            let embedded = embed_image(&mut doc, &bytes, &path.display().to_string())?;
            resources.push(("XObject", "KmIm", Object::Reference(embedded.id)));
            Some(embedded)
        }
        None => None,
    };
    let scale = args.f64("scale")? / 100.0;
    let stamped = stamp_pages(&mut doc, &mask, face, behind, &resources, |spot| {
        let gs_name = spot.names.first().cloned().unwrap_or_default();
        spot.canvas.gs(&gs_name);
        let g = spot.geometry;
        if let (Some(image), Some(name)) = (&image, spot.names.get(1)) {
            let (iw, ih) = image.display_size();
            let w = g.width * scale;
            let h = w * ih / iw;
            let (w, h) = if h > g.height * scale {
                (g.height * scale * iw / ih, g.height * scale)
            } else {
                (w, h)
            };
            let positions = placements(layout, &g, w, h);
            for (cx, cy) in positions {
                image.draw(spot.canvas, name, cx - w / 2.0, cy - h / 2.0, w, h);
            }
            return Ok(());
        }
        let text = text.unwrap_or_default();
        let unit = f64::from(spot.font.width(text, 1.0)).max(0.01);
        let (sin, cos) = angle.to_radians().sin_cos();
        let by_width = relative.map(|share| (g.width * share) as f32);
        let size = fixed.or(by_width).unwrap_or_else(|| {
            let span = if layout == "tiled" {
                g.width.min(g.height) * 0.35
            } else {
                let fit_w = g.width * 0.8 / (cos.abs() + 0.15 * sin.abs()).max(0.2);
                let fit_h = g.height * 0.8 / (sin.abs() + 0.15 * cos.abs()).max(0.2);
                fit_w.min(fit_h)
            };
            ((span / unit) as f32).clamp(8.0, 240.0)
        });
        let w = f64::from(spot.font.width(text, size));
        let h = f64::from(spot.font.cap_height(size));
        for (cx, cy) in placements(
            layout,
            &g,
            w * cos.abs() + h * sin.abs(),
            w * sin.abs() + h * cos.abs(),
        ) {
            let x = cx - (cos * w / 2.0 - sin * h / 2.0);
            let y = cy - (sin * w / 2.0 + cos * h / 2.0);
            let run = TextRun::new(spot.key, size, color, x, y).rotated(angle);
            spot.canvas.text(&run, spot.font, text);
        }
        Ok(())
    })?;
    let path = pdf_target(args, &input, "watermarked");
    save(&mut doc, &path)?;
    Ok(Output::written(
        &[path],
        json!({ "pages_stamped": stamped }),
    ))
}

fn placements(layout: &str, g: &Geometry, w: f64, h: f64) -> Vec<(f64, f64)> {
    if layout == "tiled" {
        let step_x = (w * 1.4).max(40.0);
        let step_y = (h * 1.8).max(40.0);
        let mut points = Vec::new();
        let mut row = 0;
        let mut y = step_y / 2.0;
        while y < g.height + step_y / 2.0 && points.len() < 400 {
            let offset = if row % 2 == 0 { 0.0 } else { step_x / 2.0 };
            let mut x = step_x / 2.0 - offset;
            while x < g.width + step_x / 2.0 && points.len() < 400 {
                points.push((x, y));
                x += step_x;
            }
            y += step_y;
            row += 1;
        }
        return points;
    }
    let (margin_x, margin_y) = (g.width * 0.04, g.height * 0.04);
    let left = margin_x + w / 2.0;
    let right = g.width - margin_x - w / 2.0;
    let bottom = margin_y + h / 2.0;
    let top = g.height - margin_y - h / 2.0;
    let (middle_x, middle_y) = (g.width / 2.0, g.height / 2.0);
    let x = if layout.ends_with("left") {
        left
    } else if layout.ends_with("right") {
        right
    } else {
        middle_x
    };
    let y = if layout.starts_with("top") {
        top
    } else if layout.starts_with("bottom") {
        bottom
    } else {
        middle_y
    };
    vec![(x, y)]
}

fn fill(template: &str, page: usize, total: usize, date: &str, file: &str) -> String {
    template
        .replace("{page}", &page.to_string())
        .replace("{n}", &page.to_string())
        .replace("{total}", &total.to_string())
        .replace("{date}", date)
        .replace("{file}", file)
}

pub fn page_numbers(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mut doc = load(args, &input)?;
    let mask = selected(args, "pages", page_ids(&doc).len() as u32)?;
    let format = args.str("format")?;
    let position = args.str("position")?;
    let start = args.usize("start")?;
    let size = args.int("font_size")? as f32;
    let margin = args.f64("margin")?;
    let color = parse_color(args.str("color")?)?;
    let mut first_last = (0, 0);
    let stamped = stamp_pages(&mut doc, &mask, Face3::Regular, false, &[], |spot| {
        let number = start + spot.ordinal;
        let total = start + spot.count - 1;
        if spot.ordinal == 0 {
            first_last.0 = number;
        }
        first_last.1 = number;
        let text = fill(format, number, total, "", "");
        line_text(spot, &text, position, size, margin, color);
        Ok(())
    })?;
    let path = pdf_target(args, &input, "numbered");
    save(&mut doc, &path)?;
    Ok(Output::written(
        &[path],
        json!({ "pages_numbered": stamped, "first_number": first_last.0, "last_number": first_last.1 }),
    ))
}

pub fn header_footer(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let header = args.opt_str("header");
    let footer = args.opt_str("footer");
    if header.is_none() && footer.is_none() {
        return Err(invalid("pass `header`, `footer` or both"));
    }
    let mut doc = load(args, &input)?;
    let mask = selected(args, "pages", page_ids(&doc).len() as u32)?;
    let align = args.str("align")?;
    let size = args.int("font_size")? as f32;
    let margin = args.f64("margin")?;
    let color = parse_color(args.str("color")?)?;
    let start = args.usize("start")?;
    let date = args.opt_str("date").map_or_else(today, str::to_owned);
    let file = file_name(&input);
    let stamped = stamp_pages(&mut doc, &mask, Face3::Regular, false, &[], |spot| {
        let number = start + spot.ordinal;
        let total = start + spot.count - 1;
        for (template, vertical) in [(header, "top"), (footer, "bottom")] {
            if let Some(template) = template {
                let text = fill(template, number, total, &date, &file);
                let position = format!(
                    "{vertical}-{}",
                    if align == "center" { "center" } else { align }
                );
                line_text(spot, &text, &position, size, margin, color);
            }
        }
        Ok(())
    })?;
    let path = pdf_target(args, &input, "stamped");
    save(&mut doc, &path)?;
    Ok(Output::written(
        &[path],
        json!({ "pages_stamped": stamped }),
    ))
}

pub fn bates(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mut doc = load(args, &input)?;
    let mask = selected(args, "pages", page_ids(&doc).len() as u32)?;
    let prefix = args.opt_str("prefix").unwrap_or_default().to_owned();
    let suffix = args.opt_str("suffix").unwrap_or_default().to_owned();
    let start = args.int("start")?;
    let digits = args.usize("digits")?;
    let position = args.str("position")?;
    let size = args.int("font_size")? as f32;
    let margin = args.f64("margin")?;
    let color = parse_color(args.str("color")?)?;
    let mut labels = Vec::new();
    let stamped = stamp_pages(&mut doc, &mask, Face3::Regular, false, &[], |spot| {
        let label = format!("{prefix}{:0digits$}{suffix}", start + spot.ordinal as i64);
        line_text(spot, &label, position, size, margin, color);
        labels.push(label);
        Ok(())
    })?;
    let path = pdf_target(args, &input, "bates");
    save(&mut doc, &path)?;
    Ok(Output::written(
        &[path],
        json!({
            "pages_stamped": stamped,
            "first": labels.first(),
            "last": labels.last(),
            "next_start": start + stamped as i64,
        }),
    ))
}

pub fn sign(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let text = args.opt_str("text");
    let image_path = args.opt_path("image");
    if text.is_none() && image_path.is_none() {
        return Err(invalid(
            "pass a signature `image`, a typed `text` signature, or both",
        ));
    }
    let mut doc = load(args, &input)?;
    let count = page_ids(&doc).len() as u32;
    let pages = parse_pages(args.str("pages")?, count)?;
    let mut mask = vec![false; count as usize];
    for page in &pages {
        if let Some(slot) = mask.get_mut(*page as usize - 1) {
            *slot = true;
        }
    }
    let width = args.f64("width")?;
    let position = args.str("position")?;
    let margin = args.f64("margin")?;
    let color = parse_color(args.str("color")?)?;
    let custom = (args.opt_f64("x"), args.opt_f64("y"));
    if custom.0.is_some() != custom.1.is_some() {
        return Err(invalid(
            "pass both `x` and `y` to place the signature, or neither",
        ));
    }
    let date_line = args.bool("date").then(|| {
        format!(
            "Signed {}",
            args.opt_str("date_text").map_or_else(today, str::to_owned)
        )
    });
    let mut resources = Vec::new();
    let image = match &image_path {
        Some(path) => {
            let bytes = std::fs::read(path)
                .with_context(|| format!("failed to read {}", path.display()))?;
            let embedded = embed_image(&mut doc, &bytes, &path.display().to_string())?;
            resources.push(("XObject", "KmSig", Object::Reference(embedded.id)));
            Some(embedded)
        }
        None => None,
    };
    let line = args.bool("line");
    let stamped = stamp_pages(&mut doc, &mask, Face3::Regular, false, &resources, |spot| {
        let g = spot.geometry;
        let image_h = image.as_ref().map_or(0.0, |image| {
            let (iw, ih) = image.display_size();
            width * ih / iw
        });
        let text_size = text.map_or(0.0, |text| {
            let unit = f64::from(spot.font.width(text, 1.0)).max(0.01);
            (width * 0.95 / unit).min(30.0)
        });
        let text_h = if text.is_some() { text_size * 1.2 } else { 0.0 };
        let date_size = 8.0;
        let date_h = if date_line.is_some() {
            date_size * 1.8
        } else {
            0.0
        };
        let total_h = image_h + text_h + date_h + if line { 4.0 } else { 0.0 };
        let (x, y) = match custom {
            (Some(x), Some(y)) => (x, y),
            _ => anchor(position, &g, width, total_h, margin),
        };
        let mut cursor = y + total_h;
        if let (Some(image), Some(name)) = (&image, spot.names.first()) {
            cursor -= image_h;
            image.draw(spot.canvas, name, x, cursor, width, image_h);
        }
        if let Some(text) = text {
            cursor -= text_h;
            let tw = f64::from(spot.font.width(text, text_size as f32));
            let run = TextRun::new(
                spot.key,
                text_size as f32,
                color,
                x + (width - tw) / 2.0,
                cursor + text_size * 0.25,
            )
            .italic(true);
            spot.canvas.text(&run, spot.font, text);
        }
        if line {
            cursor -= 4.0;
            spot.canvas.line(
                (x, cursor + 2.0),
                (x + width, cursor + 2.0),
                0.7,
                [0.35, 0.35, 0.35],
            );
        }
        if let Some(date_line) = &date_line {
            cursor -= date_h;
            let tw = f64::from(spot.font.width(date_line, date_size as f32));
            let run = TextRun::new(
                spot.key,
                date_size as f32,
                [0.3, 0.3, 0.3],
                x + (width - tw) / 2.0,
                cursor + date_size * 0.5,
            );
            spot.canvas.text(&run, spot.font, date_line);
        }
        Ok(())
    })?;
    let path = pdf_target(args, &input, "signed");
    save(&mut doc, &path)?;
    Ok(Output::written(
        &[path],
        json!({ "pages_signed": stamped, "pages": pages }),
    ))
}
