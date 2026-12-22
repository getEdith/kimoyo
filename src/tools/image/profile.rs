use std::cell::RefCell;
use std::sync::{Arc, Mutex, PoisonError};

use image::{DynamicImage, ImageDecoder, ImageResult, RgbaImage};
use moxcms::{
    CicpColorPrimaries, CicpProfile, CmsError, ColorProfile, DataColorSpace, Layout,
    MatrixCoefficients, RenderingIntent, TransferCharacteristics, TransformExecutor,
    TransformOptions,
};

type Transform<T> = Arc<dyn TransformExecutor<T> + Send + Sync>;
type Built<T> = Result<Transform<T>, CmsError>;

const HEADER_DATE: std::ops::Range<usize> = 24..36;
const FIXED_DATE: [u8; 12] = [0x07, 0xEA, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0];

pub fn encoded(profile: &ColorProfile) -> Option<Vec<u8>> {
    let mut icc = profile.encode().ok()?;
    icc.get_mut(HEADER_DATE)?.copy_from_slice(&FIXED_DATE);
    Some(icc)
}

fn options() -> TransformOptions {
    TransformOptions {
        rendering_intent: RenderingIntent::RelativeColorimetric,
        ..TransformOptions::default()
    }
}

const fn high_dynamic_range(transfer: TransferCharacteristics) -> bool {
    matches!(
        transfer,
        TransferCharacteristics::Smpte2084 | TransferCharacteristics::Hlg
    )
}

fn is_hdr(profile: &ColorProfile) -> bool {
    profile
        .cicp
        .is_some_and(|cicp| high_dynamic_range(cicp.transfer_characteristics))
}

fn target(space: DataColorSpace) -> ColorProfile {
    let srgb = ColorProfile::new_srgb();
    if space != DataColorSpace::Gray {
        return srgb;
    }
    let mut gray = ColorProfile::new_gray_with_gamma(2.2);
    gray.gray_trc = srgb.red_trc;
    gray
}

fn matches_srgb(profile: &ColorProfile) -> Result<bool, CmsError> {
    let (layout, samples): (Layout, Vec<u8>) = if profile.color_space == DataColorSpace::Gray {
        (Layout::Gray, (0..=u8::MAX).collect())
    } else {
        let level = |step: usize| (step * 17) as u8;
        let samples = (0..4096)
            .flat_map(|index| {
                [
                    level(index / 256),
                    level(index / 16 % 16),
                    level(index % 16),
                ]
            })
            .collect();
        (Layout::Rgb, samples)
    };
    let mut seen = vec![0; samples.len()];
    profile
        .create_transform_8bit(layout, &target(profile.color_space), layout, options())?
        .transform(&samples, &mut seen)?;
    Ok(samples
        .iter()
        .zip(&seen)
        .all(|(before, after)| before.abs_diff(*after) <= 1))
}

fn other_than_srgb(icc: &[u8], color: bool) -> Option<ColorProfile> {
    let profile = ColorProfile::new_from_slice(icc).ok()?;
    let space = if color {
        DataColorSpace::Rgb
    } else {
        DataColorSpace::Gray
    };
    let usable = profile.color_space == space && !is_hdr(&profile);
    (usable && !matches_srgb(&profile).ok()?).then_some(profile)
}

pub fn differs_from_srgb(icc: &[u8], color: bool) -> bool {
    other_than_srgb(icc, color).is_some()
}

pub fn describes(icc: &[u8], color: bool) -> bool {
    ColorProfile::new_from_slice(icc).is_ok_and(|profile| {
        matches!(
            (profile.color_space, color),
            (DataColorSpace::Rgb, true) | (DataColorSpace::Gray, false)
        )
    })
}

fn apply<T: Copy + Default>(samples: &mut [T], row: usize, build: impl FnOnce() -> Built<T>) {
    let Ok(transform) = build() else {
        return;
    };
    let mut before = vec![T::default(); row.max(1)];
    for line in samples.chunks_exact_mut(row.max(1)) {
        before.copy_from_slice(line);
        if transform.transform(&before, line).is_err() {
            line.copy_from_slice(&before);
        }
    }
}

fn apply_float(samples: &mut [f32], row: usize, build: impl FnOnce() -> Built<u16>) {
    let mut levels: Vec<u16> = samples
        .iter()
        .map(|value| (value.clamp(0.0, 1.0) * 65_535.0).round() as u16)
        .collect();
    apply(&mut levels, row, build);
    for (value, level) in samples.iter_mut().zip(levels) {
        *value = f32::from(level) / 65_535.0;
    }
}

pub fn to_srgb(image: &mut DynamicImage, icc: &[u8]) {
    let Some(profile) = other_than_srgb(icc, image.color().has_color()) else {
        return;
    };
    let target = target(profile.color_space);
    let row = image.width() as usize * usize::from(image.color().channel_count());
    let eight = |layout| profile.create_transform_8bit(layout, &target, layout, options());
    let sixteen = |layout| profile.create_transform_16bit(layout, &target, layout, options());
    match image {
        DynamicImage::ImageLuma8(pixels) => apply(pixels, row, || eight(Layout::Gray)),
        DynamicImage::ImageLumaA8(pixels) => apply(pixels, row, || eight(Layout::GrayAlpha)),
        DynamicImage::ImageRgb8(pixels) => apply(pixels, row, || eight(Layout::Rgb)),
        DynamicImage::ImageRgba8(pixels) => apply(pixels, row, || eight(Layout::Rgba)),
        DynamicImage::ImageLuma16(pixels) => apply(pixels, row, || sixteen(Layout::Gray)),
        DynamicImage::ImageLumaA16(pixels) => apply(pixels, row, || sixteen(Layout::GrayAlpha)),
        DynamicImage::ImageRgb16(pixels) => apply(pixels, row, || sixteen(Layout::Rgb)),
        DynamicImage::ImageRgba16(pixels) => apply(pixels, row, || sixteen(Layout::Rgba)),
        DynamicImage::ImageRgb32F(pixels) => apply_float(pixels, row, || sixteen(Layout::Rgb)),
        DynamicImage::ImageRgba32F(pixels) => apply_float(pixels, row, || sixteen(Layout::Rgba)),
        _ => {}
    }
}

pub fn read(mut decoder: impl ImageDecoder) -> ImageResult<DynamicImage> {
    let icc = decoder.icc_profile().ok().flatten();
    let mut image = DynamicImage::from_decoder(decoder)?;
    if let Some(icc) = icc {
        to_srgb(&mut image, &icc);
    }
    Ok(image)
}

pub fn read_named(mut decoder: impl ImageDecoder, name: &str) -> ImageResult<DynamicImage> {
    let hdr = decoder
        .icc_profile()
        .ok()
        .flatten()
        .and_then(|icc| ColorProfile::new_from_slice(&icc).ok())
        .is_some_and(|profile| is_hdr(&profile));
    if hdr {
        note(format!(
            "{name} is an HDR picture (HLG or PQ); its brightness and colors are not converted, so the result can look flat or pale"
        ));
    }
    read(decoder)
}

pub type Notes = Arc<Mutex<Vec<String>>>;

thread_local! {
    static NOTES: RefCell<Option<Notes>> = const { RefCell::new(None) };
}

fn note(text: String) {
    if let Some(notes) = notes() {
        let mut notes = notes.lock().unwrap_or_else(PoisonError::into_inner);
        if !notes.contains(&text) {
            notes.push(text);
        }
    }
}

pub fn notes() -> Option<Notes> {
    NOTES.with(|notes| notes.borrow().clone())
}

pub struct Noting(Option<Notes>);

pub fn noting(notes: Option<Notes>) -> Noting {
    Noting(NOTES.with(|current| current.replace(notes)))
}

impl Drop for Noting {
    fn drop(&mut self) {
        let previous = self.0.take();
        NOTES.with(|current| *current.borrow_mut() = previous);
    }
}

pub enum FrameColors {
    Color(Transform<u8>),
    Gray(Vec<u8>),
}

impl FrameColors {
    pub fn new(icc: Option<Vec<u8>>) -> Option<Self> {
        let icc = icc?;
        if let Some(profile) = other_than_srgb(&icc, true) {
            let target = target(profile.color_space);
            return profile
                .create_transform_8bit(Layout::Rgba, &target, Layout::Rgba, options())
                .ok()
                .map(Self::Color);
        }
        let profile = other_than_srgb(&icc, false)?;
        let levels: Vec<u8> = (0..=u8::MAX).collect();
        let mut table = vec![0; levels.len()];
        profile
            .create_transform_8bit(
                Layout::Gray,
                &target(profile.color_space),
                Layout::Gray,
                options(),
            )
            .ok()?
            .transform(&levels, &mut table)
            .ok()?;
        Some(Self::Gray(table))
    }

    pub fn convert(&self, frame: &mut RgbaImage) {
        match self {
            Self::Color(transform) => {
                let row = frame.width() as usize * 4;
                apply(frame, row, || Ok(Arc::clone(transform)));
            }
            Self::Gray(table) => {
                for pixel in frame.pixels_mut() {
                    for value in pixel.0.iter_mut().take(3) {
                        *value = table.get(usize::from(*value)).copied().unwrap_or(*value);
                    }
                }
            }
        }
    }
}

pub fn from_tags(primaries: u16, transfer: u16) -> Option<Vec<u8>> {
    let color_primaries = CicpColorPrimaries::try_from(u8::try_from(primaries).ok()?).ok()?;
    let transfer = TransferCharacteristics::try_from(u8::try_from(transfer).ok()?).ok()?;
    let plain = matches!(
        color_primaries,
        CicpColorPrimaries::Bt709 | CicpColorPrimaries::Unspecified | CicpColorPrimaries::Reserved
    );
    if plain && !high_dynamic_range(transfer) {
        return None;
    }
    let transfer_characteristics = match transfer {
        TransferCharacteristics::Unspecified | TransferCharacteristics::Reserved => {
            TransferCharacteristics::Srgb
        }
        known => known,
    };
    let color_primaries = if plain {
        CicpColorPrimaries::Bt709
    } else {
        color_primaries
    };
    let profile = ColorProfile::new_from_cicp(CicpProfile {
        color_primaries,
        transfer_characteristics,
        matrix_coefficients: MatrixCoefficients::Identity,
        full_range: true,
    });
    profile.red_trc.as_ref()?;
    encoded(&profile)
}
