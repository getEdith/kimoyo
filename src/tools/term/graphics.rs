use std::collections::BTreeMap;
use std::io::{self, Write};

use anyhow::{Context, Result};
use base64::Engine as _;
use image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
use image::imageops::FilterType;
use image::{ExtendedColorType, ImageEncoder as _, RgbaImage};

pub const PROTOCOLS: &[&str] = &["auto", "kitty", "iterm", "sixel", "blocks"];

const KITTY_CHUNK: usize = 4096;
const DEFAULT_CELL: (u32, u32) = (10, 20);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    Kitty,
    Iterm,
    Sixel,
    Blocks,
}

impl Protocol {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Kitty => "kitty",
            Self::Iterm => "iterm",
            Self::Sixel => "sixel",
            Self::Blocks => "blocks",
        }
    }

    pub fn pick(choice: &str) -> Self {
        match choice {
            "kitty" => Self::Kitty,
            "iterm" => Self::Iterm,
            "sixel" => Self::Sixel,
            "blocks" => Self::Blocks,
            _ => Self::detect(&|key| std::env::var(key).ok()),
        }
    }

    pub fn detect(env: &dyn Fn(&str) -> Option<String>) -> Self {
        let term = env("TERM").unwrap_or_default().to_ascii_lowercase();
        let program = env("TERM_PROGRAM").unwrap_or_default().to_ascii_lowercase();
        let lc_terminal = env("LC_TERMINAL").unwrap_or_default().to_ascii_lowercase();
        if env("TMUX").is_some() || term.starts_with("screen") {
            return Self::Blocks;
        }
        if env("KITTY_WINDOW_ID").is_some()
            || term.contains("kitty")
            || term.contains("ghostty")
            || program == "ghostty"
            || env("KONSOLE_VERSION").is_some()
        {
            return Self::Kitty;
        }
        if program == "iterm.app"
            || lc_terminal == "iterm2"
            || program == "wezterm"
            || program == "mintty"
            || program == "warpterminal"
            || env("WEZTERM_EXECUTABLE").is_some()
        {
            return Self::Iterm;
        }
        if term.contains("foot")
            || term.contains("mlterm")
            || term.contains("yaft")
            || term.contains("sixel")
            || program == "contour"
            || env("WT_SESSION").is_some()
        {
            return Self::Sixel;
        }
        Self::Blocks
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colors {
    True,
    Ansi256,
}

impl Colors {
    pub fn detect(env: &dyn Fn(&str) -> Option<String>) -> Self {
        let colorterm = env("COLORTERM").unwrap_or_default().to_ascii_lowercase();
        let program = env("TERM_PROGRAM").unwrap_or_default().to_ascii_lowercase();
        let term = env("TERM").unwrap_or_default().to_ascii_lowercase();
        if colorterm == "truecolor"
            || colorterm == "24bit"
            || term.contains("direct")
            || term.contains("kitty")
            || term.contains("ghostty")
            || env("KITTY_WINDOW_ID").is_some()
            || env("WT_SESSION").is_some()
            || matches!(
                program.as_str(),
                "iterm.app" | "wezterm" | "vscode" | "ghostty" | "warpterminal" | "hyper"
            )
        {
            Self::True
        } else {
            Self::Ansi256
        }
    }

    pub fn current() -> Self {
        Self::detect(&|key| std::env::var(key).ok())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Screen {
    pub cols: u16,
    pub rows: u16,
    pub cell: (u32, u32),
}

impl Screen {
    pub fn current() -> Self {
        match crossterm::terminal::window_size() {
            Ok(size) if size.columns > 0 && size.rows > 0 => {
                let cell = if size.width > 0 && size.height > 0 {
                    (
                        (u32::from(size.width) / u32::from(size.columns)).max(1),
                        (u32::from(size.height) / u32::from(size.rows)).max(1),
                    )
                } else {
                    DEFAULT_CELL
                };
                Self {
                    cols: size.columns,
                    rows: size.rows,
                    cell,
                }
            }
            _ => Self {
                cols: 80,
                rows: 24,
                cell: DEFAULT_CELL,
            },
        }
    }
}

pub fn terminal_size() -> Option<(u16, u16)> {
    crossterm::terminal::window_size()
        .ok()
        .filter(|size| size.columns > 0 && size.rows > 0)
        .map(|size| (size.columns, size.rows))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    pub cols: u16,
    pub rows: u16,
    pub width: u32,
    pub height: u32,
}

pub fn fit(
    size: (f64, f64),
    protocol: Protocol,
    cell: (u32, u32),
    max_cols: u16,
    max_rows: Option<u16>,
    grow: bool,
) -> Placement {
    let (width, height) = (size.0.max(1.0), size.1.max(1.0));
    let (cell_w, cell_h) = match protocol {
        Protocol::Blocks => (1.0, 2.0),
        _ => (f64::from(cell.0.max(1)), f64::from(cell.1.max(1))),
    };
    let native_cols = (width / cell_w).ceil().max(1.0);
    let mut cols = f64::from(max_cols.max(1));
    if !grow {
        cols = cols.min(native_cols);
    }
    let mut rows = cols * cell_w * height / width / cell_h;
    if let Some(limit) = max_rows {
        let limit = f64::from(limit.max(1));
        if rows > limit {
            rows = limit;
            cols = (rows * cell_h * width / height / cell_w).max(1.0);
        }
    }
    let cols = cols.floor().max(1.0);
    let rows = rows.ceil().max(1.0);
    let pixel_w = (cols * cell_w).round().max(1.0);
    let pixel_h = (pixel_w * height / width).round().clamp(1.0, rows * cell_h);
    Placement {
        cols: cols as u16,
        rows: rows as u16,
        width: pixel_w as u32,
        height: pixel_h as u32,
    }
}

pub fn scaled(image: &RgbaImage, placement: Placement, protocol: Protocol) -> RgbaImage {
    let (width, height) = (placement.width, placement.height);
    let shrink_only = matches!(protocol, Protocol::Kitty | Protocol::Iterm);
    if image.dimensions() == (width, height)
        || (shrink_only && image.width() <= width && image.height() <= height)
    {
        return image.clone();
    }
    let filter = if width < image.width() {
        FilterType::Triangle
    } else {
        FilterType::CatmullRom
    };
    image::imageops::resize(image, width, height, filter)
}

pub fn draw(
    out: &mut impl Write,
    image: &RgbaImage,
    protocol: Protocol,
    placement: Placement,
    origin: Option<(u16, u16)>,
) -> Result<()> {
    let picture = scaled(image, placement, protocol);
    if let Some((x, y)) = origin {
        write!(out, "\x1b[{};{}H", y + 1, x + 1)?;
    }
    match protocol {
        Protocol::Kitty => kitty(out, &picture, placement)?,
        Protocol::Iterm => iterm(out, &picture, placement)?,
        Protocol::Sixel => sixel(out, &picture)?,
        Protocol::Blocks => blocks(out, &picture, Colors::current(), origin)?,
    }
    Ok(())
}

fn png(image: &RgbaImage) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    PngEncoder::new_with_quality(&mut bytes, CompressionType::Fast, PngFilter::Adaptive)
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            ExtendedColorType::Rgba8,
        )
        .context("failed to encode the picture for the terminal")?;
    Ok(bytes)
}

pub fn kitty_clear(out: &mut impl Write) -> io::Result<()> {
    out.write_all(b"\x1b_Ga=d,d=A,q=2\x1b\\")
}

fn kitty(out: &mut impl Write, image: &RgbaImage, placement: Placement) -> Result<()> {
    let encoded = base64::engine::general_purpose::STANDARD.encode(png(image)?);
    let chunks: Vec<&[u8]> = encoded.as_bytes().chunks(KITTY_CHUNK).collect();
    let last = chunks.len().saturating_sub(1);
    for (index, chunk) in chunks.iter().enumerate() {
        let more = u8::from(index < last);
        if index == 0 {
            write!(
                out,
                "\x1b_Ga=T,f=100,q=2,c={},r={},m={more};",
                placement.cols, placement.rows
            )?;
        } else {
            write!(out, "\x1b_Gm={more};")?;
        }
        out.write_all(chunk)?;
        out.write_all(b"\x1b\\")?;
    }
    Ok(())
}

fn iterm(out: &mut impl Write, image: &RgbaImage, placement: Placement) -> Result<()> {
    let bytes = png(image)?;
    write!(
        out,
        "\x1b]1337;File=inline=1;size={};width={};height={};preserveAspectRatio=1:",
        bytes.len(),
        placement.cols,
        placement.rows
    )?;
    out.write_all(
        base64::engine::general_purpose::STANDARD
            .encode(&bytes)
            .as_bytes(),
    )?;
    out.write_all(b"\x07")?;
    Ok(())
}

fn ansi256(r: u8, g: u8, b: u8) -> u8 {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    let nearest = |value: u8| -> usize {
        LEVELS
            .iter()
            .enumerate()
            .min_by_key(|(_, level)| level.abs_diff(value))
            .map_or(0, |(index, _)| index)
    };
    let (ri, gi, bi) = (nearest(r), nearest(g), nearest(b));
    let cube = [LEVELS[ri], LEVELS[gi], LEVELS[bi]];
    let distance = |c: [u8; 3]| -> u32 {
        c.iter()
            .zip([r, g, b])
            .map(|(a, b)| u32::from(a.abs_diff(b)).pow(2))
            .sum()
    };
    let average = (u32::from(r) + u32::from(g) + u32::from(b)) / 3;
    let gray_index = ((average.saturating_sub(8)) / 10).min(23) as u8;
    let gray_level = 8 + gray_index * 10;
    if distance([gray_level; 3]) < distance(cube) {
        232 + gray_index
    } else {
        16 + 36 * ri as u8 + 6 * gi as u8 + bi as u8
    }
}

fn color_code(colors: Colors, ground: u8, rgb: [u8; 3]) -> String {
    match colors {
        Colors::True => format!("\x1b[{ground}8;2;{};{};{}m", rgb[0], rgb[1], rgb[2]),
        Colors::Ansi256 => format!("\x1b[{ground}8;5;{}m", ansi256(rgb[0], rgb[1], rgb[2])),
    }
}

pub fn blocks(
    out: &mut impl Write,
    image: &RgbaImage,
    colors: Colors,
    origin: Option<(u16, u16)>,
) -> Result<()> {
    let (width, height) = image.dimensions();
    let visible = |x: u32, y: u32| -> Option<[u8; 3]> {
        if y >= height {
            return None;
        }
        let [r, g, b, a] = image.get_pixel(x, y).0;
        (a >= 128).then_some([r, g, b])
    };
    let mut line = String::new();
    for (row, y) in (0..height).step_by(2).enumerate() {
        line.clear();
        if let Some((x, top)) = origin {
            line.push_str(&format!(
                "\x1b[{};{}H",
                u32::from(top) + row as u32 + 1,
                x + 1
            ));
        }
        let mut last = None;
        for x in 0..width {
            let upper = visible(x, y);
            let lower = visible(x, y + 1);
            let (fg, bg, glyph) = match (upper, lower) {
                (Some(top), Some(bottom)) if top == bottom => (None, Some(top), ' '),
                (Some(top), Some(bottom)) => (Some(top), Some(bottom), '\u{2580}'),
                (Some(top), None) => (Some(top), None, '\u{2580}'),
                (None, Some(bottom)) => (Some(bottom), None, '\u{2584}'),
                (None, None) => (None, None, ' '),
            };
            if last != Some((fg, bg)) {
                line.push_str("\x1b[0m");
                if let Some(color) = fg {
                    line.push_str(&color_code(colors, 3, color));
                }
                if let Some(color) = bg {
                    line.push_str(&color_code(colors, 4, color));
                }
                last = Some((fg, bg));
            }
            line.push(glyph);
        }
        line.push_str("\x1b[0m");
        if origin.is_none() {
            line.push('\n');
        }
        out.write_all(line.as_bytes())?;
    }
    Ok(())
}

fn sixel(out: &mut impl Write, image: &RgbaImage) -> Result<()> {
    let (width, height) = image.dimensions();
    let opaque: Vec<u8> = image
        .pixels()
        .flat_map(|pixel| {
            let [r, g, b, _] = pixel.0;
            [r, g, b, 255]
        })
        .collect();
    let quant = color_quant::NeuQuant::new(10, 255, &opaque);
    let palette = quant.color_map_rgb();
    let indices: Vec<Option<u8>> = image
        .pixels()
        .map(|pixel| (pixel.0[3] >= 128).then(|| quant.index_of(&pixel.0) as u8))
        .collect();
    let mut body = String::with_capacity((width * height) as usize / 2);
    body.push_str(&format!("\x1bP0;1;0q\"1;1;{width};{height}"));
    for (index, rgb) in palette.as_chunks::<3>().0.iter().enumerate() {
        let percent = |value: u8| u32::from(value) * 100 / 255;
        body.push_str(&format!(
            "#{index};2;{};{};{}",
            percent(rgb[0]),
            percent(rgb[1]),
            percent(rgb[2])
        ));
    }
    let width_usize = width as usize;
    for band in (0..height).step_by(6) {
        let mut rows: BTreeMap<u8, Vec<u8>> = BTreeMap::new();
        for offset in 0..6u32 {
            let y = band + offset;
            if y >= height {
                break;
            }
            let start = (y * width) as usize;
            for (x, slot) in indices[start..start + width_usize].iter().enumerate() {
                if let Some(color) = slot {
                    rows.entry(*color).or_insert_with(|| vec![0; width_usize])[x] |= 1 << offset;
                }
            }
        }
        let mut first = true;
        for (color, bits) in &rows {
            if !first {
                body.push('$');
            }
            first = false;
            body.push_str(&format!("#{color}"));
            push_run_length(&mut body, bits);
        }
        body.push('-');
    }
    body.push_str("\x1b\\");
    out.write_all(body.as_bytes())?;
    Ok(())
}

fn push_run_length(body: &mut String, bits: &[u8]) {
    let mut index = 0;
    while index < bits.len() {
        let value = bits[index];
        let mut run = 1;
        while index + run < bits.len() && bits[index + run] == value {
            run += 1;
        }
        let glyph = char::from(63 + value);
        if run > 3 {
            body.push_str(&format!("!{run}{glyph}"));
        } else {
            for _ in 0..run {
                body.push(glyph);
            }
        }
        index += run;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_of(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |key| {
            pairs
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| (*value).to_owned())
        }
    }

    #[test]
    fn detects_protocols_from_the_environment() {
        assert_eq!(
            Protocol::detect(&env_of(&[("KITTY_WINDOW_ID", "1")])),
            Protocol::Kitty
        );
        assert_eq!(
            Protocol::detect(&env_of(&[("TERM", "xterm-ghostty")])),
            Protocol::Kitty
        );
        assert_eq!(
            Protocol::detect(&env_of(&[("TERM_PROGRAM", "iTerm.app")])),
            Protocol::Iterm
        );
        assert_eq!(
            Protocol::detect(&env_of(&[("TERM_PROGRAM", "WezTerm")])),
            Protocol::Iterm
        );
        assert_eq!(
            Protocol::detect(&env_of(&[("TERM", "foot")])),
            Protocol::Sixel
        );
        assert_eq!(
            Protocol::detect(&env_of(&[("TERM", "xterm-256color")])),
            Protocol::Blocks
        );
        assert_eq!(
            Protocol::detect(&env_of(&[
                ("TERM_PROGRAM", "iTerm.app"),
                ("TMUX", "/tmp/x")
            ])),
            Protocol::Blocks
        );
        assert_eq!(
            Colors::detect(&env_of(&[("COLORTERM", "truecolor")])),
            Colors::True
        );
        assert_eq!(
            Colors::detect(&env_of(&[("TERM", "xterm-256color")])),
            Colors::Ansi256
        );
    }

    #[test]
    fn fits_inside_the_screen() {
        let wide = fit(
            (1000.0, 500.0),
            Protocol::Blocks,
            (10, 20),
            80,
            Some(24),
            false,
        );
        assert_eq!(
            (wide.cols, wide.rows, wide.width, wide.height),
            (80, 20, 80, 40)
        );
        let tall = fit(
            (500.0, 1000.0),
            Protocol::Blocks,
            (10, 20),
            80,
            Some(24),
            false,
        );
        assert_eq!((tall.cols, tall.rows), (24, 24));
        assert_eq!(tall.height, 48);
        let small = fit((20.0, 10.0), Protocol::Kitty, (10, 20), 80, Some(24), false);
        assert_eq!((small.cols, small.rows), (2, 1));
        let grown = fit((20.0, 10.0), Protocol::Kitty, (10, 20), 80, None, true);
        assert_eq!(
            (grown.cols, grown.rows, grown.width, grown.height),
            (80, 20, 800, 400)
        );
    }

    #[test]
    fn half_blocks_pair_rows() {
        let mut image = RgbaImage::new(2, 2);
        image.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        image.put_pixel(0, 1, image::Rgba([0, 0, 255, 255]));
        image.put_pixel(1, 0, image::Rgba([0, 255, 0, 255]));
        let mut out = Vec::new();
        blocks(&mut out, &image, Colors::True, None).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(
            text.contains("\x1b[38;2;255;0;0m\x1b[48;2;0;0;255m\u{2580}"),
            "{text:?}"
        );
        assert!(
            text.contains("\x1b[0m\x1b[38;2;0;255;0m\u{2580}"),
            "{text:?}"
        );
        assert!(text.ends_with("\x1b[0m\n"));
        assert_eq!(ansi256(255, 0, 0), 196);
        assert_eq!(ansi256(128, 128, 128), 244);
    }

    #[test]
    fn sixel_and_kitty_are_framed() {
        let image = RgbaImage::from_fn(7, 13, |x, y| {
            image::Rgba([(x * 30) as u8, (y * 15) as u8, 90, 255])
        });
        let mut out = Vec::new();
        sixel(&mut out, &image).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("\x1bP0;1;0q\"1;1;7;13#0;2;"));
        assert!(text.ends_with("-\x1b\\"));
        assert_eq!(text.matches('-').count(), 3);
        let placement = Placement {
            cols: 3,
            rows: 2,
            width: 7,
            height: 13,
        };
        let mut out = Vec::new();
        kitty(&mut out, &image, placement).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("\x1b_Ga=T,f=100,q=2,c=3,r=2,m=0;iVBOR"));
        let mut out = Vec::new();
        iterm(&mut out, &image, placement).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("\x1b]1337;File=inline=1;size="));
        assert!(text.ends_with('\x07'));
    }

    #[test]
    fn run_length_encodes_long_runs() {
        let mut body = String::new();
        push_run_length(&mut body, &[0, 0, 0, 0, 0, 1, 1, 63]);
        assert_eq!(body, "!5?@@~");
    }
}
