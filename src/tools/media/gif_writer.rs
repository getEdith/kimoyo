use image::RgbImage;

use super::gif_palette::{Nearest, palette_of};
use super::linear::{code_value, linear_to_srgb, srgb_to_linear, video_gamma_to_linear};
use super::timeline::ColorSpace;

#[cfg(target_os = "macos")]
pub(super) use super::gif_image_io::Writer;

const P3_TO_SRGB: [[f32; 3]; 3] = [
    [1.224_940_2, -0.224_940_4, 0.0],
    [-0.042_056_955, 1.042_057, 0.0],
    [-0.019_637_555, -0.078_636_05, 1.098_273_6],
];

pub(super) fn to_srgb(image: &RgbImage, color: ColorSpace) -> Vec<u8> {
    match color {
        ColorSpace::Rec709 => {
            let table: Vec<u8> = (0..=255u8)
                .map(|code| {
                    code_value(linear_to_srgb(video_gamma_to_linear(
                        f32::from(code) / 255.0,
                    )))
                })
                .collect();
            image
                .as_raw()
                .iter()
                .map(|code| table[usize::from(*code)])
                .collect()
        }
        ColorSpace::DisplayP3 => {
            let linear: Vec<f32> = (0..=255u8)
                .map(|code| srgb_to_linear(f32::from(code) / 255.0))
                .collect();
            image
                .pixels()
                .flat_map(|pixel| {
                    let source = pixel.0.map(|code| linear[usize::from(code)]);
                    P3_TO_SRGB.map(|row| {
                        let mixed: f32 = row.iter().zip(source).map(|(a, b)| a * b).sum();
                        code_value(linear_to_srgb(mixed.clamp(0.0, 1.0)))
                    })
                })
                .collect()
        }
    }
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(super) fn quantised(rgb: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let pixels = rgb.as_chunks::<3>().0;
    let palette = palette_of(pixels, 256);
    let mut nearest = Nearest::new(&palette);
    let indices = pixels
        .iter()
        .map(|&pixel| nearest.index_of(pixel))
        .collect();
    (palette.into_flattened(), indices)
}

#[cfg(not(target_os = "macos"))]
pub(super) struct Writer {
    encoder: gif::Encoder<std::io::BufWriter<std::fs::File>>,
    delay: u16,
    color: ColorSpace,
}

#[cfg(not(target_os = "macos"))]
impl Writer {
    pub(super) fn create(
        path: &std::path::Path,
        gif: &super::timeline_gif::Gif,
        _count: usize,
    ) -> anyhow::Result<Self> {
        use anyhow::Context as _;
        let file = std::fs::File::create(path)
            .with_context(|| format!("failed to write {}", path.display()))?;
        let mut encoder = gif::Encoder::new(
            std::io::BufWriter::new(file),
            gif.size.0 as u16,
            gif.size.1 as u16,
            &[],
        )?;
        if gif.looping {
            encoder.set_repeat(gif::Repeat::Infinite)?;
        }
        Ok(Self {
            encoder,
            delay: (100.0 * gif.delay()).round() as u16,
            color: gif.color,
        })
    }

    pub(super) fn add(&mut self, image: &RgbImage) -> anyhow::Result<()> {
        let (palette, indices) = quantised(&to_srgb(image, self.color));
        let mut frame = gif::Frame::from_palette_pixels(
            image.width() as u16,
            image.height() as u16,
            indices,
            palette,
            None,
        );
        frame.delay = self.delay;
        self.encoder.write_frame(&frame)?;
        Ok(())
    }

    pub(super) fn finish(self) -> anyhow::Result<()> {
        use std::io::Write as _;
        self.encoder.into_inner()?.flush()?;
        Ok(())
    }
}
