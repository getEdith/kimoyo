use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;

use anyhow::{Context, Result};
use serde_json::{Map, Value, json};
use ttf_parser::name_id;

use super::render::{self, Face, Metrics, esc, invalid, num, unsupported};
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, file, flag, int, out, short};
use crate::tools::image::{Encoding, Format, encode};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![Tool::new(
        "font-inspector",
        Category::Design,
        "Read a TTF, OTF or TTC font's names, metrics, glyph count, variable axes, OpenType features and script coverage, with an optional sample image",
        params![
            file("input", "Font file (TTF, OTF, TTC or OTC)").pos(),
            int("index", "Face index inside a collection", 0, 255).default("0"),
            flag("preview", "Also write a specimen image of the font (PNG unless `output` ends in .qoi, .ppm or .ff)"),
            short("sample", "Sample sentence for the specimen").len(1, 200).default("The quick brown fox jumps over the lazy dog"),
            out("Specimen image file (.png, or raw .qoi, .ppm or .ff); implies preview"),
        ],
        font_inspector,
    )
         .examples(examples![
             example("Names, metrics and coverage", r##"{"input":"{font}"}"##).expect("Geist Regular"),
             example("With a specimen image", r##"{"input":"{font}","sample":"Sphinx of black quartz, judge my vow","output":"{out}/specimen.png"}"##).expect("Specimen:"),
             example("Specimen as a raw QOI image", r##"{"input":"{font}","output":"{out}/specimen.qoi"}"##).expect("specimen.qoi"),
         ])
    .writes()
    .aliases(aliases![
        alias("font-info", "Show what is inside a font file"),
        alias("font-preview", "Render a specimen image of a font").preset(&[("preview", "true")]),
    ])]
}

const BLOCKS: &[(&str, u32, u32)] = &[
    ("Basic Latin", 0x20, 0x7e),
    ("Latin-1 Supplement", 0xa0, 0xff),
    ("Latin Extended-A", 0x100, 0x17f),
    ("Latin Extended-B", 0x180, 0x24f),
    ("Greek", 0x370, 0x3ff),
    ("Cyrillic", 0x400, 0x4ff),
    ("Armenian", 0x530, 0x58f),
    ("Hebrew", 0x590, 0x5ff),
    ("Arabic", 0x600, 0x6ff),
    ("Devanagari", 0x900, 0x97f),
    ("Bengali", 0x980, 0x9ff),
    ("Thai", 0xe00, 0xe7f),
    ("Georgian", 0x10a0, 0x10ff),
    ("Latin Extended Additional", 0x1e00, 0x1eff),
    ("General Punctuation", 0x2000, 0x206f),
    ("Currency Symbols", 0x20a0, 0x20cf),
    ("Letterlike Symbols", 0x2100, 0x214f),
    ("Arrows", 0x2190, 0x21ff),
    ("Mathematical Operators", 0x2200, 0x22ff),
    ("Box Drawing", 0x2500, 0x257f),
    ("Geometric Shapes", 0x25a0, 0x25ff),
    ("Hiragana", 0x3040, 0x309f),
    ("Katakana", 0x30a0, 0x30ff),
    ("CJK Unified Ideographs", 0x4e00, 0x9fff),
    ("Hangul Syllables", 0xac00, 0xd7af),
    ("Private Use Area", 0xe000, 0xf8ff),
    ("Emoji and Pictographs", 0x1f300, 0x1faff),
];

fn name(face: &ttf_parser::Face<'_>, id: u16) -> Option<String> {
    let names: Vec<ttf_parser::name::Name<'_>> = face
        .names()
        .into_iter()
        .filter(|entry| entry.name_id == id)
        .collect();
    names
        .iter()
        .filter(|entry| entry.is_unicode() && entry.language_id == 0x409)
        .chain(names.iter().filter(|entry| entry.is_unicode()))
        .find_map(ttf_parser::name::Name::to_string)
        .or_else(|| {
            names
                .iter()
                .find(|entry| {
                    entry.platform_id == ttf_parser::PlatformId::Macintosh && entry.encoding_id == 0
                })
                .map(|entry| entry.name.iter().map(|byte| char::from(*byte)).collect())
        })
        .filter(|text: &String| !text.trim().is_empty())
}

fn monospaced(face: &ttf_parser::Face<'_>) -> bool {
    if face.is_monospaced() {
        return true;
    }
    let advances: BTreeSet<u16> = ('!'..='~')
        .filter_map(|c| {
            face.glyph_index(c)
                .and_then(|id| face.glyph_hor_advance(id))
        })
        .collect();
    advances.len() == 1
}

fn features(
    table: Option<ttf_parser::opentype_layout::LayoutTable<'_>>,
    into: &mut BTreeSet<String>,
) {
    if let Some(table) = table {
        for feature in table.features {
            into.insert(feature.tag.to_string());
        }
    }
}

fn font_inspector(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let data = fs::read(&input).with_context(|| format!("failed to read {}", input.display()))?;
    if data.starts_with(b"wOFF") || data.starts_with(b"wOF2") {
        return Err(unsupported(
            "WOFF and WOFF2 fonts are compressed; convert them to TTF or OTF first",
        ));
    }
    let collection = ttf_parser::fonts_in_collection(&data);
    let index = args.uint("index")?;
    if collection.is_some_and(|count| index >= count) {
        return Err(invalid(format!(
            "`index` {index} is out of range; this collection has {} faces",
            collection.unwrap_or(1)
        )));
    }
    let face = ttf_parser::Face::parse(&data, index).map_err(|error| {
        unsupported(format!(
            "{} is not a readable font: {error}",
            input.display()
        ))
    })?;
    let family = name(&face, name_id::TYPOGRAPHIC_FAMILY)
        .or_else(|| name(&face, name_id::FAMILY))
        .unwrap_or_default();
    let subfamily = name(&face, name_id::TYPOGRAPHIC_SUBFAMILY)
        .or_else(|| name(&face, name_id::SUBFAMILY))
        .unwrap_or_default();
    let mut names = Map::new();
    for (key, id) in [
        ("family", name_id::FAMILY),
        ("subfamily", name_id::SUBFAMILY),
        ("full_name", name_id::FULL_NAME),
        ("postscript_name", name_id::POST_SCRIPT_NAME),
        ("version", name_id::VERSION),
        ("copyright", name_id::COPYRIGHT_NOTICE),
        ("trademark", name_id::TRADEMARK),
        ("manufacturer", name_id::MANUFACTURER),
        ("designer", name_id::DESIGNER),
        ("description", name_id::DESCRIPTION),
        ("vendor_url", name_id::VENDOR_URL),
        ("designer_url", name_id::DESIGNER_URL),
        ("license", name_id::LICENSE),
        ("license_url", name_id::LICENSE_URL),
        ("typographic_family", name_id::TYPOGRAPHIC_FAMILY),
        ("typographic_subfamily", name_id::TYPOGRAPHIC_SUBFAMILY),
    ] {
        if let Some(value) = name(&face, id) {
            drop(names.insert(key.to_owned(), Value::String(value)));
        }
    }
    let mut codepoints = BTreeSet::new();
    if let Some(cmap) = face.tables().cmap {
        for subtable in cmap.subtables {
            if subtable.is_unicode() {
                subtable.codepoints(|code| {
                    codepoints.insert(code);
                });
            }
        }
    }
    let coverage: Vec<Value> = BLOCKS
        .iter()
        .filter_map(|(block, start, end)| {
            let covered = codepoints.range(*start..=*end).count();
            (covered > 0).then(|| {
                let total = (end - start + 1) as usize;
                json!({ "block": block, "covered": covered, "total": total, "percent": (covered as f64 / total as f64 * 1000.0).round() / 10.0 })
            })
        })
        .collect();
    let axes: Vec<Value> = face
        .variation_axes()
        .into_iter()
        .map(|axis| {
            json!({
                "tag": axis.tag.to_string(),
                "name": name(&face, axis.name_id),
                "min": axis.min_value,
                "default": axis.def_value,
                "max": axis.max_value,
            })
        })
        .collect();
    let mut feature_tags = BTreeSet::new();
    features(face.tables().gsub, &mut feature_tags);
    features(face.tables().gpos, &mut feature_tags);
    let upem = face.units_per_em();
    let kind = if face.tables().glyf.is_some() {
        "TrueType outlines"
    } else if face.tables().cff.is_some() || face.tables().cff2.is_some() {
        "CFF outlines"
    } else {
        "bitmap or color glyphs"
    };
    let mut data_json = json!({
        "file": input.display().to_string(),
        "bytes": data.len(),
        "faces_in_file": collection.unwrap_or(1),
        "index": index,
        "family": family,
        "subfamily": subfamily,
        "names": names,
        "outlines": kind,
        "glyphs": face.number_of_glyphs(),
        "characters": codepoints.len(),
        "units_per_em": upem,
        "ascender": face.ascender(),
        "descender": face.descender(),
        "line_gap": face.line_gap(),
        "x_height": face.x_height(),
        "cap_height": face.capital_height(),
        "weight": face.weight().to_number(),
        "width_class": face.width().to_number(),
        "italic": face.is_italic(),
        "oblique": face.is_oblique(),
        "monospaced": monospaced(&face),
        "variable": face.is_variable(),
        "axes": axes,
        "features": feature_tags,
        "coverage": coverage,
        "embedding": format!("{:?}", face.permissions()),
        "color_glyphs": face.tables().colr.is_some() || face.tables().sbix.is_some() || face.tables().cbdt.is_some() || face.tables().svg.is_some(),
    });
    let mut lines = vec![
        format!("{family} {subfamily}"),
        format!(
            "{} glyphs, {} characters, {} units per em, {kind}",
            face.number_of_glyphs(),
            codepoints.len(),
            upem
        ),
        format!(
            "Weight {}, width class {}{}{}{}",
            face.weight().to_number(),
            face.width().to_number(),
            if face.is_italic() { ", italic" } else { "" },
            if monospaced(&face) {
                ", monospaced"
            } else {
                ""
            },
            if face.is_variable() { ", variable" } else { "" }
        ),
    ];
    if let Some(version) = names.get("version").and_then(Value::as_str) {
        lines.push(format!("Version: {version}"));
    }
    if let Some(designer) = names.get("designer").and_then(Value::as_str) {
        lines.push(format!("Designer: {designer}"));
    }
    if !axes_text(&face).is_empty() {
        lines.push(format!("Axes: {}", axes_text(&face)));
    }
    if !feature_tags.is_empty() {
        lines.push(format!(
            "Features: {}",
            feature_tags.iter().cloned().collect::<Vec<_>>().join(" ")
        ));
    }
    let blocks: Vec<String> = coverage
        .iter()
        .filter_map(|entry| {
            Some(format!(
                "{} {}%",
                entry["block"].as_str()?,
                entry["percent"]
            ))
        })
        .collect();
    lines.push(format!("Coverage: {}", blocks.join(", ")));
    if args.bool("preview") || args.has("output") {
        let raw = args
            .opt_path("output")
            .filter(|path| !path.is_dir())
            .and_then(|path| {
                path.extension()
                    .and_then(|ext| Format::raw(&ext.to_string_lossy()))
            });
        let ext = raw.map_or("png", Format::ext);
        let path = output::target(args, Some(&input), "font", "specimen", ext);
        let (svg, width, height) = specimen(
            &data,
            index,
            &face,
            &family,
            &subfamily,
            args.str("sample")?,
        )?;
        let db = render::font_db(&svg, Some(data.clone()));
        let tree = render::tree(&svg, db)?;
        let pixels = render::render_tree(&tree, width, height, None)?;
        let bytes = match raw {
            Some(raw) => encode(
                &image::DynamicImage::ImageRgba8(pixels),
                raw,
                Encoding::default(),
            )?,
            None => render::encode(&pixels, "png", 0)?,
        };
        output::write(&path, &bytes)?;
        if let Some(object) = data_json.as_object_mut() {
            drop(object.insert(
                "specimen".to_owned(),
                Value::String(path.display().to_string()),
            ));
        }
        let mut result = Output::written(std::slice::from_ref(&path), data_json);
        lines.push(format!("Specimen: {}", path.display()));
        result.text = lines.join("\n");
        return Ok(result);
    }
    Ok(Output::with(lines.join("\n"), data_json))
}

fn axes_text(face: &ttf_parser::Face<'_>) -> String {
    face.variation_axes()
        .into_iter()
        .map(|axis| format!("{} {}..{}", axis.tag, axis.min_value, axis.max_value))
        .collect::<Vec<_>>()
        .join(", ")
}

fn specimen(
    data: &[u8],
    index: u32,
    face: &ttf_parser::Face<'_>,
    family: &str,
    subfamily: &str,
    sample: &str,
) -> Result<(String, u32, u32)> {
    let mut db = resvg::usvg::fontdb::Database::new();
    db.load_font_data(data.to_vec());
    let info = db
        .faces()
        .find(|info| info.index == index)
        .or_else(|| db.faces().next())
        .ok_or_else(|| unsupported("the font has no usable face"))?;
    let css_family = info
        .families
        .first()
        .map_or_else(|| family.to_owned(), |(name, _)| name.clone());
    let weight = info.weight.0;
    let style = match info.style {
        resvg::usvg::fontdb::Style::Italic => "italic",
        resvg::usvg::fontdb::Style::Oblique => "oblique",
        resvg::usvg::fontdb::Style::Normal => "normal",
    };
    let metrics = Metrics::from_face(face.clone());
    let width = 1600.0;
    let margin = 64.0;
    let usable = width - margin * 2.0;
    let font = format!(
        "font-family=\"{}\" font-weight=\"{weight}\" font-style=\"{style}\"",
        esc(&css_family)
    );
    let mut body = String::new();
    let mut y = margin + 40.0;
    let _ = write!(
        body,
        "<text x=\"{margin}\" y=\"{}\" {} fill=\"#111827\">{}</text>",
        num(y),
        Face::Bold.attrs(40.0),
        esc(&format!("{family} {subfamily}"))
    );
    y += 34.0;
    let _ = write!(
        body,
        "<text x=\"{margin}\" y=\"{}\" {} fill=\"#6b7280\">{}</text>",
        num(y),
        Face::Sans.attrs(20.0),
        esc(&format!(
            "{} glyphs, {} units per em",
            face.number_of_glyphs(),
            face.units_per_em()
        ))
    );
    y += 28.0;
    let _ = write!(
        body,
        "<rect x=\"{margin}\" y=\"{}\" width=\"{}\" height=\"2\" fill=\"#e5e7eb\"/>",
        num(y),
        num(usable)
    );
    y += 24.0;
    let ascent = metrics.ascent().max(0.7);
    let descent = metrics.descent().max(0.2);
    let mut rows: Vec<(f64, String)> = Vec::new();
    for size in [96.0, 64.0, 40.0, 28.0, 20.0, 14.0] {
        for line in metrics.wrap(sample, size, usable).into_iter().take(3) {
            rows.push((size, line));
        }
    }
    for line in [
        "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
        "abcdefghijklmnopqrstuvwxyz",
        "0123456789 !?&@#$%()[]{}.,;:",
    ] {
        for wrapped in metrics.wrap(line, 36.0, usable) {
            rows.push((36.0, wrapped));
        }
    }
    for (size, line) in rows {
        y += ascent * size + 12.0;
        let _ = write!(
            body,
            "<text x=\"{margin}\" y=\"{}\" {font} font-size=\"{}\" fill=\"#111827\">{}</text>",
            num(y),
            num(size),
            esc(&line)
        );
        y += descent * size;
    }
    let height = (y + margin).ceil() as u32;
    let svg = format!(
        "{}<rect width=\"1600\" height=\"{height}\" fill=\"#ffffff\"/>{body}</svg>",
        render::svg_open(1600, height)
    );
    Ok((svg, 1600, height))
}

#[cfg(test)]
mod tests {
    use serde_json::Map;

    use super::*;
    use crate::spec::validate;
    use crate::tools::fonts;

    fn run(name: &str, args: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn inspects_and_previews_a_font() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("GeistMono.ttf");
        fs::write(&input, fonts::MONO).unwrap();
        let output = run(
            "font-inspector",
            json!({ "input": input.to_string_lossy(), "preview": true }),
        )
        .unwrap();
        assert_eq!(output.data["family"], "Geist Mono");
        assert_eq!(output.data["monospaced"], true);
        assert!(output.data["glyphs"].as_u64().unwrap() > 200);
        assert_eq!(output.data["coverage"][0]["block"], "Basic Latin");
        assert_eq!(output.data["coverage"][0]["percent"], 100.0);
        let specimen = image::open(&output.files[0]).unwrap();
        assert_eq!(specimen.width(), 1600);
        for name in ["specimen.qoi", "specimen.ppm"] {
            let target = dir.path().join(name);
            let raw = run(
                "font-inspector",
                json!({ "input": input.to_string_lossy(), "output": target.to_string_lossy() }),
            )
            .unwrap();
            assert_eq!(raw.files, vec![target.clone()]);
            let decoded = image::load_from_memory(&fs::read(&target).unwrap()).unwrap();
            assert!(
                decoded.to_rgb8() == specimen.to_rgb8(),
                "{name} differs from the PNG"
            );
        }
        let bad = dir.path().join("bad.ttf");
        fs::write(&bad, b"not a font at all").unwrap();
        let error = run("font-inspector", json!({ "input": bad.to_string_lossy() })).unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Unsupported>().is_some());
    }
}
