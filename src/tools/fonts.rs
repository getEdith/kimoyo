use std::path::Path;
use std::sync::{Arc, OnceLock};

use anyhow::Result;
use fontdb::{Database, ID, Source, Style};
use skrifa::Font;
use skrifa::raw::model::attribute::Style as FaceStyle;
use skrifa::raw::types::NameId;

use crate::spec::Invalid;

pub const SANS: &[u8] = include_bytes!("../../assets/fonts/Geist-Regular.ttf");
pub const SANS_BOLD: &[u8] = include_bytes!("../../assets/fonts/Geist-Bold.ttf");
pub const MONO: &[u8] = include_bytes!("../../assets/fonts/GeistMono-Regular.ttf");
pub const SANS_FAMILY: &str = "Geist";
pub const MONO_FAMILY: &str = "Geist Mono";

pub const BUNDLED: &[&str] = &["sans", "bold", "mono"];

const FILE_EXTENSIONS: &[&str] = &["ttf", "otf", "ttc", "otc"];

const EMOJI_FAMILIES: &[&str] = &[
    "Apple Color Emoji",
    "Noto Color Emoji",
    "Segoe UI Emoji",
    "Twemoji Mozilla",
    "Twitter Color Emoji",
    "EmojiOne Color",
    "JoyPixels",
];

#[derive(Clone)]
pub struct Face {
    pub font: Font,
    pub embolden: bool,
    pub slant: bool,
}

impl Face {
    fn plain(font: Font) -> Self {
        Self {
            font,
            embolden: false,
            slant: false,
        }
    }

    pub fn bundled(bytes: &'static [u8], name: &str) -> Result<Self> {
        let font = Font::new(bytes, 0)
            .ok_or_else(|| anyhow::anyhow!("the embedded font {name} could not be read"))?;
        Ok(Self::plain(font))
    }

    fn styled(mut self, bold: bool, italic: bool) -> Self {
        let attributes = self.font.default_attributes();
        if bold && attributes.weight.value() < 600.0 {
            if let Some(heavier) = weight_instance(&self.font, 700.0) {
                self.font = heavier;
            } else {
                self.embolden = true;
            }
        }
        if italic && !is_slanted(&self.font) {
            self.slant = true;
        }
        self
    }
}

fn is_slanted(font: &Font) -> bool {
    font.default_attributes().style != FaceStyle::Normal
}

fn weight_instance(font: &Font, weight: f32) -> Option<Font> {
    let axis = font
        .axes()
        .iter()
        .find(|axis| axis.tag() == skrifa::Tag::new(b"wght"))?;
    let value = weight.clamp(axis.min_value(), axis.max_value());
    if value < 600.0 {
        return None;
    }
    Some(
        font.instance_builder()
            .variations([("wght", value)])
            .build(),
    )
}

pub fn is_bundled(name: &str) -> bool {
    BUNDLED.contains(&name)
}

pub fn resolve(name: &str, bold: bool, italic: bool) -> Result<Face> {
    let trimmed = name.trim();
    if !looks_like_path(trimmed) {
        if let Some((first, rest)) = trimmed.split_once(',') {
            return resolve(first, bold, italic).or_else(|_| resolve(rest, bold, italic));
        }
    }
    match trimmed {
        "sans" if bold => return Ok(Face::bundled(SANS_BOLD, SANS_FAMILY)?.styled(false, italic)),
        "sans" => return Ok(Face::bundled(SANS, SANS_FAMILY)?.styled(false, italic)),
        "bold" => return Ok(Face::bundled(SANS_BOLD, SANS_FAMILY)?.styled(false, italic)),
        "mono" => return Ok(Face::bundled(MONO, MONO_FAMILY)?.styled(bold, italic)),
        _ => {}
    }
    if trimmed.is_empty() {
        return Err(Invalid("the font name is empty".to_owned()).into());
    }
    if looks_like_path(trimmed) {
        return from_file(Path::new(trimmed), bold, italic);
    }
    let database = system();
    let Some(id) = find(database, trimmed, bold, italic) else {
        return Err(Invalid(format!(
            "font `{trimmed}` is not installed; use sans, bold, mono, an installed font family, full name or PostScript name, or a path to a .ttf, .otf or .ttc file"
        ))
        .into());
    };
    let font = load_face(database, id)
        .ok_or_else(|| Invalid(format!("font `{trimmed}` could not be read")))?;
    Ok(Face::plain(font).styled(bold, italic))
}

fn looks_like_path(name: &str) -> bool {
    name.contains('/')
        || name.contains('\\')
        || Path::new(name).extension().is_some_and(|ext| {
            FILE_EXTENSIONS.contains(&ext.to_string_lossy().to_ascii_lowercase().as_str())
        })
}

fn from_file(path: &Path, bold: bool, italic: bool) -> Result<Face> {
    let bytes = std::fs::read(path).map_err(|error| {
        Invalid(format!(
            "cannot read the font file {}: {error}",
            path.display()
        ))
    })?;
    let shared: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(bytes);
    let mut faces = Vec::new();
    for index in 0..256 {
        let Some(font) = Font::new(shared.clone(), index) else {
            break;
        };
        faces.push(font);
    }
    if faces.is_empty() {
        return Err(Invalid(format!(
            "{} is not a TrueType or OpenType font",
            path.display()
        ))
        .into());
    }
    let target = if bold { 700.0 } else { 400.0 };
    let best = faces
        .into_iter()
        .min_by(|a, b| {
            face_score(a, target, italic)
                .partial_cmp(&face_score(b, target, italic))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .ok_or_else(|| Invalid(format!("{} has no usable face", path.display())))?;
    Ok(Face::plain(best).styled(bold, italic))
}

fn face_score(font: &Font, target: f32, italic: bool) -> f32 {
    let attributes = font.default_attributes();
    let style_miss = if is_slanted(font) == italic {
        0.0
    } else {
        10_000.0
    };
    style_miss + (attributes.weight.value() - target).abs()
}

fn system() -> &'static Database {
    static SYSTEM: OnceLock<Database> = OnceLock::new();
    SYSTEM.get_or_init(|| {
        let mut database = Database::new();
        database.load_system_fonts();
        database
    })
}

fn load_face(database: &Database, id: ID) -> Option<Font> {
    let (source, index) = database.face_source(id)?;
    match source {
        Source::Binary(data) | Source::SharedFile(_, data) => Font::new(data, index),
        Source::File(path) => {
            let bytes = std::fs::read(path).ok()?;
            Font::new(bytes, index)
        }
    }
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
        || a.chars()
            .filter(|c| !c.is_whitespace())
            .flat_map(char::to_lowercase)
            .eq(b
                .chars()
                .filter(|c| !c.is_whitespace())
                .flat_map(char::to_lowercase))
}

fn find(database: &Database, name: &str, bold: bool, italic: bool) -> Option<ID> {
    if let Some(id) = best_in_family(database, name, bold, italic) {
        return Some(id);
    }
    let exact = database
        .faces()
        .find(|face| same(&face.post_script_name, name))
        .map(|face| face.id)
        .or_else(|| full_name_match(database, name))?;
    Some(sibling(database, exact, bold, italic).unwrap_or(exact))
}

fn full_name_match(database: &Database, name: &str) -> Option<ID> {
    database.faces().find_map(|face| {
        let font = load_face(database, face.id)?;
        let names = font.names();
        let full = names.get(NameId::FULL_NAME)?;
        full.iter()
            .any(|entry| same(&entry.name().to_string(), name))
            .then_some(face.id)
    })
}

fn family_matches(info: &fontdb::FaceInfo, family: &str) -> bool {
    info.families.iter().any(|(name, _)| same(name, family))
}

fn weight_distance(weight: u16, target: u16) -> u32 {
    u32::from(weight.abs_diff(target))
}

fn best_in_family(database: &Database, family: &str, bold: bool, italic: bool) -> Option<ID> {
    let target = if bold { 700 } else { 400 };
    database
        .faces()
        .filter(|info| family_matches(info, family))
        .min_by_key(|info| {
            let style_miss = u32::from((info.style != Style::Normal) != italic) * 10_000;
            let stretch_miss = u32::from(info.stretch != fontdb::Stretch::Normal) * 1_000;
            style_miss + stretch_miss + weight_distance(info.weight.0, target)
        })
        .map(|info| info.id)
}

fn sibling(database: &Database, id: ID, bold: bool, italic: bool) -> Option<ID> {
    let info = database.face(id)?;
    let face_bold = info.weight.0 >= 600;
    let face_italic = info.style != Style::Normal;
    if (!bold || face_bold) && (!italic || face_italic) {
        return None;
    }
    let family = info.families.first()?.0.clone();
    let want_italic = italic || face_italic;
    let want_bold = bold || face_bold;
    let candidate = best_in_family(database, &family, want_bold, want_italic)?;
    let found = database.face(candidate)?;
    let improves_weight = !bold || found.weight.0 >= 600;
    let improves_style = !italic || found.style != Style::Normal;
    (improves_weight || improves_style).then_some(candidate)
}

pub fn emoji() -> Option<&'static Face> {
    static EMOJI: OnceLock<Option<Face>> = OnceLock::new();
    EMOJI
        .get_or_init(|| {
            if cfg!(target_os = "macos") {
                let path = Path::new("/System/Library/Fonts/Apple Color Emoji.ttc");
                if path.exists() {
                    let mut database = Database::new();
                    if database.load_font_file(path).is_ok() {
                        if let Some(info) = database.faces().next() {
                            if let Some(font) = load_face(&database, info.id) {
                                return Some(Face::plain(font));
                            }
                        }
                    }
                }
            }
            let database = system();
            EMOJI_FAMILIES.iter().find_map(|family| {
                let id = best_in_family(database, family, false, false)?;
                load_face(database, id).map(Face::plain)
            })
        })
        .as_ref()
}

pub fn fallback(bold: bool) -> Result<Face> {
    Face::bundled(if bold { SANS_BOLD } else { SANS }, SANS_FAMILY)
}
