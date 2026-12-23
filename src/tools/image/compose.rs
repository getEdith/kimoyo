use std::path::PathBuf;

use anyhow::Result;
use image::imageops::{self, FilterType};
use image::{DynamicImage, Rgba, RgbaImage};
use serde_json::json;

use super::common::{
    Encoding, Format, blend, color_arg, invalid, load, load_rgba, overlay, requested_format,
    round_corners, rounded_alpha, save, stem, to_u8,
};
use super::text_draw::{Align, Face, Styled, fit_size, paint};
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, file, files, flag, int, out, short};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "image-combine",
            Category::Image,
            "Join images side by side, stacked vertically or in a grid, with optional gaps",
            params![
                files("input", "Images to join, in order").len(2, 200).pos(),
                choice("direction", "How to arrange the images", &["horizontal", "vertical", "grid"]).default("horizontal"),
                int("columns", "Columns for the grid layout (default: square-ish)", 1, 50).optional(),
                int("gap", "Space between images in pixels", 0, 2_000).default("0"),
                short("background", "Color for gaps and empty space").len(1, 32).default("white"),
                choice("align", "Alignment of images smaller than their row or column", &["center", "start", "end"]).default("center"),
                flag("match_size", "Scale images to the same height (horizontal) or width (vertical, grid) first"),
                flag("fill", "Grid only: give every cell the same size and scale each image to cover its cell, cropping the overflow from the center"),
                int("width", "Scale the finished image to exactly this many pixels wide; with `fill`, the grid is laid out at this width", 100, 20_000).optional(),
                flag("outer_gap", "Collage layout: put the gap around the outside edge too and lay the images out inside exactly `width` pixels, with one row height, one column width or equal grid cells. Needs `width`; `match_size` and `align` do not apply"),
                super::QUALITY,
                out("Output image (default: PNG beside the first input)"),
            ],
            image_combine,
        )
        .examples(examples![
            example("Side by side", r##"{"input":["{image}","{photo}"],"output":"{out}/side.png"}"##).expect("width: 1440"),
            example("Stacked, same width, with a gap", r##"{"input":["{image}","{photo}"],"direction":"vertical","gap":20,"match_size":true,"output":"{out}/stack.png"}"##).expect("height: 900"),
            example("Grid on a dark background", r##"{"input":["{image}","{photo}","{alpha}","{image}"],"direction":"grid","gap":8,"background":"#0f172a","output":"{out}/grid.jpg"}"##).expect("width: 1448"),
            example("Even photo collage 1200 pixels wide", r##"{"input":["{image}","{photo}","{alpha}","{image}"],"direction":"grid","fill":true,"gap":6,"width":1200,"output":"{out}/collage.jpg"}"##).expect("width: 1200"),
        ])
        .writes()
        .aliases(aliases![
            alias("screenshot-stitch-vertical", "Stack screenshots on top of each other into one tall image").preset(&[("direction", "vertical")]),
            alias("screenshot-stitch-horizontal", "Place screenshots next to each other in one wide image").preset(&[("direction", "horizontal")]),
            alias("image-collage", "Arrange photos into a grid collage").preset(&[("direction", "grid")]),
            alias("photo-grid", "Lay photos out in an even grid").preset(&[("direction", "grid")]),
        ]),
        Tool::new(
            "contact-sheet",
            Category::Files,
            "Make a contact sheet: a grid of labeled thumbnails of many images in one picture",
            params![
                files("input", "Images to include").len(1, 500).pos(),
                int("columns", "Thumbnails per row", 1, 20).default("4"),
                int("thumb", "Thumbnail box size in pixels", 32, 1_024).default("240"),
                int("gap", "Space between thumbnails in pixels", 0, 200).default("16"),
                flag("no_labels", "Leave out the file names"),
                short("title", "Heading at the top of the sheet").len(1, 200).optional(),
                short("background", "Sheet color").len(1, 32).default("white"),
                out("Output image (default: PNG beside the first input)"),
            ],
            contact_sheet,
        )
        .examples(examples![
            example("Labeled sheet with a title", r##"{"input":["{image}","{photo}","{alpha}","{gif}"],"columns":2,"thumb":160,"title":"Shoot 2026-12-06","output":"{out}/sheet.png"}"##).expect("images: 4"),
            example("Thumbnails only", r##"{"input":["{image}","{photo}","{alpha}"],"columns":3,"thumb":120,"gap":8,"no_labels":true,"output":"{out}/strip.jpg"}"##).expect("width: 392"),
        ])
        .writes(),
        Tool::new(
            "image-compare",
            Category::Image,
            "Compare two images pixel by pixel: count differences, compute PSNR and write a highlighted difference image",
            params![
                file("input", "The original image").pos(),
                file("other", "The image to compare against"),
                choice("mode", "Difference overlay, or before, after and difference side by side", &["diff", "side-by-side"]).default("diff"),
                int("tolerance", "Ignore per-channel differences up to this amount", 0, 255).default("0"),
                short("highlight", "Color used to mark changed pixels").len(1, 32).default("#ff0055"),
                flag("resize", "Scale the second image to the first one's size when they differ"),
                out("Output difference image; the extension picks the format, PNG by default, or raw .qoi, .ppm or .ff and the other image-convert formats"),
            ],
            image_compare,
        )
        .examples(examples![
            example("Identical images", r##"{"input":"{image}","other":"{image}","output":"{out}/same.png"}"##).expect("identical: true"),
            example("Different images side by side", r##"{"input":"{image}","other":"{photo}","resize":true,"mode":"side-by-side","output":"{out}/diff.png"}"##).expect("identical: false"),
            example("Difference as a raw QOI image", r##"{"input":"{image}","other":"{photo}","resize":true,"output":"{out}/diff.qoi"}"##).expect("format: qoi"),
        ])
        .writes(),
        Tool::new(
            "screenshot-studio",
            Category::Image,
            "Beautify screenshots: add padding, a solid or gradient background, rounded corners, a drop shadow and an optional window frame",
            params![
                super::INPUTS,
                int("padding", "Space around the screenshot in pixels", 0, 2_000).default("64"),
                short("background", "Background color, or the gradient start color").len(1, 32).default("#6366f1"),
                short("background2", "Gradient end color (diagonal gradient when given)").len(1, 32).optional(),
                int("radius", "Corner radius of the screenshot in pixels", 0, 500).default("12"),
                int("shadow", "Shadow blur in pixels; 0 disables the shadow", 0, 300).default("32"),
                int("shadow_opacity", "Shadow opacity in percent", 0, 100).default("40"),
                flag("window", "Draw a macOS-style title bar with traffic-light buttons above the screenshot"),
                out("Output file, or a folder when several inputs are given"),
            ],
            screenshot_studio,
        )
        .examples(examples![
            example("Padding, shadow and rounded corners", r##"{"input":["{image}"],"output":"{out}/pretty.png"}"##).expect("width: 768"),
            example("Window frame on a gradient", r##"{"input":["{image}"],"window":true,"background":"#0ea5e9","background2":"#6366f1","padding":48,"output":"{out}/window.png"}"##).expect("width: 736"),
        ])
        .writes(),
    ]
}

fn offset(align: &str, free: u32) -> i64 {
    i64::from(match align {
        "start" => 0,
        "end" => free,
        _ => free / 2,
    })
}

fn cover(image: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    let (w, h) = image.dimensions();
    let scale = (f64::from(width) / f64::from(w)).max(f64::from(height) / f64::from(h));
    let sw = ((f64::from(w) * scale).ceil() as u32).max(width);
    let sh = ((f64::from(h) * scale).ceil() as u32).max(height);
    let scaled = imageops::resize(image, sw, sh, FilterType::Lanczos3);
    imageops::crop_imm(&scaled, (sw - width) / 2, (sh - height) / 2, width, height).to_image()
}

fn too_large(width: u64, height: u64) -> Result<()> {
    if width > 60_000 || height > 60_000 || width * height > 400_000_000 {
        return Err(invalid(format!(
            "the combined image would be {width}x{height} pixels, which is too large; use a smaller `width` or fewer images"
        )));
    }
    Ok(())
}

fn fill_grid(
    images: &[RgbaImage],
    columns: Option<u32>,
    gap: u32,
    width: Option<u32>,
    background: Rgba<u8>,
) -> Result<RgbaImage> {
    let count = images.len() as u32;
    let columns = columns
        .unwrap_or_else(|| f64::from(count).sqrt().ceil() as u32)
        .clamp(1, count.max(1));
    let rows = count.div_ceil(columns);
    let gaps_x = f64::from(gap) * f64::from(columns - 1);
    let total_width = width.map_or_else(
        || {
            let average = images
                .iter()
                .map(|image| f64::from(image.width()))
                .sum::<f64>()
                / f64::from(count.max(1));
            (average * f64::from(columns) + gaps_x).round()
        },
        f64::from,
    );
    let cell_width = (total_width - gaps_x) / f64::from(columns);
    if cell_width < 1.0 {
        return Err(invalid(format!(
            "a {total_width} pixel wide grid has no room for {columns} columns with a {gap} pixel gap"
        )));
    }
    let average_ratio = images
        .iter()
        .map(|image| f64::from(image.width()) / f64::from(image.height().max(1)))
        .sum::<f64>()
        / f64::from(count.max(1));
    let cell_height = cell_width / average_ratio.clamp(0.5, 2.0);
    let total_height =
        (cell_height * f64::from(rows) + f64::from(gap) * f64::from(rows - 1)).round();
    too_large(total_width as u64, total_height as u64)?;
    let mut canvas =
        RgbaImage::from_pixel(total_width as u32, (total_height as u32).max(1), background);
    for (index, image) in images.iter().enumerate() {
        let column = index as u32 % columns;
        let row = index as u32 / columns;
        let left = f64::from(column) * (cell_width + f64::from(gap));
        let top = f64::from(row) * (cell_height + f64::from(gap));
        let x0 = left.round() as u32;
        let y0 = top.round() as u32;
        let x1 = ((left + cell_width).round() as u32).min(canvas.width());
        let y1 = ((top + cell_height).round() as u32).min(canvas.height());
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        let tile = cover(image, x1 - x0, y1 - y0);
        imageops::overlay(&mut canvas, &tile, i64::from(x0), i64::from(y0));
    }
    Ok(canvas)
}

fn image_combine(args: &Args) -> Result<Output> {
    let inputs = args.paths("input");
    let direction = args.str("direction")?.to_owned();
    let gap = args.uint("gap")?;
    let background = color_arg(args, "background", "white")?;
    let align = args.str("align")?.to_owned();
    let fill = args.bool("fill");
    let width = args.opt_int("width").map(|value| value as u32);
    if fill && direction != "grid" {
        return Err(invalid(
            "`fill` lays out a grid; use it with direction=grid",
        ));
    }
    let mut images: Vec<RgbaImage> = Vec::with_capacity(inputs.len());
    for input in &inputs {
        images.push(load_rgba(input)?);
    }
    if args.bool("outer_gap") {
        let width =
            width.ok_or_else(|| invalid("`outer_gap` lays out a collage; give its `width` too"))?;
        let columns = args.opt_int("columns").map(|value| value as u32);
        let canvas =
            super::collage::render(&images, &direction, columns, fill, gap, background, width)?;
        return finish_combined(args, &inputs, canvas);
    }
    if fill {
        let canvas = fill_grid(
            &images,
            args.opt_int("columns").map(|value| value as u32),
            gap,
            width,
            background,
        )?;
        return finish_combined(args, &inputs, canvas);
    }
    if args.bool("match_size") {
        let horizontal = direction == "horizontal";
        let target = images
            .iter()
            .map(|image| {
                if horizontal {
                    image.height()
                } else {
                    image.width()
                }
            })
            .min()
            .unwrap_or(1)
            .max(1);
        for image in &mut images {
            let (w, h) = image.dimensions();
            let (nw, nh) = if horizontal {
                (
                    ((u64::from(w) * u64::from(target)) / u64::from(h)).max(1) as u32,
                    target,
                )
            } else {
                (
                    target,
                    ((u64::from(h) * u64::from(target)) / u64::from(w)).max(1) as u32,
                )
            };
            if (nw, nh) != (w, h) {
                *image = imageops::resize(image, nw, nh, FilterType::Lanczos3);
            }
        }
    }
    let count = images.len() as u32;
    let columns = match direction.as_str() {
        "horizontal" => count,
        "vertical" => 1,
        _ => args.opt_int("columns").map_or_else(
            || (f64::from(count).sqrt().ceil() as u32).max(1),
            |c| c as u32,
        ),
    };
    let rows = count.div_ceil(columns);
    let mut column_widths = vec![0u32; columns as usize];
    let mut row_heights = vec![0u32; rows as usize];
    for (index, image) in images.iter().enumerate() {
        let column = index % columns as usize;
        let row = index / columns as usize;
        if let Some(width) = column_widths.get_mut(column) {
            *width = (*width).max(image.width());
        }
        if let Some(height) = row_heights.get_mut(row) {
            *height = (*height).max(image.height());
        }
    }
    let total_width: u64 = column_widths.iter().map(|w| u64::from(*w)).sum::<u64>()
        + u64::from(gap) * u64::from(columns.saturating_sub(1));
    let total_height: u64 = row_heights.iter().map(|h| u64::from(*h)).sum::<u64>()
        + u64::from(gap) * u64::from(rows.saturating_sub(1));
    if total_width > 60_000 || total_height > 60_000 || total_width * total_height > 400_000_000 {
        return Err(invalid(format!(
            "the combined image would be {total_width}x{total_height} pixels, which is too large; use match_size or fewer images"
        )));
    }
    let mut canvas = RgbaImage::from_pixel(total_width as u32, total_height as u32, background);
    let mut y = 0u32;
    for row in 0..rows {
        let row_height = row_heights.get(row as usize).copied().unwrap_or(0);
        let mut x = 0u32;
        for column in 0..columns {
            let column_width = column_widths.get(column as usize).copied().unwrap_or(0);
            if let Some(image) = images.get((row * columns + column) as usize) {
                let free_x = column_width - image.width();
                let free_y = row_height - image.height();
                let ox = i64::from(x)
                    + if columns == 1 {
                        offset(&align, free_x)
                    } else {
                        i64::from(free_x / 2)
                    };
                let oy = i64::from(y)
                    + if rows == 1 || columns > 1 {
                        offset(&align, free_y)
                    } else {
                        0
                    };
                imageops::overlay(&mut canvas, image, ox, oy);
            }
            x += column_width + gap;
        }
        y += row_height + gap;
    }
    if let Some(width) = width {
        if width != canvas.width() {
            let height = ((f64::from(canvas.height()) * f64::from(width)
                / f64::from(canvas.width()))
            .round() as u32)
                .max(1);
            too_large(u64::from(width), u64::from(height))?;
            canvas = imageops::resize(&canvas, width, height, FilterType::Lanczos3);
        }
    }
    finish_combined(args, &inputs, canvas)
}

fn finish_combined(args: &Args, inputs: &[PathBuf], canvas: RgbaImage) -> Result<Output> {
    let format = requested_format(args)?.unwrap_or(Format::Png);
    let first = inputs.first().cloned().unwrap_or_default();
    let target = output::target(args, Some(&first), "combined", "combined", format.ext());
    let (total_width, total_height) = canvas.dimensions();
    save(
        &DynamicImage::ImageRgba8(canvas),
        &target,
        format,
        Encoding {
            quality: args.opt_int("quality").map(|quality| quality as u8),
            ..Encoding::default()
        },
    )?;
    let count = inputs.len();
    let mut extra = json!({ "width": total_width, "height": total_height, "images": count, "format": format.name() });
    super::animation::attach(
        &mut extra,
        super::animation::still_warnings(inputs.iter().map(PathBuf::as_path)),
    );
    Ok(Output::written(&[target], extra))
}

fn contact_sheet(args: &Args) -> Result<Output> {
    let inputs = args.paths("input");
    let columns = args.uint("columns")?.min(inputs.len() as u32).max(1);
    let thumb = args.uint("thumb")?;
    let gap = args.uint("gap")?;
    let labels = !args.bool("no_labels");
    let background = color_arg(args, "background", "white")?;
    let regular = Face::Regular.font()?;
    let bold = Face::Bold.font()?;
    let label_size = (thumb as f32 / 14.0).clamp(9.0, 22.0);
    let label_height = if labels {
        (label_size * 1.8).ceil() as u32
    } else {
        0
    };
    let title = args.opt_str("title");
    let title_size = (thumb as f32 / 6.0).clamp(14.0, 48.0);
    let title_height = if title.is_some() {
        (title_size * 1.9).ceil() as u32
    } else {
        0
    };
    let rows = (inputs.len() as u32).div_ceil(columns);
    let cell_height = thumb + label_height;
    let width = columns * thumb + (columns + 1) * gap;
    let height = title_height + rows * cell_height + (rows + 1) * gap;
    let mut sheet = RgbaImage::from_pixel(width, height, background);
    let ink = if super::common::luma(background) > 128.0 {
        Rgba([40, 40, 40, 255])
    } else {
        Rgba([230, 230, 230, 255])
    };
    if let Some(title) = title {
        let (size, lines) = fit_size(
            &bold,
            title,
            (width - gap * 2) as f32,
            title_size * 1.3,
            title_size,
        );
        let (mask, _) = Styled {
            font: &bold,
            size,
            lines,
            align: Align::Left,
            stroke: 0,
        }
        .masks();
        let y = i64::from(gap) + (i64::from(title_height) - i64::from(mask.height)) / 2;
        paint(&mut sheet, &mask, i64::from(gap), y, ink, 1.0);
    }
    for (index, input) in inputs.iter().enumerate() {
        let column = index as u32 % columns;
        let row = index as u32 / columns;
        let cell_x = gap + column * (thumb + gap);
        let cell_y = title_height + gap + row * (cell_height + gap);
        let image = load(input)?;
        let small = image.thumbnail(thumb, thumb).to_rgba8();
        let x = cell_x + (thumb - small.width()) / 2;
        let y = cell_y + (thumb - small.height()) / 2;
        imageops::overlay(&mut sheet, &small, i64::from(x), i64::from(y));
        if labels {
            let name = input
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let mut text = name.clone();
            let max_width = thumb as f32;
            while super::text_draw::line_width(&regular, label_size, &text) > max_width
                && text.chars().count() > 4
            {
                let keep: String = name
                    .chars()
                    .take(text.chars().count().saturating_sub(4))
                    .collect();
                text = format!("{keep}...");
            }
            let (mask, _) = Styled {
                font: &regular,
                size: label_size,
                lines: vec![text],
                align: Align::Center,
                stroke: 0,
            }
            .masks();
            let lx = i64::from(cell_x) + (i64::from(thumb) - i64::from(mask.width)) / 2;
            let ly =
                i64::from(cell_y + thumb) + (i64::from(label_height) - i64::from(mask.height)) / 2;
            paint(&mut sheet, &mask, lx, ly, ink, 1.0);
        }
    }
    let format = requested_format(args)?.unwrap_or(Format::Png);
    let first = inputs.first().cloned().unwrap_or_default();
    let target = output::target(
        args,
        Some(&first),
        "contact-sheet",
        "contact-sheet",
        format.ext(),
    );
    save(
        &DynamicImage::ImageRgba8(sheet),
        &target,
        format,
        Encoding::default(),
    )?;
    let mut extra = json!({ "width": width, "height": height, "images": inputs.len(), "columns": columns, "rows": rows });
    super::animation::attach(
        &mut extra,
        super::animation::still_warnings(inputs.iter().map(PathBuf::as_path)),
    );
    Ok(Output::written(&[target], extra))
}

fn image_compare(args: &Args) -> Result<Output> {
    let first_path = args.path("input")?;
    let second_path = args.path("other")?;
    let first = load_rgba(&first_path)?;
    let mut second = load_rgba(&second_path)?;
    if first.dimensions() != second.dimensions() {
        if !args.bool("resize") {
            return Err(invalid(format!(
                "the images have different sizes ({}x{} and {}x{}); pass `resize` to scale the second one",
                first.width(),
                first.height(),
                second.width(),
                second.height()
            )));
        }
        second = imageops::resize(&second, first.width(), first.height(), FilterType::Lanczos3);
    }
    let tolerance = args.int("tolerance")? as i32;
    let highlight = color_arg(args, "highlight", "#ff0055")?;
    let (w, h) = first.dimensions();
    let mut diff = RgbaImage::new(w, h);
    let mut changed = 0u64;
    let mut squared = 0f64;
    let mut absolute = 0f64;
    let mut min_x = u32::MAX;
    let mut min_y = u32::MAX;
    let mut max_x = 0;
    let mut max_y = 0;
    for (x, y, a) in first.enumerate_pixels() {
        let b = second.get_pixel(x, y);
        let mut largest = 0i32;
        for channel in 0..4 {
            let delta = i32::from(a.0[channel]) - i32::from(b.0[channel]);
            largest = largest.max(delta.abs());
            if channel < 3 {
                squared += f64::from(delta * delta);
                absolute += f64::from(delta.abs());
            }
        }
        let gray = to_u8(super::common::luma(*a) * 0.35 + 255.0 * 0.6);
        let base = Rgba([gray, gray, gray, 255]);
        if largest > tolerance {
            changed += 1;
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
            let strength = 0.55 + 0.45 * (largest as f32 / 255.0);
            diff.put_pixel(x, y, blend(base, highlight, strength));
        } else {
            diff.put_pixel(x, y, base);
        }
    }
    let pixels = f64::from(w) * f64::from(h);
    let mse = squared / (pixels * 3.0);
    let psnr = if mse == 0.0 {
        None
    } else {
        Some((10.0 * (255.0f64 * 255.0 / mse).log10() * 100.0).round() / 100.0)
    };
    let percent = (changed as f64 / pixels * 10_000.0).round() / 100.0;
    let image = if args.str("mode")? == "side-by-side" {
        let gap = 16;
        let mut canvas = RgbaImage::from_pixel(w * 3 + gap * 2, h, Rgba([255, 255, 255, 255]));
        imageops::overlay(&mut canvas, &first, 0, 0);
        imageops::overlay(&mut canvas, &second, i64::from(w + gap), 0);
        imageops::overlay(&mut canvas, &diff, i64::from((w + gap) * 2), 0);
        canvas
    } else {
        diff
    };
    let format = requested_format(args)?.unwrap_or(Format::Png);
    let target = output::target(args, Some(&first_path), "diff", "diff", format.ext());
    save(
        &DynamicImage::ImageRgba8(image),
        &target,
        format,
        Encoding::default(),
    )?;
    let region = (changed > 0).then(|| json!({ "x": min_x, "y": min_y, "width": max_x - min_x + 1, "height": max_y - min_y + 1 }));
    let mut extra = json!({
        "identical": changed == 0,
        "width": w,
        "height": h,
        "changed_pixels": changed,
        "changed_percent": percent,
        "mean_abs_error": (absolute / (pixels * 3.0) * 100.0).round() / 100.0,
        "psnr_db": psnr,
        "changed_region": region,
        "format": format.name(),
        "compared": format!("{} vs {}", stem(&first_path), stem(&second_path)),
    });
    super::animation::attach(
        &mut extra,
        super::animation::still_warnings([first_path.as_path(), second_path.as_path()]),
    );
    Ok(Output::written(&[target], extra))
}

fn screenshot_studio(args: &Args) -> Result<Output> {
    let padding = args.uint("padding")?;
    let start = color_arg(args, "background", "#6366f1")?;
    let end = args
        .opt_str("background2")
        .map(super::common::parse_color)
        .transpose()?;
    let radius = args.uint("radius")? as f32;
    let shadow = args.uint("shadow")?;
    let shadow_opacity = args.uint("shadow_opacity")? as f32 / 100.0;
    let window = args.bool("window");
    super::common::map_each(args, "studio", true, |image, _| {
        let mut shot = image.to_rgba8();
        if window {
            let bar = (shot.width() as f32 * 0.045).clamp(22.0, 56.0).round() as u32;
            let mut framed = RgbaImage::from_pixel(
                shot.width(),
                shot.height() + bar,
                Rgba([236, 236, 238, 255]),
            );
            imageops::replace(&mut framed, &shot, 0, i64::from(bar));
            let dot = bar as f32 * 0.26;
            let colors = [
                Rgba([255, 95, 87, 255]),
                Rgba([254, 188, 46, 255]),
                Rgba([40, 200, 64, 255]),
            ];
            for (index, color) in colors.iter().enumerate() {
                let cx = bar as f32 * 0.6 + index as f32 * dot * 3.2;
                let cy = bar as f32 / 2.0;
                for y in 0..bar {
                    for x in 0..((cx + dot + 2.0) as u32).min(framed.width()) {
                        let coverage = rounded_alpha(
                            x as f32 + 0.5 - (cx - dot),
                            y as f32 + 0.5 - (cy - dot),
                            dot * 2.0,
                            dot * 2.0,
                            dot,
                        );
                        if coverage > 0.0 {
                            let pixel = framed.get_pixel_mut(x, y);
                            *pixel = blend(*pixel, *color, coverage);
                        }
                    }
                }
            }
            shot = framed;
        }
        round_corners(&mut shot, radius);
        let width = shot.width() + padding * 2;
        let height = shot.height() + padding * 2;
        let mut canvas = RgbaImage::from_fn(width, height, |x, y| match end {
            Some(end) => {
                let t = f32::midpoint(x as f32 / width as f32, y as f32 / height as f32);
                let mut c = [0u8; 4];
                for channel in 0..4 {
                    c[channel] = to_u8(
                        f32::from(start.0[channel]) * (1.0 - t) + f32::from(end.0[channel]) * t,
                    );
                }
                Rgba(c)
            }
            None => start,
        });
        if shadow > 0 && shadow_opacity > 0.0 {
            let spread = shadow * 2;
            let mut mask =
                image::GrayImage::new(shot.width() + spread * 2, shot.height() + spread * 2);
            for (x, y, pixel) in shot.enumerate_pixels() {
                mask.put_pixel(x + spread, y + spread, image::Luma([pixel.0[3]]));
            }
            let blurred = imageops::fast_blur(&mask, shadow as f32 / 2.0);
            let shade = RgbaImage::from_fn(blurred.width(), blurred.height(), |x, y| {
                Rgba([
                    0,
                    0,
                    0,
                    to_u8(f32::from(blurred.get_pixel(x, y).0[0]) * shadow_opacity),
                ])
            });
            let drop = i64::from(shadow / 3);
            overlay(
                &mut canvas,
                &shade,
                i64::from(padding) - i64::from(spread),
                i64::from(padding) - i64::from(spread) + drop,
                1.0,
            );
        }
        overlay(
            &mut canvas,
            &shot,
            i64::from(padding),
            i64::from(padding),
            1.0,
        );
        Ok(DynamicImage::ImageRgba8(canvas))
    })
}
