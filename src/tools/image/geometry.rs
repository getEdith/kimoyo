use anyhow::Result;
use image::imageops::{self, FilterType};
use image::{DynamicImage, Rgba, RgbaImage};
use imageproc::geometric_transformations::{Border, Interpolation, rotate_about_center_no_crop};
use serde_json::json;

use super::common::{
    Encoding, OUT_HELP, color_arg, detect, folder_target, invalid, load, map_each, new_folder,
    pick_format, premultiply, round_corners, rounded_alpha, save, stem, to_u8, unpremultiply,
};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, float, int, out, short};
use crate::{aliases, examples, params};

const FILTERS: &[&str] = &["lanczos3", "cubic", "linear", "nearest"];

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "image-resize",
            Category::Image,
            "Resize images by width, height or percentage with high-quality Lanczos resampling",
            params![
                super::INPUTS,
                int("width", "Target width in pixels", 1, 100_000).optional(),
                int("height", "Target height in pixels", 1, 100_000).optional(),
                float("percent", "Scale by this percentage instead of a size", 1.0, 1000.0).optional(),
                choice("fit", "With both width and height: contain keeps everything inside, cover fills and crops, stretch ignores the aspect ratio, pad letterboxes to the exact size", &["contain", "cover", "stretch", "pad"]).default("contain"),
                choice("filter", "Resampling filter", FILTERS).default("lanczos3"),
                short("background", "Padding color for fit=pad").len(1, 32).default("transparent"),
                flag("no_enlarge", "Never make an image bigger than it already is"),
                super::QUALITY,
                super::KEEP_METADATA,
                out(OUT_HELP),
            ],
            image_resize,
        )
        .examples(examples![
            example("Resize to 320 pixels wide", r##"{"input":["{image}"],"width":320,"output":"{out}/small.png"}"##).expect("height: 200"),
            example("Square thumbnail, cropped to fill", r##"{"input":["{photo}"],"width":200,"height":200,"fit":"cover","output":"{out}/thumb.jpg"}"##).expect("width: 200"),
            example("Halve a batch", r##"{"input":["{image}","{photo}"],"percent":50,"output":"{out}"}"##).expect("320x200"),
        ])
        .writes()
        .aliases(aliases![
            alias("batch-resize", "Resize many images at once"),
            alias("bulk-thumbnails", "Make thumbnails of many images at once without enlarging small ones").preset(&[("no_enlarge", "true")]),
            alias("image-thumbnail", "Make a thumbnail that fits inside a box").preset(&[("no_enlarge", "true")]),
        ]),
        Tool::new(
            "image-crop",
            Category::Image,
            "Crop images to a rectangle or to an aspect ratio such as 16:9 or 1:1",
            params![
                super::INPUTS,
                int("x", "Left edge of the crop in pixels", 0, 100_000).optional(),
                int("y", "Top edge of the crop in pixels", 0, 100_000).optional(),
                int("width", "Crop width in pixels", 1, 100_000).optional(),
                int("height", "Crop height in pixels", 1, 100_000).optional(),
                short("aspect", "Crop to the largest area with this aspect ratio, for example 16:9").len(3, 11).optional(),
                choice("anchor", "Which part to keep for an aspect crop, or where x/y are measured from when they are omitted", &["center", "top", "bottom", "left", "right", "top-left", "top-right", "bottom-left", "bottom-right"]).default("center"),
                flag("trim", "Crop away plain borders whose color matches the top-left pixel; animations are cropped to the content of all their frames"),
                float("tolerance", "How far a border pixel may differ from the top-left pixel on any channel and still be trimmed, in percent", 0.0, 50.0).default("8"),
                super::QUALITY,
                super::KEEP_METADATA,
                out(OUT_HELP),
            ],
            image_crop,
        )
        .examples(examples![
            example("Crop to 16:9", r##"{"input":["{photo}"],"aspect":"16:9","output":"{out}/wide.jpg"}"##).expect("height: 450"),
            example("Cut out a rectangle", r##"{"input":["{image}"],"x":200,"y":120,"width":240,"height":160,"output":"{out}/box.png"}"##).expect("width: 240"),
            example("Square from the top", r##"{"input":["{photo}"],"aspect":"1:1","anchor":"top","output":"{out}/square.jpg"}"##).expect("width: 600"),
            example("Trim plain borders", r##"{"input":["{scan}"],"trim":true,"output":"{out}/trimmed.png"}"##).expect("trimmed"),
        ])
        .writes()
        .aliases(aliases![alias("batch-crop", "Crop many images the same way at once")]),
        Tool::new(
            "image-rotate",
            Category::Image,
            "Rotate images by any angle (clockwise) and flip them horizontally or vertically",
            params![
                super::INPUTS,
                float("angle", "Clockwise rotation in degrees; multiples of 90 are lossless pixel moves", -360.0, 360.0).default("0"),
                choice("flip", "Mirror the image after rotating", &["none", "horizontal", "vertical", "both"]).default("none"),
                short("background", "Fill color for the corners exposed by non-right-angle rotations").len(1, 32).default("transparent"),
                super::QUALITY,
                super::KEEP_METADATA,
                out(OUT_HELP),
            ],
            image_rotate,
        )
        .examples(examples![
            example("Quarter turn clockwise", r##"{"input":["{photo}"],"angle":90,"output":"{out}/rotated.jpg"}"##).expect("width: 600"),
            example("Tilt 15 degrees on white", r##"{"input":["{image}"],"angle":15,"background":"white","output":"{out}/tilted.png"}"##).expect("format: png"),
            example("Mirror horizontally", r##"{"input":["{image}"],"flip":"horizontal","output":"{out}/mirror.png"}"##).expect("width: 640"),
        ])
        .writes()
        .aliases(aliases![
            alias("batch-rotate", "Rotate many images at once"),
            alias("image-transform", "Rotate and flip images in one step"),
            alias("image-flip", "Mirror images horizontally or vertically").preset(&[("flip", "horizontal")]),
        ]),
        Tool::new(
            "image-split",
            Category::Image,
            "Split an image into a grid of equal tiles, for example for Instagram carousels or puzzle grids",
            params![
                super::INPUT,
                int("rows", "Number of rows", 1, 50).default("1"),
                int("columns", "Number of columns", 1, 50).default("3"),
                out("Output folder for the tiles"),
            ],
            image_split,
        )
        .examples(examples![
            example("Two by two grid", r##"{"input":"{image}","rows":2,"columns":2,"output":"{out}/tiles"}"##).expect("tile_width: 320"),
            example("Three-part carousel", r##"{"input":"{photo}","output":"{out}/carousel"}"##).expect("Wrote 3 files"),
        ])
        .writes(),
        Tool::new(
            "image-border",
            Category::Image,
            "Add a solid border around images",
            params![
                super::INPUTS,
                int("width", "Border thickness in pixels", 1, 2_000).default("20"),
                short("color", "Border color").len(1, 32).default("white"),
                int("radius", "Round the outer corners by this many pixels", 0, 5_000).default("0"),
                super::QUALITY,
                super::KEEP_METADATA,
                out(OUT_HELP),
            ],
            image_border,
        )
        .examples(examples![
            example("Dark 24 pixel frame", r##"{"input":["{image}"],"width":24,"color":"#111827","output":"{out}/framed.png"}"##).expect("width: 688"),
            example("Frame with rounded corners", r##"{"input":["{photo}"],"width":16,"radius":24,"output":"{out}/rounded-frame.png"}"##).expect("height: 632"),
        ])
        .writes(),
        Tool::new(
            "rounded-corners",
            Category::Image,
            "Round the corners of images with smooth, anti-aliased transparent corners",
            params![
                super::INPUTS,
                int("radius", "Corner radius in pixels", 1, 5_000).optional(),
                float("percent", "Corner radius as a percentage of the shorter side (used when radius is not given)", 0.1, 50.0).default("8"),
                short("background", "Fill the corners with this color instead of transparency").len(1, 32).optional(),
                out(OUT_HELP),
            ],
            rounded_corners,
        )
        .examples(examples![
            example("32 pixel radius", r##"{"input":["{image}"],"radius":32,"output":"{out}/rounded.png"}"##).expect("width: 640"),
            example("Percent radius on white", r##"{"input":["{photo}"],"percent":12,"background":"white","output":"{out}/rounded.jpg"}"##).expect("format: jpeg"),
        ])
        .writes(),
        Tool::new(
            "circle-crop",
            Category::Image,
            "Cut a centered circle out of images, for avatars and profile pictures",
            params![
                super::INPUTS,
                int("size", "Output diameter in pixels (default: the shorter side)", 8, 10_000).optional(),
                int("border", "Ring thickness in pixels", 0, 500).default("0"),
                short("border_color", "Ring color").len(1, 32).default("white"),
                out(OUT_HELP),
            ],
            circle_crop,
        )
        .examples(examples![
            example("256 pixel avatar", r##"{"input":["{photo}"],"size":256,"output":"{out}/avatar.png"}"##).expect("width: 256"),
            example("Avatar with a ring", r##"{"input":["{image}"],"border":8,"border_color":"#6366f1","output":"{out}/ring.png"}"##).expect("width: 400"),
        ])
        .writes(),
    ]
}

pub fn filter_type(name: &str) -> FilterType {
    match name {
        "nearest" => FilterType::Nearest,
        "linear" => FilterType::Triangle,
        "cubic" => FilterType::CatmullRom,
        _ => FilterType::Lanczos3,
    }
}

fn image_resize(args: &Args) -> Result<Output> {
    let width = args.opt_int("width").map(|v| v as u32);
    let height = args.opt_int("height").map(|v| v as u32);
    let percent = args.opt_f64("percent");
    if percent.is_some() && (width.is_some() || height.is_some()) {
        return Err(invalid(
            "give either `percent` or `width`/`height`, not both",
        ));
    }
    if percent.is_none() && width.is_none() && height.is_none() {
        return Err(invalid("give `width`, `height` or `percent`"));
    }
    let fit = args.str("fit")?.to_owned();
    let filter = filter_type(args.str("filter")?);
    let background = color_arg(args, "background", "transparent")?;
    let no_enlarge = args.bool("no_enlarge");
    let needs_alpha = fit == "pad" && background.0[3] < 255;
    map_each(args, "resized", needs_alpha, |image, _| {
        let (w, h) = (image.width(), image.height());
        let (tw, th) = match (percent, width, height) {
            (Some(p), _, _) => (scale(w, p / 100.0), scale(h, p / 100.0)),
            (None, Some(tw), None) => (tw, scale(h, f64::from(tw) / f64::from(w))),
            (None, None, Some(th)) => (scale(w, f64::from(th) / f64::from(h)), th),
            (None, Some(tw), Some(th)) => (tw, th),
            (None, None, None) => (w, h),
        };
        let both = percent.is_none() && width.is_some() && height.is_some();
        if no_enlarge && tw >= w && th >= h && fit != "pad" {
            return Ok(image);
        }
        Ok(if !both || fit == "stretch" {
            if no_enlarge && (tw > w || th > h) {
                image
            } else {
                image.resize_exact(tw, th, filter)
            }
        } else if fit == "cover" {
            image.resize_to_fill(tw, th, filter)
        } else {
            let mut inner = image.resize(tw, th, filter);
            if no_enlarge && (inner.width() > w || inner.height() > h) {
                inner = image;
            }
            if fit == "pad" {
                let mut canvas = RgbaImage::from_pixel(tw, th, background);
                let x = i64::from(tw.saturating_sub(inner.width()) / 2);
                let y = i64::from(th.saturating_sub(inner.height()) / 2);
                imageops::overlay(&mut canvas, &inner.to_rgba8(), x, y);
                DynamicImage::ImageRgba8(canvas)
            } else {
                inner
            }
        })
    })
}

fn scale(value: u32, factor: f64) -> u32 {
    ((f64::from(value) * factor).round() as u32).clamp(1, 100_000)
}

fn parse_aspect(raw: &str) -> Result<(f64, f64)> {
    let bad = || invalid(format!("`aspect` must look like 16:9, got {raw}"));
    let (a, b) = raw.split_once([':', 'x', '/']).ok_or_else(bad)?;
    let a: f64 = a.trim().parse().map_err(|_| bad())?;
    let b: f64 = b.trim().parse().map_err(|_| bad())?;
    if a <= 0.0 || b <= 0.0 || !a.is_finite() || !b.is_finite() || a / b > 100.0 || b / a > 100.0 {
        return Err(bad());
    }
    Ok((a, b))
}

fn anchored(anchor: &str, outer: (u32, u32), inner: (u32, u32)) -> (u32, u32) {
    let free_x = outer.0.saturating_sub(inner.0);
    let free_y = outer.1.saturating_sub(inner.1);
    let x = if anchor.contains("left") {
        0
    } else if anchor.contains("right") {
        free_x
    } else {
        free_x / 2
    };
    let y = if anchor.starts_with("top") {
        0
    } else if anchor.starts_with("bottom") {
        free_y
    } else {
        free_y / 2
    };
    (x, y)
}

fn image_crop(args: &Args) -> Result<Output> {
    if args.bool("trim") {
        if ["x", "y", "width", "height", "aspect"]
            .iter()
            .any(|key| args.has(key))
        {
            return Err(invalid(
                "`trim` finds the crop by itself; leave out `x`, `y`, `width`, `height` and `aspect`",
            ));
        }
        return super::trim::trim_borders(args, args.f64("tolerance")? / 100.0);
    }
    let aspect = args.opt_str("aspect").map(parse_aspect).transpose()?;
    let rect = (
        args.opt_int("x").map(|v| v as u32),
        args.opt_int("y").map(|v| v as u32),
        args.opt_int("width").map(|v| v as u32),
        args.opt_int("height").map(|v| v as u32),
    );
    if aspect.is_some() && (rect.2.is_some() || rect.3.is_some()) {
        return Err(invalid(
            "give either `aspect` or `width`/`height`, not both",
        ));
    }
    if aspect.is_none() && (rect.2.is_none() || rect.3.is_none()) {
        return Err(invalid(
            "give `width` and `height`, or an `aspect` such as 16:9",
        ));
    }
    let anchor = args.str("anchor")?.to_owned();
    map_each(args, "cropped", false, |image, input| {
        let (w, h) = (image.width(), image.height());
        let (cw, ch) = match aspect {
            Some((a, b)) => {
                let target = a / b;
                if f64::from(w) / f64::from(h) > target {
                    ((f64::from(h) * target).round().max(1.0) as u32, h)
                } else {
                    (w, (f64::from(w) / target).round().max(1.0) as u32)
                }
            }
            None => (rect.2.unwrap_or(w), rect.3.unwrap_or(h)),
        };
        let (ax, ay) = anchored(&anchor, (w, h), (cw.min(w), ch.min(h)));
        let x = rect.0.unwrap_or(ax);
        let y = rect.1.unwrap_or(ay);
        if x >= w || y >= h {
            return Err(invalid(format!(
                "the crop starts at {x},{y}, outside {} which is {w}x{h}",
                input.display()
            )));
        }
        let cw = cw.min(w - x);
        let ch = ch.min(h - y);
        Ok(image.crop_imm(x, y, cw, ch))
    })
}

pub fn rotate_any(image: &RgbaImage, degrees: f64, background: Rgba<u8>) -> RgbaImage {
    let premultiplied = premultiply(image);
    let mut rotated = rotate_about_center_no_crop(
        &premultiplied,
        degrees.to_radians() as f32,
        Interpolation::Bicubic,
        Border::Constant(Rgba([0, 0, 0, 0])),
    );
    unpremultiply(&mut rotated);
    if background.0[3] > 0 {
        for pixel in rotated.pixels_mut() {
            *pixel = super::common::over(background, *pixel);
        }
    }
    rotated
}

fn image_rotate(args: &Args) -> Result<Output> {
    let angle = args.f64("angle")?.rem_euclid(360.0);
    let flip = args.str("flip")?.to_owned();
    if angle == 0.0 && flip == "none" {
        return Err(invalid("nothing to do: give an `angle` or a `flip`"));
    }
    let background = color_arg(args, "background", "transparent")?;
    let right_angle = (angle % 90.0).abs() < 1e-9;
    let needs_alpha = !right_angle && background.0[3] < 255;
    map_each(args, "rotated", needs_alpha, |image, _| {
        let rotated = if right_angle {
            match angle.round() as u32 {
                90 => image.rotate90(),
                180 => image.rotate180(),
                270 => image.rotate270(),
                _ => image,
            }
        } else {
            DynamicImage::ImageRgba8(rotate_any(&image.to_rgba8(), angle, background))
        };
        Ok(match flip.as_str() {
            "horizontal" => rotated.fliph(),
            "vertical" => rotated.flipv(),
            "both" => rotated.fliph().flipv(),
            _ => rotated,
        })
    })
}

fn image_split(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let rows = args.uint("rows")?;
    let columns = args.uint("columns")?;
    if rows * columns < 2 {
        return Err(invalid("ask for at least two tiles"));
    }
    let format = pick_format(&Args::default(), detect(&input)?, false)?;
    let image = load(&input)?;
    let (w, h) = (image.width(), image.height());
    if columns > w || rows > h {
        return Err(invalid(format!(
            "a {w}x{h} image cannot be split into {rows} rows and {columns} columns"
        )));
    }
    let folder = new_folder(args, &input, "tiles")?;
    let name = stem(&input);
    let mut paths = Vec::new();
    for row in 0..rows {
        for column in 0..columns {
            let x0 = column * w / columns;
            let x1 = (column + 1) * w / columns;
            let y0 = row * h / rows;
            let y1 = (row + 1) * h / rows;
            let tile = image.crop_imm(x0, y0, x1 - x0, y1 - y0);
            let path = folder_target(
                &folder,
                &name,
                &format!("{}-{}", row + 1, column + 1),
                format.ext(),
            );
            save(&tile, &path, format, Encoding::default())?;
            paths.push(path);
        }
    }
    let mut extra = json!({
        "folder": folder.display().to_string(),
        "rows": rows,
        "columns": columns,
        "tile_width": w / columns,
        "tile_height": h / rows,
    });
    super::animation::attach(
        &mut extra,
        super::animation::still_warnings([input.as_path()]),
    );
    Ok(Output::written(&paths, extra))
}

fn image_border(args: &Args) -> Result<Output> {
    let width = args.uint("width")?;
    let color = color_arg(args, "color", "white")?;
    let radius = args.uint("radius")? as f32;
    let needs_alpha = color.0[3] < 255 || radius > 0.0;
    map_each(args, "border", needs_alpha, |image, _| {
        let inner = image.to_rgba8();
        let (w, h) = (inner.width() + width * 2, inner.height() + width * 2);
        let mut canvas = RgbaImage::from_pixel(w, h, color);
        imageops::replace(&mut canvas, &inner, i64::from(width), i64::from(width));
        if radius > 0.0 {
            round_corners(&mut canvas, radius);
        }
        Ok(DynamicImage::ImageRgba8(canvas))
    })
}

fn rounded_corners(args: &Args) -> Result<Output> {
    let fixed = args.opt_int("radius").map(|v| v as f32);
    let percent = args.f64("percent")? as f32;
    let background = args
        .opt_str("background")
        .map(super::common::parse_color)
        .transpose()?;
    let needs_alpha = background.is_none_or(|color| color.0[3] < 255);
    map_each(args, "rounded", needs_alpha, |image, _| {
        let mut rgba = image.to_rgba8();
        let radius =
            fixed.unwrap_or_else(|| rgba.width().min(rgba.height()) as f32 * percent / 100.0);
        round_corners(&mut rgba, radius);
        if let Some(color) = background {
            for pixel in rgba.pixels_mut() {
                *pixel = super::common::over(color, *pixel);
            }
        }
        Ok(DynamicImage::ImageRgba8(rgba))
    })
}

fn circle_crop(args: &Args) -> Result<Output> {
    let size = args.opt_int("size").map(|v| v as u32);
    let ring = args.uint("border")? as f32;
    let ring_color = color_arg(args, "border_color", "white")?;
    map_each(args, "circle", true, |image, _| {
        let side = image.width().min(image.height());
        let x = (image.width() - side) / 2;
        let y = (image.height() - side) / 2;
        let square = image.crop_imm(x, y, side, side);
        let diameter = size.unwrap_or(side);
        let mut rgba = if diameter == side {
            square.to_rgba8()
        } else {
            square
                .resize_exact(diameter, diameter, FilterType::Lanczos3)
                .to_rgba8()
        };
        let d = diameter as f32;
        let radius = d / 2.0;
        for (px, py, pixel) in rgba.enumerate_pixels_mut() {
            let cx = px as f32 + 0.5;
            let cy = py as f32 + 0.5;
            let coverage = rounded_alpha(cx, cy, d, d, radius);
            if ring > 0.0 {
                let distance = (cx - radius).hypot(cy - radius);
                let inner_edge = radius - ring;
                let ring_amount = (distance - inner_edge + 0.5).clamp(0.0, 1.0);
                *pixel = super::common::blend(*pixel, ring_color, ring_amount);
            }
            pixel.0[3] = to_u8(f32::from(pixel.0[3]) * coverage);
        }
        Ok(DynamicImage::ImageRgba8(rgba))
    })
}
