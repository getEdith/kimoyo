use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::imageops::FilterType;
use image::{DynamicImage, ExtendedColorType, ImageEncoder as _, RgbaImage};
use serde_json::{Value, json};

use super::animation;
use super::common::{
    Encoding, Format, OUT_HELP, color_arg, detect, encode, flatten_rgb, invalid, load, parallel,
    requested_format, resize_to_fit, single_target,
};
use super::meta::strip_gif;
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, files, flag, int, list, out, short};
use crate::{aliases, examples, params};

const FORMATS: &[&str] = &[
    "png", "jpeg", "webp", "heic", "avif", "gif", "bmp", "tiff", "ico", "icns", "qoi", "tga",
    "pnm", "hdr", "farbfeld", "jp2", "psd",
];
const ICO_SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "image-convert",
            Category::Image,
            "Convert images between PNG, JPEG, WebP (lossless), HEIC, AVIF, GIF, BMP, TIFF, ICO, ICNS, QOI, TGA, PNM, HDR and farbfeld, plus JPEG 2000 and PSD on macOS (JPEG XL, PSD, JPEG 2000, OpenEXR and DDS are read everywhere; camera RAW such as DNG, CR2, NEF and ARW on macOS), optionally shrinking them; animated GIF, WebP and PNG stay animated when written as GIF or PNG",
            params![
                files("input", "Images to convert").pos(),
                choice("format", "Target format", FORMATS),
                int("quality", "Quality for JPEG and JPEG 2000 (default 90), HEIC and AVIF (default 80)", 1, 100).optional(),
                short("background", "Color behind transparent areas in JPEG outputs (default white); BMP outputs keep their transparency unless you choose a color").len(1, 32).optional(),
                int("max_width", "Shrink wider images to this width, keeping the aspect ratio", 1, 20_000).optional(),
                int("max_height", "Shrink taller images to this height, keeping the aspect ratio", 1, 20_000).optional(),
                super::KEEP_METADATA,
                int("dpi", "Print resolution to store in PNG, JPEG and TIFF outputs, in dots per inch; the pixels stay the same", 1, 10_000).optional(),
                flag("still", "Write only the first frame of an animation"),
                flag("every_size", "Write every ICNS size from 16 to 1024 pixels, enlarging a source that is smaller"),
                out(OUT_HELP),
            ],
            image_convert,
        )
        .examples(examples![
            example("PNG to lossless WebP", r##"{"input":["{image}"],"format":"webp","output":"{out}/photo.webp"}"##).expect("webp: lossless"),
            example("Batch to JPEG, at most 400 pixels wide", r##"{"input":["{image}","{alpha}"],"format":"jpeg","max_width":400,"output":"{out}"}"##).expect("400x250"),
            example("JPEG to Targa", r##"{"input":["{photo}"],"format":"tga","output":"{out}/photo.tga"}"##).expect("format: tga"),
            example("PNG to HEIC, keeping transparency", r##"{"input":["{alpha}"],"format":"heic","output":"{out}/alpha.heic"}"##).expect("format: heic"),
            example("AVIF to JPEG", r##"{"input":["{avif}"],"format":"jpeg","output":"{out}/avif.jpg"}"##).expect("width: 64"),
            example("JPEG to PNG keeping camera data", r##"{"input":["{photo}"],"format":"png","keep_metadata":true,"output":"{out}/kept.png"}"##).expect("format: png"),
        ])
        .writes()
        .aliases(aliases![
            alias("batch-convert", "Convert many images to one format at once"),
            alias("batch-images", "Convert and shrink a batch of images in one go"),
            alias("jpg-to-png", "Convert JPEG photos to PNG").preset(&[("format", "png")]),
            alias("png-to-jpg", "Convert PNG images to JPEG, filling transparency with white").preset(&[("format", "jpeg")]),
            alias("jpg-to-webp", "Convert JPEG photos to lossless WebP").preset(&[("format", "webp")]),
            alias("png-to-webp", "Convert PNG images to lossless WebP").preset(&[("format", "webp")]),
            alias("webp-to-jpg", "Convert WebP images to JPEG").preset(&[("format", "jpeg")]),
            alias("webp-to-png", "Convert WebP images to PNG").preset(&[("format", "png")]),
            alias("bmp-to-png", "Convert BMP bitmaps to PNG").preset(&[("format", "png")]),
            alias("gif-to-png", "Convert a GIF to PNG; an animated GIF becomes an animated PNG").preset(&[("format", "png")]),
            alias("tiff-to-png", "Convert TIFF images to PNG").preset(&[("format", "png")]),
            alias("tga-to-png", "Convert Targa (TGA) images to PNG").preset(&[("format", "png")]),
            alias("png-to-tga", "Convert PNG images to Targa (TGA)").preset(&[("format", "tga")]),
            alias("ppm-to-png", "Convert PPM, PGM, PBM and PAM images to PNG").preset(&[("format", "png")]),
            alias("dds-to-png", "Convert DirectDraw Surface (DDS) textures to PNG").preset(&[("format", "png")]),
            alias("hdr-to-png", "Convert Radiance HDR images to PNG").preset(&[("format", "png")]),
            alias("qoi-to-png", "Convert QOI images to PNG").preset(&[("format", "png")]),
            alias("avif-to-jpg", "Convert AVIF images to JPEG").preset(&[("format", "jpeg")]),
            alias("avif-to-png", "Convert AVIF images to PNG, keeping transparency").preset(&[("format", "png")]),
            alias("png-to-qoi", "Convert PNG images to QOI").preset(&[("format", "qoi")]),
            alias("heic-to-jpg", "Convert iPhone HEIC/HEIF photos to JPEG").preset(&[("format", "jpeg")]),
            alias("heic-to-png", "Convert iPhone HEIC/HEIF photos to PNG, keeping transparency").preset(&[("format", "png")]),
            alias("heic-to-webp", "Convert iPhone HEIC/HEIF photos to lossless WebP").preset(&[("format", "webp")]),
            alias("jpg-to-heic", "Convert JPEG photos to HEIC, the iPhone and Mac photo format").preset(&[("format", "heic")]),
            alias("png-to-heic", "Convert PNG images to HEIC, keeping transparency").preset(&[("format", "heic")]),
            alias("jpg-to-avif", "Convert JPEG photos to AVIF").preset(&[("format", "avif")]),
            alias("png-to-avif", "Convert PNG images to AVIF, keeping transparency").preset(&[("format", "avif")]),
            alias("webp-to-avif", "Convert WebP images to AVIF").preset(&[("format", "avif")]),
            alias("heic-to-avif", "Convert HEIC photos to AVIF").preset(&[("format", "avif")]),
            alias("avif-to-heic", "Convert AVIF images to HEIC").preset(&[("format", "heic")]),
            alias("psd-to-png", "Convert Photoshop PSD files (the flattened image) to PNG").preset(&[("format", "png")]),
            alias("jp2-to-png", "Convert JPEG 2000 images to PNG").preset(&[("format", "png")]),
            alias("exr-to-png", "Convert OpenEXR images to 16-bit sRGB PNG").preset(&[("format", "png")]),
            alias("icns-to-png", "Convert the largest icon in a macOS ICNS file to PNG").preset(&[("format", "png")]),
            alias("jxl-to-png", "Convert JPEG XL images to PNG, keeping transparency").preset(&[("format", "png")]),
            alias("jxl-to-jpg", "Convert JPEG XL images to JPEG").preset(&[("format", "jpeg")]),
            alias("image-to-icns", "Make a macOS .icns app icon with every size from 16 to 1024 pixels").preset(&[("format", "icns")]),
            alias("png-to-icns", "Convert a PNG to a macOS .icns icon").preset(&[("format", "icns")]),
        ]),
        Tool::new(
            "image-compress",
            Category::Image,
            "Shrink image files: re-encode JPEG, HEIC or AVIF at a chosen quality, recompress PNG losslessly or reduce it to a palette, optionally downscale",
            params![
                files("input", "Images to compress").pos(),
                int("quality", "JPEG, HEIC, AVIF and JPEG 2000 quality; lower means smaller files", 1, 100).default("80"),
                int("colors", "Reduce PNG output to this many colors (lossy, much smaller)", 2, 256).optional(),
                choice("format", "Output format; keep leaves each file in its own format", &["keep", "jpeg", "png", "webp", "heic", "avif"]).default("keep"),
                int("max_width", "Shrink wider images to this width", 1, 20_000).optional(),
                int("max_height", "Shrink taller images to this height", 1, 20_000).optional(),
                super::KEEP_METADATA,
                flag("allow_larger", "Write the re-encoded file even when it is larger than the original"),
                out(OUT_HELP),
            ],
            image_compress,
        )
        .examples(examples![
            example("Recompress a JPEG at quality 70", r##"{"input":["{photo}"],"quality":70,"output":"{out}/photo-small.jpg"}"##).expect("percent_saved"),
            example("Reduce a PNG to 32 colors", r##"{"input":["{image}"],"colors":32,"output":"{out}/photo-32.png"}"##).expect("size: 640x400"),
            example("Downscale for the web", r##"{"input":["{photo}"],"max_width":400,"output":"{out}/web.jpg"}"##).expect("size: 400x300"),
        ])
        .writes()
        .aliases(aliases![
            alias("image-optimizer", "Optimize images for the web with smaller file sizes"),
            alias("batch-compress", "Compress many images at once"),
        ]),
        Tool::new(
            "image-to-ico",
            Category::Image,
            "Make a multi-size Windows .ico icon from an image",
            params![
                super::INPUT,
                list("sizes", "Icon sizes in pixels, from 16, 24, 32, 48, 64, 128, 256 (default 16, 32, 48, 64, 128, 256)").len(1, 7).item_len(3).default("[]"),
                out("Output .ico file"),
            ],
            image_to_ico,
        )
        .examples(examples![
            example("Every standard size", r##"{"input":"{alpha}","output":"{out}/favicon.ico"}"##).expect("sizes: [16,32,48,64,128,256]"),
            example("Only 16 and 32 pixels", r##"{"input":"{image}","sizes":["16","32"],"output":"{out}/small.ico"}"##).expect("sizes: [16,32]"),
        ])
        .writes(),
    ]
}

fn shrink(image: DynamicImage, args: &Args) -> DynamicImage {
    let max_width = args.opt_int("max_width").map_or(u32::MAX, |v| v as u32);
    let max_height = args.opt_int("max_height").map_or(u32::MAX, |v| v as u32);
    if max_width == u32::MAX && max_height == u32::MAX {
        image
    } else {
        resize_to_fit(&image, max_width, max_height)
    }
}

fn image_convert(args: &Args) -> Result<Output> {
    let format = Format::from_name(args.str("format")?).context("unknown format")?;
    let options = Encoding {
        quality: Some(args.opt_int("quality").map_or(
            if matches!(format, Format::Heic | Format::Avif) {
                super::common::HEIF_QUALITY
            } else {
                90
            },
            |quality| quality as u8,
        )),
        background: color_arg(args, "background", "white")?,
        best: false,
        every_size: args.bool("every_size"),
        lzw: true,
    };
    let inputs = args.paths("input");
    let mut sources = Vec::with_capacity(inputs.len());
    for input in &inputs {
        sources.push(detect(input)?);
    }
    let targets = output::targets(args, &inputs, "", &|_| format.ext().to_owned())?;
    if let Some(input) = inputs
        .iter()
        .zip(&targets)
        .find_map(|(input, target)| (input == target).then_some(input))
    {
        return Err(invalid(format!(
            "refusing to overwrite the input {}",
            input.display()
        )));
    }
    let jobs: Vec<(&PathBuf, &PathBuf, Format)> = inputs
        .iter()
        .zip(&targets)
        .zip(sources.iter().copied())
        .map(|((input, target), detected)| (input, target, detected))
        .collect();
    let keep = args.bool("keep_metadata") && super::carry::holds_metadata(format);
    let still = args.bool("still");
    let dpi = args.opt_int("dpi").map(|dpi| dpi as u16);
    let per_frame = |image: DynamicImage| Ok(shrink(image, args));
    let results = parallel(&jobs, |(input, target, detected)| {
        if !still {
            if let Some(animated) = animation::transform(input, *detected, format, &per_frame)? {
                output::write(target, &animated.bytes)?;
                return Ok(((animated.width, animated.height, format), None));
            }
        }
        let warning = if still {
            None
        } else {
            animation::first_frame_warning(input, *detected, format)?
        };
        let mut image = shrink(load(input)?, args);
        if format == Format::Ico {
            image = resize_to_fit(&image, 256, 256);
        }
        if format == Format::Bmp && args.has("background") {
            image = DynamicImage::ImageRgb8(flatten_rgb(&image, options.background)?);
        }
        let carried = if keep {
            super::carry::read(input, *detected)
        } else {
            super::carry::Carried::default()
        };
        let mut bytes = if format == Format::Tiff && dpi.is_some() {
            super::carry::tiff(&image, &carried, dpi)?
        } else {
            let quality = options.quality.unwrap_or(90);
            super::carry::apply(
                encode(&image, format, options)?,
                &image,
                format,
                quality,
                &carried,
            )?
        };
        if let Some(dpi) = dpi {
            bytes = super::density::write(bytes, format, dpi)?;
        }
        output::write(target, &bytes)?;
        Ok(((image.width(), image.height(), format), warning))
    })?;
    let sizes: Vec<(u32, u32, Format)> = results.iter().map(|(size, _)| *size).collect();
    let mut extra = super::common::summary(&sizes);
    animation::attach(
        &mut extra,
        results
            .into_iter()
            .filter_map(|(_, warning)| warning)
            .collect(),
    );
    if let Some(object) = extra.as_object_mut() {
        drop(object.insert("format".to_owned(), json!(format.name())));
        if format == Format::Webp {
            drop(object.insert("webp".to_owned(), json!("lossless")));
        }
    }
    Ok(Output::written(&targets, extra))
}

fn exact_palette(rgba: &RgbaImage, colors: usize) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut slots: std::collections::HashMap<[u8; 4], u8> = std::collections::HashMap::new();
    let mut palette = Vec::new();
    let mut indices = Vec::with_capacity(rgba.as_raw().len() / 4);
    for pixel in rgba.pixels() {
        let next = slots.len();
        let slot = *slots.entry(pixel.0).or_insert_with(|| {
            palette.extend_from_slice(&pixel.0);
            next.min(255) as u8
        });
        if slots.len() > colors.min(256) {
            return None;
        }
        indices.push(slot);
    }
    Some((palette, indices))
}

pub fn quantized_png(image: &DynamicImage, colors: usize) -> Result<Vec<u8>> {
    let rgba = image.to_rgba8();
    let (palette_rgba, indices) = exact_palette(&rgba, colors).unwrap_or_else(|| {
        let quant = color_quant::NeuQuant::new(10, colors, rgba.as_raw());
        let indices = rgba
            .pixels()
            .map(|pixel| quant.index_of(&pixel.0) as u8)
            .collect();
        (quant.color_map_rgba(), indices)
    });
    let count = palette_rgba.len() / 4;
    let mut palette = Vec::with_capacity(count * 3);
    let mut alpha = Vec::with_capacity(count);
    for chunk in palette_rgba.chunks(4) {
        if let [r, g, b, a] = chunk {
            palette.extend_from_slice(&[*r, *g, *b]);
            alpha.push(*a);
        }
    }
    let depth = match count {
        0..=2 => png::BitDepth::One,
        3..=4 => png::BitDepth::Two,
        5..=16 => png::BitDepth::Four,
        _ => png::BitDepth::Eight,
    };
    let bits = match depth {
        png::BitDepth::One => 1,
        png::BitDepth::Two => 2,
        png::BitDepth::Four => 4,
        _ => 8,
    };
    let width = rgba.width() as usize;
    let stride = (width * bits).div_ceil(8);
    let mut packed = vec![0u8; stride * rgba.height() as usize];
    for (row_index, row) in indices.chunks(width).enumerate() {
        for (x, index) in row.iter().enumerate() {
            let bit = x * bits;
            let byte = row_index * stride + bit / 8;
            let shift = 8 - bits - bit % 8;
            if let Some(cell) = packed.get_mut(byte) {
                *cell |= index << shift;
            }
        }
    }
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, rgba.width(), rgba.height());
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_depth(depth);
        encoder.set_compression(png::Compression::High);
        encoder.set_palette(palette);
        if alpha.iter().any(|a| *a < 255) {
            let last = alpha.iter().rposition(|a| *a < 255).map_or(0, |i| i + 1);
            alpha.truncate(last);
            encoder.set_trns(alpha);
        }
        let mut writer = encoder
            .write_header()
            .context("failed to write PNG header")?;
        writer
            .write_image_data(&packed)
            .context("failed to write PNG data")?;
        writer.finish().context("failed to finish PNG")?;
    }
    Ok(bytes)
}

fn image_compress(args: &Args) -> Result<Output> {
    let inputs = args.paths("input");
    let wanted = args.str("format")?;
    let mut formats = Vec::new();
    for input in &inputs {
        let detected = detect(input)?;
        let format = match wanted {
            "keep" => {
                let base = match detected {
                    Format::Jpeg
                    | Format::Png
                    | Format::Webp
                    | Format::Gif
                    | Format::Heic
                    | Format::Avif => detected,
                    Format::Jpeg2000 if detected.writable() => detected,
                    _ => Format::Png,
                };
                if inputs.len() == 1 {
                    requested_format(args)?.unwrap_or(base)
                } else {
                    base
                }
            }
            name => Format::from_name(name).context("unknown format")?,
        };
        formats.push(format);
    }
    let ext_of = |path: &Path| {
        inputs
            .iter()
            .position(|input| input == path)
            .and_then(|index| formats.get(index))
            .map_or("png", |format| format.ext())
            .to_owned()
    };
    let targets = output::targets(args, &inputs, "compressed", &ext_of)?;
    let options = Encoding {
        quality: Some(args.int("quality")? as u8),
        background: color_arg(args, "background", "white")?,
        best: true,
        every_size: false,
        lzw: true,
    };
    let colors = args.opt_int("colors").map(|c| c as usize);
    let resizing = args.has("max_width") || args.has("max_height");
    let jobs: Vec<(&PathBuf, &PathBuf, Format)> = inputs
        .iter()
        .zip(&targets)
        .zip(formats.iter().copied())
        .map(|((input, target), format)| (input, target, format))
        .collect();
    let results = parallel(&jobs, |(input, target, format)| {
        let original =
            fs::read(input).with_context(|| format!("failed to read {}", input.display()))?;
        let detected = detect(input)?;
        let keep_gif = *format == Format::Gif && detected == Format::Gif && !resizing;
        let animated = if keep_gif {
            None
        } else {
            animation::transform(input, detected, *format, &|image| Ok(shrink(image, args)))?
        };
        let warning = if keep_gif || animated.is_some() {
            None
        } else {
            animation::first_frame_warning(input, detected, *format)?
        };
        let image = shrink(load(input)?, args);
        let still = animated.is_none();
        let mut bytes = match (format, colors, animated) {
            (_, _, Some(animated)) => animated.bytes,
            (Format::Png, Some(colors), None) => quantized_png(&image, colors)?,
            (Format::Gif, _, None) if keep_gif => strip_gif(&original)?,
            _ => encode(&image, *format, options)?,
        };
        if still && args.bool("keep_metadata") && super::carry::holds_metadata(*format) {
            bytes = super::carry::apply(
                bytes,
                &image,
                *format,
                options.quality.unwrap_or(80),
                &super::carry::read(input, detected),
            )?;
        }
        let mut unchanged = false;
        if bytes.len() >= original.len()
            && *format == detected
            && !resizing
            && !args.bool("allow_larger")
        {
            bytes.clone_from(&original);
            unchanged = true;
        }
        output::write(target, &bytes)?;
        Ok((
            original.len() as u64,
            bytes.len() as u64,
            unchanged,
            format!("{}x{}", image.width(), image.height()),
            warning,
        ))
    })?;
    let before_total: u64 = results.iter().map(|result| result.0).sum();
    let after_total: u64 = results.iter().map(|result| result.1).sum();
    let kept: Vec<String> = inputs
        .iter()
        .zip(&results)
        .filter(|(_, result)| result.2)
        .map(|(input, _)| input.display().to_string())
        .collect();
    let sizes: Vec<Value> = results
        .iter()
        .map(|result| Value::String(result.3.clone()))
        .collect();
    let saved = before_total.saturating_sub(after_total);
    let percent = if before_total == 0 {
        0.0
    } else {
        (saved as f64 / before_total as f64 * 1000.0).round() / 10.0
    };
    let mut extra = json!({
        "bytes_before": before_total,
        "bytes_after": after_total,
        "bytes_saved": saved,
        "percent_saved": percent,
    });
    if let Some(object) = extra.as_object_mut() {
        if !kept.is_empty() {
            let message = match kept.as_slice() {
                [single] => format!(
                    "{single} was already smaller than any re-encode and was copied unchanged"
                ),
                many => format!(
                    "{} were already smaller than any re-encode and were copied unchanged",
                    many.join(", ")
                ),
            };
            drop(object.insert("kept_original".to_owned(), json!(kept)));
            drop(object.insert("kept_original_note".to_owned(), json!(message)));
        }
        if formats.contains(&Format::Webp) {
            drop(object.insert(
                "note".to_owned(),
                json!("WebP output is lossless, so it rarely beats JPEG for photos"),
            ));
        }
        if let [single] = sizes.as_slice() {
            drop(object.insert("size".to_owned(), single.clone()));
        }
    }
    animation::attach(
        &mut extra,
        results.into_iter().filter_map(|result| result.4).collect(),
    );
    Ok(Output::written(&targets, extra))
}

fn image_to_ico(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mut sizes = Vec::new();
    for raw in args.strings("sizes") {
        let size: u32 = raw
            .trim()
            .parse()
            .ok()
            .filter(|size| ICO_SIZES.contains(size))
            .ok_or_else(|| {
                invalid(format!(
                    "`sizes`: {raw} is not an icon size; use 16, 24, 32, 48, 64, 128 or 256"
                ))
            })?;
        if !sizes.contains(&size) {
            sizes.push(size);
        }
    }
    if sizes.is_empty() {
        sizes = vec![16, 32, 48, 64, 128, 256];
    }
    sizes.sort_unstable();
    let warning = animation::still_warning(&input);
    let image = load(&input)?;
    let side = image.width().max(image.height());
    let mut square = RgbaImage::new(side, side);
    image::imageops::overlay(
        &mut square,
        &image.to_rgba8(),
        i64::from((side - image.width()) / 2),
        i64::from((side - image.height()) / 2),
    );
    let square = DynamicImage::ImageRgba8(square);
    let mut encoded = Vec::new();
    for size in &sizes {
        let scaled = square
            .resize_exact(*size, *size, FilterType::Lanczos3)
            .to_rgba8();
        let mut png_bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png_bytes)
            .write_image(scaled.as_raw(), *size, *size, ExtendedColorType::Rgba8)
            .context("failed to encode icon frame")?;
        encoded.push((*size, png_bytes));
    }
    let frames: Vec<IcoFrame<'_>> = encoded
        .iter()
        .map(|(size, bytes)| {
            IcoFrame::with_encoded(bytes.as_slice(), *size, *size, ExtendedColorType::Rgba8)
                .context("failed to build icon frame")
        })
        .collect::<Result<_>>()?;
    let mut bytes = Vec::new();
    IcoEncoder::new(&mut bytes)
        .encode_images(&frames)
        .context("failed to encode ICO")?;
    let target = single_target(args, &input, "", Format::Ico);
    output::write(&target, &bytes)?;
    let mut extra = json!({ "sizes": sizes, "format": "ico" });
    animation::attach(&mut extra, warning.into_iter().collect());
    Ok(Output::written(&[target], extra))
}
