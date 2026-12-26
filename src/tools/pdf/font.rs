use std::collections::BTreeMap;
use std::fmt::Write as _;

use anyhow::{Result, anyhow};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};
use subsetter::GlyphRemapper;
use ttf_parser::{Face, GlyphId};

use crate::tools::fonts;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face3 {
    Regular,
    Bold,
    Mono,
}

pub struct Font {
    data: &'static [u8],
    face: Face<'static>,
    scale: f32,
    base: &'static str,
    remapper: GlyphRemapper,
    text: BTreeMap<u16, String>,
    pub id: ObjectId,
}

impl Font {
    pub fn new(doc: &mut Document, kind: Face3) -> Result<Self> {
        let (data, base) = match kind {
            Face3::Regular => (fonts::SANS, "Geist-Regular"),
            Face3::Bold => (fonts::SANS_BOLD, "Geist-Bold"),
            Face3::Mono => (fonts::MONO, "GeistMono-Regular"),
        };
        let face = Face::parse(data, 0)
            .map_err(|error| anyhow!("failed to read the {base} font: {error}"))?;
        let scale = 1000.0 / f32::from(face.units_per_em());
        Ok(Self {
            data,
            face,
            scale,
            base,
            remapper: GlyphRemapper::new(),
            text: BTreeMap::new(),
            id: doc.new_object_id(),
        })
    }

    pub fn used(&self) -> bool {
        self.remapper.num_gids() > 1
    }

    pub fn has(&self, c: char) -> bool {
        self.face.glyph_index(c).is_some()
    }

    fn glyph(&self, c: char) -> Option<GlyphId> {
        if c.is_control() {
            return None;
        }
        self.face
            .glyph_index(c)
            .or_else(|| self.face.glyph_index('?'))
    }

    fn advance(&self, glyph: GlyphId) -> f32 {
        self.face
            .glyph_hor_advance(glyph)
            .map_or(0.0, |advance| f32::from(advance) * self.scale)
    }

    pub fn width(&self, text: &str, size: f32) -> f32 {
        text.chars()
            .map(normalize)
            .filter_map(|c| self.glyph(c))
            .map(|glyph| self.advance(glyph))
            .sum::<f32>()
            * size
            / 1000.0
    }

    pub fn ascent(&self, size: f32) -> f32 {
        f32::from(self.face.ascender()) * self.scale * size / 1000.0
    }

    pub fn line_height(&self, size: f32) -> f32 {
        let units = i32::from(self.face.ascender()) - i32::from(self.face.descender())
            + i32::from(self.face.line_gap());
        units as f32 * self.scale * size / 1000.0
    }

    pub fn cap_height(&self, size: f32) -> f32 {
        f32::from(self.face.capital_height().unwrap_or(700)) * self.scale * size / 1000.0
    }

    pub fn encode(&mut self, text: &str) -> String {
        let mut hex = String::with_capacity(text.len() * 4 + 2);
        hex.push('<');
        for c in text.chars().map(normalize) {
            let Some(glyph) = self.glyph(c) else {
                continue;
            };
            let new = self.remapper.remap(glyph.0);
            self.text.entry(new).or_insert_with(|| c.to_string());
            let _ = write!(hex, "{new:04X}");
        }
        hex.push('>');
        hex
    }

    pub fn embed(&self, doc: &mut Document) -> Result<()> {
        let subset = subsetter::subset(self.data, 0, &self.remapper)
            .map_err(|error| anyhow!("failed to subset the {} font: {error:?}", self.base))?;
        let tag: String = {
            let mut hash: u32 = 2_166_136_261;
            for gid in self.remapper.remapped_gids() {
                hash = (hash ^ u32::from(gid)).wrapping_mul(16_777_619);
            }
            (0..6)
                .map(|index| char::from(b'A' + ((hash >> (index * 5)) % 26) as u8))
                .collect()
        };
        let name = format!("{tag}+{}", self.base);
        let length = subset.len() as i64;
        let mut file = Stream::new(dictionary! { "Length1" => length }, subset);
        drop(file.compress());
        let file_id = doc.add_object(file);
        let bbox = self.face.global_bounding_box();
        let units = |value: i16| Object::Integer((f32::from(value) * self.scale).round() as i64);
        let descriptor = dictionary! {
            "Type" => "FontDescriptor",
            "FontName" => Object::Name(name.clone().into_bytes()),
            "Flags" => 32,
            "FontBBox" => vec![units(bbox.x_min), units(bbox.y_min), units(bbox.x_max), units(bbox.y_max)],
            "ItalicAngle" => 0,
            "Ascent" => units(self.face.ascender()),
            "Descent" => units(self.face.descender()),
            "CapHeight" => units(self.face.capital_height().unwrap_or(700)),
            "StemV" => 80,
            "FontFile2" => file_id,
        };
        let descriptor_id = doc.add_object(descriptor);
        let widths: Vec<Object> = self
            .remapper
            .remapped_gids()
            .map(|old| Object::Integer(self.advance(GlyphId(old)).round() as i64))
            .collect();
        let cid_font = dictionary! {
            "Type" => "Font",
            "Subtype" => "CIDFontType2",
            "BaseFont" => Object::Name(name.clone().into_bytes()),
            "CIDSystemInfo" => dictionary! {
                "Registry" => Object::string_literal("Adobe"),
                "Ordering" => Object::string_literal("Identity"),
                "Supplement" => 0,
            },
            "FontDescriptor" => descriptor_id,
            "W" => vec![Object::Integer(0), Object::Array(widths)],
            "CIDToGIDMap" => "Identity",
        };
        let cid_id = doc.add_object(cid_font);
        let to_unicode = doc.add_object(Stream::new(Dictionary::new(), self.cmap().into_bytes()));
        doc.objects.insert(
            self.id,
            Object::Dictionary(dictionary! {
                "Type" => "Font",
                "Subtype" => "Type0",
                "BaseFont" => Object::Name(name.into_bytes()),
                "Encoding" => "Identity-H",
                "DescendantFonts" => vec![Object::Reference(cid_id)],
                "ToUnicode" => to_unicode,
            }),
        );
        Ok(())
    }

    fn cmap(&self) -> String {
        let mut cmap = String::from(
            "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
        );
        let entries: Vec<(&u16, &String)> = self.text.iter().collect();
        for chunk in entries.chunks(100) {
            let _ = writeln!(cmap, "{} beginbfchar", chunk.len());
            for (gid, text) in chunk {
                let utf16 = text.encode_utf16().fold(String::new(), |mut acc, unit| {
                    let _ = write!(acc, "{unit:04X}");
                    acc
                });
                let _ = writeln!(cmap, "<{gid:04X}> <{utf16}>");
            }
            cmap.push_str("endbfchar\n");
        }
        cmap.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
        cmap
    }
}

fn normalize(c: char) -> char {
    match c {
        '\t' | '\u{2028}' | '\u{2029}' => ' ',
        other => other,
    }
}

pub struct Fonts {
    pub regular: Font,
    pub bold: Font,
    pub mono: Font,
}

impl Fonts {
    pub fn new(doc: &mut Document) -> Result<Self> {
        Ok(Self {
            regular: Font::new(doc, Face3::Regular)?,
            bold: Font::new(doc, Face3::Bold)?,
            mono: Font::new(doc, Face3::Mono)?,
        })
    }

    pub fn get(&self, face: Face3) -> &Font {
        match face {
            Face3::Regular => &self.regular,
            Face3::Bold => &self.bold,
            Face3::Mono => &self.mono,
        }
    }

    pub fn get_mut(&mut self, face: Face3) -> &mut Font {
        match face {
            Face3::Regular => &mut self.regular,
            Face3::Bold => &mut self.bold,
            Face3::Mono => &mut self.mono,
        }
    }

    pub fn resource_dict(&self) -> Dictionary {
        let mut dict = Dictionary::new();
        for (key, font) in [
            ("F1", &self.regular),
            ("F2", &self.bold),
            ("F3", &self.mono),
        ] {
            if font.used() {
                dict.set(key, Object::Reference(font.id));
            }
        }
        dict
    }

    pub fn embed(&self, doc: &mut Document) -> Result<()> {
        for font in [&self.regular, &self.bold, &self.mono] {
            if font.used() {
                font.embed(doc)?;
            }
        }
        Ok(())
    }
}

pub fn key(face: Face3) -> &'static str {
    match face {
        Face3::Regular => "F1",
        Face3::Bold => "F2",
        Face3::Mono => "F3",
    }
}
