use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::Result;
use image::RgbaImage;
use image::imageops::FilterType;
use serde_json::{Value, json};

use super::render::{self, Face, Metrics, RASTER, Rgba, esc, invalid, num};
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, file, files, flag, float, int, out};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "color-extractor",
            Category::Design,
            "Find the dominant colors of an image with k-means, as hex codes with shares, and optionally a swatch PNG",
            params![
                file("input", "Image to sample").pos(),
                int("count", "How many colors to find", 1, 16).default("6"),
                flag("swatch", "Also write a swatch image"),
                out("Swatch image file (implies swatch)"),
            ],
            color_extractor,
        )
        .examples(examples![
            example("Four dominant colors", r##"{"input":"{image}","count":4}"##).expect("%"),
            example("Palette with a swatch image", r##"{"input":"{alpha}","count":2,"output":"{out}/swatch.png"}"##).expect("Wrote"),
        ])
        .writes()
        .aliases(aliases![
            alias("image-palette", "Extract a color palette from an image"),
            alias("palette-from-image", "Extract a color palette from an image"),
        ]),
        Tool::new(
            "color-blindness-simulator",
            Category::Design,
            "Show how an image looks with protanopia, deuteranopia, tritanopia or achromatopsia (Machado 2009 model)",
            params![
                files("input", "Images to simulate").len(1, 100).pos(),
                choice("type", "Vision deficiency, or all four", &["all", "protanopia", "deuteranopia", "tritanopia", "achromatopsia"]).default("all"),
                float("severity", "Strength of the deficiency, 0 none to 1 full", 0.0, 1.0).default("1"),
                choice("format", "Image format (default: same as the input when possible, else png)", RASTER).optional(),
                out("Output file, or a folder when several images are written"),
            ],
            color_blindness,
        )
        .examples(examples![
            example("Deuteranopia", r##"{"input":["{image}"],"type":"deuteranopia","output":"{out}/deut.png"}"##).expect("deuteranopia"),
            example("All four types into a folder", r##"{"input":["{photo}"],"output":"{out}/cvd"}"##).expect("Wrote 4 files"),
        ])
        .writes()
        .aliases(aliases![
            alias("image-color-blindness", "Simulate color blindness on an image"),
            alias("colorblind-simulator", "Simulate color blindness on an image"),
        ]),
    ]
}

#[derive(Debug, Clone)]
pub struct Cluster {
    pub color: Rgba,
    pub share: f64,
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

pub fn kmeans(image: &RgbaImage, count: usize) -> Vec<Cluster> {
    let (width, height) = image.dimensions();
    let sample = if width * height > 160 * 160 {
        let factor = (f64::from(160 * 160) / f64::from(width * height)).sqrt();
        image::imageops::resize(
            image,
            ((f64::from(width) * factor).round() as u32).max(1),
            ((f64::from(height) * factor).round() as u32).max(1),
            FilterType::Nearest,
        )
    } else {
        image.clone()
    };
    let points: Vec<[f64; 3]> = sample
        .pixels()
        .filter(|pixel| pixel.0[3] >= 128)
        .map(|pixel| {
            [
                f64::from(pixel.0[0]),
                f64::from(pixel.0[1]),
                f64::from(pixel.0[2]),
            ]
        })
        .collect();
    if points.is_empty() {
        return Vec::new();
    }
    let total = points.len() as f64;
    let mean = points.iter().fold([0.0; 3], |acc, p| {
        [acc[0] + p[0], acc[1] + p[1], acc[2] + p[2]]
    });
    let mean = [mean[0] / total, mean[1] / total, mean[2] / total];
    let mut centers: Vec<[f64; 3]> = Vec::new();
    let first = points
        .iter()
        .min_by(|a, b| distance(**a, mean).total_cmp(&distance(**b, mean)))
        .copied()
        .unwrap_or(mean);
    centers.push(first);
    while centers.len() < count {
        let farthest = points
            .iter()
            .map(|point| {
                let nearest = centers
                    .iter()
                    .map(|center| distance(*point, *center))
                    .fold(f64::MAX, f64::min);
                (nearest, *point)
            })
            .max_by(|a, b| a.0.total_cmp(&b.0));
        match farthest {
            Some((gap, point)) if gap > 1.0 => centers.push(point),
            _ => break,
        }
    }
    let mut assignment = vec![0usize; points.len()];
    for _ in 0..24 {
        let mut changed = false;
        for (index, point) in points.iter().enumerate() {
            let nearest = centers
                .iter()
                .enumerate()
                .min_by(|a, b| distance(*point, *a.1).total_cmp(&distance(*point, *b.1)))
                .map_or(0, |(position, _)| position);
            if assignment[index] != nearest {
                assignment[index] = nearest;
                changed = true;
            }
        }
        let mut sums = vec![[0.0f64; 4]; centers.len()];
        for (point, cluster) in points.iter().zip(&assignment) {
            let sum = &mut sums[*cluster];
            sum[0] += point[0];
            sum[1] += point[1];
            sum[2] += point[2];
            sum[3] += 1.0;
        }
        for (center, sum) in centers.iter_mut().zip(&sums) {
            if sum[3] > 0.0 {
                *center = [sum[0] / sum[3], sum[1] / sum[3], sum[2] / sum[3]];
            }
        }
        if !changed {
            break;
        }
    }
    let mut sizes = vec![0usize; centers.len()];
    for cluster in &assignment {
        sizes[*cluster] += 1;
    }
    let mut clusters: Vec<Cluster> = centers
        .iter()
        .zip(&sizes)
        .filter(|(_, size)| **size > 0)
        .map(|(center, size)| Cluster {
            color: Rgba::rgb(
                center[0].round() as u8,
                center[1].round() as u8,
                center[2].round() as u8,
            ),
            share: *size as f64 / total,
        })
        .collect();
    clusters.sort_by(|a, b| b.share.total_cmp(&a.share));
    clusters
}

fn swatch_svg(clusters: &[Cluster]) -> Result<(String, u32, u32)> {
    let cell = 200.0;
    let width = (cell * clusters.len() as f64) as u32;
    let height = 260;
    let mono = Metrics::new(Face::Mono)?;
    let mut svg = render::svg_open(width, height);
    let _ = write!(
        svg,
        "<rect width=\"{width}\" height=\"{height}\" fill=\"#ffffff\"/>"
    );
    for (index, cluster) in clusters.iter().enumerate() {
        let x = index as f64 * cell;
        let label = cluster.color.hex();
        let size = 22.0_f64.min(cell * 0.8 / (mono.width(&label, 1.0)));
        let _ = write!(
            svg,
            "<rect x=\"{}\" width=\"{}\" height=\"200\" fill=\"{}\"/><text x=\"{}\" y=\"236\" text-anchor=\"middle\" {} fill=\"#111827\">{}</text>",
            num(x),
            num(cell),
            cluster.color.hex(),
            num(x + cell / 2.0),
            Face::Mono.attrs(size),
            esc(&label)
        );
    }
    svg.push_str("</svg>");
    Ok((svg, width.max(1), height))
}

fn color_extractor(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let image = render::load_rgba(&input)?;
    let clusters = kmeans(&image, args.usize("count")?);
    if clusters.is_empty() {
        return Err(anyhow::anyhow!("the image has no opaque pixels to sample"));
    }
    let colors: Vec<Value> = clusters
        .iter()
        .map(|cluster| {
            json!({
                "hex": cluster.color.hex(),
                "rgb": [cluster.color.r, cluster.color.g, cluster.color.b],
                "share": (cluster.share * 1000.0).round() / 1000.0,
            })
        })
        .collect();
    let hexes: Vec<String> = clusters.iter().map(|cluster| cluster.color.hex()).collect();
    let mut lines: Vec<String> = clusters
        .iter()
        .map(|cluster| format!("{} {:>5.1}%", cluster.color.hex(), cluster.share * 100.0))
        .collect();
    let data = json!({ "count": clusters.len(), "hex": hexes, "colors": colors });
    if args.bool("swatch") || args.has("output") {
        let (svg, width, height) = swatch_svg(&clusters)?;
        let path = output::target(args, Some(&input), "image", "palette", "png");
        render::save_graphic(&path, &svg, width, height, "png")?;
        let mut result = Output::written(&[path], data);
        lines.push(result.text.lines().next().unwrap_or_default().to_owned());
        result.text = lines.join("\n");
        return Ok(result);
    }
    Ok(Output::with(lines.join("\n"), data))
}

const PROTANOPIA: [[f64; 3]; 3] = [
    [0.152286, 1.052583, -0.204868],
    [0.114503, 0.786281, 0.099216],
    [-0.003882, -0.048116, 1.051998],
];
const DEUTERANOPIA: [[f64; 3]; 3] = [
    [0.367322, 0.860646, -0.227968],
    [0.280085, 0.672501, 0.047413],
    [-0.011820, 0.042940, 0.968881],
];
const TRITANOPIA: [[f64; 3]; 3] = [
    [1.255528, -0.076749, -0.178779],
    [-0.078411, 0.930809, 0.147602],
    [0.004733, 0.691367, 0.303900],
];
const ACHROMATOPSIA: [[f64; 3]; 3] = [
    [0.2126, 0.7152, 0.0722],
    [0.2126, 0.7152, 0.0722],
    [0.2126, 0.7152, 0.0722],
];

pub fn matrix(kind: &str, severity: f64) -> [[f64; 3]; 3] {
    let full = match kind {
        "protanopia" => PROTANOPIA,
        "deuteranopia" => DEUTERANOPIA,
        "tritanopia" => TRITANOPIA,
        _ => ACHROMATOPSIA,
    };
    let mut out = [[0.0; 3]; 3];
    for (row, values) in out.iter_mut().enumerate() {
        for (column, value) in values.iter_mut().enumerate() {
            let identity = if row == column { 1.0 } else { 0.0 };
            *value = identity + (full[row][column] - identity) * severity;
        }
    }
    out
}

fn to_linear(value: u8) -> f64 {
    let c = f64::from(value) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub fn simulate(image: &RgbaImage, matrix: &[[f64; 3]; 3]) -> RgbaImage {
    let linear: Vec<f64> = (0..=255u8).map(to_linear).collect();
    let encode: Vec<u8> = (0..4096)
        .map(|index| {
            let c = f64::from(index) / 4095.0;
            let srgb = if c <= 0.0031308 {
                c * 12.92
            } else {
                1.055 * c.powf(1.0 / 2.4) - 0.055
            };
            (srgb * 255.0).round().clamp(0.0, 255.0) as u8
        })
        .collect();
    let to_srgb = |value: f64| encode[(value.clamp(0.0, 1.0) * 4095.0).round() as usize];
    let mut out = image.clone();
    for pixel in out.pixels_mut() {
        let [r, g, b, a] = pixel.0;
        let rgb = [linear[r as usize], linear[g as usize], linear[b as usize]];
        let mix = |row: &[f64; 3]| row[0] * rgb[0] + row[1] * rgb[1] + row[2] * rgb[2];
        pixel.0 = [
            to_srgb(mix(&matrix[0])),
            to_srgb(mix(&matrix[1])),
            to_srgb(mix(&matrix[2])),
            a,
        ];
    }
    out
}

fn color_blindness(args: &Args) -> Result<Output> {
    let inputs = args.paths("input");
    let chosen = args.str("type")?;
    let kinds: Vec<&str> = if chosen == "all" {
        vec!["protanopia", "deuteranopia", "tritanopia", "achromatopsia"]
    } else {
        vec![chosen]
    };
    let severity = args.f64("severity")?;
    let many = inputs.len() * kinds.len() > 1;
    let folder = args.opt_path("output").filter(|_| many);
    if let Some(dir) = &folder {
        if dir.exists() && !dir.is_dir() {
            return Err(invalid(format!(
                "`output`: {} must be a folder when several images are written",
                dir.display()
            )));
        }
    }
    let mut taken = std::collections::HashSet::new();
    let mut jobs = Vec::with_capacity(inputs.len());
    for input in &inputs {
        let ext = args
            .opt_str("format")
            .map_or_else(|| default_ext(input), str::to_owned);
        let mut paths = Vec::with_capacity(kinds.len());
        for kind in &kinds {
            let mut path = if let Some(dir) = &folder {
                let stem = input
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
                    .unwrap_or_default();
                dir.join(format!("{stem}-{kind}.{ext}"))
            } else {
                output::target(args, Some(input), "image", kind, &ext)
            };
            if (folder.is_some() && path.exists()) || taken.contains(&path) {
                let stem = path
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
                if let Some(free) = (2..10_000)
                    .map(|index| parent.join(format!("{stem}-{index}.{ext}")))
                    .find(|candidate| !candidate.exists() && !taken.contains(candidate))
                {
                    path = free;
                }
            }
            taken.insert(path.clone());
            paths.push((*kind, path));
        }
        jobs.push((input, ext, paths));
    }
    crate::tools::image::parallel(&jobs, |(input, ext, paths)| {
        let image = render::load_rgba(input)?;
        for (kind, path) in paths {
            let result = simulate(&image, &matrix(kind, severity));
            let encoding = if matches!(ext.as_str(), "png" | "jpg" | "webp") {
                ext.as_str()
            } else {
                "png"
            };
            output::write(path, &render::encode(&result, encoding, 92)?)?;
        }
        Ok(())
    })?;
    let written: Vec<PathBuf> = jobs
        .iter()
        .flat_map(|(_, _, paths)| paths.iter().map(|(_, path)| path.clone()))
        .collect();
    Ok(Output::written(
        &written,
        json!({ "types": kinds, "severity": severity }),
    ))
}

fn default_ext(input: &Path) -> String {
    match render::image_format(input) {
        Some(image::ImageFormat::Jpeg) => "jpg".to_owned(),
        Some(image::ImageFormat::WebP) => "webp".to_owned(),
        _ => "png".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Map;

    use super::*;
    use crate::spec::validate;

    fn run(name: &str, args: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn transparent_images_fail_and_garbage_is_unsupported() {
        let dir = tempfile::tempdir().unwrap();
        let clear = dir.path().join("clear.png");
        RgbaImage::new(8, 8).save(&clear).unwrap();
        let error = run(
            "color-extractor",
            json!({ "input": clear.to_string_lossy() }),
        )
        .unwrap_err();
        assert_eq!(
            crate::spec::ErrorKind::of(&error),
            crate::spec::ErrorKind::Failed
        );
        let junk = dir.path().join("junk.png");
        std::fs::write(&junk, b"not an image").unwrap();
        let error = run(
            "color-extractor",
            json!({ "input": junk.to_string_lossy() }),
        )
        .unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Unsupported>().is_some());
    }

    #[test]
    fn two_color_palette() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("two.png");
        RgbaImage::from_fn(100, 100, |x, _| {
            if x < 70 {
                image::Rgba([255, 0, 0, 255])
            } else {
                image::Rgba([0, 0, 255, 255])
            }
        })
        .save(&input)
        .unwrap();
        let output = run(
            "color-extractor",
            json!({ "input": input.to_string_lossy() }),
        )
        .unwrap();
        assert_eq!(output.data["hex"], json!(["#ff0000", "#0000ff"]));
        assert_eq!(output.data["colors"][0]["share"], 0.7);
        let output = run(
            "color-extractor",
            json!({ "input": input.to_string_lossy(), "swatch": true }),
        )
        .unwrap();
        let swatch = image::open(&output.files[0]).unwrap().to_rgba8();
        assert_eq!(swatch.dimensions(), (400, 260));
        assert_eq!(swatch.get_pixel(100, 100).0, [255, 0, 0, 255]);
        assert_eq!(swatch.get_pixel(300, 100).0, [0, 0, 255, 255]);
    }

    #[test]
    fn simulates_deficiencies() {
        let image = RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255]));
        let gray = simulate(&image, &matrix("achromatopsia", 1.0));
        let [r, g, b, _] = gray.get_pixel(0, 0).0;
        assert!(r == g && g == b && r > 100 && r < 140);
        let same = simulate(&image, &matrix("protanopia", 0.0));
        assert_eq!(same.get_pixel(0, 0).0, [255, 0, 0, 255]);
        let protan = simulate(&image, &matrix("protanopia", 1.0))
            .get_pixel(0, 0)
            .0;
        assert!(protan[0] < 160 && protan[1] > 60, "{protan:?}");
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("red.jpg");
        image::DynamicImage::ImageRgba8(RgbaImage::from_pixel(
            8,
            8,
            image::Rgba([200, 30, 30, 255]),
        ))
        .to_rgb8()
        .save(&input)
        .unwrap();
        let output = run(
            "color-blindness-simulator",
            json!({ "input": [input.to_string_lossy()] }),
        )
        .unwrap();
        assert_eq!(output.files.len(), 4);
        assert!(output.files[0].ends_with("red-protanopia.jpg"));
    }
}
