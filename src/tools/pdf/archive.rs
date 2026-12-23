use std::collections::{BTreeSet, HashSet};

use anyhow::{Context, Result};
#[cfg(target_os = "macos")]
use hayro::hayro_syntax::{Pdf, page::Page};
use lopdf::{Dictionary, Document, Object, Stream, StringFormat, dictionary};
use serde_json::json;

#[cfg(target_os = "macos")]
use super::common::open_bytes;
use super::common::{get_dict, load, name_of, page_ids, pdf_target, save, text_of, to_bytes};
use super::draw::inherited;
use super::layout::flatten_annotations;
#[cfg(target_os = "macos")]
use super::locate::page_text;
use super::ops::{annots, set_annots};
use super::raster::{Look, own_text, rasterize};
use super::render::open_pdf_bytes;
use crate::output::Output;
use crate::spec::Args;

const INVISIBLE: i64 = 1;
const HIDDEN: i64 = 1 << 1;
const PRINT: i64 = 1 << 2;
const NO_VIEW: i64 = 1 << 5;
const TOGGLE_NO_VIEW: i64 = 1 << 8;
const SRGB: &str = "sRGB IEC61966-2.1";

fn s15(value: f64) -> [u8; 4] {
    ((value * 65536.0).round() as i32).to_be_bytes()
}

fn xyz(x: f64, y: f64, z: f64) -> Vec<u8> {
    let mut tag = b"XYZ \0\0\0\0".to_vec();
    for value in [x, y, z] {
        tag.extend_from_slice(&s15(value));
    }
    tag
}

fn srgb_curve() -> Vec<u8> {
    let mut tag = b"curv\0\0\0\0".to_vec();
    let count: u32 = 1024;
    tag.extend_from_slice(&count.to_be_bytes());
    for index in 0..count {
        let v = f64::from(index) / f64::from(count - 1);
        let linear = if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        };
        tag.extend_from_slice(&((linear * 65535.0).round() as u16).to_be_bytes());
    }
    tag
}

fn description(text: &str) -> Vec<u8> {
    let mut tag = b"desc\0\0\0\0".to_vec();
    tag.extend_from_slice(&(text.len() as u32 + 1).to_be_bytes());
    tag.extend_from_slice(text.as_bytes());
    tag.push(0);
    tag.extend_from_slice(&[0; 8]);
    tag.extend_from_slice(&[0; 3]);
    tag.extend_from_slice(&[0; 67]);
    tag
}

fn notice(text: &str) -> Vec<u8> {
    let mut tag = b"text\0\0\0\0".to_vec();
    tag.extend_from_slice(text.as_bytes());
    tag.push(0);
    tag
}

pub fn srgb_profile() -> Vec<u8> {
    let curve = srgb_curve();
    let tags: [(&[u8; 4], Vec<u8>); 9] = [
        (b"desc", description(SRGB)),
        (b"cprt", notice("No copyright, use freely")),
        (b"wtpt", xyz(0.9642, 1.0, 0.8249)),
        (b"rXYZ", xyz(0.4361, 0.2225, 0.0139)),
        (b"gXYZ", xyz(0.3851, 0.7169, 0.0971)),
        (b"bXYZ", xyz(0.1431, 0.0606, 0.7141)),
        (b"rTRC", curve.clone()),
        (b"gTRC", curve.clone()),
        (b"bTRC", curve),
    ];
    let table = 4 + 12 * tags.len();
    let mut offset = 128 + table;
    let mut directory = (tags.len() as u32).to_be_bytes().to_vec();
    let mut data = Vec::new();
    for (signature, body) in &tags {
        directory.extend_from_slice(signature.as_slice());
        directory.extend_from_slice(&(offset as u32).to_be_bytes());
        directory.extend_from_slice(&(body.len() as u32).to_be_bytes());
        data.extend_from_slice(body);
        while !data.len().is_multiple_of(4) {
            data.push(0);
        }
        offset = 128 + table + data.len();
    }
    let size = 128 + table + data.len();
    let mut header = Vec::with_capacity(128);
    header.extend_from_slice(&(size as u32).to_be_bytes());
    header.extend_from_slice(&[0; 4]);
    header.extend_from_slice(&[0x02, 0x10, 0, 0]);
    header.extend_from_slice(b"mntrRGB XYZ ");
    for part in [2024u16, 1, 1, 0, 0, 0] {
        header.extend_from_slice(&part.to_be_bytes());
    }
    header.extend_from_slice(b"acsp");
    header.extend_from_slice(&[0; 24]);
    header.extend_from_slice(&[0; 4]);
    header.extend_from_slice(&s15(0.9642));
    header.extend_from_slice(&s15(1.0));
    header.extend_from_slice(&s15(0.8249));
    header.resize(128, 0);
    [header, directory, data].concat()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn xmp(title: &str, date: &str) -> String {
    let title = escape(title);
    format!(
        "<?xpacket begin=\"\u{FEFF}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\
<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\
<rdf:Description rdf:about=\"\" xmlns:pdfaid=\"http://www.aiim.org/pdfa/ns/id/\"><pdfaid:part>2</pdfaid:part><pdfaid:conformance>B</pdfaid:conformance></rdf:Description>\
<rdf:Description rdf:about=\"\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:format>application/pdf</dc:format><dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">{title}</rdf:li></rdf:Alt></dc:title></rdf:Description>\
<rdf:Description rdf:about=\"\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\"><xmp:CreateDate>{date}</xmp:CreateDate><xmp:ModifyDate>{date}</xmp:ModifyDate><xmp:MetadataDate>{date}</xmp:MetadataDate><xmp:CreatorTool>Kimoyo</xmp:CreatorTool></rdf:Description>\
<rdf:Description rdf:about=\"\" xmlns:pdf=\"http://ns.adobe.com/pdf/1.3/\"><pdf:Producer>Kimoyo</pdf:Producer></rdf:Description>\
</rdf:RDF></x:xmpmeta><?xpacket end=\"w\"?>"
    )
}

fn pdf_date(now: jiff::Timestamp) -> String {
    format!("D:{}Z", now.strftime("%Y%m%d%H%M%S"))
}

fn strip_disallowed(doc: &mut Document) -> Result<()> {
    let names = doc
        .catalog()
        .ok()
        .and_then(|catalog| catalog.get(b"Names").ok())
        .and_then(|names| get_dict(doc, names))
        .cloned();
    let catalog = doc.catalog_mut().context("the PDF has no catalog")?;
    for key in [&b"AA"[..], b"OpenAction", b"Perms"] {
        drop(catalog.remove(key));
    }
    if let Some(mut names) = names {
        for key in [&b"JavaScript"[..], b"EmbeddedFiles"] {
            drop(names.remove(key));
        }
        catalog.set("Names", names);
    }
    for page in page_ids(doc) {
        let mut kept = Vec::new();
        for item in annots(doc, page) {
            let Some(mut annot) = get_dict(doc, &item).cloned() else {
                continue;
            };
            let flags = annot.get(b"F").and_then(Object::as_i64).unwrap_or(0);
            if flags & (HIDDEN | NO_VIEW) != 0 {
                continue;
            }
            annot.set("F", (flags | PRINT) & !(INVISIBLE | TOGGLE_NO_VIEW));
            drop(annot.remove(b"AA"));
            let scripted = annot
                .get(b"A")
                .ok()
                .and_then(|action| get_dict(doc, action))
                .and_then(|action| action.get(b"S").ok())
                .and_then(name_of)
                .is_some_and(|kind| matches!(kind.as_str(), "JavaScript" | "Launch"));
            if scripted {
                drop(annot.remove(b"A"));
            }
            if let Ok(id) = item.as_reference() {
                doc.objects.insert(id, Object::Dictionary(annot));
                kept.push(item);
            } else {
                kept.push(Object::Dictionary(annot));
            }
        }
        set_annots(doc, page, kept)?;
    }
    Ok(())
}

fn unembedded_fonts(doc: &Document, root: &Object) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut seen = HashSet::new();
    let mut waiting = vec![root];
    while let Some(object) = waiting.pop() {
        match object {
            Object::Reference(id) => {
                if seen.insert(*id) {
                    waiting.extend(doc.get_object(*id).ok());
                }
            }
            Object::Array(items) => waiting.extend(items),
            Object::Stream(stream) => waiting.extend(stream.dict.iter().map(|(_, value)| value)),
            Object::Dictionary(dict) => {
                found.extend(unembedded_font(doc, dict));
                waiting.extend(dict.iter().map(|(_, value)| value));
            }
            _ => {}
        }
    }
    found
}

fn unembedded_font(doc: &Document, dict: &Dictionary) -> Option<String> {
    let simple = matches!(
        dict.get(b"Subtype").ok().and_then(name_of).as_deref(),
        Some("Type1" | "MMType1" | "TrueType" | "CIDFontType0" | "CIDFontType2")
    );
    if !dict.has_type(b"Font") || !simple {
        return None;
    }
    let descriptor = dict
        .get(b"FontDescriptor")
        .ok()
        .and_then(|descriptor| get_dict(doc, descriptor));
    let embedded = descriptor.is_some_and(|descriptor| {
        [&b"FontFile"[..], b"FontFile2", b"FontFile3"]
            .iter()
            .any(|key| descriptor.has(key))
    });
    (!embedded).then(|| {
        dict.get(b"BaseFont")
            .ok()
            .and_then(name_of)
            .unwrap_or_else(|| "unnamed font".to_owned())
    })
}

fn pages_missing_fonts(doc: &Document) -> Vec<bool> {
    page_ids(doc)
        .into_iter()
        .map(|page| {
            inherited(doc, page, b"Resources")
                .is_some_and(|resources| !unembedded_fonts(doc, &resources).is_empty())
        })
        .collect()
}

#[cfg(target_os = "macos")]
fn letters(page: &Page<'_>) -> usize {
    page_text(page, false)
        .text
        .chars()
        .filter(|letter| !letter.is_whitespace())
        .count()
}

#[cfg(target_os = "macos")]
fn embed_fonts(doc: &mut Document, original: &Pdf, label: &str) -> Result<()> {
    let wanted = pages_missing_fonts(doc);
    let mut unturned = doc.clone();
    for page in page_ids(doc) {
        unturned.get_dictionary_mut(page)?.set("Rotate", 0);
    }
    let bytes = super::quartz::embed_fonts(&to_bytes(&mut unturned)?)?;
    let redrawn = open_pdf_bytes(bytes.clone(), None, label)?;
    let mut source = open_bytes(&bytes, None, label)?;
    source.renumber_objects_with(doc.max_id + 1);
    let mut taken = Vec::new();
    for (index, (page, from)) in page_ids(doc).into_iter().zip(page_ids(&source)).enumerate() {
        let (Some(before), Some(after)) = (original.pages().get(index), redrawn.pages().get(index))
        else {
            continue;
        };
        if !wanted.get(index).copied().unwrap_or(false) || letters(after) < letters(before) {
            continue;
        }
        let content = source.get_dictionary(from)?.get(b"Contents")?.clone();
        let resources = inherited(&source, from, b"Resources")
            .unwrap_or_else(|| Object::Dictionary(Dictionary::new()));
        taken.push((page, content, resources));
    }
    doc.max_id = source.max_id;
    doc.objects.extend(source.objects);
    for (page, content, resources) in taken {
        let dict = doc.get_dictionary_mut(page)?;
        dict.set("Contents", content);
        dict.set("Resources", resources);
        drop(dict.remove(b"Group"));
    }
    Ok(())
}

pub fn to_pdfa(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let mut doc = load(args, &input)?;
    let flatten = args.str("mode")? == "flatten";
    let label = input.display().to_string();
    let mut dropped = Vec::new();
    if !flatten {
        dropped = flatten_annotations(&mut doc)?.dropped;
    }
    let pdf = open_pdf_bytes(to_bytes(&mut doc.clone())?, None, &label)?;
    #[cfg(target_os = "macos")]
    if !flatten && pages_missing_fonts(&doc).contains(&true) {
        embed_fonts(&mut doc, &pdf, &label)?;
    }
    let mask = if flatten {
        vec![true; page_ids(&doc).len()]
    } else {
        pages_missing_fonts(&doc)
    };
    let pictures = mask.iter().filter(|chosen| **chosen).count();
    let mut flattened = 0;
    if pictures > 0 {
        let look = Look {
            dpi: 200.0,
            quality: 90,
            gray: false,
        };
        let tracker = crate::progress::Tracker::new(pictures as u64, "pages");
        flattened = rasterize(
            &mut doc,
            &pdf,
            &mask,
            look,
            &mut |_, page| Ok(own_text(page)),
            &mut || tracker.advance(1),
        )?;
    }
    strip_disallowed(&mut doc)?;
    let info_title = doc
        .trailer
        .get(b"Info")
        .ok()
        .and_then(|info| get_dict(&doc, info))
        .and_then(|info| info.get(b"Title").ok())
        .and_then(|title| text_of(&doc, title))
        .filter(|title| !title.trim().is_empty());
    let title = args
        .opt_str("title")
        .map(str::to_owned)
        .or(info_title)
        .unwrap_or_else(|| {
            input
                .file_stem()
                .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned())
        });
    let now = jiff::Timestamp::now();
    let stamp = now.strftime("%Y-%m-%dT%H:%M:%SZ").to_string();
    let metadata = doc.add_object(
        Stream::new(
            dictionary! { "Type" => "Metadata", "Subtype" => "XML" },
            xmp(&title, &stamp).into_bytes(),
        )
        .with_compression(false),
    );
    let profile = doc.add_object(Stream::new(dictionary! { "N" => 3 }, srgb_profile()));
    let intent = dictionary! {
        "Type" => "OutputIntent",
        "S" => "GTS_PDFA1",
        "OutputConditionIdentifier" => Object::string_literal(SRGB),
        "Info" => Object::string_literal(SRGB),
        "RegistryName" => Object::string_literal("http://www.color.org"),
        "DestOutputProfile" => profile,
    };
    let date = pdf_date(now);
    let info = doc.add_object(dictionary! {
        "Title" => Object::String(utf16(&title), StringFormat::Hexadecimal),
        "Producer" => Object::string_literal("Kimoyo"),
        "Creator" => Object::string_literal("Kimoyo"),
        "CreationDate" => Object::string_literal(date.as_str()),
        "ModDate" => Object::string_literal(date.as_str()),
    });
    doc.trailer.set("Info", info);
    let catalog = doc.catalog_mut().context("the PDF has no catalog")?;
    catalog.set("Metadata", metadata);
    catalog.set("OutputIntents", vec![Object::Dictionary(intent)]);
    "1.7".clone_into(&mut doc.version);
    let id = blake3::hash(&to_bytes(&mut doc.clone())?).as_bytes()[..16].to_vec();
    doc.trailer.set(
        "ID",
        vec![
            Object::String(id.clone(), StringFormat::Hexadecimal),
            Object::String(id, StringFormat::Hexadecimal),
        ],
    );
    let path = pdf_target(args, &input, "pdfa");
    let missing = doc
        .trailer
        .get(b"Root")
        .map(|root| unembedded_fonts(&doc, root))
        .unwrap_or_default();
    save(&mut doc, &path)?;
    let mut out = Output::written(
        &[path],
        json!({
            "pages": page_ids(&doc).len(),
            "written_to": "PDF/A-2b rules",
            "mode": if flatten { "flatten" } else { "vector" },
            "pages_flattened": flattened,
            "fonts_not_embedded": missing,
            "dropped_without_appearance": dropped,
        }),
    );
    if !missing.is_empty() {
        out.text.push_str(&format!(
            "\nThese fonts could not be embedded: {}",
            missing.iter().cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    Ok(out)
}

fn utf16(text: &str) -> Vec<u8> {
    if text.is_ascii() {
        return text.as_bytes().to_vec();
    }
    let mut bytes = vec![0xFE, 0xFF];
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_be_bytes());
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::{srgb_profile, xmp};

    #[test]
    fn the_srgb_profile_has_a_consistent_header_and_tag_table() {
        let profile = srgb_profile();
        let size = u32::from_be_bytes(profile[0..4].try_into().unwrap()) as usize;
        assert_eq!(size, profile.len());
        assert_eq!(&profile[36..40], b"acsp");
        assert_eq!(&profile[12..24], b"mntrRGB XYZ ");
        let count = u32::from_be_bytes(profile[128..132].try_into().unwrap()) as usize;
        assert_eq!(count, 9);
        for entry in 0..count {
            let at = 132 + entry * 12;
            let offset = u32::from_be_bytes(profile[at + 4..at + 8].try_into().unwrap()) as usize;
            let length = u32::from_be_bytes(profile[at + 8..at + 12].try_into().unwrap()) as usize;
            assert!(offset.is_multiple_of(4));
            assert!(offset + length <= profile.len());
        }
    }

    #[test]
    fn the_metadata_names_pdfa_2b_and_escapes_the_title() {
        let packet = xmp("Q&A <draft>", "2026-01-02T03:04:05Z");
        assert!(
            packet
                .contains("<pdfaid:part>2</pdfaid:part><pdfaid:conformance>B</pdfaid:conformance>")
        );
        assert!(packet.contains("Q&amp;A &lt;draft&gt;"));
    }
}
