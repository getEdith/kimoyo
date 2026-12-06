use std::collections::HashSet;
use std::fmt::Write as _;

use anyhow::Result;
use image::RgbaImage;
use image::imageops::FilterType;
use serde_json::json;
use visioncortex::color_clusters::{HIERARCHICAL_MAX, KeyingAction, Runner, RunnerConfig};
use visioncortex::{Color, ColorImage, CompoundPath, PathSimplifyMode, PointF64};

use super::common::{invalid, load_rgba, luma};
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, int, out};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "image-to-svg",
            Category::Image,
            "Trace a bitmap into a scalable SVG: color layers for logos, icons and illustrations, or black and white for scans and line art",
            params![
                super::INPUT,
                choice("mode", "color traces every color region; binary traces dark shapes only", &["color", "binary"]).default("color"),
                int("colors", "Color precision: higher keeps more distinct colors (color mode)", 1, 8).default("6"),
                int("gradient_step", "Color difference between stacked layers; higher means fewer layers (color mode)", 0, 255).default("16"),
                int("speckle", "Drop blobs smaller than this many pixels across", 0, 128).default("4"),
                choice("curves", "spline fits smooth curves, polygon straight lines, pixel keeps the staircase", &["spline", "polygon", "pixel"]).default("spline"),
                int("corner_threshold", "Angles sharper than this many degrees stay corners (spline mode)", 0, 180).default("60"),
                int("threshold", "Brightness below which a pixel counts as ink (binary mode)", 1, 254).default("128"),
                int("max_size", "Downscale larger images to this many pixels on the longest side first", 16, 8_000).default("2000"),
                out("Output SVG file"),
            ],
            image_to_svg,
        )
        .writes()
        .examples(examples![
            example("Trace a logo in color", r##"{"input":"{alpha}","output":"{out}/logo.svg"}"##).expect("width: 256"),
            example("Black and white line art", r##"{"input":"{scan}","mode":"binary","output":"{out}/signature.svg"}"##).expect("mode: binary"),
            example("Flat posterized shapes with straight edges", r##"{"input":"{image}","colors":4,"gradient_step":48,"speckle":8,"curves":"polygon","output":"{out}/poster.svg"}"##).expect("curves: polygon"),
        ])
        .aliases(aliases![
            alias("vectorize-image", "Convert a PNG or JPEG into an SVG vector"),
            alias("png-to-svg", "Trace a PNG into an SVG"),
            alias("jpg-to-svg", "Trace a JPEG into an SVG"),
            alias("image-tracer", "Trace bitmaps into vector paths"),
        ]),
    ]
}

fn unused_color(image: &ColorImage) -> Color {
    let used: HashSet<[u8; 3]> = image
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| [pixel[0], pixel[1], pixel[2]])
        .collect();
    let mut candidate = 0x00ff_00ffu32;
    loop {
        let [_, r, g, b] = candidate.to_be_bytes();
        if !used.contains(&[r, g, b]) && [r, g, b] != [0, 0, 0] {
            return Color::new(r, g, b);
        }
        candidate = candidate.wrapping_add(0x0001_0307) & 0x00ff_ffff;
    }
}

struct Traced {
    svg: String,
    paths: usize,
    colors: usize,
}

struct Settings {
    curves: PathSimplifyMode,
    corner: f64,
    speckle: usize,
}

fn push_path(path: &CompoundPath, fill: &str, body: &mut String) -> bool {
    let (data, offset) = path.to_svg_string(true, PointF64::default(), Some(2));
    if data.trim().is_empty() {
        return false;
    }
    let _ = writeln!(
        body,
        "<path d=\"{data}\" fill=\"{fill}\" transform=\"translate({},{})\"/>",
        offset.x, offset.y
    );
    true
}

const LENGTH_THRESHOLD: f64 = 4.0;
const MAX_ITERATIONS: usize = 10;
const SPLICE_THRESHOLD: f64 = std::f64::consts::FRAC_PI_4;

fn trace_color(
    rgba: &RgbaImage,
    precision: i32,
    step: i32,
    settings: &Settings,
) -> (String, usize, usize) {
    let (width, height) = (rgba.width() as usize, rgba.height() as usize);
    let mut image = ColorImage {
        pixels: rgba.as_raw().clone(),
        width,
        height,
    };
    let transparent = rgba.pixels().filter(|pixel| pixel.0[3] < 128).count();
    let key = if transparent > 0 {
        let key = unused_color(&image);
        for pixel in image.pixels.as_chunks_mut::<4>().0 {
            if pixel[3] < 128 {
                pixel.copy_from_slice(&[key.r, key.g, key.b, 255]);
            } else {
                pixel[3] = 255;
            }
        }
        key
    } else {
        Color::default()
    };
    let runner = Runner::new(
        RunnerConfig {
            diagonal: step == 0,
            hierarchical: HIERARCHICAL_MAX,
            batch_size: 25_600,
            good_min_area: settings.speckle,
            good_max_area: width * height,
            is_same_color_a: 8 - precision,
            is_same_color_b: 1,
            deepen_diff: step,
            hollow_neighbours: 1,
            key_color: key,
            keying_action: KeyingAction::Discard,
        },
        image,
    );
    let clusters = runner.run();
    let view = clusters.view();
    let mut body = String::new();
    let mut paths = 0;
    let mut fills = HashSet::new();
    for &index in view.clusters_output.iter().rev() {
        let cluster = view.get_cluster(index);
        let compound = cluster.to_compound_path(
            &view,
            false,
            settings.curves,
            settings.corner,
            LENGTH_THRESHOLD,
            MAX_ITERATIONS,
            SPLICE_THRESHOLD,
        );
        let fill = cluster.residue_color().to_hex_string();
        if push_path(&compound, &fill, &mut body) {
            paths += 1;
            fills.insert(fill);
        }
    }
    (body, paths, fills.len())
}

fn trace_binary(rgba: &RgbaImage, threshold: f32, settings: &Settings) -> (String, usize) {
    let (width, height) = (rgba.width() as usize, rgba.height() as usize);
    let image = ColorImage {
        pixels: rgba.as_raw().clone(),
        width,
        height,
    };
    let binary = image.to_binary_image(|color| {
        color.a >= 128 && luma(image::Rgba([color.r, color.g, color.b, color.a])) < threshold
    });
    let clusters = binary.to_clusters(false);
    let mut body = String::new();
    let mut paths = 0;
    for index in 0..clusters.len() {
        let cluster = clusters.get_cluster(index);
        if cluster.size() < settings.speckle.max(1) {
            continue;
        }
        let compound = cluster.to_compound_path(
            settings.curves,
            settings.corner,
            LENGTH_THRESHOLD,
            MAX_ITERATIONS,
            SPLICE_THRESHOLD,
        );
        if push_path(&compound, "#000000", &mut body) {
            paths += 1;
        }
    }
    (body, paths)
}

fn trace(rgba: &RgbaImage, args: &Args) -> Result<Traced> {
    let speckle = args.usize("speckle")?;
    let settings = Settings {
        curves: match args.str("curves")? {
            "polygon" => PathSimplifyMode::Polygon,
            "pixel" => PathSimplifyMode::None,
            _ => PathSimplifyMode::Spline,
        },
        corner: f64::from(args.uint("corner_threshold")?).to_radians(),
        speckle: speckle * speckle,
    };
    let (width, height) = rgba.dimensions();
    let (body, paths, colors) = if args.str("mode")? == "binary" {
        let threshold = args.uint("threshold")? as f32;
        let (body, paths) = trace_binary(rgba, threshold, &settings);
        (body, paths, usize::from(paths > 0))
    } else {
        trace_color(
            rgba,
            args.int("colors")? as i32,
            args.int("gradient_step")? as i32,
            &settings,
        )
    };
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">\n{body}</svg>\n"
    );
    Ok(Traced { svg, paths, colors })
}

fn image_to_svg(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mut rgba = load_rgba(&input)?;
    let limit = args.uint("max_size")?;
    let (original_width, original_height) = rgba.dimensions();
    if original_width.max(original_height) > limit {
        let scale = f64::from(limit) / f64::from(original_width.max(original_height));
        let width = ((f64::from(original_width) * scale).round() as u32).max(1);
        let height = ((f64::from(original_height) * scale).round() as u32).max(1);
        rgba = image::imageops::resize(&rgba, width, height, FilterType::Triangle);
    }
    let traced = trace(&rgba, args)?;
    if traced.paths == 0 {
        return Err(invalid(format!(
            "nothing to trace in {}: it is empty or a single flat color{}",
            input.display(),
            if args.str("mode")? == "binary" {
                "; try another `threshold`"
            } else {
                ""
            }
        )));
    }
    let target = output::target(args, Some(&input), "image", "", "svg");
    output::write(&target, traced.svg.as_bytes())?;
    let mut extra = json!({
        "width": rgba.width(),
        "height": rgba.height(),
        "paths": traced.paths,
        "colors": traced.colors,
        "mode": args.str("mode")?,
        "curves": args.str("curves")?,
    });
    super::animation::attach(
        &mut extra,
        super::animation::still_warnings([input.as_path()]),
    );
    Ok(Output::written(&[target], extra))
}
