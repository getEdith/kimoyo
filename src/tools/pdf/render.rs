use std::fs;
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::Affine;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit};
use hayro::{RenderCache, RenderSettings, render_into};
use image::codecs::png::PngEncoder;
use image::codecs::webp::WebPEncoder;
use image::{DynamicImage, RgbaImage};
use serde_json::json;

use super::common::{invalid, multi_targets, parse_pages, unsupported};
use crate::output::{self, Output};
use crate::spec::Args;
use crate::tools::image::{Encoding, Format};

pub const MAX_PIXELS: f64 = 80_000_000.0;
pub const MAX_SIDE: f64 = 30_000.0;

pub fn open_pdf(path: &Path, password: Option<&str>) -> Result<Pdf> {
    let bytes = fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
    open_pdf_bytes(bytes, password, &path.display().to_string())
}

pub fn open_pdf_bytes(bytes: Vec<u8>, password: Option<&str>, label: &str) -> Result<Pdf> {
    let result = match password {
        Some(password) => Pdf::new_with_password(bytes, password),
        None => Pdf::new(bytes),
    };
    result.map_err(|error| match error {
        hayro::hayro_syntax::LoadPdfError::Decryption(_) if password.is_some() => invalid(format!(
            "the password is wrong for {label}; pass the correct `password`"
        )),
        hayro::hayro_syntax::LoadPdfError::Decryption(_) => {
            invalid(format!("{label} is password protected; pass `password`"))
        }
        hayro::hayro_syntax::LoadPdfError::Invalid => unsupported(format!(
            "{label} could not be read as a PDF (it may be damaged or truncated)"
        )),
    })
}

pub struct Renderer<'a> {
    cache: RenderCache<'a>,
    settings: InterpreterSettings,
    render: RenderSettings,
}

impl<'a> Renderer<'a> {
    pub fn new() -> Self {
        Self {
            cache: RenderCache::new(),
            settings: InterpreterSettings::default(),
            render: RenderSettings::default(),
        }
    }

    pub fn check(page: &Page<'_>, scale: f64) -> Result<(u16, u16)> {
        let (w, h) = page.render_dimensions();
        let width = (f64::from(w) * scale).round().max(1.0);
        let height = (f64::from(h) * scale).round().max(1.0);
        check_size(width, height)
    }

    pub fn page(&self, page: &'a Page<'a>, scale: f64) -> Result<RgbaImage> {
        let (width, height) = Self::check(page, scale)?;
        let transform = Affine::scale(scale) * page.initial_transform(true).to_kurbo();
        self.region(page, width, height, transform)
    }

    pub fn region(
        &self,
        page: &'a Page<'a>,
        width: u16,
        height: u16,
        transform: Affine,
    ) -> Result<RgbaImage> {
        let mut ctx = RenderContext::new(width, height);
        render_into(
            page,
            &self.cache,
            &self.settings,
            &self.render,
            &mut ctx,
            transform,
        );
        ctx.flush();
        let mut pixmap = Pixmap::new(width, height);
        ctx.render_with(
            &mut pixmap,
            &mut Resources::default(),
            RasterizerSettings {
                target_init: TargetInit::Clear(WHITE),
                ..Default::default()
            },
        );
        RgbaImage::from_raw(
            u32::from(width),
            u32::from(height),
            pixmap.data_as_u8_slice().to_vec(),
        )
        .ok_or_else(|| anyhow!("rendered page has an unexpected size"))
    }
}

pub fn check_size(width: f64, height: f64) -> Result<(u16, u16)> {
    if width > MAX_SIDE.min(f64::from(u16::MAX))
        || height > MAX_SIDE.min(f64::from(u16::MAX))
        || width * height > MAX_PIXELS
    {
        return Err(invalid(format!(
            "the rendered image would be {width} x {height} pixels; lower `dpi`"
        )));
    }
    Ok((width as u16, height as u16))
}

pub fn encode(image: &RgbaImage, format: &str, quality: u8) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let rgb = DynamicImage::ImageRgba8(image.clone()).to_rgb8();
    match format {
        "jpg" | "jpeg" => {
            let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality);
            rgb.write_with_encoder(encoder)
                .context("failed to encode JPEG")?;
        }
        "webp" => rgb
            .write_with_encoder(WebPEncoder::new_lossless(&mut bytes))
            .context("failed to encode WebP")?,
        other if let Some(raw) = Format::raw(other) => {
            bytes = crate::tools::image::encode(
                &DynamicImage::ImageRgb8(rgb),
                raw,
                Encoding::default(),
            )?;
        }
        _ => rgb
            .write_with_encoder(PngEncoder::new(&mut bytes))
            .context("failed to encode PNG")?,
    }
    Ok(bytes)
}

pub fn image_format(args: &Args) -> String {
    if let Some(format) = args.opt_str("format") {
        return format.to_owned();
    }
    let given = args
        .opt_str("output")
        .filter(|raw| !raw.ends_with('/') && !Path::new(raw).is_dir())
        .and_then(|raw| Path::new(raw).extension())
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase());
    match given.as_deref() {
        Some("jpg" | "jpeg") => "jpg".to_owned(),
        Some("webp") => "webp".to_owned(),
        Some(ext) => Format::raw(ext).map_or_else(|| "png".to_owned(), |raw| raw.name().to_owned()),
        None => "png".to_owned(),
    }
}

pub fn format_ext(format: &str) -> &str {
    Format::raw(format).map_or(format, |raw| raw.ext())
}

pub fn to_images(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let pdf = open_pdf(&input, args.opt_str("password"))?;
    let pages = pdf.pages();
    let selection = parse_pages(args.str("pages")?, pages.len() as u32)?;
    let format = image_format(args);
    let format = format.as_str();
    let ext = format_ext(format);
    let dpi = args.int("dpi")? as f64;
    let quality = args.int("quality")? as u8;
    let scale = dpi / 72.0;
    for number in &selection {
        if let Some(page) = pages.get(*number as usize - 1) {
            Renderer::check(page, scale)?;
        }
    }
    let suffixes: Vec<String> = selection.iter().map(|n| format!("page-{n}")).collect();
    let paths = if selection.len() == 1
        && args
            .opt_str("output")
            .is_some_and(|o| !o.ends_with('/') && !Path::new(o).is_dir())
    {
        vec![output::target(args, Some(&input), "output", "", ext)]
    } else {
        multi_targets(args, &input, &suffixes, ext)?
    };
    let renderer = Renderer::new();
    let mut sizes = Vec::new();
    let tracker = crate::progress::Tracker::new(selection.len() as u64, "pages");
    for (number, path) in selection.iter().zip(&paths) {
        tracker.advance(0)?;
        let page = pages
            .get(*number as usize - 1)
            .context("page out of range")?;
        let image = renderer.page(page, scale)?;
        sizes.push(json!({ "page": number, "width": image.width(), "height": image.height() }));
        output::write(path, &encode(&image, format, quality)?)?;
        tracker.advance(1)?;
    }
    Ok(Output::written(
        &paths,
        json!({ "pages": selection.len(), "dpi": dpi, "format": format, "images": sizes }),
    ))
}

pub fn screenshot(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let pdf = open_pdf(&input, args.opt_str("password"))?;
    let pages = pdf.pages();
    let number = args.uint("page")?;
    let page = pages.get(number as usize - 1).ok_or_else(|| {
        invalid(format!(
            "page {number} is out of range; the document has {} pages",
            pages.len()
        ))
    })?;
    let (page_w, page_h) = page.render_dimensions();
    let (page_w, page_h) = (f64::from(page_w), f64::from(page_h));
    let unit = args.str("unit")?;
    let factor = |value: f64, whole: f64| match unit {
        "percent" => value / 100.0 * whole,
        "mm" => value / 25.4 * 72.0,
        "in" => value * 72.0,
        _ => value,
    };
    let x = factor(args.f64("x")?, page_w);
    let y = factor(args.f64("y")?, page_h);
    let w = args
        .opt_f64("width")
        .map_or(page_w - x, |v| factor(v, page_w));
    let h = args
        .opt_f64("height")
        .map_or(page_h - y, |v| factor(v, page_h));
    if x >= page_w || y >= page_h || w <= 0.0 || h <= 0.0 {
        return Err(invalid(format!(
            "the region lies outside the page, which is {page_w:.1} x {page_h:.1} pt"
        )));
    }
    let w = w.min(page_w - x);
    let h = h.min(page_h - y);
    let scale = args.int("dpi")? as f64 / 72.0;
    let (pw, ph) = check_size((w * scale).round().max(1.0), (h * scale).round().max(1.0))?;
    let transform = Affine::scale(scale)
        * Affine::translate((-x, -y))
        * page.initial_transform(true).to_kurbo();
    let image = Renderer::new().region(page, pw, ph, transform)?;
    let format = image_format(args);
    let path = output::target(
        args,
        Some(&input),
        "output",
        &format!("page-{number}-region"),
        format_ext(&format),
    );
    output::write(&path, &encode(&image, &format, args.int("quality")? as u8)?)?;
    Ok(Output::written(
        &[path],
        json!({ "page": number, "width": pw, "height": ph, "format": format, "region_pt": [x, y, w, h] }),
    ))
}

pub fn ink_ratio(image: &RgbaImage, threshold: u8) -> f64 {
    let total = (image.width() * image.height()).max(1) as f64;
    let inked = image
        .pixels()
        .filter(|p| {
            let [r, g, b, _] = p.0;
            let luma = (u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114) / 1000;
            luma < u32::from(threshold)
        })
        .count();
    inked as f64 / total
}

pub fn content_bounds(image: &RgbaImage, threshold: u8) -> Option<(u32, u32, u32, u32)> {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, p) in image.enumerate_pixels() {
        let [r, g, b, _] = p.0;
        if r < threshold || g < threshold || b < threshold {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    (x0 <= x1 && y0 <= y1).then_some((x0, y0, x1 + 1, y1 + 1))
}
