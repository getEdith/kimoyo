use std::fs;
use std::path::Path;

use anyhow::Result;
use image::codecs::png::PngEncoder;
use image::{DynamicImage, RgbaImage};

pub const SIDE: u32 = 768;
const BYTES: usize = 200 * 1024;

fn extension(path: &Path) -> String {
    path.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

fn fit(width: f64, height: f64, side: u32) -> f64 {
    (f64::from(side) / width.max(height).max(1.0)).min(1.0)
}

fn svg(path: &Path, side: u32) -> Result<DynamicImage> {
    let text = fs::read_to_string(path)?;
    let tree = super::design::render::tree(&text, super::design::render::font_db(&text, None))?;
    let size = tree.size();
    let (width, height) = (f64::from(size.width()), f64::from(size.height()));
    let scale = f64::from(side) / width.max(height).max(1.0);
    let image: RgbaImage = super::design::render::render_tree(
        &tree,
        (width * scale).round().max(1.0) as u32,
        (height * scale).round().max(1.0) as u32,
        None,
    )?;
    Ok(DynamicImage::ImageRgba8(image))
}

fn pdf(path: &Path, side: u32) -> Result<DynamicImage> {
    let document = super::pdf::render::open_pdf(path, None)?;
    let pages = document.pages();
    let page = pages
        .first()
        .ok_or_else(|| anyhow::anyhow!("the PDF has no pages"))?;
    let (width, height) = page.render_dimensions();
    let scale = f64::from(side) / f64::from(width.max(height)).max(1.0);
    let renderer = super::pdf::render::Renderer::new();
    Ok(DynamicImage::ImageRgba8(renderer.page(page, scale)?))
}

pub fn decode(path: &Path, side: u32) -> Result<DynamicImage> {
    let image = match extension(path).as_str() {
        "svg" => svg(path, side)?,
        "pdf" => pdf(path, side)?,
        _ => super::image::load(path)?,
    };
    let scale = fit(f64::from(image.width()), f64::from(image.height()), side);
    Ok(if scale < 1.0 {
        image.resize(
            (f64::from(image.width()) * scale).round().max(1.0) as u32,
            (f64::from(image.height()) * scale).round().max(1.0) as u32,
            image::imageops::FilterType::Triangle,
        )
    } else {
        image
    })
}

pub fn previewable(path: &Path) -> bool {
    matches!(
        extension(path).as_str(),
        "png"
            | "jpg"
            | "jpeg"
            | "webp"
            | "gif"
            | "bmp"
            | "tif"
            | "tiff"
            | "ico"
            | "qoi"
            | "tga"
            | "pnm"
            | "ppm"
            | "pgm"
            | "pbm"
            | "hdr"
            | "ff"
            | "dds"
            | "avif"
            | "heic"
            | "heif"
            | "hif"
            | "heics"
            | "jxl"
            | "psd"
            | "jp2"
            | "j2k"
            | "exr"
            | "icns"
            | "svg"
            | "pdf"
    )
}

pub fn encode(path: &Path) -> Result<(Vec<u8>, &'static str)> {
    let mut side = SIDE;
    loop {
        let image = decode(path, side)?;
        let opaque =
            !image.color().has_alpha() || image.to_rgba8().pixels().all(|pixel| pixel.0[3] == 255);
        let mut bytes = Vec::new();
        let mime = if opaque {
            let rgb = DynamicImage::ImageRgb8(image.to_rgb8());
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 80)
                .encode_image(&rgb)?;
            "image/jpeg"
        } else {
            image.write_with_encoder(PngEncoder::new(&mut bytes))?;
            "image/png"
        };
        if bytes.len() <= BYTES || side <= 256 {
            return Ok((bytes, mime));
        }
        side = side * 2 / 3;
    }
}

pub struct Page {
    pub width: f64,
    pub height: f64,
    pub jpeg: Vec<u8>,
}

pub fn pdf_pages(path: &Path, side: u32, limit: usize) -> Result<(usize, Vec<Page>)> {
    let document = super::pdf::render::open_pdf(path, None)?;
    let pages = document.pages();
    let renderer = super::pdf::render::Renderer::new();
    let mut rendered = Vec::new();
    for page in pages.iter().take(limit) {
        let (width, height) = page.render_dimensions();
        let scale = f64::from(side) / f64::from(width.max(height)).max(1.0);
        let rgb = DynamicImage::ImageRgba8(renderer.page(page, scale)?).to_rgb8();
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 78).encode_image(&rgb)?;
        rendered.push(Page {
            width: f64::from(width),
            height: f64::from(height),
            jpeg,
        });
    }
    Ok((pages.len(), rendered))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previews_images_svg_and_pdf_within_budget() {
        let dir = tempfile::tempdir().unwrap();
        let big = dir.path().join("big.png");
        image::RgbImage::from_fn(3000, 2000, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8])
        })
        .save(&big)
        .unwrap();
        let (bytes, mime) = encode(&big).unwrap();
        assert_eq!(mime, "image/jpeg");
        assert!(bytes.len() <= BYTES);
        let decoded = image::load_from_memory(&bytes).unwrap();
        assert!(decoded.width() <= SIDE && decoded.height() <= SIDE);
        let svg = dir.path().join("dot.svg");
        fs::write(
            &svg,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><circle cx="5" cy="5" r="4" fill="red"/></svg>"#,
        )
        .unwrap();
        let (bytes, mime) = encode(&svg).unwrap();
        assert_eq!(mime, "image/png");
        assert_eq!(image::load_from_memory(&bytes).unwrap().width(), SIDE);
        assert!(previewable(Path::new("a/b.PDF")));
        assert!(!previewable(Path::new("a/b.csv")));
    }
}
