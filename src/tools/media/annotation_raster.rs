use anyhow::Result;

#[cfg(not(target_os = "macos"))]
use super::annotation_raster_fallback as native;
#[cfg(target_os = "macos")]
use super::annotation_raster_mac as native;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raster {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlainText {
    pub text: String,
    pub font_size: f64,
    pub color: [f64; 3],
    pub plate: Option<[f64; 3]>,
    pub highlight: Option<(usize, usize)>,
    pub size: (usize, usize),
}

pub const HIGHLIGHT: [f64; 3] = [1.0, 0.82, 0.2];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrow {
    pub canvas: (usize, usize),
    pub region: [f64; 4],
    pub color: [f64; 3],
    pub line_width: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Top,
    Center,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outline {
    pub width: f64,
    pub color: [f64; 4],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub x: f64,
    pub y: f64,
    pub blur: f64,
    pub stroke_width: f64,
    pub color: [f64; 4],
    pub stroke_color: Option<[f64; 4]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    pub start_y: f64,
    pub end_y: f64,
    pub stops: Vec<(f64, [f64; 4])>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CaptionStyle {
    pub canvas: (f64, f64),
    pub font_family: String,
    pub font_style: String,
    pub font_size: f64,
    pub line_advance: f64,
    pub alignment: Align,
    pub anchor: Anchor,
    pub font_bounds: bool,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub fill: [f64; 4],
    pub outline: Option<Outline>,
    pub shadow: Option<Shadow>,
    pub gradient: Option<Gradient>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CaptionRasters {
    pub gradient: Raster,
    pub shadow: Option<Raster>,
    pub text: Raster,
}

pub fn plain_text(job: &PlainText) -> Result<Raster> {
    native::plain_text(job)
}

#[cfg(target_os = "macos")]
pub fn arrow(job: &Arrow) -> Result<Raster> {
    native::arrow(job)
}

#[cfg(not(target_os = "macos"))]
#[allow(clippy::unnecessary_wraps)]
pub fn arrow(job: &Arrow) -> Result<Raster> {
    Ok(native::arrow(job))
}

pub fn caption(text: &str, style: &CaptionStyle, size: (usize, usize)) -> Result<CaptionRasters> {
    native::caption(text, style, size)
}

pub fn check_caption(text: &str, style: &CaptionStyle) -> Result<()> {
    native::check_caption(text, style)
}

pub fn words(text: &str) -> Vec<&str> {
    text.split(char::is_whitespace)
        .filter(|word| !word.is_empty())
        .collect()
}

pub fn word_range(text: &str, active: usize) -> Option<(usize, usize)> {
    let words = words(text);
    let word = words.get(active)?;
    let joined = words[..active]
        .iter()
        .map(|word| word.encode_utf16().count())
        .sum::<usize>()
        + active.saturating_sub(1);
    let offset = joined + usize::from(active > 0);
    let length = word.encode_utf16().count();
    (offset + length <= text.encode_utf16().count()).then_some((offset, length))
}
